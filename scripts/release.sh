#!/usr/bin/env bash
# 版の決定から GitHub Release までを自動で行う（macOS で実行。mise run release）。
#
#   scripts/release.sh [-n]
#     -n  何もせずに、次の版と CHANGELOG に入る内容を表示するだけ
#
# 1. 前回のタグ以降のコミット（Conventional Commits）から git-cliff で次の版を決める
#    （feat → 0.x の x を上げる、そのほか → 最後の桁を上げる。1.0.0 までは互換性の無い変更も x）
# 2. Cargo.toml と Cargo.lock の版、CHANGELOG.md を更新する
# 3. 各 OS 向けにビルドし（scripts/dist.sh）、bin/ptcg も作り直す
# 4. 「chore(release): vX.Y.Z」をコミットしてタグを付け、push する
# 5. GitHub の非公開リポジトリに Release を作る（scripts/release-github.sh）
#
# 前回のタグ以降にコミットが無いときは「データだけの更新」とみなし、同じ版で作り直して
# Release の添付を差し替える（mise run collect でデータを取り直したとき）。
set -euo pipefail
cd "$(dirname "$0")/.."

# SDKROOT が存在しない SDK を指していると C のビルド（aws-lc-sys）が失敗するので、今の SDK に直す
if [ "$(uname -s)" = Darwin ] && { [ -z "${SDKROOT:-}" ] || [ ! -d "$SDKROOT" ]; }; then
  SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
  export SDKROOT
fi

DRY_RUN=0
while getopts "nh" opt; do
  case "$opt" in
    n) DRY_RUN=1 ;;
    h) sed -n '2,16p' "$0"; exit 0 ;;
    *) exit 2 ;;
  esac
done

fail() { echo "$*" >&2; exit 1; }

[ "$(uname -s)" = "Darwin" ] || fail "macOS 向けのビルドがあるため、macOS で実行してください"
command -v git-cliff >/dev/null || fail "git-cliff が必要です（mise install）"
[ "$(git branch --show-current)" = "main" ] || fail "main ブランチで実行してください"
git diff --quiet && git diff --cached --quiet || fail "コミットしていない変更があります"
git remote get-url origin >/dev/null 2>&1 || fail "リモート origin がありません（GitHub のリポジトリを作って git remote add origin してください）"

git fetch --quiet --tags origin
if git rev-parse --verify --quiet "origin/main" >/dev/null; then
  [ "$(git rev-list HEAD..origin/main --count)" = 0 ] || fail "origin/main に取り込んでいないコミットがあります（git pull してください）"
fi

LAST_TAG=$(git describe --tags --abbrev=0 --match 'v[0-9]*' 2>/dev/null || true)
if [ -n "$LAST_TAG" ] && [ "$(git rev-list "$LAST_TAG"..HEAD --count)" = 0 ]; then
  MODE=data
  NEXT=$LAST_TAG
else
  MODE=code
  NEXT=$(git-cliff --bumped-version 2>/dev/null)
fi
VERSION=${NEXT#v}

if [ "$DRY_RUN" = 1 ]; then
  if [ "$MODE" = data ]; then
    echo "前回のタグ $LAST_TAG 以降にコミットが無いので、データだけを更新して $NEXT の添付を差し替えます"
  else
    echo "次の版: ${NEXT}（前回: ${LAST_TAG:-なし}）"
    echo "== CHANGELOG に入る内容"
    git-cliff --unreleased --tag "$NEXT" --strip all
  fi
  exit 0
fi

if [ "$MODE" = code ]; then
  echo "== $NEXT の準備（前回: ${LAST_TAG:-なし}）"
  python3 -I - "$VERSION" <<'PY'
import re, sys
p = "Cargo.toml"
s = open(p, encoding="utf-8").read()
s = re.sub(r'(\[workspace\.package\][^\[]*?\nversion = ")[^"]*(")', r"\g<1>" + sys.argv[1] + r"\g<2>", s, count=1)
open(p, "w", encoding="utf-8").write(s)
PY
  cargo metadata --offline --format-version 1 >/dev/null # Cargo.lock の版を合わせる
  git-cliff --tag "$NEXT" -o CHANGELOG.md
fi

echo "== ビルド"
scripts/dist.sh
cargo install --path crates/ptcg-cli --root . --locked --force --quiet

CARDS=$(target/aarch64-apple-darwin/release/ptcg info --json | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["cards"])')
[ "$CARDS" -gt 0 ] || fail "カードのデータが空です。先に mise run collect でデータを集めてください"

if [ "$MODE" = code ]; then
  git add Cargo.toml Cargo.lock CHANGELOG.md
  git commit -q -m "chore(release): $NEXT"
  git tag -a "$NEXT" -m "ptcg $VERSION"
  git push -q origin HEAD:main "$NEXT"
fi

NOTES=$(mktemp)
trap 'rm -f "$NOTES"' EXIT
git-cliff --latest --strip all > "$NOTES"
scripts/release-github.sh -c "$NOTES"
