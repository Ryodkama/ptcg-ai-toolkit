#!/usr/bin/env python3
"""カード索引 data/pkhof-cards.json の土台（cards, sets, dex）を作る。

- 公式の検索 API の全ページからカードID・カード名・画像ファイル名を集める
- PokéAPI から図鑑番号 → 日本語名（1〜1025）を集める
- TCGdex からエキスパンション記号 → 公式の枚数を集める

途中経過は .cache/index-pages.json と .cache/dex.json に保存し、中断しても続きから再開する。
rar・tk は build_card_tags.py、det は fetch_card_texts.py が追記する。
標準ライブラリだけを使う。実行: python3 -I scripts/build_card_index.py [出力先]
"""

import datetime
import json
import os
import sys
import time
import urllib.error
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_OUTPUT = os.path.join(ROOT, "data", "pkhof-cards.json")
CACHE_DIR = os.path.join(ROOT, ".cache")
PAGES_CACHE = os.path.join(CACHE_DIR, "index-pages.json")
DEX_CACHE = os.path.join(CACHE_DIR, "dex.json")

API = "https://www.pokemon-card.com/card-search/resultAPI.php?keyword=&regulation_sidebar_form=all&page={}"
POKEAPI = "https://pokeapi.co/api/v2/pokemon-species/{}"
TCGDEX = "https://api.tcgdex.net/v2/ja/sets"
IMG_PREFIX = "/assets/images/card_images/large/"
IMG_BASE = "https://www.pokemon-card.com" + IMG_PREFIX
UA = "Mozilla/5.0 (pkhof card index builder; internal use)"
DEX_MAX = 1025
RETRIES = 4


def fetch_json(url):
    for attempt in range(1, RETRIES + 1):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": UA})
            with urllib.request.urlopen(req, timeout=30) as res:
                return json.loads(res.read().decode("utf-8"))
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as e:
            if attempt == RETRIES:
                raise
            print(f"  再試行 {attempt}/{RETRIES}: {url}: {e}", file=sys.stderr)
            time.sleep(2 * attempt)


def load(path, default):
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    return default


def save(path, value):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(value, f, ensure_ascii=False, separators=(",", ":"))
    os.replace(tmp, path)


def fetch_pages():
    """{ページ番号(文字列): cardList} を返す。"""
    pages = load(PAGES_CACHE, {})
    first = fetch_json(API.format(1))
    max_page = int(first["maxPage"])
    print(f"検索 API: {first['hitCnt']} 枚, {max_page} ページ（取得済み {len(pages)} ページ）")
    pages["1"] = first["cardList"]
    for page in range(2, max_page + 1):
        if str(page) in pages:
            continue
        time.sleep(0.4)
        pages[str(page)] = fetch_json(API.format(page))["cardList"]
        if page % 20 == 0:
            save(PAGES_CACHE, pages)
            print(f"  {page}/{max_page} ページ")
    save(PAGES_CACHE, pages)
    return pages, int(first["hitCnt"])


def build_cards(pages):
    cards = {}
    for page in sorted(pages, key=int):
        for c in pages[page]:
            card_id = int(c["cardID"])
            if card_id in cards:
                continue
            thumb = c.get("cardThumbFile") or ""
            if not thumb.startswith(IMG_PREFIX):
                continue
            rest = thumb[len(IMG_PREFIX) :]
            if "/" not in rest:
                continue
            set_code, file = rest.split("/", 1)
            name = c.get("cardNameViewText") or c.get("cardNameAltText") or ""
            cards[card_id] = [card_id, name, set_code, file]
    return [cards[k] for k in sorted(cards)]


def fetch_dex():
    dex = load(DEX_CACHE, {})
    print(f"PokéAPI: 図鑑 {DEX_MAX} 種（取得済み {len(dex)}）")
    for n in range(1, DEX_MAX + 1):
        if str(n) in dex:
            continue
        time.sleep(0.1)
        data = fetch_json(POKEAPI.format(n))
        names = {x["language"]["name"]: x["name"] for x in data.get("names", [])}
        dex[str(n)] = names.get("ja-hrkt") or names.get("ja") or ""
        if n % 100 == 0:
            save(DEX_CACHE, dex)
            print(f"  {n}/{DEX_MAX}")
    save(DEX_CACHE, dex)
    return {k: dex[k] for k in sorted(dex, key=int)}


def fetch_sets():
    sets = {}
    for s in fetch_json(TCGDEX):
        official = (s.get("cardCount") or {}).get("official")
        if official:
            sets[s["id"]] = official
    print(f"TCGdex: {len(sets)} エキスパンション")
    return sets


def main(argv):
    output = argv[0] if argv else DEFAULT_OUTPUT
    pages, hit = fetch_pages()
    cards = build_cards(pages)
    if len(cards) < hit:
        print(f"注意: 取得できたカードは {len(cards)} 枚で、検索 API の総数 {hit} 枚より少ないです", file=sys.stderr)
    dex = fetch_dex()
    sets = fetch_sets()
    index = {
        "v": 1,
        "built": datetime.date.today().isoformat(),
        "source": "www.pokemon-card.com",
        "imgBase": IMG_BASE,
        "sets": sets,
        "dex": dex,
        "cards": cards,
    }
    save(output, index)
    print(f"{output} に書き出しました: {len(cards)} 枚")


if __name__ == "__main__":
    main(sys.argv[1:])
