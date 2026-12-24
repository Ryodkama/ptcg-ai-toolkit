# ptcg-ai-toolkit 設計書

この文書は、ptcg-ai-toolkit（コマンド `ptcg` と MCP サーバー）を、この文書だけを手がかりに同じ挙動で作り直せるようにするためのものです。内容はリポジトリのコードを正として書いています。コードと食い違う箇所を見つけたときは、コードの挙動を正とし、この文書を直してください。実装の場所は `crates/ptcg-core/src/deck.rs` のように添えています。

## 目次

1. 目的・範囲・対象外
2. 全体の構成
3. データ
4. コアのデータモデルと索引の組み立て
5. 検索
6. デッキ
7. 引きの確率
8. 所持カード
9. 公式サイトとの連携（ptcg-web）
10. CLI
11. MCP サーバー
12. AI 向けの説明（SKILL.md）
13. ビルドと開発の道具
14. テスト
15. 作り直すときの手順
16. 設計上の判断と理由
17. 現状の挙動で注意が要る点

---

## 1. 目的・範囲・対象外

### 目的

日本語版ポケモンカードゲーム（ポケカ）の全カードのデータを、AI と人の両方から正確に引けるようにする道具です。次の機能を、1 つの実行ファイル `ptcg` で提供します。

- カードの検索（名前、効果文、タイプ、HP、ワザ、特性、レアリティ、レギュレーション、図鑑番号など）と詳細の表示
- デッキのテキストの読み込み（カード名からカードへの名寄せ）と、デッキのルールの検証
- 引きの確率（マリガン率、初手やサイドに落ちる確率など）の計算
- 所持カードの管理と、デッキを組むのに足りないカードの照合
- 公式サイトのデッキ構築との連携（デッキコードの読み込み、デッキの保存）
- 上の機能を AI から使うための MCP サーバー（`ptcg mcp`）と、AI 向けの説明（`skills/ptcg/SKILL.md`、`ptcg guide`）

AI がカードの効果やレギュレーションを記憶や暗算に頼らず、データと計算に基づいて答えられるようにすることが狙いです。

### 対象外

| 対象外の項目 | 理由・代替 |
|---|---|
| レギュレーションマーク（G・H などの文字） | 公式の検索ページに無いため取得していません。代わりに、スタンダード・エクストラ・殿堂のそれぞれで使えるカードの一覧を取得して使います |
| ルールの Q&A（裁定）の検索 | 扱いません |
| 対戦のシミュレーター | 扱いません。確率は「見る枚数」を引数で受け取るだけで、先攻・後攻やドロー効果の解釈はしません |
| 昔の特別な構築ルール（プリズムスター、LEGEND など） | デッキの検証は 6 章の 6 つの規則だけです |

### 利用条件

データは公式カードデータベース（<https://www.pokemon-card.com/>）から集めたもので、公式サイトの利用条件により個人での利用に限ります。データを埋め込んだバイナリや data/ の JSON を公開の場所に置かないでください。データは git に入れず（`.gitignore` の `/data/*.json`）、配布するときは GitHub の**非公開**リポジトリの Release に限ります（13.3 節）。公開リポジトリの Release やパッケージ置き場には置きません（`scripts/release-github.sh` は公開リポジトリでは止まります）。

### 開発と実行の環境

- 開発（ビルド、データの取得、テスト）は macOS と Linux（WSL を含む）で行います。
- Windows では、macOS でクロスコンパイルしたバイナリ（`ptcg.exe`）を実行するだけです。Windows でのビルドは想定していません。
- 各 OS 向けの配布物を作る `mise run dist` は macOS でだけ動きます（13 章）。

---

## 2. 全体の構成

### クレート

Root のワークスペース（`[workspace]`、`resolver = "2"`、`members = ["crates/*"]`）で、edition は 2024、バージョンは `0.1.0`（`[workspace.package]`、`publish = false`）です。

```
            ┌──────────────┐
            │  ptcg-cli    │  バイナリ ptcg（clap）
            └──────┬───────┘
         ┌─────────┼──────────┐
         ▼         ▼          │
  ┌──────────┐ ┌──────────┐   │
  │ ptcg-mcp │ │ ptcg-web │   │
  │ (rmcp)   │ │ (ureq)   │   │
  └────┬─────┘ └────┬─────┘   │
       └────────────┴─────────┤
                              ▼
                       ┌────────────┐
                       │ ptcg-core  │  serde, serde_json だけに依存
                       └────────────┘
```

| クレート | 役割 | 依存 |
|---|---|---|
| `crates/ptcg-core` | カードの型、データの埋め込みと索引の組み立て、検索、デッキの読み込みと検証、引きの確率、所持カード。通信はしません | serde, serde_json |
| `crates/ptcg-web` | 公式サイトのデッキ構築との通信（デッキコードの読み込み、デッキの保存）。ネットワークに接続するのはこのクレートだけです | ptcg-core, serde_json, ureq |
| `crates/ptcg-mcp` | MCP サーバー。ptcg-core の機能を MCP のツールに変換するための層です | ptcg-core, ptcg-web, serde, serde_json, rmcp, tokio |
| `crates/ptcg-cli` | コマンド `ptcg`（`[[bin]] name = "ptcg"`, `path = "src/main.rs"`）。引数を解釈し、表か JSON で出力します | ptcg-core, ptcg-mcp, ptcg-web, tokio, serde, serde_json, clap, anyhow |

ワークスペースで揃える依存の版（`Cargo.toml` の `[workspace.dependencies]`、括弧内は `Cargo.lock` で固定された版）：

| 依存 | 指定 | 固定版 |
|---|---|---|
| serde | `1`、features `derive` | 1.0.230 |
| serde_json | `1`（`preserve_order` は無効） | 1.0.157 |
| clap | `4`、features `derive` | 4.6.10 |
| anyhow | `1` | 1.0.105 |
| ureq | `3.6`、features `json` | 3.6.0 |
| rmcp | `3.13`、`default-features = false`、features `macros`, `server`, `transport-io` | 3.13.0（schemars 1.2.3 を再公開） |
| tokio | `1`、features `macros`, `rt-multi-thread`, `io-std` | 1.54.1 |

serde_json の `preserve_order` が無効なので、`serde_json::json!` で組み立てた JSON や `serde_json::Value` を経由した JSON は、オブジェクトのキーが辞書順に並びます。構造体を直接シリアライズしたときは、構造体のフィールド順になります。出力のキー順を揃えるときは、この違いも再現してください（10 章・11 章の各出力に注記しています）。

### データの埋め込み

3 つの JSON を、ビルドのときに `include_str!` でバイナリへ埋め込みます（`crates/ptcg-core/src/index.rs` の `data_file!` マクロ）。

```rust
macro_rules! data_file {
    ($name:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/", $name))
    };
}
static EMBEDDED_INDEX: &str = data_file!("pkhof-cards.json");
static EMBEDDED_TEXTS: &str = data_file!("card-texts.json");
static EMBEDDED_REGULATIONS: &str = data_file!("regulations.json");
```

ファイルが無いとコンパイルエラーになるため、ビルドの前に `mise run data` を実行します。SKILL.md も同じ方法で埋め込みます（`crates/ptcg-cli/src/guide.rs`）。

こうする理由は、配布物をファイル 1 つにするためです。バイナリを置いた環境では Rust・Python・データの用意が要らず、ネットワークにも接続しません。データを更新したときは再ビルドが必要です。

### データの流れ

```
[公式カードデータベース]   [PokéAPI]   [TCGdex]
    │ resultAPI.php            │           │
    │ details.php              │           │
    ▼                          ▼           ▼
scripts/（mise run collect で順に実行）
  build_card_index.py   ──▶ data/pkhof-cards.json (cards, sets, dex)
  fetch_hidden_cards.py ──▶   〃 に検索に出てこない別の刷りの cards と alt を追記
  build_card_tags.py    ──▶   〃 に rar, tk, grp を追記
  fetch_regulations.py  ──▶ data/regulations.json
  fetch_card_texts.py   ──▶ data/card-texts.json、data/evolutions.json、pkhof-cards.json に det を追記
                │
                │ cargo build (include_str!)
                ▼
          bin/ptcg ──┬─ CLI (表 / --json)
                     ├─ ptcg mcp (stdio の MCP サーバー)
                     └─ ptcg-web 経由で公式サイトのデッキ構築 (deck import / register のときだけ通信)
                │
                │ mise run dist（macOS で 4 種類をビルド）→ mise run release
                ▼
     GitHub の非公開リポジトリの Release（Windows・macOS 2 種・Linux のアーカイブ、SHA256SUMS、SKILL.md）
```

以前は索引を隣のリポジトリ ptcg-champion-stage で作り、`mise run data` でコピーしていました。今はこのリポジトリの `scripts/` で集めます（3.1 節）。

---

## 3. データ

### 3.1 data/pkhof-cards.json（カード索引）

`scripts/build_card_index.py`・`scripts/fetch_hidden_cards.py`・`scripts/build_card_tags.py`・`scripts/fetch_card_texts.py` が順に作ります（`mise run collect`）。容量を減らすため、カードは配列（タプル）で詰めて書かれています。区切りに空白の無い JSON（`separators=(',', ':')`、`ensure_ascii=False`）です。

```jsonc
{
  "v": 1,
  "built": "2026-11-26",                       // 索引を作った日（ISO 形式）
  "source": "www.pokemon-card.com",
  "imgBase": "https://www.pokemon-card.com/assets/images/card_images/large/",
  "sets": {"PMCG1": 102, "SV9": 100, ...},     // エキスパンション記号 → 公式の枚数（カード番号の分母）
  "dex":  {"1": "フシギダネ", "25": "ピカチュウ", ...},  // 図鑑番号（文字列）→ 日本語名
  "cards": [                                   // カードID の昇順
    [1, "基本草エネルギー", "ENE", "000001_E_KUSAENERUGI.jpg"],
    [45806, "リザードンex", "SVJL", "045806_P_RIZADONEX.jpg"],
    ...
  ],
  "det": {                                     // ポケモンの詳細（キーはカードID の文字列）
    "1000": ["grass", "たね", 80, 214, "", [], [["なげとばす", "10"], ["つのでさくさく", "30+"]]],
    ...
  },
  "rar": {"C": [カードID, ...], "RR": [...], "SAR": [...], ...},   // レアリティ → カードID
  "tk":  {"tr": [...], "tool": [...], "sp": [...], "st": [...], "ace": [...], "esp": [...], "eace": [...]},
  "grp": {"rengeki": [...], "ancient": [...], "vmax": [...], ...},  // 「れんげき」「古代」などの区分 → カードID
  "alt": {"43521": 43362, ...}                 // 検索に出てこない別の刷り → 代表のカードID
}
```

| キー | 形 | 意味 |
|---|---|---|
| `cards[i]` | `[カードID: 整数, カード名: 文字列, エキスパンション記号: 文字列, 画像ファイル名: 文字列]` | 画像ファイル名の `_P_` / `_T_` / `_E_` で大分類が決まります。画像の URL は `imgBase + 記号 + "/" + ファイル名` です |
| `det["ID"]` | `[タイプ, 進化段階, HP, 図鑑番号, カード番号, [特性名...], [[ワザ名, ダメージ]...]]` | タイプは公式のアイコン名（`grass` など、4.3 節の表）。HP・図鑑番号は不明なら 0、カード番号は不明なら空文字です |
| `rar` | レアリティ → カードID の配列 | 19 種類：C, U, R, RR, RRR, AR, SR, SAR, MUR, MA, UR, BWR, S, SSR, HR, CHR, CSR, FUR, TR |
| `tk` | 種類のコード → カードID の配列 | `tr` グッズ、`tool` ポケモンのどうぐ、`sp` サポート、`st` スタジアム、`ace` ACE SPEC（トレーナーズ）、`esp` 特殊エネルギー、`eace` ACE SPEC（エネルギー） |
| `grp` | 区分のコード → カードID の配列 | 公式のカード検索の区分です。コードは下の `build_card_tags.py` の表。1 枚が複数に入り、ポケモンにも付くので、種類を決める `tk` とは分けます。このツールでは使わず、ptcg-engine の基本データの生成が使います |
| `sets` | 記号 → 公式の枚数 | TCGdex から取得したもので、索引に出てくる記号のすべてを含むわけではありません |
| `alt` | 別の刷りのカードID（文字列）→ 代表のカードID | 公式の検索に出てこない別の刷り（ミラー版など）です。カード自体は `cards` に入っていて、レアリティ・種類・レギュレーションは代表のカードから引き継ぎます（4.2 節） |
| `dex` | 図鑑番号 → 日本語名 | 1〜1025。公式の図鑑番号が 0 のポケモンについて、カード名から図鑑番号を推定するのに使います（4.5 節） |

Rust 側では `det`・`rar`・`tk`・`alt` に `#[serde(default)]` を付け、無い索引でも読めるようにしています。`rar` と `tk` は `BTreeMap` で受け取り、キーの順に処理するので、読み込みの結果は実行ごとに変わりません。`v` と `source` は読みません。

#### 索引の作り方（scripts/）

`scripts/collect.sh`（`mise run collect`）が次を順に実行します（`mise run fetch-index`・`fetch-hidden`・`fetch-tags`・`fetch-regulations`・`fetch-texts` で個別にも実行できます）。どれも Python の標準ライブラリだけで書かれ、`python3 -I -u` で実行します。途中経過は `.cache/` に保存するので、止めても再実行すれば続きから取得します。元は ptcg-champion-stage にあったスクリプトを、このリポジトリに移したものです。

**`scripts/build_card_index.py [出力先]`**（既定の出力先は `data/pkhof-cards.json`）

- 公式の検索 API `https://www.pokemon-card.com/card-search/resultAPI.php?keyword=&regulation_sidebar_form=all&page=N` の全ページを取得します。1 ページ目の `maxPage` でページ数を、`hitCnt` で総数を知ります。ページの間は 0.4 秒あけます。User-Agent は `Mozilla/5.0 (pkhof card index builder; internal use)` です。
- 各ページの `cardList[]` から `cardID`、`cardNameViewText`（無ければ `cardNameAltText`）、`cardThumbFile` を読みます。`cardThumbFile` が `/assets/images/card_images/large/` で始まらないものは捨て、残りを `記号/ファイル名` に分けます。同じ ID は最初の 1 件だけを使い、ID 順に並べます。
- 図鑑名は PokéAPI `https://pokeapi.co/api/v2/pokemon-species/{n}`（n = 1〜1025、間隔 0.1 秒）の `names` から、言語 `ja-hrkt`、無ければ `ja` の名前を使います。
- 公式の枚数は TCGdex `https://api.tcgdex.net/v2/ja/sets` の `id` → `cardCount.official`（値があるものだけ）です。
- 途中経過は `.cache/index-pages.json`（20 ページごと）と `.cache/dex.json`（100 件ごと）に保存し、中断しても続きから再開します。HTTP のエラー・タイムアウト・JSON の誤りは 4 回まで再試行します（待ち時間 2 秒 × 回数）。
- 出力は `v`, `built`, `source`, `imgBase`, `sets`, `dex`, `cards` だけです。カード名の HTML 文字参照（`&amp;` など）はそのまま残ります。

**`scripts/fetch_hidden_cards.py [--merge]`**

- 公式の検索 API は、名前と効果が同じでイラストやレアリティだけが違う刷り（ミラー版など）を 1 枚にまとめて返します。残りの刷りのカードID は検索に出てきませんが、デッキ構築では使え、デッキコードにも入ります（例 SV2a のズバット 43521 は 43362 にまとめられます。2 つの詳細ページは画像以外が同じです）。
- 検索で見つかったカードID の「すき間」を候補にします：同じエキスパンションの 2 枚に挟まれたすき間と、40000 以降のすき間です（2026-12-10 の索引で 6988 件）。
- 候補ごとに詳細ページ `details.php/card/{ID}` をリダイレクトを追わずに取得します。カードがあれば 200 で、無い ID は検索ページへの 302 です。200 のページから `<h1 class="Heading1 …">` の中身（HTML のまま）と、`/assets/images/card_images/large/{記号}/{ファイル名}` の画像を取ります。間隔は 0.4 秒、3 回まで再試行します。
- 結果は `.cache/hidden.json`（ID → `[名前, 記号, ファイル名]` か `null`）に保存し、中断しても続きから確かめます。
- 索引を読み直し、見つかったカードを `cards` に足して ID 順に並べ直し、`alt` を書き込みます。代表は、同じ記号で同じ名前の、検索に出てくるカードのうち ID が最も小さいものです（見つからなければ `alt` に入れず、レアリティなどは無いままです）。
- `build_card_index.py` は `cards` を作り直すので、そのあとに必ず実行します（`--merge` なら取得せずにキャッシュから足すだけです）。`fetch_card_texts.py` はこのあとに実行すれば、足したカードの効果文と詳細も取ります。

**`scripts/build_card_tags.py [--merge]`**

- 同じ検索 API に、`keyword=` と `regulation_sidebar_form=all` に加えて次の絞り込みを付け、全ページのカードID を集めます（間隔 0.5 秒、3 回まで再試行、待ち時間 3 秒 × 回数）。取れた件数が `hitCnt` より少ないと標準エラー出力に注意を出します。

| 索引での名前 | API のパラメータ |
|---|---|
| レアリティ C, U, R, RR, RRR, AR, SR, SAR, MUR, MA, UR, BWR, S, SSR, HR, CHR, CSR, FUR, TR | それぞれ `sc_rare_com`, `sc_rare_unc`, `sc_rare_rac`, `sc_rare_rr`, `sc_rare_rrr`, `sc_rare_ar`, `sc_rare_sr`, `sc_rare_sar`, `sc_rare_mur`, `sc_rare_ma`, `sc_rare_ur`, `sc_rare_bwr`, `sc_rare_scl`, `sc_rare_ssr`, `sc_rare_hr`, `sc_rare_chr`, `sc_rare_csr`, `sc_rare_fur`, `sc_rare_tr` を `1` |
| `tr` | `se_ta=trainer&sc_tr_tr=1` |
| `tool` | `se_ta=trainer&sc_tr_goods=1` |
| `sp` | `se_ta=trainer&sc_tr_sp=1` |
| `st` | `se_ta=trainer&sc_tr_st=1` |
| `ace` | `se_ta=trainer&sc_tr_acespec=1` |
| `esp` | `se_ta=energy&sc_energy_special=1` |
| `eace` | `se_ta=energy&sc_en_acespec=1` |
| `grp` の `ichigeki`（いちげき） | `battle_style_ichi=1` |
| `grp` の `rengeki`（れんげき） | `battle_style_ren=1` |
| `grp` の `fusion`（フュージョン） | `battle_style_fus=1` |
| `grp` の `ancient`（古代） | `sc_type_ancient=1` |
| `grp` の `future`（未来） | `sc_type_future=1` |
| `grp` の `prism`（プリズムスター） | `sc_pm_prism=1` |
| `grp` の `terastal`（テラスタル） | `se_ta=pokemon&sc_pm_terrastal=1` |
| `grp` の `ex`（ポケモンex） | `se_ta=pokemon&sc_pm_ex3=1` |
| `grp` の `mega_ex`（メガシンカex） | `se_ta=pokemon&sc_pm_megaevo_ex=1` |
| `grp` の `v`（ポケモンV（VMAX、VSTAR、V-UNION を含む）） | `se_ta=pokemon&sc_pm_pokev=1` |
| `grp` の `vmax`（ポケモンVMAX） | `se_ta=pokemon&sc_pm_evo_vmax=1` |
| `grp` の `vstar`（ポケモンVSTAR） | `se_ta=pokemon&sc_pm_vstar=1` |
| `grp` の `vunion`（ポケモンV-UNION） | `se_ta=pokemon&sc_pm_vunion=1` |
| `grp` の `radiant`（かがやくポケモン） | `se_ta=pokemon&sc_pm_shining=1` |
| `grp` の `gx`（ポケモンGX） | `se_ta=pokemon&sc_pm_gx=1` |
| `grp` の `ub`（ウルトラビースト） | `se_ta=pokemon&sc_pm_ub=1` |
| `grp` の `alola`（アローラポケモン） | `se_ta=pokemon&sc_ab_aurora=1` |
| `grp` の `ex_old`（ポケモンEX） | `se_ta=pokemon&sc_pm_ex2=1` |
| `grp` の `m_evo`（M進化） | `se_ta=pokemon&sc_pm_megaevo=1` |
| `grp` の `break`（BREAK進化） | `se_ta=pokemon&sc_pm_breakevo=1` |
| `grp` の `restored`（復元） | `se_ta=pokemon&sc_pm_restore=1` |
| `grp` の `dual`（デュアルタイプ） | `se_ta=pokemon&sc_pm_dual=1` |
| `grp` の `trait`（古代能力） | `se_ta=pokemon&sc_ab_ancient=1` |
| `grp` の `plasma_p`（プラズマ団のポケモン） | `se_ta=pokemon&sc_pm_plasma_p=1` |
| `grp` の `plasma_t`（プラズマ団のトレーナーズ） | `se_ta=trainer&sc_pm_plasma_t=1` |
| `grp` の `plasma_e`（プラズマ団のエネルギー） | `se_ta=energy&sc_pm_plasma_e=1` |
| `grp` の `flare`（フレア団ハイパーギア） | `se_ta=trainer&sc_tr_flare=1` |
| `grp` の `great`（グレートポケモン） | `se_ta=pokemon&sc_pm_great=1` |
| `grp` の `legend`（伝説（LEGEND）） | `se_ta=pokemon&sc_pm_legend=1` |
| `grp` の `sp`（SP） | `se_ta=pokemon&sc_pm_sp=1` |
| `grp` の `lv_x`（LV.X） | `se_ta=pokemon&sc_pm_evo_x=1` |

