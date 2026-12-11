# ptcg-ai-toolkit

日本語版ポケモンカードゲームの全カードのデータを、AI と人の両方から正確に引くためのコマンド `ptcg` と MCP サーバーです。

- カードの検索（名前、効果文、タイプ、HP、ワザ、特性、レアリティ、レギュレーション、図鑑番号など）と詳細の表示
- デッキのテキストの読み込みと、ルールの検証（60 枚、同名 4 枚、ACE SPEC、かがやく、たねポケモン、レギュレーション）
- 引きの確率（マリガン率、初手やサイドに落ちる確率）の厳密な計算
- 所持カードの管理と、デッキに足りないカードの照合
- 公式サイトのデッキ構築との連携（デッキコードの読み込み、デッキの保存）
- AI から使うための MCP サーバー（`ptcg mcp`）と説明（[skills/ptcg/SKILL.md](skills/ptcg/SKILL.md)、`ptcg guide`）

> カードのデータは公式カードデータベース（https://www.pokemon-card.com/）から集めたもので、公式サイトの利用条件により個人での利用に限ります。

## 目次

1. [インストール](#インストール)
2. [CLI の使い方](#cli-の使い方)
3. [MCP サーバーの使い方](#mcp-サーバーの使い方)
4. [AI ツールへの登録](#ai-ツールへの登録)
5. [開発者向けの文書](#開発者向けの文書)

## インストール

ターミナルで次の 1 行を実行すると、[Releases](../../releases) の最新の版から環境に合う `ptcg` を取得し、ハッシュ（`SHA256SUMS`）を確かめてから置きます。

**macOS、Linux、WSL：**

```sh
curl -fsSL https://raw.githubusercontent.com/Ryodkama/ptcg-ai-toolkit/main/install.sh | bash
```

**Windows：** PowerShell ではプロンプトが `PS C:\>`、コマンドプロンプト（CMD）では `PS` なしの `C:\>` と表示されます。

Windows PowerShell：

```powershell
irm https://raw.githubusercontent.com/Ryodkama/ptcg-ai-toolkit/main/install.ps1 | iex
```

Windows CMD：

```bat
curl -fsSL https://raw.githubusercontent.com/Ryodkama/ptcg-ai-toolkit/main/install.cmd -o install.cmd && install.cmd && del install.cmd
```

インストールしたら、新しいターミナルで `ptcg info` を実行し、収録データの日付と枚数を確かめてください。もう一度同じコマンドを実行すれば、最新の版に更新できます。

| 環境 | `ptcg` の場所 | Skill（`SKILL.md`）の場所 |
| --- | --- | --- |
| macOS、Linux、WSL | `~/.local/bin/ptcg` | `~/.local/share/ptcg/skills/ptcg` |
| Windows | `%LOCALAPPDATA%\Programs\ptcg\ptcg.exe` | `%LOCALAPPDATA%\Programs\ptcg\skills\ptcg` |

- macOS・Linux・WSL で `~/.local/bin` が PATH に無いときは、スクリプトが最後に足し方を表示します（`~/.zshrc` や `~/.bashrc` に `export PATH="$HOME/.local/bin:$PATH"`）。
- Windows では、ユーザーの環境変数 `Path` にインストール先を自動で足します。
- 対応しているのは Windows (x86_64)、macOS (Apple シリコン・Intel)、Linux / WSL (x86_64) です。

### リポジトリが非公開のとき

非公開の間は上の URL を開けないので、リポジトリに招待してもらい、[GitHub CLI（gh）](https://cli.github.com/) で `gh auth login` してから、`gh` でスクリプトを取得します。スクリプトは `gh` でログインしていれば `gh` で Release を取得します。

```sh
# macOS、Linux、WSL
gh api repos/Ryodkama/ptcg-ai-toolkit/contents/install.sh -H "Accept: application/vnd.github.raw" | bash
```

```powershell
# Windows PowerShell
gh api repos/Ryodkama/ptcg-ai-toolkit/contents/install.ps1 -H "Accept: application/vnd.github.raw" | Out-String | iex
```

### 設定できること

インストールのスクリプトは、次の環境変数で動きを変えられます。

| 環境変数 | 内容 | 既定 |
| --- | --- | --- |
| `PTCG_VERSION` | 取得する版のタグ（例 `v0.1.0`） | 最新の版 |
| `PTCG_INSTALL_DIR` | `ptcg` を置く場所 | 上の表のとおり |
| `PTCG_SHARE_DIR` | Skill を置く場所（macOS・Linux・WSL のみ） | `~/.local/share/ptcg` |
| `PTCG_REPO` | 取得元のリポジトリ | `Ryodkama/ptcg-ai-toolkit` |

例：`curl -fsSL https://raw.githubusercontent.com/Ryodkama/ptcg-ai-toolkit/main/install.sh | PTCG_VERSION=v0.1.0 bash` で、その版を入れます。

### 手動でインストールする

[Releases](../../releases) から環境に合うアーカイブを取得して展開し、中の `ptcg`（Windows は `ptcg.exe`）を PATH の通った場所に置きます。アーカイブには `skills/ptcg/SKILL.md` も入っています。

| 環境 | ファイル |
| --- | --- |
| Windows (x86_64) | `ptcg-<版>-windows-x86_64.zip` |
| macOS (Apple シリコン) | `ptcg-<版>-macos-arm64.tar.gz` |
| macOS (Intel) | `ptcg-<版>-macos-x86_64.tar.gz` |
| Linux / WSL (x86_64) | `ptcg-<版>-linux-x86_64.tar.gz` |

macOS で「開発元を確認できない」と出るときは、`xattr -d com.apple.quarantine <ptcg の場所>` を実行します。

## CLI の使い方

AI から使うときは `--json` を付けると、表ではなく JSON で出力します。全コマンドの説明は `ptcg --help`、`ptcg <コマンド> --help`、AI 向けの説明は `ptcg guide` で表示できます。

### カードを探す

```sh
ptcg card search りざーどん                       # 名前の一部（ひらがな・カタカナ、全角・半角を区別しない）
ptcg card search --text "ベンチにいるかぎり"      # 効果文（特性・ワザの効果、特別なルール、トレーナーズ）
ptcg card search --type 雷 --hp-min 200 --regulation standard
ptcg card search --cost-max 2 --damage-min 120 --sort damage   # エネルギー 2 個以下で 120 以上のワザ
ptcg card search --kind sp --regulation standard  # スタンダードで使えるサポート
ptcg card search --number "SV9 012/100"           # エキスパンション記号とカード番号
ptcg card search --dex 6                          # 図鑑番号（ex・V などはカード名から推定）
ptcg card search --kind sp --role draw --regulation standard   # スタンダードで使えるドローのサポート
ptcg card search --role search_pokemon,draw       # ポケモンを探して、ドローもできるカード
ptcg card search ピカチュウ --limit 50 --offset 50 # 51〜100 件目
```

| 条件                                    | オプション                                                                                                                              |
| --------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| カード全体                              | `--text` `--category` `--kind` `--regulation` `--set` `--number` `--rarity` `--illustrator` `--role`                                    |
| ポケモン                                | `--type` `--stage` `--hp-min` `--hp-max` `--dex` `--weakness` `--resistance` `--retreat-max` `--ability` `--has-ability` `--no-ability` |
| ワザ（同じ 1 つのワザがすべてを満たす） | `--attack` `--damage-min` `--cost-max`                                                                                                  |
| 出力                                    | `--sort newest\|oldest\|hp\|damage` `--limit`（既定 20、0 で全件）`--offset` `--json`                                                   |

指定できる値は `ptcg card values <type|stage|kind|rarity|regulation|set|category|role>` で確かめられます。

`--role` の役割は、効果文の決まった言い回しからカードに付けたものです（ドロー、ポケモンを探す、トレーナーズを探す、エネルギーを探す、好きなカードを探す、進化の補助、エネルギーの加速、エネルギーの移動、トラッシュから回収、入れ替え、にげるの補助、呼び出し、回復、ダメージ軽減・HP 増加、ダメージ増加、ベンチ・ダメカンへの攻撃、特殊状態、サイドを多くとる、手札干渉、エネルギーを減らす、どうぐ・スタジアムを除く、ロック、相手の山札を削る）。コードと枚数は `ptcg card values role` で、カードごとの役割は `ptcg card show` で確かめられます。

```sh
ptcg card show 45806          # カードの詳細（効果文、コスト、弱点・抵抗力・にげる、画像 URL）
ptcg card open 45806          # 公式サイトの詳細ページをブラウザで開く（--image で画像）
ptcg card values type         # タイプのコードと日本語名
```

### デッキ

デッキは 1 行に「カード名 枚数」で書いたテキストファイルです。

```
# deck.txt
ピカチュウex 4
2 ボスの指令
ハイパーボール ×4
基本雷エネルギー 10枚
SV9 012/100 2        # エキスパンション記号とカード番号で版を指定
id:45806 1           # カードID で版を指定
```

名前で書いたカードは、指定したレギュレーションで使える最も新しい版になります。同じ名前で効果の違うカードがあるときは注意が出ます。

```sh
ptcg deck check deck.txt                    # ルールの検証と役割の内訳（既定はスタンダード。違反があると終了コード 1）
ptcg deck check deck.txt --regulation any   # レギュレーションを確かめない
cat deck.txt | ptcg deck check -            # 標準入力から
ptcg deck odds deck.txt                     # マリガン率、初手・8 枚目までに引ける確率、サイド落ち
ptcg deck odds deck.txt --seen 10           # 10 枚目までに引ける確率
ptcg deck import J8xxc4-ouPvXp-D8GYxx -o deck.txt   # 公式サイトのデッキコードを読み込む
ptcg deck register deck.txt --open          # 公式サイトに保存してデッキコードを発行し、編集画面を開く
ptcg deck open J8xxc4-ouPvXp-D8GYxx         # デッキコードの編集画面を開く
```

`deck register` で保存したデッキは、デッキコードを知っている人なら誰でも見られます。

### 確率

```sh
ptcg odds --copies 4 --draw 7                    # 60 枚に 4 枚あるカードを 7 枚引いて 1 枚以上引く確率
ptcg odds --copies 3 --draw 13 --at-least 2      # 13 枚で 2 枚以上
ptcg odds --copies 1 --draw 7 --deck-size 53     # 山札 53 枚のとき
```

### 所持カード

所持カードは `~/.ptcg/collection.json` に保存します（環境変数 `PTCG_COLLECTION` で場所を変えられます）。

```sh
ptcg collection add "ナンジャモ 4" "id:45806 1"   # 追加（デッキと同じ書き方）
ptcg collection remove "ナンジャモ 1"             # 減らす
ptcg collection import owned.txt                  # ファイルからまとめて追加
ptcg collection list                              # 一覧
ptcg collection missing deck.txt                  # デッキを組むのに足りないカード（再録は合わせて数える）
ptcg collection path                              # 保存先
```

### そのほか

```sh
ptcg info      # 収録データの作成日と枚数
ptcg guide     # AI 向けの説明（SKILL.md）
ptcg mcp       # MCP サーバーとして起動する
```

## MCP サーバーの使い方

`ptcg mcp` は標準入出力で通信する MCP サーバーです。AI ツールの設定に「コマンド `ptcg`、引数 `mcp`」として登録すると、AI が次のツールを使えるようになります。

| ツール               | 内容                                                                                   |
| -------------------- | -------------------------------------------------------------------------------------- |
| `search_cards`       | 条件でカードを検索する（結果は要約。1〜100 件）                                        |
| `get_cards`          | カードID で詳細（効果文、コスト、弱点など）を取得する（1〜20 件）                      |
| `list_values`        | 検索条件に指定できる値の一覧                                                           |
| `get_index_info`     | 収録データの作成日と枚数                                                               |
| `check_deck`         | デッキのルールの検証とマリガン率                                                       |
| `deck_odds`          | デッキの引きの確率                                                                     |
| `calc_odds`          | 山札から引く確率（超幾何分布）                                                         |
| `import_deck_code`   | 公式サイトのデッキコードを読み込む（通信する）                                         |
| `register_deck`      | デッキを公式サイトに保存してデッキコードを発行する（通信する。頼んだときだけ使われる） |
| `collection_list`    | 所持カードの一覧                                                                       |
| `collection_missing` | デッキに足りない所持カード                                                             |

所持カードの追加・削減は MCP からはできません（AI が勝手に書き換えないため）。CLI の `ptcg collection add` で行います。

AI への頼み方の例：

- 「スタンダードで使える、エネルギー 2 個以下で 120 ダメージ以上出せる雷ポケモンを探して」
- 「このデッキがルールに合っているか確かめて、マリガン率も教えて」（デッキのテキストを貼る）
- 「デッキコード J8xxc4-ouPvXp-D8GYxx のデッキで、ボスの指令を 8 枚目までに引ける確率は？」
- 「このデッキを組むのに、手持ちで足りないカードは？」

## AI ツールへの登録

ローカルで動く MCP サーバー（標準入出力）に対応した AI ツールなら使えます。どのツールでも、`ptcg` の場所はフルパスで書くのが確実です（`which ptcg`、Windows は `where ptcg` で確かめられます）。登録したら AI ツールを再起動し、「ptcg のデータの作成日を教えて」などと頼んで動くことを確かめてください。

### Claude Desktop

設定ファイルを開き、`mcpServers` に `ptcg` を足します（Claude Desktop の「設定」→「開発者」→「設定を編集」からも開けます）。

| OS      | 設定ファイル                                                      |
| ------- | ----------------------------------------------------------------- |
| macOS   | `~/Library/Application Support/Claude/claude_desktop_config.json` |
| Windows | `%APPDATA%\Claude\claude_desktop_config.json`                     |

```json
{
  "mcpServers": {
    "ptcg": {
      "command": "/Users/<ユーザー>/.local/bin/ptcg",
      "args": ["mcp"]
    }
  }
}
```

Windows では `"command": "C:\\tools\\ptcg\\ptcg.exe"` のように `\` を 2 つ重ねて書きます。

### Claude Code

```sh
claude mcp add --scope user ptcg -- ptcg mcp     # すべてのプロジェクトで使う
```

MCP の代わりに（または一緒に）Skill としても使えます。インストールのスクリプトが置いた `skills/ptcg` をコピーすると、Claude Code が CLI の使い方を覚えた状態で `ptcg` を呼びます。

```sh
mkdir -p ~/.claude/skills && cp -R ~/.local/share/ptcg/skills/ptcg ~/.claude/skills/
```

Windows（PowerShell）では次のとおりです。

```powershell
New-Item -ItemType Directory -Force "$HOME\.claude\skills" | Out-Null
Copy-Item -Recurse -Force "$env:LOCALAPPDATA\Programs\ptcg\skills\ptcg" "$HOME\.claude\skills\"
```

### Codex CLI

```sh
codex mcp add ptcg -- ptcg mcp
```

または `~/.codex/config.toml` に書きます。

```toml
[mcp_servers.ptcg]
command = "ptcg"
args = ["mcp"]
```

### Gemini CLI

```sh
gemini mcp add -s user ptcg ptcg mcp      # すべてのフォルダで使う（-s を付けないと今のフォルダだけ）
gemini mcp list                           # 登録と接続の状態を確かめる
```

または `~/.gemini/settings.json`（今のフォルダだけなら `.gemini/settings.json`）に書きます。

```json
{
  "mcpServers": {
    "ptcg": { "command": "ptcg", "args": ["mcp"] }
  }
}
```

Gemini CLI は、信頼していないフォルダでは MCP サーバーを起動しません。`Disconnected` と出るときは、そのフォルダで `gemini trust` を実行します。会話の中では `/mcp` で使えるツールを確かめられます。

### GitHub Copilot CLI

```sh
copilot mcp add ptcg -- ptcg mcp          # ~/.copilot/mcp-config.json に登録される
copilot mcp list                          # 登録を確かめる
```

または `~/.copilot/mcp-config.json` に書きます。

```json
{
  "mcpServers": {
    "ptcg": {
      "type": "local",
      "command": "ptcg",
      "args": ["mcp"],
      "tools": ["*"]
    }
  }
}
```

会話の中では `/mcp` で接続の状態とツールを確かめられます。

### ChatGPT

ChatGPT（Web・デスクトップアプリ）は、手元のパソコンで動く MCP サーバー（`ptcg mcp`）を直接は使えません。ChatGPT が接続できるのはインターネットから HTTPS で届く MCP サーバーだけで、追加できるのも Business・Enterprise・Edu のプランの Web 版に限られます（2026 年 12 月時点）。

`ptcg` をインターネットに公開すると、個人での利用に限るカードのデータを外に出すことになるので、この方法はおすすめしません。OpenAI のツールで使いたいときは、上の [Codex CLI](#codex-cli) を使ってください。

### MCP に対応していない AI

コマンドを実行できる AI なら、最初に「`ptcg guide` を読んでから、ポケモンカードのことは `ptcg` コマンドで調べて答えて」と指示します。

## 開発者向けの文書

| 文書                                       | 内容                                                                               |
| ------------------------------------------ | ---------------------------------------------------------------------------------- |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | 開発の準備、データの集め方、ビルドとテスト、困ったとき                             |
| [docs/RELEASE.md](docs/RELEASE.md)         | コミットメッセージの書き方、版の付け方、CHANGELOG とリリースノート、リリースの手順 |
| [docs/DESIGN.md](docs/DESIGN.md)           | 設計書（データの形、検索・デッキ・確率の規則、CLI と MCP の仕様）                  |
| [CHANGELOG.md](CHANGELOG.md)               | 変更履歴（リリースのときに自動で作る）                                             |
