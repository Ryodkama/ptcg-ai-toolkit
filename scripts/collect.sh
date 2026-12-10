#!/usr/bin/env bash
# 公式サイトなどからカードのデータをすべて集め、data/ に置く（数時間かかる）。
# どの段階も途中経過を .cache/ に保存するので、止めても再実行すれば続きから取得する。
set -euo pipefail
cd "$(dirname "$0")/.."
echo "== $(date '+%F %T') カードの一覧（cards, sets, dex）"
python3 -I -u scripts/build_card_index.py
echo "== $(date '+%F %T') 検索に出てこない別の刷り（cards, alt）"
python3 -I -u scripts/fetch_hidden_cards.py
echo "== $(date '+%F %T') レアリティと種類（rar, tk）"
python3 -I -u scripts/build_card_tags.py
echo "== $(date '+%F %T') レギュレーション"
python3 -I -u scripts/fetch_regulations.py
echo "== $(date '+%F %T') 効果文とポケモンの詳細（det）"
python3 -I -u scripts/fetch_card_texts.py
echo "== $(date '+%F %T') 完了"