- 結果を `.cache/tags.json` に保存し、索引を読み直してから `rar`、`tk`、`grp` を書き込みます（一時ファイルに書いてから置き換えます）。`--merge` では取得せず、保存済みの結果を書き込むだけです。

**ポケモンの詳細（`det`）**

- 以前は `build_card_details.py` が詳細ページを取得していましたが、効果文（3.2 節）と同じページなので、今は `scripts/fetch_card_texts.py` が 1 回の取得で両方を取り出します（公式サイトへのアクセスを約 1.7 万回減らすため）。
- 画像ファイル名に `_P_` を含むカードについて、同じ HTML から `parse_det` で次を取り出し、`.cache/details.json` に保存します（404 は `null`）。
- HTML の解析（`parse_det`）：`&nbsp;` を空白にして空白を詰め、`class="LeftBox` から `class="RightBox` の手前までを左側、`RightBox` 以降を右側とします（`RightBox` が無ければ解析結果は `null`）。右側は `class="SubSection` の手前で切ります。
  - タイプ：`hp-type">タイプ</span>` に続く `<span class="icon-XXX icon"` の XXX
  - 進化段階：`<span class="type">…</span>` のタグを除いた文字列から空白をすべて除いたもの
  - HP：`hp-num">数字<`
  - 図鑑番号：左側の `No.(\d{1,4})`
  - カード番号：左側の `>\s*(\d{1,3})\s*/\s*(\d{1,3})\s*<` を `分子/分母` にしたもの
  - 特性・ワザ：右側を `<h2>` の見出しで分け、見出しに `ワザ` を含めばワザ、`特性`・`パワー`・`ボディー`・`能力` のどれかを含めば特性の節とし、それ以外の節は無視します。節の中の `<h4>` ごとに、`<span class="f_right…">` の中身をダメージ、残りのタグを除いた文字列を名前とします。名前がちょうど `特性` か `ワザ` の `<h4>` は小見出しで、次の 1 件の種類をそれに変えます（VSTARパワーの中の「特性」「ワザ」など）。
- 書き出しのときに索引を読み直し、`null` 以外の結果を `det` に入れます（一時ファイルに書いてから置き換えます）。

### 3.2 data/card-texts.json（効果文）

`scripts/fetch_card_texts.py` が作ります。区切りに空白の無い JSON です。

```jsonc
{
  "v": 1,
  "built": "2026-12-10",          // 書き出した日。未取得の空ファイルでは ""
  "cards": {
    "45806": {
      "number": "006/021",
      "illustrator": "5ban Graphics",
      "weakness": {"type": "grass", "value": "×2"},
      "resistance": null,
      "retreat": 2,
      "notes": ["このポケモンは、ベンチにいるかぎり、ワザのダメージを受けない。"],
      "abilities": [{"name": "れんごくしはい", "text": "自分の番に、…そして山札を切る。"}],
      "attacks": [{"name": "バーニングダーク", "text": "相手がすでにとったサイドの枚数×30ダメージ追加。",
                   "cost": ["fire", "fire"], "damage": "180+"}],
      "rules": ["ポケモンexがきぜつしたとき、相手はサイドを2枚とる。"]
    },
    "50848": {
      "number": "031/038",
      "illustrator": "Studio Bora Inc.",
      "texts": ["このカードをつけているポケモンは、にげるためのエネルギーが2個ぶん少なくなる。",
                "ポケモンのどうぐは、自分の番に何枚でも、…つけたままにする。"]
    }
  }
}
```

| キー | 型 | 意味 |
|---|---|---|
| `number` | 文字列 | カード番号（`分子/分母`、先頭の 0 は表記どおり） |
| `illustrator` | 文字列 | イラストレーター |
| `weakness` / `resistance` | `{"type": タイプのコード, "value": 文字列}` か `null` | 例 `{"type": "steel", "value": "−20"}` |
| `retreat` | 整数 | にげるエネルギーの数 |
| `notes` | 文字列の配列 | 最初の見出しより前の段落（テラスタルの「ベンチにいるかぎり…」など） |
| `abilities` | `{"name", "text", "section"?}` の配列 | 特性など |
| `attacks` | `{"name", "text", "cost": [タイプのコード...], "damage", "section"?}` の配列 | `cost` の `plus` は GX ワザなどの追加分のアイコンです |
| `rules` | 文字列の配列 | 見出し「特別なルール」の段落 |
| `texts` | 文字列の配列 | トレーナーズ・エネルギーの効果文 |

値の無いキーは書き出しません（`weakness`・`resistance`・`retreat` は表があれば `null` や 0 でも書きます）。

#### 取得の仕組み（scripts/fetch_card_texts.py）

- 対象は `data/pkhof-cards.json` の全カード（ポケモン以外も含む）のうち、`.cache/card-texts.json` に無いもの（ポケモンは `.cache/details.json` に無いものも）です。索引が無ければ `data/pkhof-cards.json がありません。先に mise run data を実行してください` で終了します（実際には `mise run fetch-index` で索引を作ります）。
- URL は `https://www.pokemon-card.com/card-search/details.php/card/{ID}`、User-Agent は `Mozilla/5.0 (ptcg-ai-toolkit card text builder; internal use)`、タイムアウト 30 秒、間隔 `WAIT = 0.4` 秒です。404 は空ページとして扱い、ほかの HTTP エラーと `URLError`・`TimeoutError` は 3 回まで再試行します（待ち時間 3 秒 × 回数）。
- 取得結果はキャッシュ `.cache/card-texts.json` に、カードID の文字列 → 解析結果（空ページや解析できないページは `null`）で保存します。100 件ごとと最後に保存し、途中で止めても次回は続きから取得します。`null` もキャッシュに入るので、404 のカードは取り直しません。例外が起きたカードはキャッシュに入らず、次回に取り直します。
- 最後に、キャッシュのうち値が空でないもの（`null` と `{}` を除く）を `data/card-texts.json` に書き出し、`{OUTPUT} に書き出しました: N 枚, X.X MB` と表示します。キャッシュと出力は一時ファイル（`.tmp`）に書いてから置き換えます。
- 引数 `--merge` は取得せずに書き出しだけを行います。`--parse ファイル` は保存した詳細ページの HTML を解析して表示します（確認用）。
- 進み具合は `n/全体 枚（残り約 M 分）` の形で表示します。全件でおよそ 4〜5 時間かかります。
- 同じページからポケモンの詳細（`det`）と進化の系統（下の「進化の系統」）も取り出します（3.1 節）。`--parse` は効果文に続けて `det` と進化の系統も表示します。

#### 詳細ページの解析規則（parse）

1. `&nbsp;` を空白にし、連続する空白を 1 つにします。`class="LeftBox` と `class="RightBox` の位置を探し、`RightBox` が無ければ `None` を返します。左側は `LeftBox` から `RightBox` の手前まで（`LeftBox` が無ければ空）、右側は `RightBox` 以降です。右側は `class="SubSection` か `<h2 class="mt20">進化` が最初に現れる位置（位置が 0 より大きいとき）で切ります。
2. 断片を文字列にする関数 `clean`：
   - エネルギーのアイコン `<span class="icon-XXX icon"></span>` を日本語のタイプ名に置き換えます（`grass`→草、`fire`→炎、`water`→水、`electric`→雷、`psychic`→超、`fighting`→闘、`dark`→悪、`steel`→鋼、`dragon`→ドラゴン、`fairy`→フェアリー、`none`→無色、`plus`→＋、表に無いものは空文字）。
   - `<br>` を改行に、残りのタグを削除し、`html.unescape` で文字参照を戻します。
   - 行ごとに空白とタブの連続を 1 つにして前後を削り、空行を除いてつなぎます。
3. 段落 `paragraphs`：`<p[^>]*>(.*?)</p>` の中身を順に `clean` し、空でないものを返します。
4. カード番号：左側の `>\s*(\d{1,3})\s*/\s*(\d{1,3})\s*<` を `分子/分母` にします。イラストレーター：左側の `class="author">` の後の最初の `<a>` の中身です。
5. 弱点・抵抗力・にげる：右側の最初の `<table>…</table>` の `<td>` が 3 つ以上あれば、1 つ目を弱点、2 つ目を抵抗力、3 つ目のアイコンの数をにげるエネルギーの数とします。弱点・抵抗力は、アイコンが無いか、アイコンを除いた文字列が空か `--` なら `null`、それ以外は `{"type": 最初のアイコン名, "value": アイコンを除いた文字列}` です。表は右側から取り除きます。
6. 右側を `<h2[^>]*>(.*?)</h2>` で分けます。最初の見出しより前の段落が `notes` です。見出しごとに：
   - 見出しが `特別なルール` なら、段落を `rules` に加えます。
   - 見出しに `ワザ` を含めば既定の種類をワザ、`特性`・`パワー`・`ボディー`・`能力` のどれかを含めば特性とします。どれでもなければ（「サポート」「特殊エネルギー」など）段落を `texts` に加えます。
   - ワザ・特性の節では、`<h4>(.*?)</h4>(.*?)` を次の `<h4>` か終わりまで読みます。`<span class="f_right…">` の中身をダメージ（`clean` したもの）、その span を除いた見出しのアイコンをコスト、アイコンを除いた文字列を名前とします。名前がちょうど `特性` か `ワザ` なら小見出しとして次の 1 件の種類に使い、項目は作りません。名前が空なら飛ばします。
   - 項目は `{"name", "text": 段落を改行でつないだもの}` で、見出しが `ワザ` でも `特性` でもないときは `"section": 見出し`（GXワザ、VSTARパワー、ポケパワー、ポケボディー、古代能力 など）を付けます。種類がワザなら `cost`（アイコン名の配列）と `damage` を付けて `attacks` に、そうでなければ `abilities` に入れます。
7. `notes`, `abilities`, `attacks`, `rules`, `texts` は空でなければ出力に入れます。

#### 進化の系統（data/evolutions.json）

SV 期とメガ期（記号が `SV` か `M` で始まるもの。`M` で始まる古い `MPS08`・`MDB`・`MG_pcgbw`・`MMB-P`・`MMB-S` は除く）と、エクストラで使えるカード（`data/regulations.json` の `extra`）のポケモン（画像ファイル名が `_P_` の基本エネルギーを除く）について、詳細ページの「進化」の節から進化の系統を取り出します。ptcg-engine の基本データの生成で、進化元に使います。

```jsonc
{
  "v": 1,
  "built": "2026-12-12",
  "cards": {
    "48353": {                                  // メガリザードンXex（2進化）
      "from": ["リザード"],
      "line": [["ヒトカゲ"], ["リザード"], ["リザードン", "リザードンGX", "リザードンex", "メガリザードンXex", "メガリザードンYex"]]
    }
  }
}
```

| キー | 型 | 意味 |
|---|---|---|
| `from` | 文字列の配列 | 進化元の名前（ページの表記のまま）。たねと、化石から復元するポケモンは空。ふつうは 1 つで、2 つ以上なら公式のページから決められない（ケムッソの系統のアゲハントなど） |
| `line` | 文字列の配列の配列 | 系統の全体を、たねから進化の順に段ごとに並べたもの。このカード以外の分岐や、BREAK のような上の段も含みます |

- キャッシュ `.cache/evolutions.json` には、カードID → 節の HTML（節が無ければ空文字、ページが無ければ `null`）を保存し、書き出すときに解析します。解析の規則を直しても取り直さずに済みます。
- 進化段階は `.cache/details.json` から取ります（索引を作り直した直後は索引に `det` が無いため）。そこにも無いカードは進化段階が不明です。
- 書き出すときは、今の索引の対象でキャッシュを絞ってから解析します。索引から消えたカードや対象外になったカードは書き出しません（キャッシュには残します）。対象のうち、節があってこのカードの位置が分かったものだけを書き出します。たねは節が無いことが多く、ふつうの取得で取れたものだけが入ります。
- 引数 `--evolution` は、対象のうちたね以外（進化段階が不明なものを含む）で `.cache/evolutions.json` に無いものだけを取得し、`data/evolutions.json` だけを書き出します。効果文は変えず、進化段階が不明だったカードの詳細だけを `.cache/details.json` に足します。始めに、進化ポケモンと進化段階が不明なものの枚数を分けて表示します。引数なしの実行でも、同じカードを未取得の分として取得します。
- `--merge` は、索引が無くても効果文を書き出し、進化の系統の書き出しだけを飛ばしてそのことを表示します。
- 名前の中のアイコンは、`text::clean_name`（4.4 節）と同じく文字に直します（M マーク → `M`、プリズムスター → `◇`。例 `MサーナイトEX`）。
- 進化段階（`det` の `1進化`・`2進化`）と系統の中の位置（下から何段目か）が合わなければ、進化段階の 1 つ下の段を `from` にします。公式のページで、カジッチュから進化するアップリューとタルップルが、カミッチュの上に並ぶためです。
- 最後に、たね以外で進化元が取れなかったもの・2 つ以上のもの・上の規則で進化段階から決めたもの・進化段階が不明で進化元も無いものを、`ID・名前・記号・進化段階・理由` のタブ区切りで表示し、`.cache/evolutions-missing.tsv` に書きます。
- 系統の中にこのカードの名前が無いとき（アーゴヨンGX など）は、進化段階の 1 つ下の段を `from` にします。節が無いカード（アローラ ベトベトンGX など。V-UNION も）は書き出しません。
- 古いページでは、段の中の印が `<a class="in-box ev_on|ev_off">` に付いています。`<div>` の印と合わないときは、`<a>` の印を使います。段の見出し「復元」はカードの名前ではないので、系統から除きます。
- 解析：節（`<h2 class="mt20">進化</h2>` から `class="SubSection` の手前まで）には、最終の進化から順に段が並びます。分岐した段は `<div class="evolution evbox">` に 2 枚ずつ入り、それ以外の段は `<div class="evolution ev_on|ev_off">` 1 つです。名前の後の矢印（`<div class="arrow_`）は、上の段へ進化することを表します。矢印の無い `evbox` は前の段に含め（イーブイの進化先、ライチュウBREAK の下でライチュウと並ぶアローラライチュウ）、矢印のある `evbox` は前の段も矢印のある `evbox` のときだけ含めます（ケムッソの系統の 2 進化と 1 進化は別の段）。`ev_on` の付いた段がこのカードで、そのすぐ下の段が `from` です。

### 3.3 data/regulations.json（レギュレーション）

`scripts/fetch_regulations.py` が作ります。

```json
{"built":"2026-12-10","standard":[カードID, ...],"extra":[...],"hall":[...]}
```

- 検索 API `https://www.pokemon-card.com/card-search/resultAPI.php?keyword=&regulation_sidebar_form=X&page=N` を、`X` = `XY`（standard）、`BW`（extra）、`DP`（hall）のそれぞれで全ページ取得し、`cardList[].cardID` を集めて昇順に並べます。`regulation_sidebar_form` の値は、公式の検索画面のラジオボタンと同じです。
- User-Agent は `Mozilla/5.0 (ptcg-ai-toolkit regulation builder; internal use)`、間隔 `WAIT = 0.5` 秒、3 回まで再試行（待ち時間 3 秒 × 回数）です。`maxPage` が無いときは 1 ページとして扱います。
- 進み具合は 50 ページごとと最後のページで表示します。数分で終わります。キャッシュや再開の仕組みはありません。
- レギュレーションは時期によって変わるので、新しい弾が出たときや変更があったときに取り直します。

### 3.4 mise run data が作る空のファイル

ビルドには 3 つの JSON が要ります。`mise run data` は、無いファイルだけを次の内容で作ります。これで未取得でもビルドできます（カードは 0 枚になり、効果文・レギュレーションを使う条件に一致するカードは無くなります）。CI（13.3 節）も同じ空のファイルでビルドします。

```sh
mkdir -p data
test -f data/pkhof-cards.json || echo '{"v":1,"built":"","source":"www.pokemon-card.com","imgBase":"https://www.pokemon-card.com/assets/images/card_images/large/","sets":{},"dex":{},"cards":[]}' > data/pkhof-cards.json
test -f data/card-texts.json || echo '{"v":1,"built":"","cards":{}}' > data/card-texts.json
test -f data/regulations.json || echo '{"built":"","standard":[],"extra":[],"hall":[]}' > data/regulations.json
```

### 3.5 既知のデータの癖

2026-11-26 の索引で確かめた値です。

