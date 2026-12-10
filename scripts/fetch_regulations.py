#!/usr/bin/env python3
"""公式カードデータベースから、レギュレーションごとに使えるカードID の一覧を取得する。

data/regulations.json に {"built", "standard", "extra", "hall"} を書き出す。
標準ライブラリだけを使う。数分で終わる。実行: python3 -I scripts/fetch_regulations.py
"""

import datetime
import json
import os
import sys
import time
import urllib.error
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUTPUT = os.path.join(ROOT, "data", "regulations.json")
API = "https://www.pokemon-card.com/card-search/resultAPI.php"
UA = "Mozilla/5.0 (ptcg-ai-toolkit regulation builder; internal use)"
WAIT = 0.5
RETRIES = 3

# 公式の検索画面のラジオボタンの値
FORMS = [("standard", "XY"), ("extra", "BW"), ("hall", "DP")]


def fetch_json(url):
    for attempt in range(1, RETRIES + 1):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": UA})
            with urllib.request.urlopen(req, timeout=30) as res:
                return json.loads(res.read().decode("utf-8"))
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as e:
            if attempt == RETRIES:
                raise
            print(f"  再試行 {attempt}/{RETRIES}: {e}", file=sys.stderr)
            time.sleep(3 * attempt)


def fetch_ids(form):
    ids = set()
    page = 1
    max_page = 1
    while page <= max_page:
        url = f"{API}?keyword=&regulation_sidebar_form={form}&page={page}"
        data = fetch_json(url)
        if page == 1:
            max_page = int(data.get("maxPage") or 1)
        for card in data.get("cardList") or []:
            ids.add(int(card["cardID"]))
        if page % 50 == 0 or page == max_page:
            print(f"  {form}: {page}/{max_page} ページ（{len(ids)} 枚）")
        page += 1
        if page <= max_page:
            time.sleep(WAIT)
    return sorted(ids)


def main():
    out = {"built": datetime.date.today().isoformat()}
    for key, form in FORMS:
        print(f"{key}（{form}）を取得します")
        out[key] = fetch_ids(form)
        time.sleep(WAIT)
    os.makedirs(os.path.dirname(OUTPUT), exist_ok=True)
    tmp = OUTPUT + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, separators=(",", ":"))
    os.replace(tmp, OUTPUT)
    counts = ", ".join(f"{k} {len(out[k])}" for k, _ in FORMS)
    print(f"{OUTPUT} に書き出しました: {counts}")


if __name__ == "__main__":
    main()
