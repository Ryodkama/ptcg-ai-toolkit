#!/usr/bin/env python3
"""公式カードデータベースの詳細ページから、カードの効果文を取得する。

data/pkhof-cards.json の全カードのうち、キャッシュ（.cache/card-texts.json）に無いものを
1 枚ずつ取得し、data/card-texts.json に書き出す。中断しても次回は続きから取得する。
全件でおよそ 4〜5 時間かかる。標準ライブラリだけを使う。

ポケモン（画像ファイル名が _P_）のページからは、同じページからポケモンの詳細（det:
タイプ・進化段階・HP・図鑑番号・カード番号・特性名・ワザ名とダメージ）も取り出し、
.cache/details.json に保存して、書き出しのときに data/pkhof-cards.json の det に入れる
（ptcg-champion-stage の build_card_details.py の代わり。同じページを 2 回取得しないため）。

  python3 -I scripts/fetch_card_texts.py           未取得の分を取得して書き出す
  python3 -I scripts/fetch_card_texts.py --merge   取得せずにキャッシュから書き出すだけ
  python3 -I scripts/fetch_card_texts.py --parse F 保存した詳細ページの HTML を解析して表示する
"""

import datetime
import html
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INDEX = os.path.join(ROOT, "data", "pkhof-cards.json")
OUTPUT = os.path.join(ROOT, "data", "card-texts.json")
CACHE = os.path.join(ROOT, ".cache", "card-texts.json")
DET_CACHE = os.path.join(ROOT, ".cache", "details.json")
URL = "https://www.pokemon-card.com/card-search/details.php/card/{}"
UA = "Mozilla/5.0 (ptcg-ai-toolkit card text builder; internal use)"
WAIT = 0.4
RETRIES = 3
SAVE_EVERY = 100

ICON_LABELS = {
    "grass": "草",
    "fire": "炎",
    "water": "水",
    "electric": "雷",
    "psychic": "超",
    "fighting": "闘",
    "dark": "悪",
    "steel": "鋼",
    "dragon": "ドラゴン",
    "fairy": "フェアリー",
    "none": "無色",
    "plus": "＋",
}

ICON_RE = re.compile(r'<span class="icon-([a-z]+) icon"></span>')
ABILITY_WORDS = ("特性", "パワー", "ボディー", "能力")


# ---- 解析 ----


def clean(fragment):
    """HTML の断片を文字列にする（アイコンは日本語のタイプ名に置き換える）。"""
    s = ICON_RE.sub(lambda m: ICON_LABELS.get(m.group(1), ""), fragment)
    s = re.sub(r"<br\s*/?>", "\n", s)
    s = re.sub(r"<[^>]+>", "", s)
    s = html.unescape(s)
    lines = [re.sub(r"[ \t]+", " ", line).strip() for line in s.split("\n")]
    return "\n".join(line for line in lines if line)


def paragraphs(fragment):
    out = []
    for m in re.finditer(r"<p[^>]*>(.*?)</p>", fragment, re.S):
        text = clean(m.group(1))
        if text:
            out.append(text)
    return out


def weak_resist(td):
    icons = ICON_RE.findall(td)
    value = clean(ICON_RE.sub("", td))
    if not icons or value in ("", "--"):
        return None
    return {"type": icons[0], "value": value}