| 癖 | 内容と扱い |
|---|---|
| カード名の HTML 文字参照 | 121 件の名前に `&amp;` などが残っています（例 `セレビィ&amp;フシギバナGX`）。読み込むときに `text::clean_name` で戻します |
| カード名のアイコンのタグ | 149 件の名前にアイコンのタグが残っています（M マーク `<span class="pcg pcg-megamark"></span>` 101 件、プリズムスター `<span class="pcg pcg-prismstar"></span>` 48 件）。`text::clean_name` が `M` と `◇` に置き換え、ほかのタグは消します（例 `MリザードンEX`、`ネクロズマ◇`）。これで M の付くカードも図鑑番号を推定できます |
| 画像ファイル名が `_P_` の基本エネルギー | 13 件の基本エネルギー（ID 33281〜33285、45440、45441、45464、45465、45489、45490、45513、45514）は、ファイル名が `_P_` で、`det` が `["", "", 0, 0, "", [], []]` です。読み込みでは中身が空の `det` を無いものとして扱い、名前が `エネルギー` で終わるのでエネルギーに分類します（4.2 節） |
| 進化段階・タイプが空の詳細 | 進化段階が空のものが 14 件、タイプが空のものが 13 件あります。タイプが空で HP も 0 の 13 件が上の基本エネルギーで、残りの 1 件（ID 38073 のヒードラン）はタイプと HP があり、進化段階だけが空のポケモンです |
| 索引に無いカードID を指すレアリティ | `rar` の RR のうち 21 件は `cards` に無いカードID です。読み込みでは単に使われません |
| 図鑑番号 0 | `det` の 3541 件は図鑑番号が 0 です。上の基本エネルギーを除くと、ポケモン 3528 件で、主に ex・V・GX など図鑑の情報が印刷されていないカードです。カード名から図鑑番号を推定して `dex_from_name` に入れます（4.5 節） |
| 複数の種類に入るカード | `tk` で 79 件が 2 つの種類に入っています（`ace` + `tr` 45 件、`ace` + `tool` 24 件、`eace` + `esp` 7 件、`ace` + `st` 3 件）。4.2 節の優先順で 1 つに決めます |
| `sets` に無い記号 | 索引のエキスパンションは 332 種類ありますが、`sets` は 200 件です。無い記号の公式枚数は 0 として扱います |
| 画像が `/legend/` のカード | 検索 API の 23648 枚のうち 59 枚（LEGEND・BREAK など）は画像が `/assets/images/card_images/legend/` にあり、索引の作り方の規則で捨てられます（2026-12-10）。デッキコードの取り込みでは 9.4 節の名前での指定になります |
| 検索 API に出てこないカード | 検索 API は同じカードの別の刷りを 1 枚にまとめるので、残りの刷り（例 43521 のズバット、SV2a）が結果に出てきません。`fetch_hidden_cards.py` が詳細ページを確かめて索引に足し、`alt` で代表と結びます（3.1 節）。それでも索引に無いカードは、デッキコードの取り込みで名前で指定します（9.4 節） |
| 古いカードの ID のすき間 | 同じエキスパンションの 2 枚に挟まれたすき間は 6034 件あり、多くは DP 以前の古いカードです。確かめた例（5011、10136、19050、23502、25134）はどれも 302 で、カードがありませんでした（欠番） |
| カード番号が空 | `det` の 2145 件はカード番号が空です。効果文の `number` があればそちらを使います |

規模の目安：カード 23581 枚（画像ファイル名ではポケモン 17653、トレーナーズ 4948、エネルギー 980。読み込み後の大分類はポケモン 17640、トレーナーズ 4948、エネルギー 993）、`det` 17653 件（うちポケモンの詳細として使うのは 17640 件）、レギュレーションは standard 5979・extra 21221・hall 23521 件（2026-12-10）。

---

## 4. コアのデータモデルと索引の組み立て

### 4.1 型（crates/ptcg-core/src/card.rs）

```rust
#[derive(Serialize)] #[serde(rename_all = "lowercase")]
pub enum Category { Pokemon, Trainer, Energy }   // JSON では "pokemon" / "trainer" / "energy"

pub struct Card {
    pub id: u32,
    pub name: String,
    pub set: String,                              // エキスパンション記号
    pub category: Category,
    pub number: Option<String>,                   // None なら JSON に出さない
    pub rarity: Option<String>,                   // 〃
    pub kind: Option<String>,                     // 〃（vocab::KINDS のコード）
    pub regulations: Vec<String>,                 // 空なら出さない。"standard" → "extra" → "hall" の順
    pub texts: Vec<String>,                       // 空なら出さない
    pub rules: Vec<String>,                       // 空なら出さない
    pub illustrator: Option<String>,              // None なら出さない
    pub pokemon: Option<PokemonInfo>,             // None なら出さない
    pub image_url: String,
    pub page_url: String,
    #[serde(skip)] pub base_kind: Option<String>,        // ACE SPEC で上書きする前の種類
    #[serde(skip)] pub(crate) name_key: String,          // normalize(name)
    #[serde(skip)] pub(crate) text_key: String,          // 全文検索用
    #[serde(skip)] pub(crate) number_parts: Option<(u32, u32)>,  // "139/108" → (139, 108)
}

pub struct PokemonInfo {
    #[serde(rename = "type")] pub ptype: String,   // タイプのコード
    pub stage: String,
    pub hp: u32,
    pub dex: u32,                                  // 公式のデータの図鑑番号。不明なら 0
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dex_from_name: Vec<u32>,                   // dex が 0 のとき、カード名から推定した番号（4.5 節）。空なら出さない
    pub abilities: Vec<Ability>,                   // 空でも出す
    pub attacks: Vec<Attack>,                      // 空でも出す
    pub weakness: Option<WeakResist>,              // None なら出さない
    pub resistance: Option<WeakResist>,            // 〃
    pub retreat: Option<u32>,                      // 効果文が未取得なら None（出さない）
    pub notes: Vec<String>,                        // 空なら出さない
}

pub struct Ability {
    pub name: String,
    pub text: String,            // 空なら出さない
    pub section: Option<String>, // 見出しが「特性」以外のとき（ポケパワーなど）。None なら出さない
}

pub struct Attack {
    pub name: String,
    pub cost: Option<Vec<String>>, // None なら出さない
    pub damage: String,            // 表記どおり（"30+", "20×", ダメージなしは ""）。常に出す
    pub text: String,              // 空なら出さない
    pub section: Option<String>,   // 見出しが「ワザ」以外のとき（GXワザなど）
}

pub struct WeakResist {
    #[serde(rename = "type")] pub ptype: String,
    pub value: String,             // 例 "×2", "−20"
}
```

JSON のフィールド順は上の宣言順です（`ptcg card show --json` と MCP の `get_cards`）。

`Attack::cost` の `Option` には意味があります。`None` は効果文が未取得でコストが分からないこと、`Some(vec![])` はコストが 0 個のワザです。この 2 つを区別するため、コストの条件（`cost_max`）は `None` のワザには一致しません（5 章）。

補助のメソッド：

- `Attack::damage_value()`：`text::leading_number(&damage)`。先頭の ASCII 数字の並びを u32 にしたもの（`"30+"` → 30、`""` や `"×"` → None）。
- `Attack::cost_count()`：`cost` のうち `"plus"` 以外の数。`cost` が `None` なら `None`。
- `PokemonInfo::has_dex(n)`：`dex == n` か、`dex_from_name` が `n` を含むとき真。
- `PokemonInfo::max_damage()`：ワザの `damage_value()` の最大値。
- `Category::parse(s)`：前後の空白を除いて小文字にし、`"pokemon" | "p" | "ポケモン"`、`"trainer" | "t" | "トレーナーズ"`、`"energy" | "e" | "エネルギー"` を受け付けます。
- `Category::label()`：`ポケモン` / `トレーナーズ` / `エネルギー`。

### 4.2 索引の組み立て（crates/ptcg-core/src/index.rs）

公開する型は次のとおりです。

```rust
pub struct SetInfo { pub code: String, pub official: u32, pub cards: usize }   // Serialize

pub struct CardIndex {
    pub built: String,              // 索引の built
    pub texts_built: String,        // 効果文の built（未取得なら ""）
    pub regulations_built: String,  // レギュレーションの built（未取得なら ""）
    pub cards: Vec<Card>,           // カードID 順
    pub sets: Vec<SetInfo>,         // 索引に最初に出てくる順
    pub dex: HashMap<u32, String>,
}
```

| 関数 | 内容 |
|---|---|
| `CardIndex::embedded()` | 埋め込んだ 3 つの JSON から読み込みます |
| `CardIndex::from_json(index)` | 索引だけから読み込みます（効果文・レギュレーションは無し）。テスト用 |
| `CardIndex::from_sources(index, texts: Option, regulations: Option)` | 3 つの JSON 文字列から読み込みます。`texts`・`regulations` が `None` なら空として扱います。JSON の誤りは `serde_json::Error` で返します |
| `CardIndex::get(id)` | `cards` を二分探索して 1 枚を返します |

効果文とレギュレーションの JSON は、構造体に `#[serde(default)]` を付けて、無いキーを既定値（空）として読みます。効果文の 1 項目（`RawItem`）も同様で、特性には `cost` と `damage` がありません。

組み立ての規則：

1. **レアリティ**：`rar`（`BTreeMap`）をキーの辞書順に走査し、カードID → レアリティの表を作ります。1 枚が複数に入っていると、辞書順で後のレアリティが残ります（現在の索引では重複がありません）。
2. **種類（kind）と元の種類（base_kind）**：優先順 `KIND_PRIORITY = ["ace", "eace", "sp", "st", "tool", "tr", "esp"]` を使います（表に無い種類は最も低い順位）。`tk` をキーの辞書順に走査し、カードごとに最初に見つかった種類を入れ、以後はより優先順位の高い種類が見つかったときだけ置き換えます。つまり複数の種類に入るカードは、最も優先順位の高い種類になり、ACE SPEC が最優先です（元の search.js と同じ）。`base_kind` は同じ規則を `ace`・`eace` を除いた種類だけで行ったもので、ACE SPEC のグッズ・どうぐ・スタジアムを、公式サイトのどの欄に入れるかを決めるのに使います（9 章）。結果は走査順に依存せず決まります。
3. **図鑑の表**：`dex` のキーを u32 にできたものだけで `HashMap<u32, String>` を作り、それから推定用の `DexNames` を作ります（4.5 節）。
4. **レギュレーション**：`standard`、`extra`、`hall` の順に、カードID ごとのコードの配列を作ります。
   - **別の刷り**：`alt` の各項目について、別の刷りにまだ値が無ければ、代表のカードのレアリティ・種類・元の種類・レギュレーションを写します（検索から作る `rar`・`tk`・レギュレーションには別の刷りが入らないため）。
5. **カードごと**（`cards` の順）：
   - 名前：`clean_name` したもの。まず `unescape_html` で`&lt;`→`<`、`&gt;`→`>`、`&quot;`→`"`、`&#39;`→`'` を置き換え、最後に `&amp;`→`&` を置き換えます（`&amp;lt;` を `<` にしないため。`&` を含まない名前はそのまま）。続けて M マークのタグを `M`、プリズムスターのタグを `◇` にし、残りのタグを消して前後の空白を除きます。`name_key = normalize(name)`。
   - 詳細：`det["ID"]` のうち、タイプが空文字で HP が 0 のものは中身が空とみなし、無いものとして扱います。
   - 大分類：ファイル名に `_T_` を含めばトレーナーズ、`_E_` を含めばエネルギー、（空でない）詳細が無く名前が `エネルギー` で終わればエネルギー（画像ファイル名が `_P_` の基本エネルギーのため）、それ以外はポケモンです。
   - 効果文 `texts.cards["ID"]` を取り出し、大分類がポケモンで詳細があるときだけポケモンの詳細を作ります（後述）。それ以外の `pokemon` は `None` で、ポケモン以外のカードがポケモンの詳細を持つことはありません。詳細の `dex` が 0 なら、`dex_from_name = DexNames::infer(名前)` を入れます。
   - カード番号：効果文の `number`、無ければ（空でない）詳細のカード番号、空文字なら `None`。`number_parts` は `/` で分けて両側を trim して u32 にしたものです。
   - `image_url = imgBase + set + "/" + file`、`page_url = "https://www.pokemon-card.com/card-search/details.php/card/" + id`。
   - `texts`、`rules`、`illustrator` は効果文から取ります。
   - `text_key`（全文検索用）：ポケモンの詳細があれば `notes`、各特性の名前と効果文、各ワザの名前と効果文の順に並べ、続けて `rules`、`texts` を並べて、改行（`\n`）でつないでから `normalize` します。効果文が未取得でも、特性名・ワザ名は `det` から入ります。
   - エキスパンションの出現順と枚数を数えます。
6. 最後に `cards` をカードID 順に並べ替えます。`sets` は出現順に、`official = sets[記号]`（無ければ 0）、`cards = 索引の枚数` で作ります。`dex` には 3 で作った表を入れます。

**ポケモンの詳細（`to_pokemon_info`）**：タイプ・進化段階・HP・図鑑番号は `det` から取ります。効果文に特性かワザが 1 つでもあれば、特性とワザは効果文のもの（効果文・コスト・section つき、`cost = Some(...)`）を使います。無ければ `det` の特性名とワザ名・ダメージを使い、効果文は空、`cost = None`、`section = None` にします。弱点・抵抗力・にげる・notes は効果文があればそこから取ります（無ければ `None` と空）。`dex_from_name` はここでは空で、上の手順で埋めます。

### 4.3 コードと日本語名（crates/ptcg-core/src/vocab.rs）

| 表 | コードと日本語名 |
|---|---|
| `TYPES` | grass 草、fire 炎、water 水、electric 雷、psychic 超、fighting 闘、dark 悪、steel 鋼、dragon ドラゴン、fairy フェアリー、none 無色 |
| `KINDS` | tr グッズ、tool ポケモンのどうぐ、sp サポート、st スタジアム、ace ACE SPEC、esp 特殊エネルギー、eace ACE SPEC（エネルギー） |
| `REGULATIONS` | standard スタンダード、extra エクストラ、hall 殿堂 |

- `vocab::resolve(table, input)`：入力の前後の空白を除き、コードと ASCII の大文字・小文字を区別せずに一致するか、日本語名と完全に一致すれば、そのコードを返します（例 `FIRE`→`fire`、`炎`→`fire`、`無色`→`none`、`ひこう`→None）。
- `vocab::label(table, code)`：コードから日本語名を返します。表に無ければコードをそのまま返します。

### 4.4 文字列の正規化（crates/ptcg-core/src/text.rs）

`normalize(s)` は 1 文字ずつ次の変換をしてから、Unicode の小文字化（`char::to_lowercase`）をします。

| 入力 | 変換 |
|---|---|
| U+FF01〜U+FF5E（全角の ！〜～） | コードポイントから 0xFEE0 を引いた半角（`Ｖ`→`V`、`１`→`1`、`／`→`/`） |
| U+3041〜U+3096（ひらがな ぁ〜ゖ） | 0x60 を足したカタカナ |
| U+3000（全角の空白） | 半角の空白 |
| そのほか | そのまま（半角カタカナ、長音、゛゜などは変えません） |

ほかに `unescape_html`（4.2 節）と `leading_number`（4.1 節）を置きます。

### 4.5 カード名からの図鑑番号の推定（crates/ptcg-core/src/dexname.rs）

ex・V・VMAX・GX などのカードには図鑑の情報が印刷されておらず、公式のデータでも図鑑番号が 0 です。そこで、カード名に含まれるポケモンの名前（索引の `dex` 表、1025 種）から番号を推定し、`PokemonInfo::dex_from_name` に入れます。推定するのは `dex` が 0 のポケモンだけです。

`DexNames::new(entries)` は、名前が空の項目を除き、名前の全角の英数字・記号（U+FF01〜U+FF5E）だけを半角にして（`fold_width`）、図鑑番号順に持ちます。ひらがなはカタカナにしません（`normalize` とは違います）。「ロケット団のポリゴン2」の「の」を名前の区切りとして使うためです。全角を半角にするのは、図鑑が「ポリゴン２」、カードが「ポリゴン2」のように書かれているためです。

`DexNames::infer(card_name)` の手順：

1. カード名を `fold_width` します。カタカナは U+30A1〜U+30FA と長音 `ー` とします。
2. 図鑑のすべての名前について、カード名の中のすべての出現位置を探します。名前の直後にカタカナが続く出現は別のポケモンとみなして除きます（「ミュウツー」の中の「ミュウ」）。
3. ほかの出現の範囲に含まれ、それより短い出現を除きます（「レアコイル」の中の「コイル」）。
4. 出現の直前の文字がカタカナなら除きます。ただし、直前までの文字列が次の前置きのどれかで終わるときは認めます：メガ、ゲンシ、ダーク、ガラル、ヒスイ、アローラ、パルデア、ブラック、ホワイト、オリジン、サトシ、アーマード、ウルトラ、ヒート、ウォッシュ、フロスト、スピン、カット、マリオ、ルイージ（`PREFIXES`）。
5. 残った出現の図鑑番号を昇順に並べ、重複を除いて返します。TAG TEAM（「ピカチュウ&ゼクロムGX」）のように複数のポケモンを含むカードは、番号を複数返します。見つからなければ空です。

| カード名 | 結果 |
|---|---|
| マホイップex、マホイップVMAX | [869] |
| メガリザードンXex | [6] |
| オリジンディアルガVSTAR | [483] |
| ピカチュウ&ゼクロムGX | [25, 644] |
| ミュウツーV | [150]（151 のミュウではない） |
| ミュウex | [151] |
| レアコイル | [82]（中のコイル 81 は除く） |
| ロケット団のポリゴン2 | [233] |
| ナンジャモ | [] |

公式の図鑑番号があるカードでこの推定を確かめると、14,112 枚のうち 14,050 枚（99.6%）で公式の番号と一致しました（2026-11-26 の索引）。公式の番号が 0 のポケモンは 3,528 枚です。

### 4.6 データの情報と値の一覧（crates/ptcg-core/src/catalog.rs）

CLI（`ptcg info`、`ptcg card values`）と MCP（`get_index_info`、`list_values`）が同じ内容を返すよう、ここで作ります。

```rust
#[derive(Serialize)]
pub struct IndexInfo {               // JSON のフィールド順もこの順
    pub built: String,
    pub texts_built: String,         // 未取得なら ""
    pub regulations_built: String,   // 未取得なら ""
    pub cards: usize,
    pub pokemon_with_detail: usize,  // pokemon が Some のカード
    pub cards_with_text: usize,      // イラストレーターがある、texts が空でない、コストが Some のワザがある、のどれか
    pub cards_with_regulation: usize,// regulations が空でないカード
    pub sets: usize,                 // index.sets の数
}

pub enum ValueField { Category, Type, Stage, Kind, Rarity, Regulation, Set, Role }

#[derive(Serialize)]
pub struct ValueEntry {              // None のフィールドは出さない
    pub value: String,
    pub label: Option<String>,       // category, type, kind, regulation
    pub cards: Option<usize>,        // stage, rarity, set
    pub official: Option<u32>,       // set
}
```

- `CardIndex::info()` が `IndexInfo` を返します。
- `CardIndex::values(field)` が `Vec<ValueEntry>` を返します。値の並びと中身は 10.5 節の表のとおりです（例 `[{"value": "standard", "label": "スタンダード"}, ...]`、`[{"value": "たね", "cards": 10581}, ...]`、`[{"value": "SV9", "cards": 132, "official": 100}, ...]`）。

---

### 4.7 カードの役割（crates/ptcg-core/src/roles.rs）

AI がデッキを組んだり直したりするときに「ドローは何枚あるか」「呼び出しは入っているか」を数えられるよう、効果文からカードに役割を付けます。プレイヤーの間の呼び方（ドローソース、サーチ、入れ替え、呼び出し、エネ加速、回収、手札干渉、ロックなど）を元に、次の 23 種類にしています。表の順が表示の順です。

