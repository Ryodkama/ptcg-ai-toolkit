#!/usr/bin/env bash
# 各 OS 向けの ptcg をビルドし、dist/ にアーカイブと SHA256SUMS を作る（macOS で実行）。
set -euo pipefail
cd "$(dirname "$0")/.."

# SDKROOT が存在しない SDK を指していると C のビルド（aws-lc-sys）が失敗するので、今の SDK に直す
if [ "$(uname -s)" = Darwin ] && { [ -z "${SDKROOT:-}" ] || [ ! -d "$SDKROOT" ]; }; then
  SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
  export SDKROOT
fi

if [ "$(uname -s)" != "Darwin" ]; then
  echo "macOS 向けのビルドがあるため、macOS で実行してください" >&2
  exit 1
fi

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf dist && mkdir -p dist

# 名前 ターゲット 方法
TARGETS=(
  "windows-x86_64 x86_64-pc-windows-gnu zigbuild"
  "macos-arm64 aarch64-apple-darwin build"
  "macos-x86_64 x86_64-apple-darwin build"
  "linux-x86_64 x86_64-unknown-linux-musl zigbuild"
)

for t in "${TARGETS[@]}"; do
  read -r name target method <<<"$t"
  echo "== $name ($target)"
  cargo "$method" --release --locked -p ptcg-cli --target "$target"
  work=$(mktemp -d)
  mkdir -p "$work/skills/ptcg"
  cp skills/ptcg/SKILL.md "$work/skills/ptcg/"
  if [ "$name" = "windows-x86_64" ]; then
    cp "target/$target/release/ptcg.exe" "$work/"
    (cd "$work" && zip -qr "$OLDPWD/dist/ptcg-$VERSION-$name.zip" ptcg.exe skills)
  else
    cp "target/$target/release/ptcg" "$work/"
    tar -czf "dist/ptcg-$VERSION-$name.tar.gz" -C "$work" ptcg skills
  fi
  rm -rf "$work"
done

(cd dist && shasum -a 256 ./* > SHA256SUMS)

BIN=target/aarch64-apple-darwin/release/ptcg
"$BIN" info
for key in texts_built regulations_built; do
  if "$BIN" info --json | grep -q "\"$key\": \"\""; then
    echo "注意: $key が未取得です。この情報を使う検索条件には、どのカードも一致しません" >&2
  fi
done
echo "dist/ に作りました"
ls -l dist
