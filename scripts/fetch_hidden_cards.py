#!/usr/bin/env python3
"""公式の検索に出てこないカード（別の刷り）を詳細ページから探し、索引に足す。

公式の検索 API は、名前・効果が同じでイラストやレアリティだけが違う刷り（ミラー版など）を
1 枚にまとめて返すため、残りの刷りのカードIDは検索結果に出てこない（例: SV2a のズバット
43521 は 43362 にまとめられる）。デッキコードにはその ID が入るので、索引に無いと読み込めない。

ここでは、検索で見つかったカードIDの「すき間」を候補にして詳細ページを 1 枚ずつ確かめる。
- 同じエキスパンションの 2 枚に挟まれたすき間
- 40000 以降のすき間（最近のカードは別の刷りが多いため）
ページがあれば（200）名前と画像を取り、無ければ（公式は検索ページへの 302 を返す）飛ばす。

結果は .cache/hidden.json に保存し（中断しても続きから）、data/pkhof-cards.json の cards に
足して、alt（別の刷りのID → 代表のカードID）を書き込む。代表は、同じエキスパンションで
同じ名前の、検索に出てくるカードのうち ID がいちばん小さいもの。ptcg はレアリティ・種類・
レギュレーションを代表から引き継ぐ。標準ライブラリだけを使う。

build_card_index.py は cards を作り直すので、そのあとで --merge を実行し直すこと。

  python3 -I -u scripts/fetch_hidden_cards.py           候補を確かめて索引に足す
  python3 -I -u scripts/fetch_hidden_cards.py --merge   確かめずにキャッシュから足すだけ
"""

import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INDEX = os.path.join(ROOT, "data", "pkhof-cards.json")
CACHE = os.path.join(ROOT, ".cache", "hidden.json")
URL = "https://www.pokemon-card.com/card-search/details.php/card/{}"
UA = "Mozilla/5.0 (ptcg-ai-toolkit hidden card finder; internal use)"
RECENT_FROM = 40000
WAIT = 0.4
RETRIES = 3
SAVE_EVERY = 200

H1_RE = re.compile(r'<h1 class="Heading1[^"]*">(.*?)</h1>', re.S)
IMG_RE = re.compile(r'src="/assets/images/card_images/large/([^/"]+)/([^"/]+)"')


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


OPENER = urllib.request.build_opener(NoRedirect)


def fetch(card_id):
    """詳細ページを取得する。カードが無い（302・404）ときは None。"""
    for attempt in range(1, RETRIES + 1):
        try:
            req = urllib.request.Request(URL.format(card_id), headers={"User-Agent": UA})
            with OPENER.open(req, timeout=30) as res:
                return res.read().decode("utf-8", errors="replace")
        except urllib.error.HTTPError as e:
            if e.code in (301, 302, 303, 404):
                return None
            if attempt == RETRIES:
                raise
        except (urllib.error.URLError, TimeoutError):
            if attempt == RETRIES:
                raise
        time.sleep(3 * attempt)


def parse(page):
    """[名前, エキスパンション記号, 画像ファイル名] を返す。読めないページは None。"""
    name = H1_RE.search(page)
    img = IMG_RE.search(page)
    if not name or not img:
        return None
    # 検索 API の cardNameViewText と同じく、HTML のまま持つ（文字参照やアイコンは ptcg が直す）
    return [name.group(1).strip(), img.group(1), img.group(2)]


def candidates(cards):
    ids = {c[0] for c in cards}
    out = set()
    for a, b in zip(cards, cards[1:]):
        if a[2] == b[2]:
            out.update(range(a[0] + 1, b[0]))
    if cards:
        out.update(range(RECENT_FROM, cards[-1][0]))
    return sorted(out - ids)


def load_json(path, default):
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    return default


def write_json(path, value):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(value, f, ensure_ascii=False, separators=(",", ":"))
    os.replace(tmp, path)


def merge(cache):
    # 書く直前に読み直す（ほかの手順と同時に動いても消し合わないため）
    index = load_json(INDEX, None)
    if index is None:
        sys.exit("data/pkhof-cards.json がありません。先に build_card_index.py を実行してください")
    hidden = {int(k): v for k, v in cache.items() if v}
    visible = [c for c in index["cards"] if c[0] not in hidden]
    first = {}
    for c in sorted(visible):
        first.setdefault((c[2], c[1]), c[0])
    alt = {}
    for card_id, (name, set_code, _file) in sorted(hidden.items()):
        rep = first.get((set_code, name))
        if rep is not None:
            alt[str(card_id)] = rep
    cards = visible + [[k, *v] for k, v in hidden.items()]
    index["cards"] = sorted(cards)
    index["alt"] = alt
    write_json(INDEX, index)
    print(f"{INDEX} に別の刷りを {len(hidden)} 枚足しました（代表が分かったもの {len(alt)} 枚）")


def main(argv):
    cache = load_json(CACHE, {})
    if argv[:1] == ["--merge"]:
        merge(cache)
        return
    index = load_json(INDEX, None)
    if index is None:
        sys.exit("data/pkhof-cards.json がありません。先に build_card_index.py を実行してください")
    known = {int(k) for k, v in cache.items() if v}
    visible = sorted(c for c in index["cards"] if c[0] not in known)
    todo = [i for i in candidates(visible) if str(i) not in cache]
    total = len(todo)
    print(f"未確認 {total} 件（確認済み {len(cache)} 件、見つかった別の刷り {len(known)} 枚）")
    try:
        for n, card_id in enumerate(todo, 1):
            try:
                page = fetch(card_id)
                cache[str(card_id)] = parse(page) if page else None
            except Exception as e:  # 1 件の失敗では止めず、次回に確かめ直す
                print(f"  {card_id}: {e}", file=sys.stderr)
            if n % SAVE_EVERY == 0:
                write_json(CACHE, cache)
                found = sum(1 for v in cache.values() if v)
                left = (total - n) * (WAIT + 0.2) / 60
                print(f"{n}/{total} 件（見つかった {found} 枚、残り約 {left:.0f} 分）")
            time.sleep(WAIT)
    finally:
        write_json(CACHE, cache)
    merge(cache)


if __name__ == "__main__":
    main(sys.argv[1:])