| コード | 役割 | 判定の言い回し（文ごと） | 例 |
|---|---|---|---|
| `draw` | ドロー | 「山札」と「引く」。相手だけが主語の文は除く。山札の上の数枚を見て種類を問わず選ぶもの（アクロマの実験など）もドロー | 博士の研究、ナンジャモ |
| `search_pokemon` | ポケモンを探す | 山札の対象（下記）に「ポケモン」があり、手札に加えるかベンチに出す | ネストボール、ハイパーボール |
| `search_trainer` | トレーナーズを探す | 対象に「グッズ」「サポート」「スタジアム」「トレーナーズ」「どうぐ」 | ペパー、ポケギア3.0 |
| `search_energy` | エネルギーを探す | 対象に「エネルギー」があり、手札に加える | 大地の器 |
| `search_any` | 好きなカードを探す | 対象が「カード」（種類の指定なし） | ピジョットex の特性 |
| `evolve` | 進化の補助 | 「進化させる」「とばして進化」「でも進化できる」 | ふしぎなアメ |
| `accel` | エネルギーの加速 | 山札・トラッシュの対象がエネルギーで「につける」、または手札のエネルギーを「につける」（相手が主語の文は除く） | リザードンex の特性 |
| `energy_move` | エネルギーの移動 | 「つけ替える」（相手のエネルギーを動かすものは除く） | エネルギーつけかえ |
| `recover` | トラッシュから回収 | トラッシュの対象を手札に加える・ベンチに出す・山札にもどす | 夜のタンカ、すごいつりざお |
| `switch` | 入れ替え | 「入れ替え」と自分のポケモン（「自分のバトルポケモン」「自分を」「このポケモンを」「おたがい」など） | ポケモンいれかえ |
| `retreat` | にげるの補助 | 「にげる」「エネルギー」と「少なく」「なくなる」 | ふうせん |
| `gust` | 呼び出し | 「入れ替え」と相手のポケモン（相手が選ぶ「ふきとばし」も含む） | ボスの指令 |
| `heal` | 回復 | ダメージカウンターを「とる」、HP の「回復」、特殊状態を「回復させる」 | |
| `protect` | ダメージ軽減・HP 増加 | 「ダメージを受けない」「効果を受けない」、受けるダメージの「-」、最大HP の「+」「大きくなる」、「弱点はなくなる」 | ヒーローマント |
| `damage_up` | ダメージ増加 | 「ダメージ」と「「+」（受けるダメージと最大HP を除く） | マキシマムベルト |
| `spread` | ベンチ・ダメカンへの攻撃 | 相手のベンチ・相手のポケモン全員などへのダメージ、相手へのダメカンを「のせる」「のせ替える」 | |
| `status` | 特殊状態 | 相手を「どく」「やけど」「マヒ」「ねむり」「こんらん」に「する」 | |
| `extra_prize` | サイドを多くとる | 「サイド」と「多くとる」 | ブライア |
| `hand_disrupt` | 手札干渉 | 相手の手札をトラッシュ・山札にもどす、おたがいの手札を山札にもどす（文をまたいでもよい） | ナンジャモ、ジャッジマン |
| `energy_removal` | エネルギーを減らす | 相手のポケモンについているエネルギーをトラッシュ・手札・山札・ロストゾーンへ | 改造ハンマー |
| `tool_removal` | どうぐ・スタジアムを除く | 「どうぐ」「スタジアム」をトラッシュ・ロストゾーン・手札・山札へ | ロストスイーパー |
| `lock` | ロック | 相手かおたがいについて「使えない」「なくなる」「にげられない」「そのワザは失敗」など。「しか使えない」、にげるのエネルギー、弱点、「少なくなる」は除く | 頂への雪道 |
| `mill` | 相手の山札を削る | 「相手の山札」をトラッシュ・ロストゾーンへ | |

判定の仕組み：

- 効果文を「。」と改行で文に分け、文ごとに言い回しを探します。括弧で始まる補足の文（「（入れ替えは相手から行う。…）」）は見ません。トレーナーズの種類ごとの決まったルールの文（「グッズは、」「サポートは、」「ポケモンのどうぐは、」などで始まる文）は役割を持ちません（`is_rule_text`）。
- 探す・回収する対象は、「山札から」「山札にある」「山札の」「トラッシュから」「トラッシュの」「トラッシュにある」の直後から最初の「を」までです（`object_near`）。直後が「選び」なら、その前の「〇〇を、」を対象にします（「ポケモンを、自分の山札から選び」）。「山札の上」「山札の下」「山札の一番」は対象の印にしません。
- 山札の上の数枚を見る文（「山札を上から7枚見る。その中から…」「最初に出た…」）は、前の文で山札を見たことを覚えておき、「その中から」「その中の」「最初に出た」「見て、」の後ろを対象にします。
- `Card.roles` はトレーナーズ・エネルギーの効果文と特性から、`Card.attack_roles` はワザの効果文から判定し、どちらも ROLES の順で重複なしです。索引を読み込むときに計算するので、データのファイルは増えません。

規則で判定する理由と限界：効果文の言い回しはほぼ決まっていて（トレーナーズの効果文は種類ごとに数えると少ない）、規則なら毎回同じ結果になり、テストで固定でき、新しいカードもデータを取り直すだけで判定できます。LLM による一括の分類は、準備が要り、結果が揺れ、誤りに気づきにくいので使いません。珍しい言い回しのカードは役割が付かないか、ずれることがあります。2026-12-11 のデータでは、効果文 30204 件（トレーナーズ・エネルギー・特性に限ると 9534 件）のうち 18667 件（同 7810 件）に役割が付きます。付かない文の多くは、コインやダメージの計算だけのワザの文、エネルギーの種類を決める文です。

規則を直すときは、`cargo run -p ptcg-core --example roles_report -- data/pkhof-cards.json data/card-texts.json [件数]` で、役割の付かなかった効果文を出てくる回数の多い順に表示できます。環境変数 `ROLE=コード` でその役割の付いた効果文（誤判定の確認）を、`NO_ATTACKS=1` でワザを除いた結果を表示します。

---

## 5. 検索（crates/ptcg-core/src/search.rs）

### 5.1 SearchQuery

```rust
#[derive(Default)]
pub struct SearchQuery {
    // カード全体
    pub name: Option<String>, pub text: Option<String>, pub category: Option<Category>,
    pub kind: Option<String>, pub set: Option<String>, pub number: Option<CardNumber>,
    pub rarity: Vec<String>, pub regulation: Option<String>, pub illustrator: Option<String>,
    pub roles: Vec<String>, // 役割のコード（4.7 節）。すべてを roles か attack_roles に持つカード
    // ポケモン
    pub ptype: Option<String>, pub stage: Option<String>, pub hp_min: Option<u32>, pub hp_max: Option<u32>,
    pub dex: Option<u32>, pub weakness: Option<String>, pub resistance: Option<String>,
    pub retreat_max: Option<u32>, pub ability: Option<String>, pub has_ability: Option<bool>,
    // ワザ
    pub attack: Option<String>, pub damage_min: Option<u32>, pub cost_max: Option<u32>,
    // 並びと範囲
    pub sort: Sort, pub limit: usize /* 0 なら上限なし */, pub offset: usize,
}
pub enum Sort { #[default] Newest, Oldest, Hp, Damage }
pub struct SearchResult<'a> { pub total: usize, pub cards: Vec<&'a Card> }
```

指定した条件（`Some` か空でない `Vec`）をすべて満たすカードを返します。指定していない条件は常に満たすとみなします。部分一致に使う文字列（name, text, illustrator, ability, attack）は、検索の前に 1 回だけ `normalize` します（`Prepared`）。

ptcg-core は `kind`・`regulation`・`ptype`・`weakness`・`resistance` にコード（`fire` など）が入っている前提で比べます。日本語名からコードへの変換と、表に無い値のエラーは、呼び出し側（CLI と MCP）が `vocab::resolve` で行います。

### 5.2 条件ごとの一致の規則

| 条件 | 一致の規則 |
|---|---|
| `name` | `normalize(条件)` が `name_key` に含まれる（部分一致） |
| `text` | `normalize(条件)` が `text_key` に含まれる（4.2 節の全文。特性名・ワザ名も含む） |
| `category` | 大分類が等しい |
| `kind` | `card.kind == Some(条件)`（完全一致。ACE SPEC のグッズは `ace` で、`tr` では一致しません） |
| `set` | エキスパンション記号が ASCII の大文字・小文字を区別せずに等しい |
| `number` | 5.4 節 |
| `rarity` | カードにレアリティがあり、条件のどれかと ASCII の大文字・小文字を区別せずに等しい（OR） |
| `regulation` | `card.regulations` に条件のコードを含む |
| `illustrator` | カードにイラストレーターがあり、`normalize(イラストレーター)` が `normalize(条件)` を含む |

ポケモンの条件（`ptype`, `stage`, `hp_min`, `hp_max`, `dex`, `weakness`, `resistance`, `retreat_max`, `ability`, `has_ability`）とワザの条件（`attack`, `damage_min`, `cost_max`）のどれか 1 つでも指定すると、`pokemon` が `None` のカードは除かれます。トレーナーズとエネルギーは、ポケモンの条件を付けた時点で結果に入りません。

| 条件 | 一致の規則 |
|---|---|
| `ptype` | `pokemon.ptype == 条件`（完全一致） |
| `stage` | `pokemon.stage == 条件`（完全一致。正規化しません） |
| `hp_min` / `hp_max` | `hp >= 下限` / `hp <= 上限` |
| `dex` | `pokemon.has_dex(条件)`：公式の図鑑番号が等しいか、カード名から推定した番号（`dex_from_name`）に含まれる |
| `weakness` / `resistance` | 弱点・抵抗力があり、そのタイプが条件と等しい |
| `retreat_max` | `retreat` が `Some(r)` で `r <= 上限`。効果文が未取得（`None`）なら一致しません |
| `has_ability` | `Some(true)` は特性が 1 つ以上、`Some(false)` は特性が 0 個（`abilities` には VSTARパワーの特性やポケパワーなども含まれます） |
| `ability` | 特性のどれかについて、`normalize(特性名)` が条件を含む |

ワザの条件は、同じ 1 つのワザがすべてを満たすときに一致します。ワザのどれか 1 つについて、次をすべて満たす必要があります。

- `attack`：`normalize(ワザ名)` が条件を含む
- `damage_min`：`damage_value()` が `Some(d)` で `d >= 下限`（ダメージなしのワザは一致しません）
- `cost_max`：`cost_count()` が `Some(n)` で `n <= 上限`（コストが不明なワザは一致しません。`plus` は数えません）

例えば `cost_max = 2, damage_min = 100` は、エネルギー 2 個以下で 100 ダメージ以上のワザを持つポケモンで、「2 個以下のワザ」と「100 以上のワザ」が別々のワザでは一致しません。

### 5.3 並び順とページ送り

1. 全カード（カードID 順）を条件で絞り込みます。
2. 並べ替え：
   - `Oldest`：カードID の昇順（そのまま）
   - `Newest`（既定）：カードID の降順
   - `Hp`：HP の降順（ポケモンの詳細が無ければ 0）、同じなら ID の降順
   - `Damage`：`max_damage()` の降順（無ければ 0）、同じなら ID の降順
3. `total` は並べ替え後、範囲を切る前の件数です。
4. `offset` 件を飛ばし、`limit` 件を取ります（`limit == 0` なら上限なし）。

`SearchQuery::matches(card)` で 1 枚だけの判定もできます。

### 5.4 カード番号（CardNumber）

```rust
pub struct CardNumber { pub set: Option<String>, pub num: u32, pub total: Option<u32> }
```

`CardNumber::parse(input)` の手順：

1. `normalize` して前後の空白を除きます（全角の数字やスラッシュも受け付けます。記号は小文字になります）。
2. 空白を含めば、最初の空白の前を記号、後ろ（trim）を残りとします。空白が無ければ、最後の `-` で分け、後ろが ASCII 数字で始まれば前を記号、後ろを残りとします（`S8a-P` のように記号自体にハイフンがあるため、最後のハイフンで分けます）。どちらでもなければ記号なしで全体が残りです。
3. 残りに `/` があれば、前を分子、後ろ（trim して u32）を分母とします。分母が数字でなければ `None` です。
4. 分子を u32 にできなければ `None` です。

| 入力 | 結果 |
|---|---|
| `139/108` | set なし, 139, 108 |
| `１３９／１０８` | set なし, 139, 108 |
| `SV9 12` | set `sv9`, 12, なし |
| `SV9-012/100` | set `sv9`, 12, 100 |
| `S8a-P-005` | set `s8a-p`, 5, なし |
| `12` | set なし, 12, なし |
| `SV9` | None |

一致の規則：カードの `number_parts` が `(num, total)` のとき、`num` が等しく、分母を指定していれば分母が等しく、記号を指定していれば記号が ASCII の大文字・小文字を区別せずに等しいこと。カード番号の無いカードは一致しません。`025/078` のような先頭の 0 は数値で比べるので無視されます。

---

## 6. デッキ（crates/ptcg-core/src/deck.rs）

### 6.1 テキストの書式

1 行に 1 種類を書きます。

```
# コメント
ピカチュウex 4             カード名（完全一致）と枚数
2 ボスの指令               枚数は先頭でもよい
ハイパーボール ×4
ボスの指令×2               区切らずに付けた枚数
基本雷エネルギー 10枚
SV9 012/100 2              エキスパンション記号とカード番号で版を指定
id:45806 1                 カードIDで版を指定
id:45806 1 # リザードンex  行の途中の「 #」から後ろはコメント
```

行の処理（`parse_deck`）：

1. `str::lines()` で行に分けます（末尾の `\r` は除かれます）。行番号は 1 から数えます。
2. 行の中で最初の ` #`（半角の空白と `#`）から後ろを捨て、前後の空白を除きます。空行と、`#` で始まる行は飛ばします。
3. 枚数の分離（`split_count`）：
   - 空白（Unicode の空白。全角の空白を含む）で語に分けます。
   - 枚数の語の判定：語の先頭の `x`・`X`・`×` をすべて除き、末尾の `枚` を除き、さらに末尾の `x`・`X`・`×` を除いた結果が空でなく、すべて ASCII の数字なら、その数（u32 にできなければ枚数ではない）です。全角の数字は枚数として扱いません。
   - 語が 2 つ以上なら、最後の語、次に最初の語を枚数として試し、当たれば残りの語を半角の空白 1 つでつないだものをカードの指定とします。
   - 当たらなければ、`×`、`x`、`X` の順に、行を最後のその文字で分けます。右側（trim）が枚数で、左側（trim）が空でなければ、それを使います（`ボスの指令×2`）。
   - どれにも当たらなければ、行全体が指定で枚数は 1 です。
   - 例：`ピカチュウ 2`→(ピカチュウ, 2)、`2 ピカチュウ`→(ピカチュウ, 2)、`ボスの指令 ×2`→(ボスの指令, 2)、`基本雷エネルギー 10枚`→(基本雷エネルギー, 10)、`SV9 012/100 2`→(SV9 012/100, 2)、`ナンジャモ`→(ナンジャモ, 1)。
4. 枚数が 0 なら、エラー `枚数が 0 です` です。
5. 指定をカードに結びつけます（6.2 節）。
6. 同じカードID が前の行に既にあれば、その項目に枚数を足します（項目の `line` と `resolved_by` は最初の行のまま）。無ければ新しい項目を足します。項目の並びは最初に出てきた順です。
7. エラーは全行を読んでからまとめて返します。1 行でもエラーがあれば、`Err(Vec<ParseError>)` です。

```rust
pub enum ResolvedBy { Id, Number, Name }   // JSON では "id" / "number" / "name"
pub struct DeckEntry { pub card_id: u32, pub count: u32, pub resolved_by: ResolvedBy, pub line: String }
pub struct Deck { pub entries: Vec<DeckEntry>, pub warnings: Vec<String> }
pub struct ParseError { pub line_no: usize, pub line: String, pub message: String }
// Display: "{line_no} 行目「{line}」: {message}"（line はコメントを除き trim した行）

pub fn format_parse_errors(errors: &[ParseError]) -> String
// "デッキを読み込めませんでした:\n" に、各エラーを "  {Display}"（空白 2 文字の字下げ）にして改行でつないだもの。CLI と MCP が共通で使う
```

`Deck::total()` は枚数の合計、`Deck::counts()` は `(カードID, 枚数)` の並びです。

### 6.2 指定の解決（resolve_spec）

指定の前後の空白を除いてから、次の順に試します。

**カードID**：`id:` か `ID:` で始まる場合です。残りを trim して u32 にします。

- 読めない：`カードID「{残り}」を読めません`（残りは trim する前の文字列）
- 索引に無い：`カードID {id} は索引にありません`

**カード番号**：指定が `/` か `／` を含み、`CardNumber::parse` で読める場合です（スラッシュの無い指定は、名前と取り違えないよう番号とみなしません）。番号だけの条件で検索し（並びは Newest）、

- 0 件：`カード番号「{spec}」のカードが見つかりません`
- 1 件：そのカード
- 複数：`カード番号「{spec}」に当てはまるカードが {件数} 枚あります。エキスパンション記号を付けてください（例: {先頭の記号} {先頭の番号}）`（先頭は ID の最も大きいカード）

カード番号での解決はレギュレーションを考慮しません。

**名前**：`find_by_exact_name(spec)` で、`normalize(trim(spec))` と `name_key` が完全に一致するカードを新しい順（ID の降順）で集めます。

- 1 件も無い：名前の部分一致で検索し（Newest、`limit: 50`）、出てきた順を保ったまま一覧全体で重複を除いたカード名を、先頭から 5 件まで候補にします。候補が無ければ `「{spec}」という名前のカードが見つかりません`、あれば `「{spec}」という名前のカードが見つかりません。候補: {名前を「、」でつないだもの}` です。
- 候補のうち、指定したレギュレーションで使える最初の（最も新しい）カードを選びます。使えるものが無いか、レギュレーションを指定していなければ、最も新しいカードを選びます。
- 候補全体の効果の署名（6.3 節）を重複なく数え、2 種類以上あり、選んだカードが基本エネルギー（大分類がエネルギーで `kind` が無い）でなければ、次の注意を `warnings` に足します。`「{spec}」には効果の違うカードが {種類数} 種類あります。カードID {id}（{記号 番号}）として扱いました。違う場合は id:カードID かカード番号で指定してください`（`{記号 番号}` はカード番号があれば `SV9 012/100`、無ければ記号だけ）。同じ文面の注意が既に `warnings` にあれば足さないので、同じ名前を 2 行に書いても注意は 1 回だけです。

### 6.3 効果の署名（effect_signature）

名寄せの注意と、所持カードの照合（8 章）で使う文字列です。

- 大分類がポケモンで、ポケモンの詳細があるとき：`"{hp}|{stage}|"` に続けて、特性ごとに `"{name}:{text};"`、ワザごとに `"{name}:{cost}:{damage}:{text};"`（`cost` はコストのコードを `,` でつないだもの。コストが不明なら空文字）を足します（索引にはポケモン以外に空の詳細が付くことがあるので、ポケモンのときだけ見ます）。
- 続けて `texts` を `|` でつないだもの、最後に `rules` を `|` でつないだものを足します（`texts` と `rules` の間に区切りはありません）。

弱点・抵抗力・にげる・notes・イラストレーターなどは含みません。効果文が未取得のカードは、HP・進化段階・特性名・ワザ名・ダメージだけで比べることになります（コストは空になります）。

### 6.4 検証（check_deck）

`check_deck(deck, regulation: Option<&str>)` は次の 6 つを確かめます。定数は `DECK_SIZE = 60`、`MAX_SAME_NAME = 4` です。

