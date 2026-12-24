#!/usr/bin/env python3
"""公式カードデータベースの詳細ページから、カードの効果文を取得する。

data/pkhof-cards.json の全カードのうち、キャッシュ（.cache/card-texts.json）に無いものを
1 枚ずつ取得し、data/card-texts.json に書き出す。中断しても次回は続きから取得する。
全件でおよそ 4〜5 時間かかる。標準ライブラリだけを使う。

ポケモン（画像ファイル名が _P_）のページからは、同じページからポケモンの詳細（det:
タイプ・進化段階・HP・図鑑番号・カード番号・特性名・ワザ名とダメージ）も取り出し、
.cache/details.json に保存して、書き出しのときに data/pkhof-cards.json の det に入れる
（ptcg-champion-stage の build_card_details.py の代わり。同じページを 2 回取得しないため）。

SV 期とメガ期のポケモンは、ページの「進化」の節から進化の系統も取り出し、
.cache/evolutions.json に保存して data/evolutions.json に書き出す。

  python3 -I scripts/fetch_card_texts.py             未取得の分を取得して書き出す
  python3 -I scripts/fetch_card_texts.py --evolution 進化の系統が未取得の進化ポケモンだけを取得する
  python3 -I scripts/fetch_card_texts.py --merge     取得せずにキャッシュから書き出すだけ
  python3 -I scripts/fetch_card_texts.py --parse F   保存した詳細ページの HTML を解析して表示する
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
EVO_OUTPUT = os.path.join(ROOT, "data", "evolutions.json")
EVO_CACHE = os.path.join(ROOT, ".cache", "evolutions.json")
REGULATIONS = os.path.join(ROOT, "data", "regulations.json")
EVO_MISSING = os.path.join(ROOT, ".cache", "evolutions-missing.tsv")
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

# 進化の系統を取るエキスパンション（SV と M で始まる記号。M で始まる古いものは除く）。
# ほかのエキスパンションは、エクストラで使えるカードだけを取る
EVO_PREFIXES = ("SV", "M")
EVO_OLD_SETS = {"MPS08", "MDB", "MG_pcgbw", "MMB-P", "MMB-S"}
EVO_HEAD = '<h2 class="mt20">進化</h2>'
# 名前の中のアイコン（ptcg-core の text::clean_name と同じ）
NAME_ICONS = {"megamark": "M", "prismstar": "◇"}
NAME_ICON_RE = re.compile(r'<span class="pcg pcg-([a-z]+)">\s*</span>')
EVO_TOKEN_RE = re.compile(
    r'<div class="evolution evbox">'
    r'|<div class="(evolution|(?:evolution )?in-box) ev_(on|off)">\s*<a[^>]*>(.*?)</a>\s*(<div class="arrow_)?',
    re.S,
)
# 古いページでは、段の中の印が <a> に付いている
EVO_INNER_MARK_RE = re.compile(r'<div class="evolution ev_(?:on|off)">\s*<a class="in-box ev_(on|off)"')
EVO_ANCHOR_BOX_RE = re.compile(r'<a class="in-box ev_(on|off)"')
# 化石から復元するポケモンの下に並ぶ見出し。カードではない
EVO_RESTORED = "復元"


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


def clean_name(fragment):
    """カード名の HTML を文字列にする。M マークなどのアイコンは文字に直す。"""
    return clean(NAME_ICON_RE.sub(lambda m: NAME_ICONS.get(m.group(1), ""), fragment))


def evolution_section(page):
    """「進化」の節の HTML。無ければ空文字。"""
    page = re.sub(r"\s+", " ", page.replace("&nbsp;", " "))
    at = page.find(EVO_HEAD)
    if at < 0:
        return ""
    end = page.find('class="SubSection', at)
    return page[at : end if end > 0 else len(page)]


def parse_evolution(section):
    """「進化」の節を {"from": [進化元の名前...], "line": [[たねの名前...], [1 進化...], ...]} にする。

    節が無ければ None。このカードが系統に無ければ stage が None になる。
    """
    if not section:
        return None
    section = EVO_INNER_MARK_RE.sub(r'<div class="evolution ev_\1"> <a', section)
    section = EVO_ANCHOR_BOX_RE.sub(r'<div class="in-box ev_\1"> <a', section)
    # 上（最終の進化）から順に並ぶ。分岐は evbox に 2 枚ずつ入る
    units = []
    for m in EVO_TOKEN_RE.finditer(section):
        if m.group(1) is None:
            units.append({"box": True, "items": []})
            continue
        item = (clean_name(m.group(3)), m.group(2) == "on", bool(m.group(4)))
        if m.group(1) == "evolution":
            units.append({"box": False, "items": [item]})
        elif units and units[-1]["box"]:
            units[-1]["items"].append(item)
    # 矢印は上の段へ進化することを表す。矢印の無い evbox は前の段に含め
    # （イーブイの進化先、BREAK の下のライチュウと並ぶアローラライチュウなど）、
    # 矢印のある evbox は前の段にも矢印があるときだけ含める（ケムッソの系統は別の段）
    levels = []
    for unit in units:
        if not unit["items"]:
            continue
        arrow = any(i[2] for i in unit["items"])
        last = levels[-1] if levels else None
        if unit["box"] and last and (not arrow or last["box"] and last["arrow"]):
            last["items"].extend(unit["items"])
            last["arrow"] = last["arrow"] or arrow
        else:
            levels.append({"box": unit["box"], "arrow": arrow, "items": list(unit["items"])})
    levels = [lv for lv in levels if [i[0] for i in lv["items"]] != [EVO_RESTORED]]
    names = [[i[0] for i in lv["items"]] for lv in levels]
    here = [n for n, lv in enumerate(levels) if any(i[1] for i in lv["items"])]
    if not names or len(here) > 1:
        return None
    if not here:
        return {"from": [], "line": names[::-1], "stage": None}
    below = names[here[0] + 1] if here[0] + 1 < len(names) else []
    return {"from": below, "line": names[::-1], "stage": len(names) - 1 - here[0]}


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


def extra_cards():
    """エクストラで使えるカードの ID。data/regulations.json が無ければ空。"""
    if not os.path.exists(REGULATIONS):
        return set()
    with open(REGULATIONS, encoding="utf-8") as f:
        return {str(i) for i in json.load(f)["extra"]}


def evo_targets(index, det_cache):
    """進化の系統を取るポケモンの {カードID: (名前, 記号, 進化段階)}。

    進化段階は .cache/details.json から取り、無ければ None（索引を作り直した直後の新しいカードなど）。
    """
    det = {**index.get("det", {}), **{k: v for k, v in det_cache.items() if v}}
    extra = extra_cards()
    out = {}
    for c in index["cards"]:
        recent = c[2].startswith(EVO_PREFIXES) and c[2] not in EVO_OLD_SETS
        if "_P_" in c[3] and (recent or str(c[0]) in extra):
            d = det.get(str(c[0]))
            if d and not d[0]:  # 画像ファイル名が _P_ の基本エネルギー
                continue
            out[str(c[0])] = (c[1], c[2], d[1] if d else None)
    return out


STAGE_LEVELS = {"1進化": 1, "2進化": 2}


def report_evolutions(targets, evolutions, evo_cache):
    """進化元が取れなかったか確かでない進化ポケモンを表示してファイルに書く。"""
    rows = []
    for card_id, (name, sym, stage) in targets.items():
        if stage == "たね":
            continue
        evo = evolutions.get(card_id)
        if stage is None and evo and evo["from"]:
            continue
        if stage is None:
            reason = "進化段階が不明"
        elif card_id not in evo_cache:
            reason = "未取得"
        elif evo_cache[card_id] is None:
            reason = "ページが無い"
        elif not evo:
            reason = "節が無いか解析できない"
        elif not evo["from"]:
            reason = "進化元が無い"
        elif len(evo["from"]) > 1:
            reason = "進化元が複数"
        elif evo.get("by_stage"):
            reason = "進化段階から進化元を決めた"
        else:
            continue
        rows.append(f"{card_id}\t{name}\t{sym}\t{stage or ''}\t{reason}")
    os.makedirs(os.path.dirname(EVO_MISSING), exist_ok=True)
    with open(EVO_MISSING, "w", encoding="utf-8") as f:
        f.write("ID\t名前\t記号\t進化段階\t理由\n")
        f.writelines(r + "\n" for r in rows)
    print(f"進化元が取れなかったか確かでないカード {len(rows)} 枚（{EVO_MISSING}）")
    for r in rows:
        print("  " + r)


def export_evolutions(index, det_cache, evo_cache):
    """今の対象のうちキャッシュにあるものを解析して書き出し、取れなかったものを表示する。"""
    targets = evo_targets(index, det_cache)
    evolutions = {}
    for card_id in sorted(targets, key=int):
        evo = parse_evolution(evo_cache.get(card_id))
        if not evo:
            continue
        # 系統の位置が進化段階と合わなければ、進化段階の 1 つ下の段を進化元にする
        # （カジッチュから進化するアップリューが、カミッチュの上に並ぶなど）
        level = STAGE_LEVELS.get(targets[card_id][2])
        if level and evo["stage"] != level and level <= len(evo["line"]) - 1:
            evo["from"] = evo["line"][level - 1]
            evo["by_stage"] = True
        elif evo["stage"] is None:
            continue
        evolutions[card_id] = evo
    cards = {k: {"from": v["from"], "line": v["line"]} for k, v in evolutions.items()}
    write_json(EVO_OUTPUT, {"v": 1, "built": datetime.date.today().isoformat(), "cards": cards})
    print(f"{EVO_OUTPUT} に書き出しました: {len(cards)} 枚")
    report_evolutions(targets, evolutions, evo_cache)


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
        print(json.dumps(parse_evolution(evolution_section(page)), ensure_ascii=False))
        return
    cache = load_cache()
    det_cache = load_cache(DET_CACHE)
    evo_cache = load_cache(EVO_CACHE)
    if argv[:1] == ["--merge"]:
        export(cache, det_cache)
        if os.path.exists(INDEX):
            with open(INDEX, encoding="utf-8") as f:
                export_evolutions(json.load(f), det_cache, evo_cache)
        else:
            print("data/pkhof-cards.json が無いので、進化の系統は書き出しません")
        return
    if not os.path.exists(INDEX):
        sys.exit("data/pkhof-cards.json がありません。先に mise run data を実行してください")
    with open(INDEX, encoding="utf-8") as f:
        index = json.load(f)
    evolution_only = argv[:1] == ["--evolution"]
    pokemon = {str(c[0]) for c in index["cards"] if "_P_" in c[3]}
    targets = evo_targets(index, det_cache)
    # 進化の系統は、たね以外と進化段階が不明なものが未取得なら取得する
    evo_todo = {k for k, v in targets.items() if v[2] != "たね" and k not in evo_cache}
    if evolution_only:
        unknown = sum(1 for k in evo_todo if targets[k][2] is None)
        print(f"進化ポケモン {len(evo_todo) - unknown} 枚、進化段階が不明 {unknown} 枚")
    todo = [
        str(c[0])
        for c in index["cards"]
        if str(c[0]) in evo_todo
        or (
            not evolution_only
            and (str(c[0]) not in cache or (str(c[0]) in pokemon and str(c[0]) not in det_cache))
        )
    ]
    total = len(todo)
    print(f"未取得 {total} 枚（取得済み {len(evo_cache) if evolution_only else len(cache)} 枚）")

    def save():
        if not evolution_only:
            write_json(CACHE, cache)
        write_json(DET_CACHE, det_cache)
        write_json(EVO_CACHE, evo_cache)

    try:
        for n, card_id in enumerate(todo, 1):
            try:
                page = fetch(card_id)
                if not evolution_only:
                    cache[card_id] = parse(page) if page else None
                if card_id in pokemon and (not evolution_only or card_id not in det_cache):
                    det_cache[card_id] = parse_det(page) if page else None
                if card_id in targets:
                    # 節の HTML を残し、解析の規則を直しても取り直さずに済むようにする
                    evo_cache[card_id] = evolution_section(page) if page else None
            except Exception as e:  # 1 枚の失敗では止めず、次回に取り直す
                print(f"  {card_id}: {e}", file=sys.stderr)
            if n % SAVE_EVERY == 0:
                save()
                left = (total - n) * (WAIT + 0.2) / 60
                print(f"{n}/{total} 枚（残り約 {left:.0f} 分）")
            time.sleep(WAIT)
    finally:
        save()
    if not evolution_only:
        export(cache, det_cache)
    export_evolutions(index, det_cache, evo_cache)


if __name__ == "__main__":
    main(sys.argv[1:])
