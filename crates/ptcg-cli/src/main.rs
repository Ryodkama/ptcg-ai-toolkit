//! コマンド `ptcg`。

mod browser;
mod deck_cmd;
mod guide;
mod output;

use anyhow::{Context, Result, anyhow};
use clap::{Args, Parser, Subcommand, ValueEnum};
use ptcg_core::{CardIndex, CardNumber, Category, SearchQuery, Sort, ValueField, roles, vocab};

#[derive(Parser)]
#[command(
    name = "ptcg",
    version,
    about = "日本語版ポケモンカードゲームのカードの検索、デッキの検証、引きの確率の計算",
    after_help = "AI から使うときの説明は ptcg guide で表示できます。"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

// 引数は 1 回だけ作るので、大きさの差は問題にならない
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
pub enum Command {
    /// カードを検索・表示する
    #[command(subcommand)]
    Card(CardCmd),
    /// デッキの検証、公式サイトとの連携、引きの確率
    #[command(subcommand)]
    Deck(DeckCmd),
    /// 山札から引く確率を計算する（超幾何分布）
    Odds(OddsArgs),
    /// 所持カードを管理する
    #[command(subcommand)]
    Collection(CollectionCmd),
    /// 埋め込んだデータの作成日と枚数を表示する
    Info {
        #[arg(long)]
        json: bool,
    },
    /// AI 向けの使い方の説明を表示する
    Guide,
    /// MCP サーバーとして起動する（標準入出力）
    Mcp,
}

#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
pub enum CardCmd {
    /// 条件でカードを検索する
    Search(SearchArgs),
    /// カードの詳細を表示する
    Show {
        id: u32,
        #[arg(long)]
        json: bool,
    },
    /// カードの詳細ページをブラウザで開く
    Open {
        id: u32,
        /// 画像を開く
        #[arg(long)]
        image: bool,
    },
    /// 検索条件に指定できる値の一覧
    Values {
        field: FieldArg,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum FieldArg {
    Category,
    Type,
    Stage,
    Kind,
    Rarity,
    Regulation,
    Set,
    Role,
}

impl From<FieldArg> for ValueField {
    fn from(f: FieldArg) -> Self {
        match f {
            FieldArg::Category => ValueField::Category,
            FieldArg::Type => ValueField::Type,
            FieldArg::Stage => ValueField::Stage,
            FieldArg::Kind => ValueField::Kind,
            FieldArg::Rarity => ValueField::Rarity,
            FieldArg::Regulation => ValueField::Regulation,
            FieldArg::Set => ValueField::Set,
            FieldArg::Role => ValueField::Role,
        }
    }
}

#[derive(Clone, Copy, ValueEnum, Default)]
pub enum SortArg {
    #[default]
    Newest,
    Oldest,
    Hp,
    Damage,
}

#[derive(Args)]
pub struct SearchArgs {
    /// カード名の一部
    pub name: Option<String>,

    /// 効果文の一部
    #[arg(long, help_heading = "カードの条件")]
    pub text: Option<String>,
    /// 分類（pokemon / trainer / energy）
    #[arg(long, help_heading = "カードの条件")]
    pub category: Option<String>,
    /// 種類（tr, tool, sp, st, ace, esp, eace か日本語名）
    #[arg(long, help_heading = "カードの条件")]
    pub kind: Option<String>,
    /// 使えるレギュレーション（standard / extra / hall）
    #[arg(long, help_heading = "カードの条件")]
    pub regulation: Option<String>,
    /// エキスパンション記号
    #[arg(long, help_heading = "カードの条件")]
    pub set: Option<String>,
    /// カード番号（139/108、SV9 12、SV9-012）
    #[arg(long, help_heading = "カードの条件")]
    pub number: Option<String>,
    /// レアリティ（, 区切りでどれか）
    #[arg(long, value_delimiter = ',', help_heading = "カードの条件")]
    pub rarity: Vec<String>,
    /// イラストレーターの一部
    #[arg(long, help_heading = "カードの条件")]
    pub illustrator: Option<String>,
    /// 役割（draw, search_pokemon, switch, gust など。, 区切りはすべてを持つ。一覧は ptcg card values role）
    #[arg(long, value_delimiter = ',', help_heading = "カードの条件")]
    pub role: Vec<String>,

    /// タイプ（fire や 炎）
    #[arg(long = "type", help_heading = "ポケモンの条件")]
    pub ptype: Option<String>,
    /// 進化段階（たね、1進化 など。完全一致）
    #[arg(long, help_heading = "ポケモンの条件")]
    pub stage: Option<String>,
    /// HP の下限
    #[arg(long, help_heading = "ポケモンの条件")]
    pub hp_min: Option<u32>,
    /// HP の上限
    #[arg(long, help_heading = "ポケモンの条件")]
    pub hp_max: Option<u32>,
    /// 全国図鑑の番号（カード名から推定した番号でも一致）
    #[arg(long, help_heading = "ポケモンの条件")]
    pub dex: Option<u32>,
    /// 弱点のタイプ
    #[arg(long, help_heading = "ポケモンの条件")]
    pub weakness: Option<String>,
    /// 抵抗力のタイプ
    #[arg(long, help_heading = "ポケモンの条件")]
    pub resistance: Option<String>,
    /// にげるエネルギーの数の上限
    #[arg(long, help_heading = "ポケモンの条件")]
    pub retreat_max: Option<u32>,
    /// 特性名の一部
    #[arg(long, help_heading = "ポケモンの条件")]
    pub ability: Option<String>,
    /// 特性を持つ
    #[arg(long, conflicts_with = "no_ability", help_heading = "ポケモンの条件")]
    pub has_ability: bool,
    /// 特性を持たない
    #[arg(long, help_heading = "ポケモンの条件")]
    pub no_ability: bool,

    /// ワザ名の一部
    #[arg(
        long,
        help_heading = "ワザの条件（同じ 1 つのワザが、指定したすべてを満たすこと）"
    )]
    pub attack: Option<String>,
    /// ワザのダメージの下限
    #[arg(
        long,
        help_heading = "ワザの条件（同じ 1 つのワザが、指定したすべてを満たすこと）"
    )]
    pub damage_min: Option<u32>,
    /// ワザのエネルギーの数の上限
    #[arg(
        long,
        help_heading = "ワザの条件（同じ 1 つのワザが、指定したすべてを満たすこと）"
    )]
    pub cost_max: Option<u32>,

    /// 並び順
    #[arg(long, value_enum, default_value_t = SortArg::Newest, help_heading = "出力")]
    pub sort: SortArg,
    /// 件数（0 なら全件）
    #[arg(long, default_value_t = 20, help_heading = "出力")]
    pub limit: usize,
    /// 飛ばす件数
    #[arg(long, default_value_t = 0, help_heading = "出力")]
    pub offset: usize,
    /// JSON で出力する
    #[arg(long, help_heading = "出力")]
    pub json: bool,
}