| code | 規則 | message |
|---|---|---|
| `deck_size` | 合計がちょうど 60 枚 | `デッキは 60 枚ちょうどにします（今は {total} 枚）` |
| `same_name` | 同じ名前（表示名の完全一致）のカードは 4 枚まで。基本エネルギー（大分類がエネルギーで `kind` が無い）は数えません。版が違っても合算します | `同じ名前のカードは 4 枚までです: {name}（{n} 枚）`（違反した名前ごとに 1 件、名前の辞書順） |
| `ace_spec` | `kind` が `ace` か `eace` のカードは合わせて 1 枚まで | `ACE SPEC はデッキに 1 枚までです: {名前×枚数 を「、」でつないだもの}` |
| `radiant` | 名前が `かがやく` で始まるカードは合わせて 1 枚まで | `かがやくポケモンはデッキに 1 枚までです: {名前×枚数...}` |
| `no_basic` | 進化段階が `たね` のカードが 1 枚以上 | `たねポケモンを 1 枚以上入れます` |
| `regulation` | 指定したレギュレーションで使えないカードが無い | `{日本語名}で使えないカードがあります: {名前（記号 番号）を「、」でつないだもの}` |

エラーは上の表の順に並びます。索引に無いカードID の項目は飛ばします。

結果の型（JSON のフィールド順も同じ）：

```rust
pub struct DeckCheck {
    pub ok: bool,                      // errors が空なら true
    pub regulation: Option<String>,    // None なら出さない
    pub summary: DeckSummary,          // {total, pokemon, basic_pokemon, trainer, energy}
    pub errors: Vec<Issue>,            // {code, message}
    pub warnings: Vec<String>,         // Deck.warnings をそのまま
    pub roles: Vec<RoleCount>,         // 役割の内訳。{role, label, count, cards: ["名前×枚数", ...]}
    pub cards: Vec<CheckedEntry>,
}
pub struct CheckedEntry {
    pub id: u32, pub name: String, pub count: u32, pub set: String,
    pub number: Option<String>,        // None なら出さない
    pub category: Category,
    pub kind: Option<String>,          // None なら出さない
    pub stage: Option<String>,         // ポケモンの詳細があれば進化段階。None なら出さない
    pub legal: bool,                   // レギュレーションを指定しなければ常に true
    pub resolved_by: ResolvedBy,
    pub roles: Vec<&'static str>,      // カードの roles。空なら出さない
    pub attack_roles: Vec<&'static str>, // カードの attack_roles。空なら出さない
}
```

`roles`（役割の内訳）は、ROLES の順に、その役割をカードの `roles` に持つ項目の枚数の合計と `名前×枚数` の一覧です。1 枚も無い役割は出しません。ワザの役割（`attack_roles`）は数えません（ワザは毎ターン 1 回しか使えず、デッキの潤滑の目安にならないため）。

`summary` の pokemon・trainer・energy は大分類ごとの枚数、`basic_pokemon` は進化段階が `たね` の枚数です。

---

## 7. 引きの確率（crates/ptcg-core/src/odds.rs）

60 枚程度なら組み合わせの数（最大 C(60,30) ≈ 1.2×10^17）は u128 に収まるので、近似を使わずに整数で計算し、最後に割り算だけを f64 で行います。「何ターン目までに」は先攻・後攻やドロー効果で見る枚数が変わるので、ここでは見る枚数を引数で受け取ります。定数は `OPENING_HAND = 7`、`PRIZES = 6` です。

### 7.1 関数

`binom(n, k) -> u128`：`k > n` なら 0。`k = min(k, n-k)` とし、`r = 1` から `i = 0..k` について `r = r * (n - i) / (i + 1)` を繰り返します（毎回割り切れます）。

`prob_at_least(population, copies, draws, at_least) -> Result<f64, OddsError>`

```
P = Σ_{x = at_least}^{min(copies, draws)} C(copies, x) · C(population − copies, draws − x)  ÷  C(population, draws)
```

範囲が空なら 0 です。引数の誤りは `OddsError(String)` で返します（`Display` は文字列そのまま）。

| 条件 | メッセージ |
|---|---|
| `population == 0` | `山札の枚数は 1 枚以上にしてください` |
| `copies > population` | `目的のカードの枚数（{copies}）が山札の枚数（{population}）より多いです` |
| `draws > population` | `引く枚数（{draws}）が山札の枚数（{population}）より多いです` |

`prob_none(population, excluded, draws)`（非公開）：`C(population − excluded, draws) / C(population, draws)`。

`mulligan_rate(deck_size, basics)`：`prob_none(deck_size, basics, 7)`。初手 7 枚にたねポケモンが無い確率です。

`opening_hand_given_no_mulligan(deck_size, basics, target, target_basic)`：マリガンしなかった（初手にたねポケモンがある）ときに、目的のカードが初手に 1 枚以上ある確率です。`target_basic` は目的のカードのうちたねポケモンの枚数です。包除原理で求めます。

```
union = target + basics − target_basic
both  = 1 − P0(target) − P0(basics) + P0(union)       // P0(k) = prob_none(n, k, 7)
no_mulligan = 1 − P0(basics)
結果 = no_mulligan == 0 なら 0、そうでなければ both / no_mulligan
```

`all_prized(deck_size, copies)`：`copies == 0` か `copies > 6` なら 0。それ以外は `C(deck_size − copies, 6 − copies) / C(deck_size, 6)`。目的のカードがすべてサイドの 6 枚に入る確率で、初手の条件は考えません。

### 7.2 デッキ全体（CardIndex::deck_odds）

`deck_odds(deck, seen) -> Result<DeckOdds, OddsError>`：

1. `size = deck.total()`。`size < 7` なら `デッキが {size} 枚です。初手の確率を計算するには 7 枚以上必要です`（0÷0 を避けるための確認です）。
2. `seen > size` なら `見る枚数（{seen}）がデッキの枚数（{size}）より多いです`。
3. 項目を順に見て、カード名（表示名）ごとに枚数と、そのうちたねポケモン（進化段階 `たね`）の枚数を合算します。並びは名前が最初に出てきた順です。デッキ全体のたねポケモンの枚数 `basics` も数えます。索引に無いカードは飛ばします。
4. 名前ごとに `in_opening_hand = opening_hand_given_no_mulligan(size, basics, count, basic_count)`、`within_seen = prob_at_least(size, count, seen, 1)`（誤りなら 0）、`all_prized = all_prized(size, count)` を計算します。

```rust
pub struct DeckOdds { pub deck_size: u32, pub basic_pokemon: u32, pub mulligan_rate: f64, pub seen: u32, pub cards: Vec<CardOdds> }
pub struct CardOdds { pub name: String, pub count: u32, pub in_opening_hand: f64, pub within_seen: f64, pub all_prized: f64 }
```

### 7.3 テストで使っている基準値

| 式 | 値 |
|---|---|
| `binom(5, 2)` | 10 |
| `binom(60, 7)` | 386206920 |
| `binom(60, 30)` | 118264581564861424 |
| `binom(3, 5)` | 0 |
| `prob_at_least(60, 4, 7, 1)` | 1 − C(56,7)/C(60,7) ≈ 0.399500（実際の出力 0.3994996257446656） |
| `prob_at_least(60, 4, 7, 0)` | 1 |
| `mulligan_rate(60, 10)` | C(50,7)/C(60,7) ≈ 0.258629 |
| `all_prized(60, 1)` | 0.1 |
| `all_prized(60, 7)` | 0 |
| `opening_hand_given_no_mulligan(60, 10, 4, 4)` | ≈ 0.538866 |
| `opening_hand_given_no_mulligan(60, 10, 4, 0)` | ≈ 0.376952 |
| `opening_hand_given_no_mulligan(60, 60, 4, 4)` | `prob_at_least(60, 4, 7, 1)` と等しい |

---

## 8. 所持カード（crates/ptcg-core/src/collection.rs）

### ファイル

```json
{
  "v": 1,
  "cards": {
    "45806": 2,
    "50553": 4
  }
}
```

- 型は `Collection { v: u32（無ければ 1）, cards: BTreeMap<u32, u32>（無ければ空） }` で、カードID 順に保存されます。`Collection::default()` も `v = 1` の空の所持カードです（`Default` を手で実装しています）。
- 保存先（`Collection::default_path()`）：環境変数 `PTCG_COLLECTION` があればそのパス、無ければ `std::env::home_dir()` の `.ptcg/collection.json`。ホームが分からなければ `None` です。
- 読み込み（`load`）：ファイルが無ければ `{v: 1, cards: {}}`。JSON の誤りは `io::Error::other` にして返します。
- 保存（`save`）：親フォルダを作り、`path.with_extension("json.tmp")`（例 `collection.json.tmp`）に整形した JSON と末尾の改行を書いてから、`rename` で置き換えます。書きかけのファイルが残らないようにするためです。

### 追加・削減

- `add(deck)`：デッキの各 `(ID, 枚数)` を足します。
- `remove(deck)`：持っている ID だけ、枚数を飽和減算します（0 未満にしません）。0 になった ID は消します。持っていない ID は無視します。
- `total()`：枚数の合計（索引に無い ID も含みます）。

追加・削減の入力はデッキと同じ書式で、名前はレギュレーションを考慮せず最も新しい版に結びつけます（CLI がレギュレーション `None` で読み込むため）。

### 足りないカード（missing_for_deck）

再録など、名前と効果が同じカードを持っていれば、持っているものとして数えます。

1. 所持カードの各 ID について、索引にあれば `(表示名, 効果の署名)` ごとに枚数を合算します。
2. デッキの各項目も `(表示名, 効果の署名)` ごとに合算します。並びは最初に出てきた順で、代表の ID は最初の項目の ID です。
3. 必要数より持っている数が少ない組だけを `Shortage { name, id, need, have, missing = need − have }` として返します。
4. `MissingReport { missing_total: missing の合計, cards }`。

---

## 9. 公式サイトとの連携（crates/ptcg-web/src/lib.rs）

公式サイトのデッキ構築（<https://www.pokemon-card.com/deck/deck.html>）のページの JavaScript から読み取った仕組みに基づきます。公式サイトの作りが変わると動かなくなることがあります。

### 9.1 公式サイトの仕組み

- 公式の編集画面は、作成中のデッキをブラウザの Cookie に保存しています。そのため、外からデッキを渡す方法はデッキコードだけです。編集画面で開くときも、いったんデッキを保存してデッキコードを発行し、そのコードを読み込んだ編集画面 `deck.html?deckID=コード` を開きます。保存したデッキは、デッキコードを知っている人なら誰でも見られます。
- デッキは、欄ごとの隠しフィールドに `カードID_枚数_1` を `-` でつないだ値で入ります。欄は `deck_pke`（ポケモン）、`deck_gds`（グッズ）、`deck_tool`（ポケモンのどうぐ）、`deck_tech`（わざマシン）、`deck_sup`（サポート）、`deck_sta`（スタジアム）、`deck_ene`（エネルギー）、`deck_ajs`（調整用カード。デッキに含まない）です。

| 用途 | URL |
|---|---|
| デッキの表示（隠しフィールドに中身が入る） | `https://www.pokemon-card.com/deck/confirm.html/deckID/{コード}/`（`view_url`） |
| 編集画面 | `https://www.pokemon-card.com/deck/deck.html?deckID={コード}`（`edit_url`） |
| 保存 | `POST https://www.pokemon-card.com/deck/deckRegistCall.php` |

### 9.2 デッキコード

`is_deck_code(s)`：`-` で分けて 3 つで、それぞれ ASCII の英数字ちょうど 6 文字（例 `J8xxc4-ouPvXp-D8GYxx`）。

### 9.3 HTTP クライアント

ureq の `Agent` を毎回作ります。全体のタイムアウト 30 秒、User-Agent `Mozilla/5.0 (ptcg-ai-toolkit; personal use)` です。ureq 3 の既定どおり、4xx・5xx の応答はエラーになります。

### 9.4 読み込み（fetch_deck）

1. コードを trim し、形が正しくなければ通信せずに `WebError::NotFound(code)` です。
2. `view_url` を GET し、本文を文字列で読みます。
3. 隠しフィールドを、`deck_ajs` を除く 7 欄の順（pke, gds, tool, tech, sup, sta, ene）に読みます。値の取り出し（`hidden_value`）は、HTML の中で最初の `name="欄名"` の位置から次の `>` までをタグとみなし、その中の `value="` から次の `"` までです。値を `-` で分け、空でない各項目を `_` で分けた最初の 2 つを ID と枚数として読みます（読めない項目は飛ばします）。
4. 1 件も無ければ `NotFound(code)` です。
5. 出力は次のテキストです。索引に無い ID は、公式サイトの詳細ページ（`details.php/card/{ID}`）を 1 回取得して最初の `<h1>` の中身をカード名として読み（`clean_name` で文字参照とアイコンを直す）、索引に同じ名前（`find_by_exact_name`）のカードがあれば `{名前} {枚数} # カードID {id} は索引に無いため、名前で指定しました` と名前で書きます。名前を読めないか、索引に同じ名前が無ければ `id:{id} {枚数} # （索引に無いカード）` です。公式の検索 API に出てこないカード（例 43521 のズバット）がデッキ構築では使えることがあり、そのままでは検証や確率の計算で「索引にありません」のエラーになるためです。

```
# デッキコード J8xxc4-ouPvXp-D8GYxx
id:50957 4 # ピカチュウex
id:48963 2 # …
```

この出力はデッキの書式そのものなので、そのまま `ptcg deck check -` などに渡せます。

### 9.5 保存（register_deck）

カードの欄の決め方（`field_of`）：

| 大分類・種類 | 欄 |
|---|---|
| ポケモン | `deck_pke` |
| エネルギー（特殊エネルギーと `eace` を含む） | `deck_ene` |
| トレーナーズで、名前に `わざマシン` を含む | `deck_tech` |
| トレーナーズで、種類（`kind` が `ace` なら `base_kind`）が `tool` | `deck_tool` |
| 〃 `sp` | `deck_sup` |
| 〃 `st` | `deck_sta` |
| そのほかのトレーナーズ（`tr`、種類の無いものを含む） | `deck_gds` |

フォームの中身（この順で `application/x-www-form-urlencoded` で送ります）：

| 名前 | 値 |
|---|---|
| `deckSize` | `60` |
| `deckView` | `2` |
| `regulation_deck_itm` | `XY` |
| `deck_ajs` | 空 |
| `saveDeckID` | 空 |
| `deck_pke`, `deck_gds`, `deck_tool`, `deck_tech`, `deck_sup`, `deck_sta`, `deck_ene` | 各欄の `{id}_{枚数}_1` をデッキの項目順に `-` でつないだもの（空の欄も送ります） |

ヘッダーに `X-Requested-With: XMLHttpRequest` と `Referer: https://www.pokemon-card.com/deck/deck.html` を付けます。索引に無い ID の項目は送りません。

応答は JSON として読みます。`result` が数値の 1 か文字列の `"1"` で、`deckID` が空でない文字列ならそれがデッキコードです。そうでなければ、`errMsg` の文字列の配列が空でなければ `Rejected(メッセージ)`、空なら `Unexpected(応答の JSON 全体)` です。デッキのルール違反があっても、ptcg 側では送信を止めません。

### 9.6 エラー

```rust
pub enum WebError { Http(String), NotFound(String), Rejected(Vec<String>), Unexpected(String) }
```

| 種類 | 発生する場面 | Display |
|---|---|---|
| `Http` | 接続できない、タイムアウト、4xx・5xx、本文や JSON を読めない（`ureq::Error` から変換） | `公式サイトに接続できませんでした: {e}` |
| `NotFound` | デッキコードの形が正しくない、ページに隠しフィールドの中身が無い | `デッキコード {code} のデッキが見つかりませんでした` |
| `Rejected` | 保存の応答に `errMsg` がある | `公式サイトが保存を受け付けませんでした: {「、」でつないだメッセージ}` |
| `Unexpected` | 保存の応答の形が想定と違う | `公式サイトの応答を読めませんでした（仕組みが変わった可能性があります）: {e}` |

---

## 10. CLI（crates/ptcg-cli/src）

### 10.1 コマンドの一覧

clap の derive で作ります。`ptcg --version` は `ptcg 0.1.0` を出します。トップのヘルプの末尾に `AI から使うときの説明は ptcg guide で表示できます。` を出します（`after_help`）。

```
ptcg
├── card
│   ├── search [NAME] [条件...] [--sort] [--limit] [--offset] [--json]
│   ├── show <ID> [--json]
│   ├── open <ID> [--image]
│   └── values <FIELD> [--json]
├── deck
│   ├── check <FILE> [--regulation standard] [--json]
│   ├── import <CODE> [-o, --output <PATH>]
│   ├── register <FILE> [--open] [--json]
│   ├── open <CODE>
│   └── odds <FILE> [--seen 8] [--json]
├── odds --copies N --draw N [--deck-size 60] [--at-least 1] [--json]
├── collection
│   ├── add <ENTRY>...          (1 つ以上必須)
│   ├── remove <ENTRY>...       (1 つ以上必須)
│   ├── import <FILE>
│   ├── list [--json]
│   ├── missing <FILE> [--json]
│   └── path
├── info [--json]
├── guide
└── mcp
```

`guide` と `odds` はカードのデータを読み込まずに処理します。ほかのコマンドは最初に `CardIndex::embedded()` を呼び、失敗すると `埋め込んだカードのデータを読めませんでした` のエラーになります。

### 10.2 終了コードとエラーの出し方

| 状況 | 終了コード | 出力 |
|---|---|---|
| 成功 | 0 | |
| 実行時のエラー（`main` が `anyhow::Error` を返す） | 1 | 標準エラー出力に `Error: {メッセージ}`。`context` を付けたエラーは anyhow の Debug 表示（`Caused by:` の連鎖）になります |
| `deck check` でルール違反がある（`--json` の有無によらない） | 1 | 結果（表か JSON）を標準出力に出してから `std::process::exit(1)` |
| 引数の誤り（clap） | 2 | clap の標準のエラー表示 |

### 10.3 ファイルと標準入力

`deck check`、`deck register`、`deck odds`、`collection import`、`collection missing` の `<FILE>` は、`-` なら標準入力を最後まで読みます。そうでなければファイルを UTF-8 で読み、失敗すると `{file} を読めませんでした` です。

デッキの読み込みエラーは、`ptcg_core::format_parse_errors` ですべての行をまとめて次の形にします（MCP も同じ文面です）。

```
デッキを読み込めませんでした:
  1 行目「ピカチュ 1」: 「ピカチュ」という名前のカードが見つかりません。候補: ピカチュウex、…
```

### 10.4 card search

