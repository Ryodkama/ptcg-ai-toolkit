#!/usr/bin/env bash
# dist/ の配布物を、GitHub の非公開リポジトリの Release に載せる（先に mise run dist）。
#
#   scripts/release-github.sh [-n] [-c 変更点のファイル]
#     -n  送信せずに、作る Release の内容を表示するだけ
#     -c  リリースノートの先頭に入れる変更点（scripts/release.sh が git-cliff で作る）
#
# ふだんは mise run release（scripts/release.sh）から呼ぶ。
#
# データは公式サイトの利用条件で個人での利用に限るため、リポジトリが公開（PUBLIC）なら止める。
set -euo pipefail
cd "$(dirname "$0")/.."

DRY_RUN=0
CHANGES=""
while getopts "nhc:" opt; do
  case "$opt" in
    n) DRY_RUN=1 ;;
    c) CHANGES=$OPTARG ;;
    h) sed -n '2,11p' "$0"; exit 0 ;;
    *) exit 2 ;;
  esac
done

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TAG="v$VERSION"
BIN=target/aarch64-apple-darwin/release/ptcg
FILES=(
  "dist/ptcg-$VERSION-windows-x86_64.zip"
  "dist/ptcg-$VERSION-macos-arm64.tar.gz"
  "dist/ptcg-$VERSION-macos-x86_64.tar.gz"
  "dist/ptcg-$VERSION-linux-x86_64.tar.gz"
  "dist/SHA256SUMS"
  "skills/ptcg/SKILL.md"
)
for f in "${FILES[@]}" "$BIN"; do
  if [ ! -f "$f" ]; then
    echo "$f がありません。先に mise run dist を実行してください" >&2
    exit 1
  fi
done

command -v gh >/dev/null || { echo "gh（GitHub CLI）が必要です" >&2; exit 1; }
gh auth status >/dev/null 2>&1 || { echo "gh auth login でログインしてください" >&2; exit 1; }
REPO=$(gh repo view --json nameWithOwner -q .nameWithOwner)
VISIBILITY=$(gh repo view --json visibility -q .visibility)
if [ "$VISIBILITY" = "PUBLIC" ]; then
  echo "$REPO は公開リポジトリです。データは個人での利用に限るため、公開の場所には置けません" >&2
  exit 1
fi

# 収集したデータの日付を Release の説明に入れる
INFO=$("$BIN" info)
for key in texts_built regulations_built; do
  if "$BIN" info --json | grep -q "\"$key\": \"\""; then
    echo "注意: $key が未取得です。この情報を使う検索条件には、どのカードも一致しません" >&2
  fi
done
NOTES=$(mktemp)
trap 'rm -f "$NOTES"' EXIT
if [ -n "$CHANGES" ] && [ -s "$CHANGES" ]; then
  { echo "## 変更点"; echo; cat "$CHANGES"; echo; } > "$NOTES"
fi
cat >> "$NOTES" <<NOTES_EOF
日本語版ポケモンカードゲームのカードを検索し、デッキの検証と引きの確率を計算するコマンド \`ptcg\`（MCP サーバーつき）です。

> データは公式カードデータベース（https://www.pokemon-card.com/）から集めたもので、個人での利用に限ります。このリポジトリの外に再配布しないでください。

## 収録データ

\`\`\`
$INFO
\`\`\`

## ダウンロード

| 環境 | ファイル |
|---|---|
| Windows (x86_64) | ptcg-$VERSION-windows-x86_64.zip |
| macOS (Apple シリコン) | ptcg-$VERSION-macos-arm64.tar.gz |
| macOS (Intel) | ptcg-$VERSION-macos-x86_64.tar.gz |
| Linux / WSL (x86_64、静的リンク) | ptcg-$VERSION-linux-x86_64.tar.gz |

次の 1 行でインストールできます（macOS・Linux・WSL。Windows は README を見てください）。リポジトリが非公開の間は、gh でログインしてから README の「リポジトリが非公開のとき」の方法で実行します。

\`\`\`sh
curl -fsSL https://raw.githubusercontent.com/$REPO/main/install.sh | PTCG_VERSION=$TAG bash
\`\`\`

手動で取得するときは次のとおりです。

\`\`\`sh
gh release download $TAG -R $REPO -p 'ptcg-$VERSION-macos-arm64.tar.gz' -p SHA256SUMS
shasum -a 256 -c SHA256SUMS --ignore-missing
tar -xzf ptcg-$VERSION-macos-arm64.tar.gz
\`\`\`

アーカイブの中身は \`ptcg\`（Windows は \`ptcg.exe\`）と \`skills/ptcg/SKILL.md\` です。実行ファイルを PATH の通った場所に置き、\`ptcg info\` で確かめてください。macOS で「開発元を確認できない」と出るときは \`xattr -d com.apple.quarantine ptcg\` を実行します。

## AI ツールへの登録

- Claude Desktop など MCP に対応した AI：設定ファイルの mcpServers に \`{"ptcg": {"command": "ptcg のフルパス", "args": ["mcp"]}}\` を足します。
- Claude Code：\`claude mcp add ptcg -- ptcg mcp\`。Skill として使うなら \`skills/ptcg\` を \`~/.claude/skills/\` にコピーします。
- ほかの AI：まず \`ptcg guide\` を読んでから使うよう指示します。
NOTES_EOF

if [ "$DRY_RUN" = 1 ]; then
  echo "== ${REPO}（${VISIBILITY}）に $TAG を作ります（-n のため送信しません）"
  printf '  %s\n' "${FILES[@]}"
  echo "== 説明"
  cat "$NOTES"
  exit 0
fi

if gh release view "$TAG" >/dev/null 2>&1; then
  # データだけを更新したときは、同じ版の Release の添付を差し替える
  gh release upload "$TAG" "${FILES[@]}" --clobber
  gh release edit "$TAG" --notes-file "$NOTES"
else
  gh release create "$TAG" "${FILES[@]}" --title "ptcg $VERSION" --notes-file "$NOTES" \
    --target "$(git rev-parse HEAD)"
fi
gh release view "$TAG" --json url -q .url
