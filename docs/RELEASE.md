# リリースの手順

ptcg の版の付け方、変更履歴とリリースノートの作られ方、リリースの手順をまとめます。仕組みの詳細は [DESIGN.md](DESIGN.md) の 13 章にあります。

## 全体の流れ

```
ふだん                       リリースするとき（この Mac で）
───────────────────────     ──────────────────────────────────────────────
Conventional Commits で  →  mise run collect   … データを取り直す（任意。数時間）
コミットする                 mise run release-preview … 次の版と変更点を確かめる
                             mise run release   … 版の決定 → CHANGELOG → ビルド
                                                   → コミット・タグ・push → GitHub Release
```

手で書くのはコミットメッセージだけです。版、`CHANGELOG.md`、リリースノートは、コミットメッセージから自動で作ります。

## 1. コミットメッセージの書き方

[Conventional Commits](https://www.conventionalcommits.org/ja/) の形で書きます。`mise run setup` を一度実行しておくと、形が違うコミットを `.githooks/commit-msg` が止めます。

```
<種類>(<範囲>): <何が変わったか>
```

| 種類 | 使うとき | 次の版への影響（今が 0.1.0 のとき） | CHANGELOG の見出し |
|---|---|---|---|
| `feat` | 機能を足した | 0.2.0 | 新しい機能 |
| `fix` | 不具合を直した | 0.1.1 | 不具合の修正 |
| `perf` | 速くした | 0.1.1 | 速さの改善 |
| `refactor` | 挙動を変えずに中を整理した | 0.1.1 | 内部の整理 |
| `docs` | 文書だけを直した | 0.1.1 | 文書 |
| `build` / `ci` | ビルド・配布・CI を直した | 0.1.1 | ビルド・配布 |
| `test` | テストだけを直した | 0.1.1 | テスト |
| `chore` / `style` | そのほか | 0.1.1 | そのほか |
| `feat!` など `!` 付き | 互換性の無い変更（JSON の形やオプションを変えたなど） | 0.2.0（1.0.0 からは 2.0.0） | 先頭に「[互換性の無い変更]」 |

範囲には `core`・`web`・`cli`・`mcp`・`data` などを使います（省略可）。例：

```
feat(cli): card search に --foo を足す
fix(core): 名前の解決で基本エネルギーに注意を出さないようにする
docs: README に MCP の登録方法を書く
feat(mcp)!: search_cards の結果から rarity を外す
```

1 行目はそのまま CHANGELOG とリリースノートに載ります。読む人に「何が変わったか」が伝わる文にしてください。

## 2. 版の付け方

- 版は [Semantic Versioning](https://semver.org/lang/ja/)（`MAJOR.MINOR.PATCH`）で、`Cargo.toml` の `[workspace.package]` の `version` が正です。`ptcg --version` にも出ます。
- タグは `v{版}`（例 `v0.1.0`）です。
- 次の版は git-cliff が、前回のタグ以降のコミットから決めます（[cliff.toml](../cliff.toml) の `[bump]`）。
  - `feat` が 1 つでもあれば MINOR を上げる（0.1.0 → 0.2.0）
  - なければ PATCH を上げる（0.1.0 → 0.1.1）
  - 1.0.0 になるまでは、互換性の無い変更でも MINOR を上げる
  - 最初の版は `v0.1.0`
- 版を手で書き換える必要はありません。1.0.0 にしたいときなどは、`Cargo.toml` を直さずに `git-cliff --bumped-version` の結果を見ながら、`cliff.toml` の設定を変えるか、`git tag` で目印を付けて調整します。

## 3. CHANGELOG とリリースノート

| 作るもの | 中身 | 作るタイミング |
|---|---|---|
| [CHANGELOG.md](../CHANGELOG.md) | 全部の版の変更点（種類ごとの見出しつき）。手で編集しない | `mise run release` が作り直してコミットする |
| GitHub Release の説明 | 今回の版の変更点、収録データの日付と枚数（`ptcg info`）、ダウンロードの表、インストールと AI ツールへの登録の手順 | `mise run release` が作る |

`chore(release): vX.Y.Z` のコミットは CHANGELOG に載りません。

## 4. リリースの手順

macOS で、`main` ブランチにいて、コミットしていない変更が無い状態で実行します。

```sh
mise run collect           # データを新しくするとき（数時間。途中で止めても続きから）
mise run release-preview   # 次の版と CHANGELOG に入る内容を表示する（何も変えない）
mise run release           # リリースする
```

`mise run release`（`scripts/release.sh`）が行うこと：

1. 確認：macOS、`main` ブランチ、コミットしていない変更が無い、リモート `origin` がある、`origin/main` に取り込んでいないコミットが無い
2. 前回のタグ以降のコミットから次の版を決める
3. `Cargo.toml`・`Cargo.lock` の版と `CHANGELOG.md` を更新する
4. Windows・macOS（Apple シリコン、Intel）・Linux 向けにビルドし（`scripts/dist.sh`）、`bin/ptcg` も作り直す
5. カードのデータが空なら、ここで止める
6. `chore(release): vX.Y.Z` をコミットし、タグ `vX.Y.Z` を付けて `main` とタグを push する
7. GitHub の Release を作り、アーカイブ 4 つと `SHA256SUMS`、`SKILL.md` を添付する（`scripts/release-github.sh`）

### データだけを新しくするとき

前回のタグ以降にコミットが無いときは、版を変えずに「データだけの更新」になります。同じ版でビルドし直し、Release の添付と説明（収録データの日付）を差し替えます。

```sh
mise run collect
mise run release
```

### 途中で失敗したとき

| 失敗した場所 | 直し方 |
|---|---|
| ビルド（手順 4）より前 | 原因を直して、もう一度 `mise run release` |
| ビルドの途中（コミット前） | `git checkout Cargo.toml Cargo.lock CHANGELOG.md` で版の変更を戻してから、やり直す |
| push のあと、Release の作成 | `scripts/release-github.sh -c <(git-cliff --latest --strip all)` で Release だけを作り直す |

## 5. 配布の範囲

- データは公式サイトの利用条件で個人での利用に限るため、Release は**非公開リポジトリ**にだけ作ります。リポジトリが公開になっていると `scripts/release-github.sh` は止まります。
- 他の人に使ってもらうときは、リポジトリの Settings → Collaborators で招待し、権限を Read にします。渡す範囲が利用条件の「個人での利用」に収まるかは、各自で確認してください。
- 配布物は GitHub Actions では作りません。CI（`.github/workflows/ci.yml`）は空のデータでテストだけを行います。データを GitHub のサーバーに置かないためです。

## 6. 初めてリリースするとき

1. GitHub に**非公開**のリポジトリを作る
2. `git remote add origin git@github.com:<ユーザー>/ptcg-ai-toolkit.git`
3. `git push -u origin main`
4. `mise run collect` でデータを集める（初回は 5 時間ほど）
5. `mise run release-preview` で `v0.1.0` になることを確かめる
6. `mise run release`