| 引数・オプション | 型・既定 | 見出し | 内容 |
|---|---|---|---|
| `[NAME]` | 文字列 | | カード名の一部 |
| `--text` | 文字列 | カードの条件 | 効果文の一部 |
| `--category` | 文字列 | カードの条件 | `Category::parse`。失敗すると `分類 {s} は使えません（pokemon / trainer / energy）` |
| `--kind` | 文字列 | カードの条件 | `vocab::KINDS` で解決 |
| `--regulation` | 文字列 | カードの条件 | `vocab::REGULATIONS` で解決 |
| `--set` | 文字列 | カードの条件 | エキスパンション記号 |
| `--number` | 文字列 | カードの条件 | `CardNumber::parse`。失敗すると `カード番号 {s} を読めません（例: 139/108、SV9 12、SV9-012）` |
| `--rarity` | 文字列の並び、`,` 区切り（`value_delimiter = ','`） | カードの条件 | 値は検査しません |
| `--illustrator` | 文字列 | カードの条件 | |
| `--role` | `,` 区切りの文字列（すべてを持つ） | カードの条件 | 役割のコードか日本語名（4.7 節）。`vocab::resolve(roles::ROLES, …)` でコードにする |
| `--type` | 文字列 | ポケモンの条件 | `vocab::TYPES` で解決 |
| `--stage` | 文字列 | ポケモンの条件 | 値は検査しません |
| `--hp-min` / `--hp-max` | u32 | ポケモンの条件 | |
| `--dex` | u32 | ポケモンの条件 | 公式の図鑑番号か、カード名から推定した番号（`dex_from_name`）のどちらかが一致すればよい |
| `--weakness` / `--resistance` | 文字列 | ポケモンの条件 | `vocab::TYPES` で解決 |
| `--retreat-max` | u32 | ポケモンの条件 | |
| `--ability` | 文字列 | ポケモンの条件 | |
| `--has-ability` | フラグ（`--no-ability` と同時に指定できない） | ポケモンの条件 | `has_ability = Some(true)` |
| `--no-ability` | フラグ | ポケモンの条件 | `has_ability = Some(false)` |
| `--attack` | 文字列 | ワザの条件（同じ 1 つのワザが、指定したすべてを満たすこと） | |
| `--damage-min` | u32 | 〃 | |
| `--cost-max` | u32 | 〃 | |
| `--sort` | `newest`（既定）/ `oldest` / `hp` / `damage` | 出力 | |
| `--limit` | usize、既定 20 | 出力 | 0 なら全件 |
| `--offset` | usize、既定 0 | 出力 | |
| `--json` | フラグ | 出力 | |

vocab で解決できない値は `{項目名} {s} は使えません。ptcg card values {field} で一覧を確認できます` のエラーです（項目名は `種類`・`レギュレーション`・`タイプ`・`弱点のタイプ`・`抵抗力のタイプ`、field は `kind`・`regulation`・`type`）。

人向けの出力は 1 枚 1 行です。

```
 45806  SVJL 006/021 RR  リザードンex  悪 2進化 HP330
```

書式は `"{id:>6}  {set}{ 番号があれば ' 番号'} {rarity か '-'}  {name}"` に、ポケモンの詳細があれば `"  {タイプの日本語名} {stage} HP{hp}"`、無くて種類があれば `"  {種類の日本語名}"` を足したものです。最後に `--- 全 {total} 件中 {offset+1}〜{offset+件数} 件目` を出し、続きがあれば `    続きは --offset {offset+件数} で表示できます` を出します。0 件なら `条件に合うカードはありませんでした（全 {total} 件）` だけです。

`--json` の出力（`json!` 経由なのでキーは辞書順）：

```
{"cards": [Card の全項目, ...], "count": 返した件数, "offset": offset, "total": 総数}
```

`cards` の各カードも `Value` を経由するので、キーは辞書順になります。MCP の `search_cards` と違い、効果文を含む全項目を返します。

### 10.5 card show / open / values

`card show <ID>`：索引に無ければ `カードID {id} は索引にありません`。`--json` は `Card` を構造体の順で出します。人向けの出力の例：

```
リザードンex（カードID 45806）
  分類: ポケモン
  エキスパンション: SVJL 006/021
  レギュレーション: エクストラ、殿堂
  タイプ: 悪  進化段階: 2進化  HP: 330
  このポケモンは、ベンチにいるかぎり、ワザのダメージを受けない。
  特性: れんごくしはい
        自分の番に、…そして山札を切る。
  ワザ: [炎][炎] バーニングダーク 180+
        相手がすでにとったサイドの枚数×30ダメージ追加。
  弱点: 草×2  抵抗力: なし  にげる: 2
  特別なルール: ポケモンexがきぜつしたとき、相手はサイドを2枚とる。
  イラストレーター: 5ban Graphics
  画像: https://www.pokemon-card.com/assets/images/card_images/large/SVJL/045806_P_RIZADONEX.jpg
  詳細: https://www.pokemon-card.com/card-search/details.php/card/45806
```

行の規則：`種類:` は `kind` があるとき、`レアリティ:` はあるとき、`レギュレーション:` は空でないとき、`図鑑番号:` は 0 より大きいとき、`弱点…にげる` の行は `retreat` があるときだけ出します。特性・ワザの見出しは `section`（無ければ `特性` / `ワザ`）です。コストは空でなければ `[タイプの日本語名]` を並べ、`plus` は `[+]` にします。効果文は 6 文字の空白で字下げし、改行ごとに 1 行にします。`texts` は字下げした効果文として、`rules` は `特別なルール:` を付けて出します。

`card open <ID> [--image]`：`{name}（カードID {id}）を開きます: {url}` を出し、詳細ページ（`--image` なら画像の URL）をブラウザで開きます。

`card values <FIELD>`：FIELD は `category`, `type`, `stage`, `kind`, `rarity`, `regulation`, `set`, `role`。値は `CardIndex::values()`（4.6 節）で作るので、MCP の `list_values` と同じ内容です。`--json` は `ValueEntry` の配列をそのまま出します（例 `[{"value": "standard", "label": "スタンダード"}, ...]`、`[{"value": "たね", "cards": 10581}, ...]`、`[{"value": "SV9", "cards": 132, "official": 100}, ...]`。キーは構造体の順）。人向けは `値<TAB>説明` の行で、説明は次の表のとおりです。

| FIELD | 値と説明 |
|---|---|
| `category` | `pokemon` / `trainer` / `energy` と日本語名（`label`） |
| `type`, `kind`, `regulation` | vocab の表の順に、コードと日本語名（`label`） |
| `stage` | ポケモンの詳細の進化段階ごとの枚数（空文字を除く）。説明は `{n} 枚`、枚数の多い順（同数は値の辞書順） |
| `rarity` | レアリティごとの枚数。並びは stage と同じ |
| `set` | `index.sets` の順に、説明 `{cards} 枚（公式の枚数 {official}）` |
| `role` | `roles::ROLES` の順に、コードと日本語名（`label`）と、その役割を `roles` か `attack_roles` に持つカードの枚数（`cards`）。説明は `{label}（{n} 枚）` |

### 10.6 deck

`deck check <FILE> [--regulation R] [--json]`：`R` の既定は `standard`。`any` なら確かめません（`None`）。それ以外は `vocab::REGULATIONS` で解決し（日本語名も可）、失敗すると `レギュレーション {r} は使えません（standard / extra / hall / any）` です。名前の解決にも同じレギュレーションを使います。`--json` は `DeckCheck` を出し、違反があれば出力のあとに終了コード 1 にします。人向けの出力：

```
4 枚（ポケモン 4（たね 4）、トレーナーズ 0、エネルギー 0）
× デッキは 60 枚ちょうどにします（今は 4 枚）
注意: 「ピカチュウ」には効果の違うカードが 105 種類あります。…
```

違反が無ければ要約の次に `ルール違反はありません` を出します。続けて各エラーを `× {message}`、各注意を `注意: {warning}` で出し、違反があれば終了コード 1 にします。

`deck import <CODE> [-o PATH]`：`ptcg_web::fetch_deck` の結果を、`-o` が無ければ標準出力にそのまま、あればファイルに書いて `書き出しました: {path}` を出します。書けなければ `{path} に書けませんでした` です。

`deck register <FILE> [--open] [--json]`：レギュレーション `standard` で読み込み・検証してから、ルール違反があっても保存します（作りかけのデッキを公式の画面で仕上げることもあるため）。`--json` は `{"check": DeckCheck, "code", "edit_url", "view_url"}`（キーは辞書順）、人向けは次のとおりです。

```
デッキコード: {code}
編集画面: https://www.pokemon-card.com/deck/deck.html?deckID={code}
表示: https://www.pokemon-card.com/deck/confirm.html/deckID/{code}/
注意（ルール違反）: {message}      ← エラーごと
```

`--open` なら、そのあと編集画面をブラウザで開きます。

`deck open <CODE>`：コードを trim して形を確かめ、正しくなければ `デッキコード {code} の形が正しくありません（例: J8xxc4-ouPvXp-D8GYxx）` です。`開きます: {edit_url}` を出してブラウザで開きます。このコマンド自体は通信しません。

`deck odds <FILE> [--seen N] [--json]`：`N` の既定は 8（初手 7 枚と最初のドロー）。レギュレーションなしで読み込みます。`--json` は `DeckOdds` です。人向けの出力：

```
60 枚、たねポケモン 4 枚、マリガン率 60.1%
枚数  初手に引ける  8枚目までに引ける  すべてサイド落ち  カード
   4       100.0%              44.5%              0.0%  ピカチュウex
   2        19.9%              25.1%              0.8%  ボスの指令
（初手に引ける確率は、マリガンしなかった場合のもの）
```

各行は `"{count:>4}  {初手:>12}  {seen枚目まで:>18}  {サイド:>16}  {name}"`、百分率は `{:.1}%` です。

### 10.7 odds

`ptcg odds --copies N --draw N [--deck-size 60] [--at-least 1] [--json]`。`prob_at_least` を呼びます。`--json` は `{"at_least", "copies", "deck_size", "draw", "probability"}`、人向けは次のとおりです。

```
60 枚の山札に 4 枚あるカードを、7 枚引いて 1 枚以上引ける確率: 39.9%
```

### 10.8 collection

すべてのサブコマンドで、最初に保存先を決めます（決められなければ `所持カードの保存先が分かりません。環境変数 PTCG_COLLECTION でファイルを指定してください`）。`path` 以外は続けてファイルを読み込みます（失敗すると `{path} を読めませんでした`）。

| サブコマンド | 処理と出力 |
|---|---|
| `add <ENTRY>...` | 引数を改行でつないでデッキとして読み（レギュレーションなし）、`add` して保存。`保存しました: {path}（全 {total} 枚）` |
| `remove <ENTRY>...` | 同様に読んで `remove` して保存 |
| `import <FILE>` | ファイルか標準入力を読んで `add` して保存 |
| `list [--json]` | 索引にある ID だけを ID 順に `"{id:>6}  {set} {number か ''}  {name}  ×{n}"`、最後に `--- 全 {total} 枚（{種類数} 種類）`。合計は索引にあるカードだけで数えます。索引に無い ID があれば、続けて `    索引に無いカードID が {件数} 件あります（データが古いか、ファイルを直接編集した可能性があります）` を出します。`--json` は `{"cards": [{"count", "id", "name", "number"(無ければ null), "set"}], "total", "unknown_ids": 索引に無い ID の件数}`（キーは辞書順） |
| `missing <FILE> [--json]` | 足りないカードを `{name}  あと {missing} 枚（必要 {need}、所持 {have}、カードID {id}）`、最後に `--- 足りないカードは合わせて {missing_total} 枚`。足りていれば `デッキのカードはすべて揃っています`。`--json` は `MissingReport` |
| `path` | 保存先のパスを出します。ファイルは読まないので、ファイルが壊れていても場所は表示できます |

保存に失敗すると `{path} に保存できませんでした` です。

### 10.9 info

```
索引の作成日: 2026-11-26
効果文の取得日: 2026-12-10            ← 空なら「未取得」
レギュレーションの取得日: 2026-12-10
カード: 23581 枚（詳細のあるポケモン 17640 枚、効果文のあるカード N 枚、レギュレーションで使えるカード 23454 枚）
エキスパンション: 332 種類
```

- 詳細のあるポケモン：`pokemon` が `Some` のカードの数
- 効果文のあるカード：イラストレーターがある、`texts` が空でない、コストが `Some` のワザがある、のどれかを満たすカードの数
- レギュレーションで使えるカード：`regulations` が空でないカードの数

値は `CardIndex::info()`（4.6 節）で作ります。`--json` は `IndexInfo` をそのまま整形して出します（キーは `built`, `texts_built`, `regulations_built`, `cards`, `pokemon_with_detail`, `cards_with_text`, `cards_with_regulation`, `sets` の順）。MCP の `get_index_info` と同じ内容です。

### 10.10 guide と mcp

`ptcg guide` は、埋め込んだ SKILL.md から先頭の frontmatter を除いた本文を、そのまま（`print!`）出します。除き方（`strip_frontmatter`）：文字列が `---\n` で始まり、その後に `\n---\n` があれば、その後ろを `trim_start` したもの。どちらかが無ければ全体をそのまま返します。

`ptcg mcp` は tokio のマルチスレッドのランタイムを作り、`ptcg_mcp::serve_stdio(index)` を実行します。止まったときのエラーは `MCP サーバーが停止しました: {e}` です。

### 10.11 ブラウザで開く（crates/ptcg-cli/src/browser.rs）

| 環境 | コマンド | 判定 |
|---|---|---|
| macOS | `open URL` | コンパイル時の `cfg!(target_os = "macos")` |
| Windows | `rundll32 url.dll,FileProtocolHandler URL` | `cfg!(target_os = "windows")`。`cmd /C start` は `&` などを cmd が解釈するので使いません |
| WSL | `wslview URL`、失敗したら `explorer.exe URL` | 実行時に環境変数 `WSL_DISTRO_NAME` があるか |
| そのほかの Linux | `xdg-open URL` | |

コマンドを起動できなければ `{program} を起動できませんでした`、終了コードが 0 以外なら `{program} が失敗しました（{status}）` です。`explorer.exe` は開けたときも終了コード 1 を返すことがあるので、起動できたかだけを見ます。

---

## 11. MCP サーバー（crates/ptcg-mcp/src/lib.rs）

### 11.1 構成

- rmcp 3.13（`default-features = false`、features `macros`, `server`, `transport-io`）を使い、標準入出力（`rmcp::transport::stdio()`）で通信します。`serve_stdio` はクライアントが接続を閉じるまで戻りません（`service.waiting().await`）。
- 標準出力はプロトコルの通信路なので、`println!` などで何かを出してはいけません。ログが要るときは標準エラー出力を使います（現在はログを出していません）。
- `CardServer { index: Arc<CardIndex>, tool_router: ToolRouter<Self> }`。`#[tool_router]` の impl の `#[tool]` 関数がツールになり、`#[tool_handler]` で `ServerHandler` につなぎます。
- `get_info()`：capabilities は tools だけ（`ServerCapabilities::builder().enable_tools().build()`）、serverInfo は `{"name": "ptcg", "version": CARGO_PKG_VERSION}`、instructions は次の文字列です。

```
日本語版ポケモンカードゲームのカードの検索と、デッキの検証・確率計算を行うサーバーです（公式カードデータベースから作成）。
- search_cards で条件を組み合わせて検索し、気になるカードの詳細（効果文など）は get_cards で取得してください。
- タイプ・進化段階・種類・レギュレーションなどに指定できる値は list_values で確認できます。
- 検索結果が多いときは total を見て、条件を足すか offset でページを送ってください。
- デッキの枚数やルール（同名 4 枚まで、ACE SPEC、レギュレーションなど）は、自分で数えずに check_deck で確かめてください。
- 引きの確率（マリガン率、初手やサイドの確率）は、暗算せずに deck_odds か calc_odds で計算してください。
- 公式サイトのデッキコードは import_deck_code で読み込めます。デッキを公式サイトのデッキ構築画面で編集できるようにするには register_deck を使います（ユーザーが頼んだときだけ）。
- デッキは 1 行に「カード名 枚数」で書きます（例: "ピカチュウex 4"）。版を指定するときは "id:カードID 枚数" か "SV9 012/100 枚数"。
```

- 引数の型は `#[derive(Deserialize, schemars::JsonSchema)]` で、`///` のコメントがそのまま JSON Schema の description になります。すべての引数の型に `#[serde(deny_unknown_fields)]` を付けるので、スキーマは `"additionalProperties": false` になり、知らない引数はエラーになります（AI の打ち間違いに気づけるように）。引数の無いツールのスキーマは `{"properties": {}, "type": "object"}` です。
- ツールの結果は、JSON を `serde_json::to_string`（空白なし）で文字列にし、1 つのテキストの ContentBlock にした成功結果です。`json!` で組み立てる結果はキーが辞書順になります。

定数：`DEFAULT_LIMIT = 20`、`MAX_LIMIT = 100`、`MAX_IDS = 20`。

### 11.2 ツール

各ツールの description は次のとおりです（表のあとに引数と結果を書きます）。

| ツール | description |
|---|---|
| `search_cards` | ポケモンカードを条件で検索する。名前・効果文・タイプ・HP・ワザ・レギュレーション・役割（ドロー、ポケモンを探す、入れ替え、呼び出しなど）を組み合わせられる。結果は要約で、効果文は get_cards で取得する |
| `get_cards` | カードID を指定して、カードの詳細（特性・ワザの効果文とエネルギーコスト、弱点・抵抗力・にげる、特別なルール、トレーナーズの効果文、画像 URL）を取得する |
| `list_values` | 検索条件に指定できる値の一覧を取得する（タイプ、進化段階、種類、レアリティ、レギュレーション、エキスパンション、役割） |
| `get_index_info` | カードのデータの作成日と枚数（効果文やレギュレーションを取得済みのカードの枚数を含む）を取得する |
| `check_deck` | デッキのルールを検証する（60 枚ちょうど、同名 4 枚まで、ACE SPEC 1 枚まで、かがやく 1 枚まで、たねポケモン 1 枚以上、レギュレーション）。カード名の名寄せとマリガン率、役割の内訳（ドロー・サーチ・入れ替えなどの枚数）も返す |
| `deck_odds` | デッキの引きの確率を計算する。マリガン率と、カードごと（同名は合算）の「マリガンしなかったときに初手にある確率」「seen 枚目までに引ける確率」「すべてサイドに落ちる確率」を返す |
| `calc_odds` | 山札から引く確率を計算する（超幾何分布）。deck_size 枚の山札に copies 枚あるカードを、draw 枚引いて at_least 枚以上引ける確率 |
| `import_deck_code` | 公式サイトのデッキコードのデッキを読み込む（通信する）。デッキのテキスト（他のツールにそのまま渡せる）と、スタンダードでの検証結果を返す |
| `register_deck` | デッキを公式サイトに保存してデッキコードを発行し、公式のデッキ構築画面で編集できる URL（edit_url）を返す（通信する）。保存したデッキはコードを知っている人なら誰でも見られるので、ユーザーが頼んだときだけ使う。ルール違反があっても保存し、check に結果を入れる |
| `collection_list` | ユーザーの所持カードの一覧を取得する（登録は ptcg collection add で、ユーザーが行う） |
| `collection_missing` | デッキを組むのに、所持カードで足りないカードを調べる。名前と効果が同じカード（再録など）は合わせて数える |

#### search_cards

引数（`SearchParams`、`#[serde(default)]` なので全部省略できます）：

| 名前 | JSON の型 | 内容 |
|---|---|---|
| `name` | string | カード名の一部 |
| `text` | string | 効果文の一部 |
| `category` | `"pokemon"` / `"trainer"` / `"energy"` | 分類 |
| `kind` | string | 種類のコードか日本語名（`vocab::KINDS` で解決） |
| `regulation` | `"standard"` / `"extra"` / `"hall"` | 使えるレギュレーション（スキーマは各値に description 付きの oneOf） |
| `set` | string | エキスパンション記号 |
| `number` | string | カード番号 |
| `rarity` | string の配列（既定 `[]`） | どれかに当てはまればよい |
| `illustrator` | string | |
| `roles` | string[] | 役割のコードか日本語名（4.7 節。すべてを持つカード）。description に全コードと日本語名を並べる |
| `type` | string | タイプのコードか日本語名 |
| `stage` | string | 進化段階（完全一致、検査しない） |
| `hp_min`, `hp_max`, `dex`, `retreat_max`, `damage_min`, `cost_max` | integer（uint32） | |
| `weakness`, `resistance` | string | タイプのコードか日本語名 |
| `ability`, `attack` | string | 部分一致 |
| `has_ability` | boolean | true なら特性を持つ、false なら持たない |
| `sort` | `"newest"` / `"oldest"` / `"hp"` / `"damage"`（既定 newest） | |
| `limit` | integer（既定 20） | 1〜100（description は `返す件数（1〜100、既定 20）`）。範囲外は黙って直さず、ツールのエラー `limit は 1〜100 で指定してください（{limit} が指定されました）` を返します。CLI のような全件指定（0）はありません |
| `offset` | integer（既定 0） | |