#[derive(Subcommand)]
pub enum DeckCmd {
    /// デッキのルールを検証する（違反があると終了コード 1）
    Check {
        /// デッキのファイル（- で標準入力）
        file: String,
        /// レギュレーション（standard / extra / hall / any）
        #[arg(long, default_value = "standard")]
        regulation: String,
        #[arg(long)]
        json: bool,
    },
    /// 公式サイトのデッキコードのデッキを読み込む
    Import {
        code: String,
        /// 書き出すファイル
        #[arg(short, long)]
        output: Option<String>,
    },
    /// デッキを公式サイトに保存してデッキコードを発行する
    Register {
        file: String,
        /// 保存したあと編集画面をブラウザで開く
        #[arg(long)]
        open: bool,
        #[arg(long)]
        json: bool,
    },
    /// デッキコードの編集画面をブラウザで開く
    Open { code: String },
    /// デッキの引きの確率
    Odds {
        file: String,
        /// 見る枚数（既定は初手 7 枚と最初のドロー）
        #[arg(long, default_value_t = 8)]
        seen: u32,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args)]
pub struct OddsArgs {
    /// 目的のカードの枚数
    #[arg(long)]
    pub copies: u32,
    /// 引く枚数
    #[arg(long)]
    pub draw: u32,
    /// 山札の枚数
    #[arg(long, default_value_t = 60)]
    pub deck_size: u32,
    /// 何枚以上引くか
    #[arg(long, default_value_t = 1)]
    pub at_least: u32,
    #[arg(long)]
    pub json: bool,
}

#[derive(Subcommand)]
pub enum CollectionCmd {
    /// 所持カードに追加する（例 "ナンジャモ 4"）
    Add {
        #[arg(required = true)]
        entries: Vec<String>,
    },
    /// 所持カードから減らす
    Remove {
        #[arg(required = true)]
        entries: Vec<String>,
    },
    /// デッキの書式のファイルをまとめて追加する
    Import { file: String },
    /// 所持カードの一覧
    List {
        #[arg(long)]
        json: bool,
    },
    /// デッキを組むのに足りないカード
    Missing {
        file: String,
        #[arg(long)]
        json: bool,
    },
    /// 所持カードのファイルの場所
    Path,
}

fn resolve_vocab(
    table: vocab::Table,
    value: &Option<String>,
    label: &str,
    field: &str,
) -> Result<Option<String>> {
    match value {
        None => Ok(None),
        Some(s) => vocab::resolve(table, s)
            .map(|c| Some(c.to_string()))
            .ok_or_else(|| {
                anyhow!("{label} {s} は使えません。ptcg card values {field} で一覧を確認できます")
            }),
    }
}

