#!/usr/bin/env bash
# ptcg を GitHub の Release から取得してインストールする（macOS・Linux・WSL）。
#
#   curl -fsSL https://raw.githubusercontent.com/Ryodkama/ptcg-ai-toolkit/main/install.sh | bash
#
# gh（GitHub CLI）でログインしていれば gh で取得する（リポジトリが非公開でも取得できる）。
# そうでなければ curl で公開の Release から取得する。
# 環境変数で変えられるもの:
#   PTCG_REPO         取得元のリポジトリ（既定 Ryodkama/ptcg-ai-toolkit）
#   PTCG_VERSION      取得する版のタグ（例 v0.1.0。既定は最新）
#   PTCG_INSTALL_DIR  ptcg を置く場所（既定 ~/.local/bin）
#   PTCG_SHARE_DIR    SKILL.md を置く場所（既定 ~/.local/share/ptcg）
set -euo pipefail

REPO="${PTCG_REPO:-Ryodkama/ptcg-ai-toolkit}"
TAG="${PTCG_VERSION:-}"
BIN_DIR="${PTCG_INSTALL_DIR:-$HOME/.local/bin}"
SHARE_DIR="${PTCG_SHARE_DIR:-$HOME/.local/share/ptcg}"

fail() {
  echo "エラー: $*" >&2
  exit 1
}

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) PLATFORM=macos-arm64 ;;
  Darwin-x86_64) PLATFORM=macos-x86_64 ;;
  Linux-x86_64 | Linux-amd64) PLATFORM=linux-x86_64 ;;
  *) fail "この環境（$(uname -s) $(uname -m)）向けのビルドはありません" ;;
esac

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

echo "$REPO の ${TAG:-最新の版} から ptcg（${PLATFORM}）を取得します"
if command -v gh >/dev/null && gh auth status >/dev/null 2>&1; then
  # shellcheck disable=SC2086
  gh release download $TAG -R "$REPO" -D "$WORK" -p "ptcg-*-$PLATFORM.tar.gz" -p SHA256SUMS ||
    fail "取得できませんでした（リポジトリを見られるか、Release があるかを確かめてください）"
  ARCHIVE=$(cd "$WORK" && ls ptcg-*-"$PLATFORM".tar.gz)
else
  command -v curl >/dev/null || fail "curl が必要です"
  if [ -z "$TAG" ]; then
    TAG=$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" |
      sed -n 's/^ *"tag_name": *"\([^"]*\)".*/\1/p' | head -1) || true
    [ -n "$TAG" ] || fail "最新の版が分かりませんでした（リポジトリが非公開なら gh auth login してから実行してください）"
  fi
  ARCHIVE="ptcg-${TAG#v}-$PLATFORM.tar.gz"
  BASE="https://github.com/$REPO/releases/download/$TAG"
  curl -fsSL -o "$WORK/$ARCHIVE" "$BASE/$ARCHIVE" || fail "$BASE/$ARCHIVE を取得できませんでした"
  curl -fsSL -o "$WORK/SHA256SUMS" "$BASE/SHA256SUMS" || fail "$BASE/SHA256SUMS を取得できませんでした"
fi

EXPECTED=$(awk -v f="$ARCHIVE" '$2 == f || $2 == "./" f { print $1 }' "$WORK/SHA256SUMS")
[ -n "$EXPECTED" ] || fail "SHA256SUMS に $ARCHIVE がありません"
if command -v sha256sum >/dev/null; then
  ACTUAL=$(sha256sum "$WORK/$ARCHIVE" | awk '{ print $1 }')
else
  ACTUAL=$(shasum -a 256 "$WORK/$ARCHIVE" | awk '{ print $1 }')
fi
[ "$EXPECTED" = "$ACTUAL" ] || fail "$ARCHIVE のハッシュが SHA256SUMS と一致しません"

tar -xzf "$WORK/$ARCHIVE" -C "$WORK"
mkdir -p "$BIN_DIR" "$SHARE_DIR/skills"
install -m 755 "$WORK/ptcg" "$BIN_DIR/ptcg"
rm -rf "$SHARE_DIR/skills/ptcg"
cp -R "$WORK/skills/ptcg" "$SHARE_DIR/skills/"
if [ "$(uname -s)" = Darwin ]; then
  xattr -d com.apple.quarantine "$BIN_DIR/ptcg" 2>/dev/null || true
fi

echo
echo "インストールしました: $BIN_DIR/ptcg（${ARCHIVE}）"
echo "Skill（SKILL.md）: $SHARE_DIR/skills/ptcg"
"$BIN_DIR/ptcg" info || true

case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *)
    echo
    echo "$BIN_DIR が PATH にありません。シェルの設定（~/.zshrc や ~/.bashrc）に次を足してください:"
    echo "  export PATH=\"$BIN_DIR:\$PATH\""
    ;;
esac