結果（キーは辞書順）：`{"cards": [CardSummary...], "count", "offset", "total"}`。`CardSummary` は文脈を節約するために効果文を除いた要約です。

| フィールド | 内容 |
|---|---|
| `id`, `name`, `set`, `category` | 常に出します |
| `number`, `kind`, `rarity` | あるときだけ |
| `roles`, `attack_roles` | 役割のコード（4.7 節）。空なら出しません |
| `regulations` | 空でなければ |
| `type`, `stage`, `hp` | ポケモンの詳細があるとき |
| `abilities` | 特性名の配列（空なら出さない） |
| `attacks` | `"{ワザ名} {ダメージ}"` を右側の空白を削ったもの（例 `"でんきショック 20"`、ダメージなしは名前だけ）。空なら出さない |

#### get_cards

引数 `{"ids": [uint32, ...]}`（必須）。空か 21 件以上なら、ツールのエラー `ids は 1〜20 件で指定してください` です。結果は `{"cards": [Card...], "not_found": [ID...]}` で、`cards` は指定した順（索引にあるものだけ、重複もそのまま）、`not_found` は索引に無い ID です。

#### list_values

引数 `{"field": "category" | "type" | "stage" | "kind" | "rarity" | "regulation" | "set" | "role"}`（必須）。`CardIndex::values()`（4.6 節）の `ValueEntry` の配列を返すので、CLI の `card values --json` と同じ内容です（JSON は空白なし）。

| field | 結果 |
|---|---|
| `category`, `type`, `kind`, `regulation` | `[{"value": コード, "label": 日本語名}, ...]`（表の順） |
| `stage`, `rarity` | `[{"value": 値, "cards": 枚数}, ...]`（空文字を除き、枚数の降順、同数は値の昇順） |
| `set` | `[{"value", "cards", "official"}, ...]`（`index.sets` の順） |

#### get_index_info

引数なし。`CardIndex::info()` の `IndexInfo`（`built`, `texts_built`, `regulations_built`, `cards`, `pokemon_with_detail`, `cards_with_text`, `cards_with_regulation`, `sets`）を返します。CLI の `info --json` と同じ内容です。

#### check_deck

引数 `{"deck": string（必須）, "regulation": "standard" | "extra" | "hall" | "any"（既定 standard）}`。`any` は確かめません。名前の解決にも同じレギュレーションを使います。結果は `{"check": DeckCheck, "mulligan_rate": number | null}` で、`mulligan_rate` は合計が 7 枚以上なら `mulligan_rate(合計, たねの枚数)`、7 枚未満なら `null` です。

#### deck_odds

引数 `{"deck": string（必須）, "seen": uint32（既定 8）}`。レギュレーションなしで読み込み、`DeckOdds` を返します。`deck_odds` の誤り（7 枚未満、seen が多すぎる）はツールのエラーです。

#### calc_odds

引数 `{"copies": uint32（必須）, "draw": uint32（必須）, "deck_size": uint32（既定 60）, "at_least": uint32（既定 1）}`。結果 `{"at_least", "copies", "deck_size", "draw", "probability"}`。引数の誤りはツールのエラーです。

#### import_deck_code

引数 `{"code": string}`。コードを trim し、`ptcg_web::fetch_deck` を `spawn_blocking` で実行します。結果のテキストをレギュレーション `standard` で読み込み・検証し、`{"check": DeckCheck, "deck": テキスト}` を返します。

#### register_deck

引数 `{"deck": string}`。`standard` で読み込み・検証してから（通信の前）、`ptcg_web::register_deck` を `spawn_blocking` で実行します。結果は `{"check", "code", "edit_url", "view_url"}` です。

#### collection_list

引数なし。所持カードを読み、`{"cards": [{"count", "id", "name", "number", "set"}], "total", "unknown_ids"}` を返します（キーは辞書順）。`cards` は索引にある ID だけ、`total` はそのカードの枚数の合計、`unknown_ids` は索引に無い ID の件数で、CLI の `collection list --json` と同じ数え方です。

#### collection_missing

引数 `{"deck": string}`。レギュレーションなしで読み込み、`MissingReport` を返します。

所持カードを変更するツール（追加・削減）は公開しません。AI が会話の流れで書き換えないよう、CLI の `ptcg collection add` / `remove` でだけ行います。

### 11.3 エラーの方針

| 誤りの種類 | 返し方 |
|---|---|
| 引数の値の誤り（範囲外の limit、使えないタイプ・種類、読めないカード番号、ids の件数） | ツールの結果として `isError: true` とメッセージのテキスト。AI が読んで直せるようにするためです |
| デッキの行の誤り | ツールのエラー。`ptcg_core::format_parse_errors` の文面で、CLI と同じです（各行を空白 2 文字で字下げ） |
| 確率の引数の誤り | ツールのエラー（`OddsError` の文） |
| 通信の誤り | ツールのエラー（`WebError` の Display）。スレッドが中断したときは `処理が中断されました: {e}` |
| 所持カードの保存先が分からない、読めない | ツールのエラー：`所持カードの保存先が分かりません。環境変数 PTCG_COLLECTION を設定してください`、`所持カード（{path}）を読めませんでした: {e}` |
| 引数の JSON の形の誤り（知らないキー、型の誤り） | rmcp 3.13 が、ツールの結果として `isError: true` と `failed to deserialize parameters: …` を返します（実際の動作で確認） |
| 知らないツール名 | rmcp がプロトコルのエラー（code -32602, `tool not found`）を返します |
| 結果を JSON にできない | プロトコルのエラー（`McpError::internal_error("JSON にできませんでした: …")`） |

使えない値のメッセージは `{項目名} "{s}" は使えません。list_values (field: {field}) で使える値を確認してください`、カード番号は `カード番号 "{s}" を読めません（例: "139/108"、"SV9 12"）` です。

### 11.4 通信と非同期

ureq は同期処理なので、通信を伴うツール（`import_deck_code`、`register_deck`）は `tokio::task::spawn_blocking` で別のスレッドに渡し、`Arc<CardIndex>` を共有します。ほかのツールは async 関数の中でそのまま計算します。

---

## 12. AI 向けの説明（SKILL.md）

`skills/ptcg/SKILL.md` は、AI に `ptcg` コマンドの使い方を伝える唯一の文章です。

- 先頭の frontmatter に `name: ptcg` と `description`（いつ使うか）を書き、Claude Code の Skill として `~/.claude/skills/ptcg/` にコピーして使えます。
- 同じファイルを `include_str!` でバイナリに埋め込み、`ptcg guide` で frontmatter を除いて表示します。Claude Code 以外の AI には「まず `ptcg guide` を読んでから使って」と指示します。
- `mise run dist` のアーカイブにも `skills/ptcg/SKILL.md` として同梱します。
- 内容：基本の流れ（`--json` を付ける、`card show` で確かめる、回答に記号とカード番号を添える）、コマンドの表、検索の条件の表、デッキの書き方、公式サイトとの連携、確率の出し方、カードの写真から調べる方法、使い方のこつ、注意点。

文章とコマンドがずれないよう、`crates/ptcg-cli/src/guide.rs` のテストが次を確かめます。

| テスト | 確かめること |
|---|---|
| `every_search_option_is_documented` | clap の定義から `card search` の全オプションの long 名（`help` を除く）を取り出し、`--{long}` の文字列が SKILL.md（frontmatter を含む全文）に含まれること |
| `every_subcommand_is_documented` | トップのサブコマンドごとに、サブコマンドを持つものは `ptcg {親} {子}`、持たないものは `ptcg {名前}` の文字列が SKILL.md に含まれること（`ptcg help` は除く） |
| `body_has_no_frontmatter` | 本文が `# ptcg` で始まり、SKILL.md が `---\nname: ptcg\n` で始まること |
| `strips_frontmatter` | `strip_frontmatter` の規則 |

`.gitattributes` の `* text=auto eol=lf` で改行を LF に揃えるのは、frontmatter の判定が `---\n` を前提にしているためでもあります。

---

## 13. ビルドと開発の道具

### 13.1 mise.toml

```toml
[tools]
rust = { version = "1.100.1", targets = "x86_64-pc-windows-gnu,x86_64-apple-darwin,x86_64-unknown-linux-musl" }
zig = "0.17.1"
"github:rust-cross/cargo-zigbuild" = "0.24.1"
git-cliff = "2.14.2"

[env]
_.path = ["{{config_root}}/bin"]   # mise を有効にしたシェルでは、このディレクトリにいる間だけ bin/ が PATH に入る
```

| タスク | 実行内容 |
|---|---|
| `data` | 3.4 節のとおり。無いデータを空のファイルで作る |
| `collect` | `scripts/collect.sh`。下の 5 つを順に実行する（数時間） |
| `fetch-index` | `python3 -I -u scripts/build_card_index.py`（10 分ほど） |
| `fetch-hidden` | `python3 -I -u scripts/fetch_hidden_cards.py`（未確認の分だけ。初回 1 時間ほど） |
| `fetch-tags` | `python3 -I -u scripts/build_card_tags.py`（数分） |
| `fetch-regulations` | `python3 -I -u scripts/fetch_regulations.py`（数分） |
| `fetch-texts` | `python3 -I -u scripts/fetch_card_texts.py`（未取得の分だけ。全件で 4〜5 時間） |
| `check` | `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` を順に実行 |
| `build` | `cargo install --path crates/ptcg-cli --root . --locked --force`（`bin/ptcg` に置く。`--locked` で Cargo.lock のとおりの版を使う） |
| `dist` | `scripts/dist.sh`（macOS で実行） |
| `release` | `scripts/release.sh`。版の決定から GitHub Release までを自動で行う（13.3 節） |
| `release-preview` | `scripts/release.sh -n`。次の版と CHANGELOG に入る内容を表示するだけ |
| `setup` | `git config core.hooksPath .githooks`。コミットメッセージの検査を有効にする |

`.envrc`（direnv）は `PATH_add bin` で、このディレクトリにいる間だけ `bin/` を PATH に入れます。mise の `_.path` と同じ働きで、mise を有効にしていないシェルでも `bin/ptcg` を `ptcg` として使えます（初回は `direnv allow`）。個人の設定は `.envrc.local`（git に入れない）に書けば読み込まれます。

`cargo install --root .` は `bin/`、`.crates.toml`、`.crates2.json` を作ります。これらと `/target`、`/dist`、`/data/*.json`、`/.cache`（収集の途中経過）、`/.envrc.local` は `.gitignore` に入っています。`bin/ptcg` はビルドした時点のコードとデータのコピーなので、どちらかを更新したら `mise run build` をやり直します。

### 13.2 各 OS 向けのビルド（scripts/dist.sh）

1. `uname -s` が `Darwin` でなければ `macOS 向けのビルドがあるため、macOS で実行してください` で終了します（macOS 向けは macOS でしかビルドできないため）。
2. ワークスペースの `Cargo.toml` の最初の `version = "…"` を VERSION とし、`dist/` を作り直します。
3. 次の 4 つを `cargo {build|zigbuild} --release --locked -p ptcg-cli --target {ターゲット}` でビルドします。

| 名前 | ターゲット | 方法 | アーカイブ |
|---|---|---|---|
| windows-x86_64 | `x86_64-pc-windows-gnu` | zigbuild | `ptcg-VERSION-windows-x86_64.zip`（`ptcg.exe`） |
| macos-arm64 | `aarch64-apple-darwin` | build | `ptcg-VERSION-macos-arm64.tar.gz` |
| macos-x86_64 | `x86_64-apple-darwin` | build | `ptcg-VERSION-macos-x86_64.tar.gz` |
| linux-x86_64 | `x86_64-unknown-linux-musl` | zigbuild | `ptcg-VERSION-linux-x86_64.tar.gz`（静的リンク） |

4. 一時ディレクトリに実行ファイルと `skills/ptcg/SKILL.md` を置き、Windows は `zip -qr`、ほかは `tar -czf` でアーカイブにします。アーカイブの中身は `ptcg`（または `ptcg.exe`）と `skills/ptcg/SKILL.md` です。
5. `dist/` で `shasum -a 256 ./* > SHA256SUMS` を実行します（行は `{sha256}  ./{ファイル名}`。SHA256SUMS 自身は含まれません）。
6. `target/aarch64-apple-darwin/release/ptcg info` で埋め込んだデータを表示し、`info --json` の `texts_built` か `regulations_built` が空なら、`注意: {key} が未取得です。この情報を使う検索条件には、どのカードも一致しません` を標準エラー出力に出します。

### 13.3 版とリリース（scripts/release.sh、scripts/release-github.sh）

#### 版の付け方

- コミットメッセージは Conventional Commits の形（`feat(cli): …`、`fix(core): …`、`docs: …`、互換性の無い変更は `feat!: …`）で書きます。`.githooks/commit-msg` が形を確かめます（`mise run setup` で有効）。
- 版は Semantic Versioning で、`Cargo.toml` の `[workspace.package]` の `version` が正です。タグは `v{版}` です。
- 次の版は git-cliff（`cliff.toml` の `[bump]`）が前回のタグ以降のコミットから決めます。`feat` があれば 0.x の x、無ければ最後の桁を上げます。1.0.0 までは互換性の無い変更も x を上げます（`breaking_always_bump_major = false`）。最初の版は `v0.1.0` です。
- `CHANGELOG.md` は git-cliff が作ります（手で編集しません）。種類ごとに「新しい機能」「不具合の修正」「速さの改善」「内部の整理」「文書」「ビルド・配布」「テスト」「そのほか」に分け、`chore(release)` のコミットは載せません。

#### mise run release（scripts/release.sh [-n]）

macOS で実行します。`-n` は次の版と CHANGELOG に入る内容を表示するだけです。

1. 確認：macOS であること、git-cliff があること、`main` ブランチであること、コミットしていない変更が無いこと、リモート `origin` があること、`origin/main` に取り込んでいないコミットが無いこと（`git fetch --tags` のあと）。
2. 前回のタグ（`git describe --tags --abbrev=0 --match 'v[0-9]*'`）以降にコミットが無ければ「データだけの更新」、あれば `git-cliff --bumped-version` で次の版を決めます。
3. コードの更新なら、`Cargo.toml` の版を書き換え、`cargo metadata --offline` で `Cargo.lock` を合わせ、`git-cliff --tag {次の版} -o CHANGELOG.md` で変更履歴を作り直します。
4. `scripts/dist.sh`（13.2 節）で 4 種類をビルドし、`bin/ptcg` も作り直します。バイナリの `info --json` の `cards` が 0 なら、`カードのデータが空です。先に mise run collect でデータを集めてください` で止めます。
5. コードの更新なら、`chore(release): v{版}` をコミットし、注釈つきタグ `v{版}` を付け、`main` とタグを push します。
6. `git-cliff --latest --strip all` で今回の変更点を作り、`scripts/release-github.sh -c` に渡して Release を作ります。データだけの更新では、同じ版の Release の添付と説明を差し替えます。

#### GitHub への載せ方（scripts/release-github.sh [-n] [-c 変更点のファイル]）

- ふだんは `scripts/release.sh` から呼びます。`-n` は送信せずに、作る Release の内容（添付と説明）を表示するだけ、`-c` はリリースノートの先頭に「変更点」として入れる文章、`-h` は使い方の表示です。
- 添付するのは `dist/ptcg-VERSION-{windows-x86_64.zip, macos-arm64.tar.gz, macos-x86_64.tar.gz, linux-x86_64.tar.gz}`、`dist/SHA256SUMS`、`skills/ptcg/SKILL.md` です。どれかが無いか、`target/aarch64-apple-darwin/release/ptcg` が無ければ `先に mise run dist を実行してください` で終了します。
- `gh`（GitHub CLI）でログインしている必要があります。`gh repo view` でリポジトリの公開範囲を調べ、`PUBLIC` なら終了します。データは公式サイトの利用条件で個人での利用に限るため、配布は非公開（PRIVATE・INTERNAL）のリポジトリだけです。
- リリースノートは、変更点（`-c`）、バイナリの `ptcg info` の結果（収録データの日付と枚数）、個人利用の注意、環境ごとのファイルの表、`gh release download` での取得と `shasum -c` での確認、インストール（macOS の quarantine の外し方を含む）、AI ツールへの登録（Claude Desktop の mcpServers、`claude mcp add`、Skill のコピー、`ptcg guide`）で作ります。`texts_built` か `regulations_built` が空なら注意を標準エラー出力に出します。
- 同じタグの Release が無ければ `gh release create`、あれば `gh release upload --clobber` で添付を差し替え、`gh release edit` で説明を更新します。
- 非公開リポジトリの Release は、ブラウザでログインして取得するか、`gh release download` で取得します。
- リリースノートの手順には、下のインストールのスクリプトを `PTCG_VERSION=タグ` 付きで実行する 1 行も入れます。

#### インストールのスクリプト（install.sh、install.ps1、install.cmd）

利用者が 1 行でインストールできるよう、リポジトリの直下に 3 つのスクリプトを置きます。`gh` を使えない人でも入れられるよう、リポジトリを公開したときに `raw.githubusercontent.com` の URL から取得してシェルに渡す形にします。非公開の間は `gh api repos/{リポジトリ}/contents/{ファイル} -H "Accept: application/vnd.github.raw"` で取得します。

| 環境 | 1 行のコマンド |
|---|---|
| macOS・Linux・WSL | `curl -fsSL https://raw.githubusercontent.com/{リポジトリ}/main/install.sh \| bash` |
| Windows PowerShell | `irm https://raw.githubusercontent.com/{リポジトリ}/main/install.ps1 \| iex` |
| Windows CMD | `curl -fsSL …/install.cmd -o install.cmd && install.cmd && del install.cmd` |

- 取得の方法：`gh` があってログインしていれば `gh release download [タグ] -R リポジトリ -p 'ptcg-*-{環境}.{tar.gz|zip}' -p SHA256SUMS`（非公開でも取得できる）。そうでなければ、タグが無いときは `https://api.github.com/repos/{リポジトリ}/releases/latest` の `tag_name` を最新の版とし、`https://github.com/{リポジトリ}/releases/download/{タグ}/ptcg-{版}-{環境}.{tar.gz|zip}` と `SHA256SUMS` を `curl`（PowerShell は `Invoke-WebRequest`。TLS 1.2 を有効にする）で取得します。
- 共通の流れ：一時ディレクトリに取得し、`SHA256SUMS` の行（ファイル名は `./` 付きでも無しでもよい）とハッシュが一致しなければ終了します。展開した実行ファイルと `skills/ptcg` を置き、`ptcg info` を表示します。
- `install.sh`：`uname -s`・`uname -m` から `macos-arm64`・`macos-x86_64`・`linux-x86_64` を選び、それ以外は終了します。`~/.local/bin/ptcg`（`install -m 755`）と `~/.local/share/ptcg/skills/ptcg` に置き、macOS では quarantine の属性を外します。PATH に無ければ足し方を表示します。日本語の直後の変数は、`set -u` の下で名前の一部と読まれないよう `${…}` で囲みます。
- `install.ps1`：`%LOCALAPPDATA%\Programs\ptcg` に `ptcg.exe` と `skills\ptcg` を置き、ユーザーの環境変数 `Path` に無ければ足します。Windows PowerShell はパイプで受けた文字列を UTF-8 以外の文字コードで読むことがあるので、ファイルは ASCII だけで書き、メッセージは英語です。全体を `& { … }` で囲み、`iex` で実行しても変数が呼び出し側に残らないようにします。
- `install.cmd`：PowerShell を `-ExecutionPolicy Bypass` で起動し、`irm` で `install.ps1` を取得して実行するだけです。ラベルを使わないので、改行が LF でも動きます。
- 環境変数：`PTCG_REPO`（既定 `Ryodkama/ptcg-ai-toolkit`）、`PTCG_VERSION`（既定は最新の版）、`PTCG_INSTALL_DIR`、`PTCG_SHARE_DIR`（`install.sh` のみ）。

