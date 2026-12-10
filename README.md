# ptcg-ai-toolkit

日本語版ポケモンカードゲームの全カードのデータを、AI と人の両方から正確に引くためのコマンド `ptcg` と MCP サーバーです。

- カードの検索（名前、効果文、タイプ、HP、ワザ、特性、レアリティ、レギュレーション、図鑑番号など）と詳細の表示
- デッキのテキストの読み込みと、ルールの検証（60 枚、同名 4 枚、ACE SPEC、かがやく、たねポケモン、レギュレーション）
- 引きの確率（マリガン率、初手やサイドに落ちる確率）の厳密な計算
- 所持カードの管理と、デッキに足りないカードの照合
- 公式サイトのデッキ構築との連携（デッキコードの読み込み、デッキの保存）
- AI から使うための MCP サーバー（`ptcg mcp`）と説明（[skills/ptcg/SKILL.md](skills/ptcg/SKILL.md)、`ptcg guide`）

設計の詳細は [docs/DESIGN.md](docs/DESIGN.md)、変更履歴は [CHANGELOG.md](CHANGELOG.md) にあります。

> カードのデータは公式カードデータベース（https://www.pokemon-card.com/）から集めたもので、公式サイトの利用条件により個人での利用に限ります。データ（`data/*.json`）とデータを埋め込んだバイナリは、公開の場所に置かないでください。

## 使う

[Releases](../../releases) から環境に合うアーカイブを取得し、中の `ptcg`（Windows は `ptcg.exe`）を PATH の通った場所に置きます。

```sh
ptcg info
ptcg card search りざーどん
ptcg card search --type 雷 --hp-min 200 --regulation standard
ptcg deck check deck.txt
ptcg odds --copies 4 --draw 7
```

AI ツールに登録するときは、MCP サーバーとして `ptcg mcp` を指定します（例 `claude mcp add ptcg -- ptcg mcp`）。

## 開発

[mise](https://mise.jdx.dev/) と [direnv](https://direnv.net/) を使います（macOS か Linux）。

```sh
mise install          # Rust 1.100.1、zig、cargo-zigbuild、git-cliff
mise run setup        # コミットメッセージの検査を有効にする
direnv allow          # このディレクトリでは bin/ptcg を ptcg として使える
mise run data         # 空のデータを置く（これだけでビルドできる。カードは 0 枚）
mise run collect      # 公式サイトなどからデータを集める（数時間。中断しても続きから）
mise run check        # fmt・clippy・テスト
mise run build        # bin/ptcg を作る
```

コミットメッセージは [Conventional Commits](https://www.conventionalcommits.org/ja/) の形で書きます（`feat(cli): …`、`fix(core): …`、`docs: …` など）。版と CHANGELOG はここから自動で決まります。

## リリース

macOS で `mise run release` を実行すると、次をすべて自動で行います。

1. 前回のタグ以降のコミットから次の版を決める（`feat` は 0.x の x、ほかは最後の桁を上げる）
2. `Cargo.toml`・`Cargo.lock` の版と `CHANGELOG.md` を更新する
3. Windows・macOS（Apple シリコン、Intel）・Linux 向けにビルドする
4. `chore(release): vX.Y.Z` をコミットし、タグを付けて push する
5. GitHub の Release を作り、変更点・収録データの日付・使い方をリリースノートに入れる

前回のタグ以降にコミットが無いときは、データだけを取り直したとみなし、同じ版の Release の添付を差し替えます。`mise run release-preview` で、次の版と変更点を確かめられます。リポジトリが公開になっているときは、データを守るためにリリースを止めます。
