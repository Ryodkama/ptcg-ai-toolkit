#!/usr/bin/env python3
"""カード索引にレアリティ（rar）、種類（tk）、「れんげき」「古代」などの区分（grp）を書き込む。

公式の検索 API に絞り込みを付けて全ページのカードID を集め、.cache/tags.json に保存してから
data/pkhof-cards.json に書き込む。--merge なら取得せずに保存済みの結果を書き込むだけ。
標準ライブラリだけを使う。実行: python3 -I scripts/build_card_tags.py [--merge]
"""

import json
import os
import sys
import time
import urllib.error
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INDEX = os.path.join(ROOT, "data", "pkhof-cards.json")
CACHE = os.path.join(ROOT, ".cache", "tags.json")
API = "https://www.pokemon-card.com/card-search/resultAPI.php?keyword=&regulation_sidebar_form=all&page={page}&{query}"
UA = "Mozilla/5.0 (pkhof card index builder; internal use)"
WAIT = 0.5
RETRIES = 3

RARITIES = [
    ("C", "com"), ("U", "unc"), ("R", "rac"), ("RR", "rr"), ("RRR", "rrr"), ("AR", "ar"),
    ("SR", "sr"), ("SAR", "sar"), ("MUR", "mur"), ("MA", "ma"), ("UR", "ur"), ("BWR", "bwr"),
    ("S", "scl"), ("SSR", "ssr"), ("HR", "hr"), ("CHR", "chr"), ("CSR", "csr"), ("FUR", "fur"),
    ("TR", "tr"),
]
KINDS = [
    ("tr", "se_ta=trainer&sc_tr_tr=1"),
    ("tool", "se_ta=trainer&sc_tr_goods=1"),
    ("sp", "se_ta=trainer&sc_tr_sp=1"),
    ("st", "se_ta=trainer&sc_tr_st=1"),
    ("ace", "se_ta=trainer&sc_tr_acespec=1"),
    ("esp", "se_ta=energy&sc_energy_special=1"),
    ("eace", "se_ta=energy&sc_en_acespec=1"),
]
# カードの区分。1 枚が複数に入る。tk はカードの種類の判定に使うので、分けて持つ。
GROUPS = [
    ("ichigeki", "battle_style_ichi=1"),  # 「いちげき」
    ("rengeki", "battle_style_ren=1"),  # 「れんげき」
    ("fusion", "battle_style_fus=1"),  # 「フュージョン」
    ("ancient", "sc_type_ancient=1"),  # 「古代」
    ("future", "sc_type_future=1"),  # 「未来」
    ("prism", "sc_pm_prism=1"),  # プリズムスター
    ("terastal", "se_ta=pokemon&sc_pm_terrastal=1"),  # テラスタル
    ("ex", "se_ta=pokemon&sc_pm_ex3=1"),  # ポケモンex
    ("mega_ex", "se_ta=pokemon&sc_pm_megaevo_ex=1"),  # メガシンカex
    ("v", "se_ta=pokemon&sc_pm_pokev=1"),  # ポケモンV（VMAX、VSTAR、V-UNION を含む）
    ("vmax", "se_ta=pokemon&sc_pm_evo_vmax=1"),  # ポケモンVMAX
    ("vstar", "se_ta=pokemon&sc_pm_vstar=1"),  # ポケモンVSTAR
    ("vunion", "se_ta=pokemon&sc_pm_vunion=1"),  # ポケモンV-UNION
    ("radiant", "se_ta=pokemon&sc_pm_shining=1"),  # かがやくポケモン
    ("gx", "se_ta=pokemon&sc_pm_gx=1"),  # ポケモンGX
    ("ub", "se_ta=pokemon&sc_pm_ub=1"),  # ウルトラビースト
    ("alola", "se_ta=pokemon&sc_ab_aurora=1"),  # アローラポケモン
    ("ex_old", "se_ta=pokemon&sc_pm_ex2=1"),  # ポケモンEX
    ("m_evo", "se_ta=pokemon&sc_pm_megaevo=1"),  # M進化
    ("break", "se_ta=pokemon&sc_pm_breakevo=1"),  # BREAK進化
    ("restored", "se_ta=pokemon&sc_pm_restore=1"),  # 復元
    ("dual", "se_ta=pokemon&sc_pm_dual=1"),  # デュアルタイプ
    ("trait", "se_ta=pokemon&sc_ab_ancient=1"),  # 古代能力
    ("plasma_p", "se_ta=pokemon&sc_pm_plasma_p=1"),  # プラズマ団のポケモン
    ("plasma_t", "se_ta=trainer&sc_pm_plasma_t=1"),  # プラズマ団のトレーナーズ
    ("plasma_e", "se_ta=energy&sc_pm_plasma_e=1"),  # プラズマ団のエネルギー
    ("flare", "se_ta=trainer&sc_tr_flare=1"),  # フレア団ハイパーギア
    ("great", "se_ta=pokemon&sc_pm_great=1"),  # グレートポケモン
    ("legend", "se_ta=pokemon&sc_pm_legend=1"),  # 伝説（LEGEND）
    ("sp", "se_ta=pokemon&sc_pm_sp=1"),  # SP
    ("lv_x", "se_ta=pokemon&sc_pm_evo_x=1"),  # LV.X
]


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


def fetch_ids(label, query):
    ids = []
    page, max_page, hit = 1, 1, 0
    while page <= max_page:
        data = fetch_json(API.format(page=page, query=query))
        if page == 1:
            max_page = int(data.get("maxPage") or 1)
            hit = int(data.get("hitCnt") or 0)
        ids.extend(int(c["cardID"]) for c in data.get("cardList") or [])
        page += 1
        time.sleep(WAIT)
    ids = sorted(set(ids))
    if len(ids) < hit:
        print(f"注意: {label} は {len(ids)} 枚で、hitCnt {hit} より少ないです", file=sys.stderr)
    print(f"  {label}: {len(ids)} 枚")
    return ids


def save_json(path, value):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(value, f, ensure_ascii=False, separators=(",", ":"))
    os.replace(tmp, path)


def main(argv):
    if argv[:1] == ["--merge"]:
        with open(CACHE, encoding="utf-8") as f:
            tags = json.load(f)
    else:
        tags = {"rar": {}, "tk": {}, "grp": {}}
        for label, code in RARITIES:
            tags["rar"][label] = fetch_ids(label, f"sc_rare_{code}=1")
        for label, query in KINDS:
            tags["tk"][label] = fetch_ids(label, query)
        for label, query in GROUPS:
            tags["grp"][label] = fetch_ids(label, query)
        save_json(CACHE, tags)
    with open(INDEX, encoding="utf-8") as f:
        index = json.load(f)
    index["rar"] = tags["rar"]
    index["tk"] = tags["tk"]
    if "grp" in tags:  # 区分を取る前のキャッシュには無い
        index["grp"] = tags["grp"]
    save_json(INDEX, index)
    print(f"{INDEX} に rar、tk、grp を書き込みました")


if __name__ == "__main__":
    main(sys.argv[1:])