#### CI（.github/workflows/ci.yml）

main への push と pull request のたびに（タグの push では動かしません）、`ubuntu-latest`・`windows-latest` で Rust 1.100.1 を使い、`cargo clippy --all-targets --locked -- -D warnings` と `cargo test --locked` を実行します（`cargo fmt --check` は ubuntu だけ）。データは git に無いので、3.4 節の空のファイルを置いてからビルドします。配布物は CI では作りません（データを GitHub のサーバーに置かないため、macOS の手元で `mise run dist` します）。macOS は手元の `mise run check` とリリースのビルドで確かめるので、CI では動かしません（GitHub の macOS の実行環境は混み合うと割り当てられずに失敗し、非公開リポジトリでは無料枠の消費も 10 倍のため）。同じブランチで新しい push があれば、前の実行は取り消します（`concurrency`）。どのジョブも 30 分で打ち切ります。

---

## 14. テスト

`cargo test` で実行する単体テストだけです（統合テストのディレクトリはありません）。テストの数は ptcg-core 33、ptcg-mcp 9、ptcg-web 3、ptcg-cli 4 の合計 49 です。テスト用の索引は、実際の索引と同じ形の小さな JSON をテストの中に書いています。

| モジュール | テスト | 確かめること |
|---|---|---|
| `ptcg-core/src/text.rs` | `normalize_kana_and_width` | `ぴかちゅうＶ` → `ピカチュウv` |
| | `leading_number_reads_digits` | `30+`→30、`120`→120、空と `×`→None |
| `ptcg-core/src/vocab.rs` | `resolve_accepts_code_and_label` | コード、大文字のコード、日本語名、`無色`→`none`、`ひこう`→None |
| `ptcg-core/src/dexname.rs` | `infers_from_card_names` | 4.5 節の表のうち、マホイップex・VMAX、メガリザードンXex、オリジンディアルガVSTAR、ピカチュウ&ゼクロムGX |
| | `avoids_wrong_matches` | ミュウツーV とミュウex の区別、レアコイルの中のコイルを除く、全角の図鑑名と半角のカード名（ロケット団のポリゴン2）、ナンジャモは空 |
| `ptcg-core/src/catalog.rs` | `values_and_info` | category の先頭が `pokemon`・`ポケモン`、stage の先頭が `たね` 3 枚、info の cards 9・cards_with_regulation 9（deck.rs のテスト用の索引） |
| `ptcg-core/src/search.rs`（索引 6 枚、効果文 3 枚、レギュレーションつき） | `name_matches_hiragana_newest_first` | `ぴかちゅう` で [4, 1] |
| | `name_html_entity_is_unescaped` | `レシラム&amp;リザードンGX` が戻り、`&リザードン` で一致 |
| | `combines_type_and_hp` | electric かつ HP 100 以上で [4] |
| | `pokemon_conditions_exclude_trainers` | `hp_max 1000` でポケモンだけ [6, 4, 2, 1] |
| | `has_ability_and_damage` | 特性あり＋ダメージ 200 以上で [4]、特性なしで [6, 1] |
| | `kind_rarity_and_category` | `sp`→[3]、`rr`→[4, 2]、エネルギー→[5] |
| | `full_text_search_covers_attacks_rules_and_trainers` | `まひ`→ワザの効果文、`サイドを2枚`→ルール、`手札を山札に`→トレーナーズ |
| | `attack_conditions_apply_to_the_same_attack` | コスト 2 以下＋100 以上→[2]、コスト 1 以下＋100 以上→なし、コスト不明のカードは `cost_max 10` に一致しない |
| | `weakness_retreat_regulation_illustrator` | 弱点 water→[2]、にげる 1 以下→[1]、standard→[4, 3, 2]、`nishida`→[1] |
| | `card_number_parse` | 5.4 節の表 |
| | `sort_and_paging` | 並び順と `offset`・`limit`、`total` |
| | `get_by_id_and_sets` | ID で取得、無い ID、sets の順と枚数 |
| `ptcg-core/src/deck.rs`（同名で効果の違うピカチュウ、ACE SPEC、かがやく、基本エネルギーを含む索引 9 枚） | `split_count_formats` | 6.1 節の例 |
| | `parse_by_name_id_and_number_and_merge_lines` | 2 行のナンジャモを合算し、使える版の新しいもの（4）を選ぶ。ID・番号での解決 |
| | `name_with_different_effects_warns_and_prefers_legal` | 使える版を選び、`効果の違うカードが 2 種類` の注意。同じ名前を 2 行に書いても注意は 1 回。再録は注意しない |
| | `unknown_name_suggests_candidates` | 候補つきのエラーと、枚数 0 のエラーが同時に返る |
| | `check_finds_all_rule_violations` | エラーの順 deck_size, same_name, ace_spec, radiant, regulation、合計 43、たね 7 |
| | `valid_deck_passes` | 正しいデッキは ok、たねが無いデッキは no_basic |
| `ptcg-core/src/odds.rs` | `binom_values`, `at_least_matches_hand_calculation`, `mulligan_and_prizes`, `opening_hand_conditional` | 7.3 節の基準値 |
| | `deck_odds_groups_by_name` | 版の違うピカチュウを名前で合算、within_seen、seen 61 と 7 枚未満のデッキはエラー |
| `ptcg-core/src/collection.rs` | `add_remove_and_missing` | 再録は持っているとみなし、効果の違うカードはみなさない。remove で 0 になった ID は消える |
| | `save_and_load_roundtrip` | 無いファイルは空として読み、保存して読み直せる |
| `ptcg-web/src/lib.rs` | `deck_code_shape` | デッキコードの形 |
| | `parses_hidden_fields_and_skips_adjustment_cards` | 実際のページから抜き出した隠しフィールドを読み、`deck_ajs` を除く |
| | `form_puts_cards_into_official_fields` | ACE SPEC のグッズ・どうぐを元の欄に入れる、`deckSize` が 60 |
| `ptcg-cli/src/guide.rs` | 12 章の 4 つ | |
| `ptcg-mcp/src/lib.rs` | `search_returns_summaries` | `type: "雷"` で要約が返り、ワザが `"でんきショック 20"` |
| | `bad_value_is_a_tool_error_not_a_protocol_error` | 使えないタイプは `is_error == Some(true)` で `list_values` を案内 |
| | `limit_out_of_range_is_a_tool_error` | `limit: 0` はツールのエラーで、`1〜100` を案内 |
| | `get_cards_reports_missing_ids` | `not_found` に無い ID |
| | （ほか 5 つ） | 11 章の各ツールの結果とエラーの方針 |

通信を伴う処理（公式サイトへの GET・POST）は自動テストに含めていません。

### 端から端までの確かめ方

`mise run check` が通ることに加えて、ビルドしたバイナリを MCP サーバーとして起動し、JSON-RPC を標準入力から送ります。

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"calc_odds","arguments":{"copies":4,"draw":7}}}' \
  '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"search_cards","arguments":{"type":"ひこう"}}}' \
  | (cat; sleep 2) | bin/ptcg mcp
```

期待する応答（抜粋）：

```
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"ptcg",...
{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"{\"at_least\":1,\"copies\":4,\"deck_size\":60,\"draw\":7,...
{"jsonrpc":"2.0","id":4,"result":{"content":[{"type":"text","text":"タイプ \"ひこう\" は使えません。list_values (field: type) で...
```

`(cat; sleep 2)` は、応答が返る前に標準入力が閉じてサーバーが終わらないようにするためです。`tools/list` では 11 個のツールが返ります。CLI は `ptcg info`、`ptcg card search りざーどん`、`ptcg odds --copies 4 --draw 7`（`39.9%`）などで確かめます。

---

## 15. 作り直すときの手順

依存の少ないものから順に作ると、各段階でテストを通しながら進められます。

1. **ワークスペース**：`Cargo.toml`（2 章の依存の表）、`mise.toml`（13.1 節）、`.gitignore`、`.gitattributes`（`* text=auto eol=lf`）を置きます。`mise install` で Rust 1.100.1 と追加のターゲット、zig、cargo-zigbuild を入れます。
2. **データ**：`mise run data` で空のファイルを置けばビルドできます。実際のデータは 3 章のスクリプト（`build_card_index.py`、`build_card_tags.py`、`fetch_regulations.py`、`fetch_card_texts.py`）を作り、`mise run collect` で集めます。
3. **ptcg-core の土台**：`text.rs`（normalize, unescape_html, leading_number）、`vocab.rs`（3 つの表、resolve, label）、`card.rs`（型と serde の属性。出さない条件まで同じにする）。
4. **図鑑番号の推定**：`dexname.rs`（4.5 節の DexNames と PREFIXES）。表の例をテストにします。**索引の読み込み**：`index.rs`（`include_str!` の埋め込み、Raw 型、`rar`・`tk` の BTreeMap、種類の優先順、空の詳細とエネルギーの判定、`dex_from_name`、4.2 節の組み立て規則）。`from_sources` に小さな JSON を渡すテストを書きます。
5. **検索**：`search.rs`（CardNumber、SearchQuery、Prepared による 1 回だけの正規化、5 章の規則、並び順とページ送り）。14 章の search のテストを移します。続けて `catalog.rs`（4.6 節の info と values）を作ります。
6. **デッキ**：`deck.rs`（split_count、resolve_spec、effect_signature、parse_deck の合算とエラーの集約、check_deck の 6 規則とエラーの順）。
7. **確率**：`odds.rs`（u128 の binom、7 章の式、deck_odds）。7.3 節の値で確かめます。
8. **所持カード**：`collection.rs`（ファイルの形、保存先、一時ファイルからの置き換え、missing_for_deck）。
9. **lib.rs**：モジュールを公開し、`Ability, Attack, Card, Category, PokemonInfo, WeakResist, IndexInfo, ValueEntry, ValueField, Collection, Deck, DeckCheck, ParseError, format_parse_errors, CardIndex, DeckOdds, CardNumber, SearchQuery, SearchResult, Sort` を再公開します（モジュールは card, catalog, collection, deck, dexname, index, odds, roles, search, text, vocab。`RoleCount` も再公開）。
10. **ptcg-web**：9 章（URL、デッキコードの形、hidden_value、field_of、deck_form、register_deck の応答の判定、WebError）。通信しない部分のテストを書きます。
11. **SKILL.md**：12 章の内容で `skills/ptcg/SKILL.md` を書きます（CLI のテストが参照するので、CLI より先に置きます）。
12. **ptcg-cli**：`main.rs`（コマンドの定義と to_query、vocab による検査）、`output.rs`（表と JSON）、`deck_cmd.rs`（deck・odds・collection）、`guide.rs`（埋め込みと frontmatter の除去、SKILL.md のテスト）、`browser.rs`。10 章の文言と書式をそのまま使います。
13. **ptcg-mcp**：11 章（引数の型と deny_unknown_fields、CardSummary、11 個のツール、エラーの方針、spawn_blocking、get_info）。`ptcg mcp` から `serve_stdio` を呼びます。
14. **確認**：`mise run check`、`mise run build`、14 章の JSON-RPC の確認。
15. **配布**：`scripts/dist.sh`（13.2 節）、`cliff.toml`・`.githooks/commit-msg`・`scripts/release.sh`・`scripts/release-github.sh`・`.github/workflows/ci.yml`（13.3 節）、`.envrc`（13.1 節）。

---

## 16. 設計上の判断と理由

| 判断 | 理由 |
|---|---|
| データを `include_str!` でバイナリに埋め込む | 配布物をファイル 1 つにし、置いた環境で Rust・Python・データの用意を不要にするため。オフラインで動きます。代わりにデータの更新には再ビルドが要ります |
| カードの役割は規則で判定する（LLM を使わない） | 公式の効果文は言い回しがほぼ決まっていて、規則で大部分を判定できるため。結果が毎回同じでテストで固定でき、準備も要りません（4.7 節） |
| ネットワークに接続するのは ptcg-web だけ | ほかのクレートがオフラインで動くことを保証し、通信する箇所を限定して見通しを良くするため |
| CLI と MCP は ptcg-core を呼ぶ薄い層にする | 検索・検証・確率の規則を 1 か所に置き、CLI と MCP の結果を一致させるため |
| 日本語名からコードへの変換と値の検査は呼び出し側で行う | ptcg-core はコードだけを扱い、エラーの案内（`ptcg card values` か `list_values`）を呼び出し側の文脈に合わせるため |
| `Attack::cost` を `Option` にし、不明なコストは `cost_max` に一致させない | 効果文が未取得のカードを「コスト 0 個」と誤って一致させないため |
| ワザの条件は同じ 1 つのワザで満たす | 「エネルギー 2 個以下で 120 ダメージ以上」のような問いを正しく表すため |
| ポケモンの条件を指定するとポケモン以外を除く | HP やタイプの条件にトレーナーズが混ざらないようにするため |
| MCP の `search_cards` は要約を返し、CLI の `card search --json` は全項目を返す | MCP は AI の文脈（トークン）を節約し、詳細は `get_cards` で必要な分だけ取らせるため。CLI は 1 回の実行で必要な情報を渡せるよう全項目を返し、件数は `--limit` で絞らせます |
| MCP の `limit` は 1〜100 に制限し、範囲外はエラーにする | 1 回の結果が大きくなりすぎないようにするため。黙って直すと AI が件数を誤解するので、エラーで返して直させます |
| `info` と値の一覧は ptcg-core の `catalog.rs` で作り、CLI と MCP で共有する | 2 つの出口で内容や形がずれないようにするため |
| ex・V などの図鑑番号はカード名から推定し、公式の番号とは別のフィールドに入れる | 公式のデータに番号が無いカードも `--dex` で見つけられるようにしつつ、公式の値と推定の値を区別できるようにするため |
| 複数の種類に入るカードの種類は、固定の優先順で決める | HashMap の走査順に依存せず、実行ごとに結果が変わらないようにするため |
| 引数の誤りはプロトコルのエラーではなく、ツールのエラー（isError）で返す | AI がメッセージを読んで引数を直せるようにするため。プロトコルのエラーはクライアントによっては AI に見えません |
| 引数の型に `deny_unknown_fields` を付ける | AI の打ち間違いを黙って無視せず、気づけるようにするため |
| MCP では所持カードの追加・削減を公開しない | ユーザーのファイルを AI が会話の流れで書き換えないため。変更は CLI でユーザーが行います |
| `register` はユーザーが頼んだときだけ使うよう、説明と description に書く | 保存したデッキはデッキコードを知っている人なら誰でも見られるため |
| `register` はルール違反があっても保存する | 作りかけのデッキを公式の画面で仕上げる使い方があるため。違反は結果の `check` で知らせます |
| デッキを編集画面で開くときも、いったん保存する | 公式の編集画面は作成中のデッキを Cookie に持つため、外から渡す方法がデッキコードしかないため |
| 名前で書いたカードは、指定したレギュレーションで使える最も新しい版を選び、効果の違う版があれば注意を出す | 多くの再録を毎回指定させずに済ませつつ、ワザの違う同名カードの取り違えに気づけるようにするため |
| 番号として扱うのはスラッシュを含む指定だけ | 数字を含むカード名と取り違えないため |
| 確率は近似を使わず u128 の整数で計算する | 60 枚規模では厳密に計算でき、AI の暗算の誤りを避けるという目的に合うため |
| 「何ターン目まで」ではなく「見る枚数」を受け取る | 先攻・後攻やドロー効果の解釈を計算に混ぜないため |
| 所持カードの照合は (名前, 効果の署名) で行う | 再録を持っていればデッキに使えるため。効果の違う同名カードは区別します |
| 所持カードの保存は一時ファイルからの置き換え | 書きかけのファイルが残らないようにするため |
| SKILL.md を説明の唯一の元にし、テストで網羅を確かめる | Skill と `ptcg guide` の内容がずれず、オプションやコマンドを足したときの書き忘れを防ぐため |
| スクレイパーは標準ライブラリだけの Python で、間隔をあけて取得し、キャッシュで再開できるようにする | 依存を増やさず、公式サイトに負荷をかけず、長時間の取得を中断しても続けられるようにするため |
| 版・CHANGELOG・リリースノートを Conventional Commits から自動で作る | 手作業の版上げや書き漏らしを無くし、`mise run release` 1 回でリリースできるようにするため |
| 配布は GitHub の非公開リポジトリの Release に限り、配布物は CI ではなく手元で作る | データは個人での利用に限るため、公開の場所や GitHub のビルド環境にデータを置かないため。CI は空のデータでテストだけを行います |
| `dist` は macOS で実行し、Windows・Linux は cargo-zigbuild でクロスコンパイルする | macOS 向けは macOS でしかビルドできず、1 台で 4 種類を作るため。Linux は musl の静的リンクでディストリビューションを問いません |

---

## 17. 現状の挙動で注意が要る点

作り直すときに同じ挙動にするか直すかを判断できるよう、コードから読み取れる注意点を挙げます。どれも現在の実装の挙動です。

1. **図鑑番号の推定の誤り**：カード名からの推定（4.5 節）は、公式の番号があるカードで確かめて 99.6% の一致で、残りの 0.4% 程度は誤ります。`--dex` の検索は推定の番号でも一致するので、推定の誤りがそのまま検索結果に出ます。推定するのは公式の番号が 0 のカードだけです。
2. **エネルギーへの分類の条件**：画像ファイル名が `_P_` のカードは、空でない詳細が無く、名前が `エネルギー` で終わるときだけエネルギーになります。詳細が無く名前が `エネルギー` で終わらない `_P_` のカードは、ポケモンの詳細を持たないポケモンとして扱われます（現在の索引には該当がありません）。
3. **CLI と MCP の差**：
   - 検索の件数の指定は、CLI では `--limit 0` が全件、MCP では 1〜100 以外（0 を含む）がツールのエラーです。MCP で全件を返さないのは、AI の文脈が大きくなりすぎないようにするためです（16 章）。
4. **効果の署名の範囲**：HP・進化段階・特性・ワザ（コストを含む）・効果文・特別なルールで比べ、弱点・抵抗力・にげる・notes は含みません。それらだけが違うカードは同じ効果とみなされます。また `texts` と `rules` を区切りなしでつなぐので、境目の違いは区別しません。
5. **データの収集の時間**：効果文と詳細の取得（`fetch_card_texts.py`）は 1 枚ずつ 0.4 秒あけて取得するので、全件で 4〜5 時間かかります。2 回目以降は未取得の分だけを取りに行きます。
6. **詳細の取得のまとめ方**：元の ptcg-champion-stage では `build_card_details.py` と `fetch_card_texts.py` が同じ詳細ページを別々に取得していましたが、今は `fetch_card_texts.py` が 1 回の取得で両方を取り出します。どちらの解析も同じ HTML を使うので、結果の形は変わりません。
