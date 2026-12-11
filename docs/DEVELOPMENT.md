# 開発の手順

ptcg を手元でビルドし、データを集め、テストするための手順です。リリースの手順は [RELEASE.md](RELEASE.md)、設計の詳細は [DESIGN.md](DESIGN.md) にあります。

## 必要なもの

| 道具 | 用途 |
|---|---|
| macOS か Linux（WSL を含む） | 開発の環境。配布物（`mise run dist`）を作るのは macOS だけ |
| [mise](https://mise.jdx.dev/) | Rust 1.100.1、zig、cargo-zigbuild、git-cliff の用意と、タスクの実行 |
| [direnv](https://direnv.net/) | このディレクトリにいる間だけ `bin/ptcg` を `ptcg` として使う（任意） |
| Python 3（標準ライブラリだけ） | データの収集のスクリプト |
| [gh](https://cli.github.com/) | GitHub Release の作成（リリースするときだけ） |
| macOS では Xcode か Command Line Tools | C のコードを含む依存（ureq が使う TLS）のビルド |

## 準備

```sh
git clone git@github.com:<ユーザー>/ptcg-ai-toolkit.git
cd ptcg-ai-toolkit
mise install          # Rust 1.100.1 と追加のターゲット、zig、cargo-zigbuild、git-cliff
mise run setup        # コミットメッセージの検査（Conventional Commits）を有効にする
direnv allow          # bin/ を PATH に入れる（.envrc）
mise run data         # 空のデータを置く。これだけでビルドとテストができる（カードは 0 枚）
```

個人の環境変数などは `.envrc.local`（git に入れない）に書くと、direnv が読み込みます。

## データを集める

カードのデータは git に入れません（公式サイトの利用条件で個人での利用に限るため）。各自の手元で集めます。

```sh
mise run collect      # すべて集める（初回は 5 時間ほど）
```

`collect` は次を順に実行します。どの段階も途中経過を `.cache/` に保存するので、止めても再実行すれば続きから取得します。

| タスク | 内容 | 時間の目安 | 書き出すファイル |
|---|---|---|---|
| `mise run fetch-index` | カードの一覧（公式の検索 API）、図鑑の名前（PokéAPI）、エキスパンションの枚数（TCGdex） | 15〜20 分 | `data/pkhof-cards.json` |
| `mise run fetch-hidden` | 検索に出てこない別の刷り（ミラー版など。詳細ページを 1 件ずつ確かめる） | 初回 1 時間ほど（2 回目からは新しい候補だけ） | `data/pkhof-cards.json` の `cards`・`alt` |
| `mise run fetch-tags` | レアリティと種類 | 数分 | `data/pkhof-cards.json` の `rar`・`tk` |
| `mise run fetch-regulations` | スタンダード・エクストラ・殿堂で使えるカード | 数分 | `data/regulations.json` |
| `mise run fetch-texts` | 効果文とポケモンの詳細（1 枚ずつ） | 4〜5 時間（2 回目からは新しいカードだけ） | `data/card-texts.json`、`data/evolutions.json`、`data/pkhof-cards.json` の `det` |

公式サイトに負荷をかけないよう、どのスクリプトも 1 回ごとに 0.4〜0.5 秒あけて取得します。間隔を縮めないでください。

進み具合はキャッシュのファイル（`.cache/*.json`）の更新で分かります。バックグラウンドで動かすなら次のようにします。

```sh
nohup mise run collect > .cache/collect.log 2>&1 &
tail -f .cache/collect.log
```

新しい弾が出たときやレギュレーションが変わったときに取り直します。データを変えたら `mise run build` でバイナリを作り直します（データはビルドのときにバイナリへ埋め込むため）。

## ビルドとテスト

```sh
mise run check        # cargo fmt --check、clippy（警告はエラー）、cargo test
mise run build        # bin/ptcg を作る（direnv が有効なら ptcg で使える）
ptcg info             # 埋め込んだデータの日付と枚数
mise run dist         # Windows・macOS 2 種・Linux 向けのアーカイブを dist/ に作る（macOS で実行）
```

MCP サーバーを端から端まで確かめるときは、JSON-RPC を標準入力から送ります（[DESIGN.md](DESIGN.md) の 14 章）。

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"calc_odds","arguments":{"copies":4,"draw":7}}}' \
  | (cat; sleep 2) | ptcg mcp
```

## ディレクトリの構成

| 場所 | 内容 |
|---|---|
| `crates/ptcg-core` | カードの型、データの埋め込みと索引、検索、デッキ、確率、所持カード（通信しない） |
| `crates/ptcg-web` | 公式サイトのデッキ構築との通信（通信するのはここだけ） |
| `crates/ptcg-mcp` | MCP サーバー |
| `crates/ptcg-cli` | コマンド `ptcg` |
| `skills/ptcg/SKILL.md` | AI 向けの説明（`ptcg guide` で表示。バイナリに埋め込む） |
| `scripts/` | データの収集、配布物のビルド、リリース |
| `install.sh`、`install.ps1`、`install.cmd` | 利用者向けのインストールのスクリプト（Release から取得する。README の 1 行のコマンドで使う） |
| `data/` | 集めたデータ（git に入れない） |
| `docs/` | 設計書、開発とリリースの手順 |

## コミット

コミットメッセージは [Conventional Commits](https://www.conventionalcommits.org/ja/) の形で書きます。版、CHANGELOG、リリースノートはここから自動で作ります。書き方は [RELEASE.md](RELEASE.md) の「コミットメッセージの書き方」を見てください。

```
feat(cli): card search に --foo を足す
fix(core): 名前の解決で基本エネルギーに注意を出さないようにする
```

`card search` のオプションやサブコマンドを足したときは、`skills/ptcg/SKILL.md` にも書きます。書き忘れると `ptcg-cli` のテストが失敗します。

## CI

push と pull request のたびに、GitHub Actions（`.github/workflows/ci.yml`）が macOS・Linux・Windows で clippy とテストを実行します。データは GitHub に置かないので、空のデータでビルドします。配布物は CI では作りません。

## 困ったとき

| 症状 | 原因と対処 |
|---|---|
| ビルドで `include_str!` のファイルが無いと言われる | データのファイルが無い。`mise run data` で空のファイルを置く |
| macOS で `SDK "...MacOSX13.3.sdk" cannot be located` や `Failed to locate 'clang'` | 環境変数 `SDKROOT` が存在しない SDK を指している。`export SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"` にする |
| `edition 2024` が使えないと言われる | 古い Rust を使っている。`mise install` して mise の Rust（1.100.1）を使う |
| `ptcg card search` で何も見つからない | データが空か古い。`ptcg info` で日付と枚数を確かめ、`mise run collect` と `mise run build` |
| 効果文やレギュレーションの条件で何も見つからない | `fetch-texts` か `fetch-regulations` が終わっていない（`ptcg info` で「未取得」と出る） |
| `ptcg` が古いまま | `bin/ptcg` はビルドした時点のコードとデータのコピー。`mise run build` をやり直す |