/// 検索の引数を SearchQuery にする（日本語名からコードへの変換と値の検査を含む）。
pub fn to_query(a: &SearchArgs) -> Result<SearchQuery> {
    let category = match &a.category {
        None => None,
        Some(s) => Some(
            Category::parse(s)
                .ok_or_else(|| anyhow!("分類 {s} は使えません（pokemon / trainer / energy）"))?,
        ),
    };
    let number = match &a.number {
        None => None,
        Some(s) => Some(CardNumber::parse(s).ok_or_else(|| {
            anyhow!("カード番号 {s} を読めません（例: 139/108、SV9 12、SV9-012）")
        })?),
    };
    Ok(SearchQuery {
        name: a.name.clone(),
        text: a.text.clone(),
        category,
        kind: resolve_vocab(vocab::KINDS, &a.kind, "種類", "kind")?,
        set: a.set.clone(),
        number,
        rarity: a.rarity.clone(),
        regulation: resolve_vocab(
            vocab::REGULATIONS,
            &a.regulation,
            "レギュレーション",
            "regulation",
        )?,
        illustrator: a.illustrator.clone(),
        roles: a
            .role
            .iter()
            .map(|r| {
                resolve_vocab(roles::ROLES, &Some(r.clone()), "役割", "role").map(Option::unwrap)
            })
            .collect::<Result<_>>()?,
        ptype: resolve_vocab(vocab::TYPES, &a.ptype, "タイプ", "type")?,
        stage: a.stage.clone(),
        hp_min: a.hp_min,
        hp_max: a.hp_max,
        dex: a.dex,
        weakness: resolve_vocab(vocab::TYPES, &a.weakness, "弱点のタイプ", "type")?,
        resistance: resolve_vocab(vocab::TYPES, &a.resistance, "抵抗力のタイプ", "type")?,
        retreat_max: a.retreat_max,
        ability: a.ability.clone(),
        has_ability: if a.has_ability {
            Some(true)
        } else if a.no_ability {
            Some(false)
        } else {
            None
        },
        attack: a.attack.clone(),
        damage_min: a.damage_min,
        cost_max: a.cost_max,
        sort: match a.sort {
            SortArg::Newest => Sort::Newest,
            SortArg::Oldest => Sort::Oldest,
            SortArg::Hp => Sort::Hp,
            SortArg::Damage => Sort::Damage,
        },
        limit: a.limit,
        offset: a.offset,
    })
}

fn load_index() -> Result<CardIndex> {
    CardIndex::embedded().context("埋め込んだカードのデータを読めませんでした")
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Guide => {
            print!("{}", guide::body());
            Ok(())
        }
        Command::Odds(a) => deck_cmd::odds(&a),
        Command::Mcp => {
            let index = load_index()?;
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
            rt.block_on(ptcg_mcp::serve_stdio(index))
                .map_err(|e| anyhow!("MCP サーバーが停止しました: {e}"))
        }
        Command::Info { json } => output::info(&load_index()?, json),
        Command::Card(c) => {
            let index = load_index()?;
            match c {
                CardCmd::Search(a) => {
                    let q = to_query(&a)?;
                    output::search(&index, &q, a.json)
                }
                CardCmd::Show { id, json } => {
                    let card = index
                        .get(id)
                        .ok_or_else(|| anyhow!("カードID {id} は索引にありません"))?;
                    output::show(card, json)
                }
                CardCmd::Open { id, image } => {
                    let card = index
                        .get(id)
                        .ok_or_else(|| anyhow!("カードID {id} は索引にありません"))?;
                    let url = if image {
                        &card.image_url
                    } else {
                        &card.page_url
                    };
                    println!("{}（カードID {}）を開きます: {url}", card.name, card.id);
                    browser::open(url)
                }
                CardCmd::Values { field, json } => output::values(&index, field.into(), json),
            }
        }
        Command::Deck(d) => {
            if let DeckCmd::Open { code } = &d {
                return deck_cmd::open(code);
            }
            let index = load_index()?;
            match d {
                DeckCmd::Check {
                    file,
                    regulation,
                    json,
                } => deck_cmd::check(&index, &file, &regulation, json),
                DeckCmd::Import { code, output } => {
                    deck_cmd::import(&index, &code, output.as_deref())
                }
                DeckCmd::Register { file, open, json } => {
                    deck_cmd::register(&index, &file, open, json)
                }
                DeckCmd::Odds { file, seen, json } => {
                    deck_cmd::deck_odds(&index, &file, seen, json)
                }
                DeckCmd::Open { .. } => unreachable!(),
            }
        }
        Command::Collection(c) => deck_cmd::collection(&load_index()?, c),
    }
}