def parse(page):
    """詳細ページの HTML を解析する。右側が無ければ None。"""
    page = re.sub(r"\s+", " ", page.replace("&nbsp;", " "))
    left_at = page.find('class="LeftBox')
    right_at = page.find('class="RightBox')
    if right_at < 0:
        return None
    left = page[left_at:right_at] if left_at >= 0 else ""
    right = page[right_at:]
    cut = [p for p in (right.find('class="SubSection'), right.find('<h2 class="mt20">進化')) if p > 0]
    if cut:
        right = right[: min(cut)]

    out = {}
    m = re.search(r">\s*(\d{1,3})\s*/\s*(\d{1,3})\s*<", left)
    if m:
        out["number"] = f"{m.group(1)}/{m.group(2)}"
    m = re.search(r'class="author">.*?<a[^>]*>(.*?)</a>', left, re.S)
    if m:
        out["illustrator"] = clean(m.group(1))

    m = re.search(r"<table.*?</table>", right, re.S)
    if m:
        tds = re.findall(r"<td[^>]*>(.*?)</td>", m.group(0), re.S)
        if len(tds) >= 3:
            out["weakness"] = weak_resist(tds[0])
            out["resistance"] = weak_resist(tds[1])
            out["retreat"] = len(ICON_RE.findall(tds[2]))
        right = right[: m.start()] + right[m.end() :]

    notes, abilities, attacks, rules, texts = [], [], [], [], []
    parts = re.split(r"<h2[^>]*>(.*?)</h2>", right, flags=re.S)
    notes = paragraphs(parts[0])
    for i in range(1, len(parts), 2):
        heading = clean(parts[i])
        body = parts[i + 1]
        if heading == "特別なルール":
            rules.extend(paragraphs(body))
            continue
        if "ワザ" in heading:
            default = "attack"
        elif any(w in heading for w in ABILITY_WORDS):
            default = "ability"
        else:
            texts.extend(paragraphs(body))
            continue
        pending = None
        items = re.split(r"<h4>(.*?)</h4>", body, flags=re.S)
        for j in range(1, len(items), 2):
            head, content = items[j], items[j + 1]
            damage = ""
            m = re.search(r'<span class="f_right[^"]*">(.*?)</span>', head, re.S)
            if m:
                damage = clean(m.group(1))
                head = head[: m.start()] + head[m.end() :]
            cost = ICON_RE.findall(head)
            name = clean(ICON_RE.sub("", head))
            if name in ("特性", "ワザ"):
                pending = "ability" if name == "特性" else "attack"
                continue
            if not name:
                continue
            kind = pending or default
            pending = None
            item = {"name": name, "text": "\n".join(paragraphs(content))}
            if heading not in ("ワザ", "特性"):
                item["section"] = heading
            if kind == "attack":
                item["cost"] = cost
                item["damage"] = damage
                attacks.append(item)
            else:
                abilities.append(item)

    for key, value in (
        ("notes", notes),
        ("abilities", abilities),
        ("attacks", attacks),
        ("rules", rules),
        ("texts", texts),
    ):
        if value:
            out[key] = value
    return out


def parse_det(page):
    """ポケモンの詳細 [タイプ, 進化段階, HP, 図鑑番号, カード番号, [特性名], [[ワザ名, ダメージ]]]。"""
    page = re.sub(r"\s+", " ", page.replace("&nbsp;", " "))
    left_at = page.find('class="LeftBox')
    right_at = page.find('class="RightBox')
    if right_at < 0:
        return None
    left = page[left_at:right_at] if left_at >= 0 else ""
    right = page[right_at:]
    cut = right.find('class="SubSection')
    if cut > 0:
        right = right[:cut]
    m = re.search(r'hp-type">タイプ</span>\s*<span class="icon-([a-z]+) icon"', right)
    ptype = m.group(1) if m else ""
    m = re.search(r'<span class="type">(.*?)</span>', right, re.S)
    stage = re.sub(r"\s+", "", re.sub(r"<[^>]+>", "", m.group(1))) if m else ""
    m = re.search(r'hp-num">(\d+)<', right)
    hp = int(m.group(1)) if m else 0
    m = re.search(r"No\.(\d{1,4})", left)
    dex = int(m.group(1)) if m else 0
    m = re.search(r">\s*(\d{1,3})\s*/\s*(\d{1,3})\s*<", left)
    number = f"{m.group(1)}/{m.group(2)}" if m else ""
    abilities, attacks = [], []
    parts = re.split(r"<h2[^>]*>(.*?)</h2>", right, flags=re.S)
    for i in range(1, len(parts), 2):
        heading = clean(parts[i])
        if "ワザ" in heading:
            default = "attack"
        elif any(w in heading for w in ABILITY_WORDS):
            default = "ability"
        else:
            continue
        pending = None
        for head in re.findall(r"<h4>(.*?)</h4>", parts[i + 1], re.S):
            damage = ""
            m = re.search(r'<span class="f_right[^"]*">(.*?)</span>', head, re.S)
            if m:
                damage = clean(m.group(1))
                head = head[: m.start()] + head[m.end() :]
            name = clean(ICON_RE.sub("", head))
            if name in ("特性", "ワザ"):
                pending = "ability" if name == "特性" else "attack"
                continue
            if not name:
                continue
            kind = pending or default
            pending = None
            if kind == "attack":
                attacks.append([name, damage])
            else:
                abilities.append(name)
    return [ptype, stage, hp, dex, number, abilities, attacks]


# ---- 取得 ----


def fetch(card_id):
    """詳細ページを取得する。404 は空ページとして扱う。"""
    for attempt in range(1, RETRIES + 1):
        try:
            req = urllib.request.Request(URL.format(card_id), headers={"User-Agent": UA})
            with urllib.request.urlopen(req, timeout=30) as res:
                return res.read().decode("utf-8", errors="replace")
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return ""
            if attempt == RETRIES:
                raise
        except (urllib.error.URLError, TimeoutError):
            if attempt == RETRIES:
                raise
        time.sleep(3 * attempt)


def write_json(path, value, compact=True):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        if compact:
            json.dump(value, f, ensure_ascii=False, separators=(",", ":"))
        else:
            json.dump(value, f, ensure_ascii=False)
    os.replace(tmp, path)


def load_cache(path=CACHE):
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    return {}


def export(cache, det_cache):
    cards = {k: v for k, v in cache.items() if v}
    write_json(OUTPUT, {"v": 1, "built": datetime.date.today().isoformat(), "cards": cards})
    size = os.path.getsize(OUTPUT) / 1024 / 1024
    print(f"{OUTPUT} に書き出しました: {len(cards)} 枚, {size:.1f} MB")
    if os.path.exists(INDEX) and det_cache:
        # 書く直前に読み直す（tags と同時に動いても消し合わないため）
        with open(INDEX, encoding="utf-8") as f:
            index = json.load(f)
        index["det"] = {k: v for k, v in sorted(det_cache.items(), key=lambda x: int(x[0])) if v}
        write_json(INDEX, index)
        print(f"{INDEX} に det を書き込みました: {len(index['det'])} 枚")


def main(argv):
    if len(argv) >= 2 and argv[0] == "--parse":
        with open(argv[1], encoding="utf-8") as f:
            page = f.read()
        print(json.dumps(parse(page), ensure_ascii=False, indent=2))
        print(json.dumps(parse_det(page), ensure_ascii=False))
        return
    cache = load_cache()
    det_cache = load_cache(DET_CACHE)
    if argv[:1] == ["--merge"]:
        export(cache, det_cache)
        return
    if not os.path.exists(INDEX):
        sys.exit("data/pkhof-cards.json がありません。先に mise run data を実行してください")
    with open(INDEX, encoding="utf-8") as f:
        index = json.load(f)
    pokemon = {str(c[0]) for c in index["cards"] if "_P_" in c[3]}
    todo = [
        str(c[0])
        for c in index["cards"]
        if str(c[0]) not in cache or (str(c[0]) in pokemon and str(c[0]) not in det_cache)
    ]
    total = len(todo)
    print(f"未取得 {total} 枚（取得済み {len(cache)} 枚）")
    try:
        for n, card_id in enumerate(todo, 1):
            try:
                page = fetch(card_id)
                cache[card_id] = parse(page) if page else None
                if card_id in pokemon:
                    det_cache[card_id] = parse_det(page) if page else None
            except Exception as e:  # 1 枚の失敗では止めず、次回に取り直す
                print(f"  {card_id}: {e}", file=sys.stderr)
            if n % SAVE_EVERY == 0:
                write_json(CACHE, cache)
                write_json(DET_CACHE, det_cache)
                left = (total - n) * (WAIT + 0.2) / 60
                print(f"{n}/{total} 枚（残り約 {left:.0f} 分）")
            time.sleep(WAIT)
    finally:
        write_json(CACHE, cache)
        write_json(DET_CACHE, det_cache)
    export(cache, det_cache)


if __name__ == "__main__":
    main(sys.argv[1:])
