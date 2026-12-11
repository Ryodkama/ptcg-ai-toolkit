//! MCP サーバー。ptcg-core の機能を MCP のツールにする層。
//!
//! 標準出力はプロトコルの通信路なので、`println!` などで何かを出してはいけない。

use std::sync::Arc;

use ptcg_core::{
    Card, CardIndex, CardNumber, Category, Collection, SearchQuery, Sort, ValueField,
    format_parse_errors, odds, roles, vocab,
};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{
    ErrorData as McpError, ServerHandler, ServiceExt, schemars, tool, tool_handler, tool_router,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const DEFAULT_LIMIT: usize = 20;
pub const MAX_LIMIT: usize = 100;
pub const MAX_IDS: usize = 20;

const INSTRUCTIONS: &str = "日本語版ポケモンカードゲームのカードの検索と、デッキの検証・確率計算を行うサーバーです（公式カードデータベースから作成）。
- search_cards で条件を組み合わせて検索し、気になるカードの詳細（効果文など）は get_cards で取得してください。
- タイプ・進化段階・種類・レギュレーションなどに指定できる値は list_values で確認できます。
- 検索結果が多いときは total を見て、条件を足すか offset でページを送ってください。
- デッキの枚数やルール（同名 4 枚まで、ACE SPEC、レギュレーションなど）は、自分で数えずに check_deck で確かめてください。
- 引きの確率（マリガン率、初手やサイドの確率）は、暗算せずに deck_odds か calc_odds で計算してください。
- 公式サイトのデッキコードは import_deck_code で読み込めます。デッキを公式サイトのデッキ構築画面で編集できるようにするには register_deck を使います（ユーザーが頼んだときだけ）。
- デッキは 1 行に「カード名 枚数」で書きます（例: \"ピカチュウex 4\"）。版を指定するときは \"id:カードID 枚数\" か \"SV9 012/100 枚数\"。";

// ---- 引数の型 ----

#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum CategoryArg {
    /// ポケモン
    Pokemon,
    /// トレーナーズ
    Trainer,
    /// エネルギー
    Energy,
}

#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RegulationArg {
    /// スタンダード
    Standard,
    /// エクストラ
    Extra,
    /// 殿堂
    Hall,
}

impl RegulationArg {
    fn code(self) -> &'static str {
        match self {
            RegulationArg::Standard => "standard",
            RegulationArg::Extra => "extra",
            RegulationArg::Hall => "hall",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum DeckRegulationArg {
    /// スタンダード
    #[default]
    Standard,
    /// エクストラ
    Extra,
    /// 殿堂
    Hall,
    /// レギュレーションを確かめない
    Any,
}

impl DeckRegulationArg {
    fn code(self) -> Option<&'static str> {
        match self {
            DeckRegulationArg::Standard => Some("standard"),
            DeckRegulationArg::Extra => Some("extra"),
            DeckRegulationArg::Hall => Some("hall"),
            DeckRegulationArg::Any => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SortArg {
    /// 新しい順（既定）
    #[default]
    Newest,
    /// 古い順
    Oldest,
    /// HP の高い順
    Hp,
    /// ワザの最大ダメージの高い順
    Damage,
}

#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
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

fn default_limit() -> usize {
    DEFAULT_LIMIT
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SearchParams {
    /// カード名の一部（ひらがな・カタカナ、全角・半角を区別しない）
    pub name: Option<String>,
    /// 効果文の一部（特性名・ワザ名、特別なルール、トレーナーズの効果文を含む）
    pub text: Option<String>,
    /// 分類
    pub category: Option<CategoryArg>,
    /// 種類のコードか日本語名（tr グッズ、tool ポケモンのどうぐ、sp サポート、st スタジアム、ace ACE SPEC、esp 特殊エネルギー、eace ACE SPEC（エネルギー））
    pub kind: Option<String>,
    /// 使えるレギュレーション
    pub regulation: Option<RegulationArg>,
    /// エキスパンション記号（例 SV9）
    pub set: Option<String>,
    /// カード番号（例 "139/108"、"SV9 12"）
    pub number: Option<String>,
    /// レアリティ（どれかに当てはまればよい）
    pub rarity: Vec<String>,
    /// イラストレーターの名前の一部
    pub illustrator: Option<String>,
    /// 役割のコードか日本語名（すべてを持つカード）。draw ドロー、search_pokemon ポケモンを探す、search_trainer トレーナーズを探す、search_energy エネルギーを探す、search_any 好きなカードを探す、evolve 進化の補助、accel エネルギーの加速、energy_move エネルギーの移動、recover トラッシュから回収、switch 入れ替え、retreat にげるの補助、gust 呼び出し、heal 回復、protect ダメージ軽減・HP 増加、damage_up ダメージ増加、spread ベンチ・ダメカンへの攻撃、status 特殊状態、extra_prize サイドを多くとる、hand_disrupt 手札干渉、energy_removal エネルギーを減らす、tool_removal どうぐ・スタジアムを除く、lock ロック、mill 相手の山札を削る
    pub roles: Vec<String>,
    /// ポケモンのタイプのコードか日本語名（fire、炎 など）
    #[serde(rename = "type")]
    pub ptype: Option<String>,
    /// 進化段階（たね、1進化、2進化 など。完全一致）
    pub stage: Option<String>,
    /// HP の下限
    pub hp_min: Option<u32>,
    /// HP の上限
    pub hp_max: Option<u32>,
    /// 全国図鑑の番号（ex・V などはカード名から推定した番号でも一致）
    pub dex: Option<u32>,
    /// 弱点のタイプのコードか日本語名
    pub weakness: Option<String>,
    /// 抵抗力のタイプのコードか日本語名
    pub resistance: Option<String>,
    /// にげるエネルギーの数の上限
    pub retreat_max: Option<u32>,
    /// 特性名の一部
    pub ability: Option<String>,
    /// true なら特性を持つ、false なら持たない
    pub has_ability: Option<bool>,
    /// ワザ名の一部（ワザの条件は同じ 1 つのワザがすべてを満たすこと）
    pub attack: Option<String>,
    /// ワザのダメージの下限
    pub damage_min: Option<u32>,
    /// ワザのエネルギーの数の上限
    pub cost_max: Option<u32>,
    /// 並び順
    pub sort: SortArg,
    /// 返す件数（1〜100、既定 20）
    #[serde(default = "default_limit")]
    pub limit: usize,
    /// 飛ばす件数
    pub offset: usize,
}

impl Default for SearchParams {
    fn default() -> Self {
        SearchParams {
            name: None,
            text: None,
            category: None,
            kind: None,
            regulation: None,
            set: None,
            number: None,
            rarity: Vec::new(),
            illustrator: None,
            roles: Vec::new(),
            ptype: None,
            stage: None,
            hp_min: None,
            hp_max: None,
            dex: None,
            weakness: None,
            resistance: None,
            retreat_max: None,
            ability: None,
            has_ability: None,
            attack: None,
            damage_min: None,
            cost_max: None,
            sort: SortArg::Newest,
            limit: DEFAULT_LIMIT,
            offset: 0,
        }
    }
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetCardsParams {
    /// カードID（1〜20 件）
    pub ids: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListValuesParams {
    /// 値の一覧を取得する項目
    pub field: FieldArg,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckDeckParams {
    /// デッキのテキスト（1 行に「カード名 枚数」）
    pub deck: String,
    /// レギュレーション（既定 standard。any は確かめない）
    #[serde(default)]
    pub regulation: DeckRegulationArg,
}

fn default_seen() -> u32 {
    8
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeckOddsParams {
    /// デッキのテキスト（1 行に「カード名 枚数」）
    pub deck: String,
    /// 見る枚数（既定 8 = 初手 7 枚と最初のドロー）
    #[serde(default = "default_seen")]
    pub seen: u32,
}

fn default_deck_size() -> u32 {
    60
}

fn default_at_least() -> u32 {
    1
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalcOddsParams {
    /// 目的のカードの枚数
    pub copies: u32,
    /// 引く枚数
    pub draw: u32,
    /// 山札の枚数（既定 60）
    #[serde(default = "default_deck_size")]
    pub deck_size: u32,
    /// 何枚以上引くか（既定 1）
    #[serde(default = "default_at_least")]
    pub at_least: u32,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeckCodeParams {
    /// 公式サイトのデッキコード（例 J8xxc4-ouPvXp-D8GYxx）
    pub code: String,
}

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeckParams {
    /// デッキのテキスト（1 行に「カード名 枚数」）
    pub deck: String,
}

// ---- 結果 ----

/// 検索結果の 1 枚の要約（効果文を除く）。
#[derive(Debug, Serialize)]
pub struct CardSummary {
    pub id: u32,
    pub name: String,
    pub set: String,
    pub category: Category,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarity: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub regulations: Vec<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub ptype: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hp: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub abilities: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attacks: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attack_roles: Vec<&'static str>,
}

impl From<&Card> for CardSummary {
    fn from(c: &Card) -> Self {
        let p = c.pokemon.as_ref();
        CardSummary {
            id: c.id,
            name: c.name.clone(),
            set: c.set.clone(),
            category: c.category,
            number: c.number.clone(),
            kind: c.kind.clone(),
            rarity: c.rarity.clone(),
            regulations: c.regulations.clone(),
            ptype: p.map(|p| p.ptype.clone()),
            stage: p.map(|p| p.stage.clone()),
            hp: p.map(|p| p.hp),
            abilities: p
                .map(|p| p.abilities.iter().map(|a| a.name.clone()).collect())
                .unwrap_or_default(),
            attacks: p
                .map(|p| {
                    p.attacks
                        .iter()
                        .map(|a| format!("{} {}", a.name, a.damage).trim_end().to_string())
                        .collect()
                })
                .unwrap_or_default(),
            roles: c.roles.clone(),
            attack_roles: c.attack_roles.clone(),
        }
    }
}

fn ok_json<T: Serialize>(value: &T) -> Result<CallToolResult, McpError> {
    let s = serde_json::to_string(value)
        .map_err(|e| McpError::internal_error(format!("JSON にできませんでした: {e}"), None))?;
    Ok(CallToolResult::success(vec![ContentBlock::text(s)]))
}

fn tool_error(message: impl Into<String>) -> Result<CallToolResult, McpError> {
    Ok(CallToolResult::error(vec![ContentBlock::text(
        message.into(),
    )]))
}

fn bad_value(label: &str, s: &str, field: &str) -> String {
    format!(
        "{label} \"{s}\" は使えません。list_values (field: {field}) で使える値を確認してください"
    )
}

fn resolve(
    table: vocab::Table,
    value: &Option<String>,
    label: &str,
    field: &str,
) -> Result<Option<String>, String> {
    match value {
        None => Ok(None),
        Some(s) => vocab::resolve(table, s)
            .map(|c| Some(c.to_string()))
            .ok_or_else(|| bad_value(label, s, field)),
    }
}

fn to_query(p: &SearchParams) -> Result<SearchQuery, String> {
    if p.limit < 1 || p.limit > MAX_LIMIT {
        return Err(format!(
            "limit は 1〜100 で指定してください（{} が指定されました）",
            p.limit
        ));
    }
    let number = match &p.number {
        None => None,
        Some(s) => Some(CardNumber::parse(s).ok_or_else(|| {
            format!("カード番号 \"{s}\" を読めません（例: \"139/108\"、\"SV9 12\"）")
        })?),
    };
    Ok(SearchQuery {
        name: p.name.clone(),
        text: p.text.clone(),
        category: p.category.map(|c| match c {
            CategoryArg::Pokemon => Category::Pokemon,
            CategoryArg::Trainer => Category::Trainer,
            CategoryArg::Energy => Category::Energy,
        }),
        kind: resolve(vocab::KINDS, &p.kind, "種類", "kind")?,
        set: p.set.clone(),
        number,
        rarity: p.rarity.clone(),
        regulation: p.regulation.map(|r| r.code().to_string()),
        illustrator: p.illustrator.clone(),
        roles: p
            .roles
            .iter()
            .map(|r| resolve(roles::ROLES, &Some(r.clone()), "役割", "role").map(Option::unwrap))
            .collect::<Result<_, _>>()?,
        ptype: resolve(vocab::TYPES, &p.ptype, "タイプ", "type")?,
        stage: p.stage.clone(),
        hp_min: p.hp_min,
        hp_max: p.hp_max,
        dex: p.dex,
        weakness: resolve(vocab::TYPES, &p.weakness, "弱点のタイプ", "type")?,
        resistance: resolve(vocab::TYPES, &p.resistance, "抵抗力のタイプ", "type")?,
        retreat_max: p.retreat_max,
        ability: p.ability.clone(),
        has_ability: p.has_ability,
        attack: p.attack.clone(),
        damage_min: p.damage_min,
        cost_max: p.cost_max,
        sort: match p.sort {
            SortArg::Newest => Sort::Newest,
            SortArg::Oldest => Sort::Oldest,
            SortArg::Hp => Sort::Hp,
            SortArg::Damage => Sort::Damage,
        },
        limit: p.limit,
        offset: p.offset,
    })
}

#[derive(Clone)]
pub struct CardServer {
    index: Arc<CardIndex>,
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl CardServer {
    pub fn new(index: CardIndex) -> Self {
        CardServer {
            index: Arc::new(index),
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "ポケモンカードを条件で検索する。名前・効果文・タイプ・HP・ワザ・レギュレーション・役割（ドロー、ポケモンを探す、入れ替え、呼び出しなど）を組み合わせられる。結果は要約で、効果文は get_cards で取得する"
    )]
    async fn search_cards(
        &self,
        Parameters(p): Parameters<SearchParams>,
    ) -> Result<CallToolResult, McpError> {
        let q = match to_query(&p) {
            Ok(q) => q,
            Err(m) => return tool_error(m),
        };
        let r = self.index.search(&q);
        let cards: Vec<CardSummary> = r.cards.iter().map(|c| CardSummary::from(*c)).collect();
        ok_json(&json!({
            "cards": cards,
            "count": cards.len(),
            "offset": q.offset,
            "total": r.total,
        }))
    }

    #[tool(
        description = "カードID を指定して、カードの詳細（特性・ワザの効果文とエネルギーコスト、弱点・抵抗力・にげる、特別なルール、トレーナーズの効果文、画像 URL）を取得する"
    )]
    async fn get_cards(
        &self,
        Parameters(p): Parameters<GetCardsParams>,
    ) -> Result<CallToolResult, McpError> {
        if p.ids.is_empty() || p.ids.len() > MAX_IDS {
            return tool_error("ids は 1〜20 件で指定してください");
        }
        let mut cards: Vec<&Card> = Vec::new();
        let mut not_found = Vec::new();
        for id in &p.ids {
            match self.index.get(*id) {
                Some(c) => cards.push(c),
                None => not_found.push(*id),
            }
        }
        // Card は構造体の順のまま入れる
        let cards: Vec<Value> = cards
            .into_iter()
            .map(serde_json::to_value)
            .collect::<Result<_, _>>()
            .map_err(|e| McpError::internal_error(format!("JSON にできませんでした: {e}"), None))?;
        ok_json(&json!({"cards": cards, "not_found": not_found}))
    }

    #[tool(
        description = "検索条件に指定できる値の一覧を取得する（タイプ、進化段階、種類、レアリティ、レギュレーション、エキスパンション、役割）"
    )]
    async fn list_values(
        &self,
        Parameters(p): Parameters<ListValuesParams>,
    ) -> Result<CallToolResult, McpError> {
        let field = match p.field {
            FieldArg::Category => ValueField::Category,
            FieldArg::Type => ValueField::Type,
            FieldArg::Stage => ValueField::Stage,
            FieldArg::Kind => ValueField::Kind,
            FieldArg::Rarity => ValueField::Rarity,
            FieldArg::Regulation => ValueField::Regulation,
            FieldArg::Set => ValueField::Set,
            FieldArg::Role => ValueField::Role,
        };
        ok_json(&self.index.values(field))
    }

    #[tool(
        description = "カードのデータの作成日と枚数（効果文やレギュレーションを取得済みのカードの枚数を含む）を取得する"
    )]
    async fn get_index_info(&self) -> Result<CallToolResult, McpError> {
        ok_json(&self.index.info())
    }

    #[tool(
        description = "デッキのルールを検証する（60 枚ちょうど、同名 4 枚まで、ACE SPEC 1 枚まで、かがやく 1 枚まで、たねポケモン 1 枚以上、レギュレーション）。カード名の名寄せとマリガン率、役割の内訳（ドロー・サーチ・入れ替えなどの枚数）も返す"
    )]
    async fn check_deck(
        &self,
        Parameters(p): Parameters<CheckDeckParams>,
    ) -> Result<CallToolResult, McpError> {
        let reg = p.regulation.code();
        let deck = match self.index.parse_deck(&p.deck, reg) {
            Ok(d) => d,
            Err(e) => return tool_error(format_parse_errors(&e)),
        };
        let check = self.index.check_deck(&deck, reg);
        let total = check.summary.total;
        let mulligan = (total >= odds::OPENING_HAND)
            .then(|| odds::mulligan_rate(total, check.summary.basic_pokemon));
        ok_json(&json!({"check": check, "mulligan_rate": mulligan}))
    }

    #[tool(
        description = "デッキの引きの確率を計算する。マリガン率と、カードごと（同名は合算）の「マリガンしなかったときに初手にある確率」「seen 枚目までに引ける確率」「すべてサイドに落ちる確率」を返す"
    )]
    async fn deck_odds(
        &self,
        Parameters(p): Parameters<DeckOddsParams>,
    ) -> Result<CallToolResult, McpError> {
        let deck = match self.index.parse_deck(&p.deck, None) {
            Ok(d) => d,
            Err(e) => return tool_error(format_parse_errors(&e)),
        };
        match self.index.deck_odds(&deck, p.seen) {
            Ok(o) => ok_json(&o),
            Err(e) => tool_error(e.to_string()),
        }
    }

    #[tool(
        description = "山札から引く確率を計算する（超幾何分布）。deck_size 枚の山札に copies 枚あるカードを、draw 枚引いて at_least 枚以上引ける確率"
    )]
    async fn calc_odds(
        &self,
        Parameters(p): Parameters<CalcOddsParams>,
    ) -> Result<CallToolResult, McpError> {
        match odds::prob_at_least(p.deck_size, p.copies, p.draw, p.at_least) {
            Ok(prob) => ok_json(&json!({
                "at_least": p.at_least,
                "copies": p.copies,
                "deck_size": p.deck_size,
                "draw": p.draw,
                "probability": prob,
            })),
            Err(e) => tool_error(e.to_string()),
        }
    }

    #[tool(
        description = "公式サイトのデッキコードのデッキを読み込む（通信する）。デッキのテキスト（他のツールにそのまま渡せる）と、スタンダードでの検証結果を返す"
    )]
    async fn import_deck_code(
        &self,
        Parameters(p): Parameters<DeckCodeParams>,
    ) -> Result<CallToolResult, McpError> {
        let index = self.index.clone();
        let code = p.code.trim().to_string();
        let text =
            match tokio::task::spawn_blocking(move || ptcg_web::fetch_deck(&index, &code)).await {
                Ok(Ok(t)) => t,
                Ok(Err(e)) => return tool_error(e.to_string()),
                Err(e) => return tool_error(format!("処理が中断されました: {e}")),
            };
        let deck = match self.index.parse_deck(&text, Some("standard")) {
            Ok(d) => d,
            Err(e) => return tool_error(format_parse_errors(&e)),
        };
        let check = self.index.check_deck(&deck, Some("standard"));
        ok_json(&json!({"check": check, "deck": text}))
    }

    #[tool(
        description = "デッキを公式サイトに保存してデッキコードを発行し、公式のデッキ構築画面で編集できる URL（edit_url）を返す（通信する）。保存したデッキはコードを知っている人なら誰でも見られるので、ユーザーが頼んだときだけ使う。ルール違反があっても保存し、check に結果を入れる"
    )]
    async fn register_deck(
        &self,
        Parameters(p): Parameters<DeckParams>,
    ) -> Result<CallToolResult, McpError> {
        let deck = match self.index.parse_deck(&p.deck, Some("standard")) {
            Ok(d) => d,
            Err(e) => return tool_error(format_parse_errors(&e)),
        };
        let check = self.index.check_deck(&deck, Some("standard"));
        let index = self.index.clone();
        let code = match tokio::task::spawn_blocking(move || ptcg_web::register_deck(&index, &deck))
            .await
        {
            Ok(Ok(c)) => c,
            Ok(Err(e)) => return tool_error(e.to_string()),
            Err(e) => return tool_error(format!("処理が中断されました: {e}")),
        };
        ok_json(&json!({
            "check": check,
            "edit_url": ptcg_web::edit_url(&code),
            "view_url": ptcg_web::view_url(&code),
            "code": code,
        }))
    }

    #[tool(
        description = "ユーザーの所持カードの一覧を取得する（登録は ptcg collection add で、ユーザーが行う）"
    )]
    async fn collection_list(&self) -> Result<CallToolResult, McpError> {
        let col = match load_collection() {
            Ok(c) => c,
            Err(m) => return tool_error(m),
        };
        let mut cards = Vec::new();
        let mut total = 0;
        for (id, n) in &col.cards {
            if let Some(c) = self.index.get(*id) {
                total += n;
                cards.push(json!({"count": n, "id": c.id, "name": c.name, "number": c.number, "set": c.set}));
            }
        }
        let unknown = col.cards.len() - cards.len();
        ok_json(&json!({"cards": cards, "total": total, "unknown_ids": unknown}))
    }

    #[tool(
        description = "デッキを組むのに、所持カードで足りないカードを調べる。名前と効果が同じカード（再録など）は合わせて数える"
    )]
    async fn collection_missing(
        &self,
        Parameters(p): Parameters<DeckParams>,
    ) -> Result<CallToolResult, McpError> {
        let deck = match self.index.parse_deck(&p.deck, None) {
            Ok(d) => d,
            Err(e) => return tool_error(format_parse_errors(&e)),
        };
        let col = match load_collection() {
            Ok(c) => c,
            Err(m) => return tool_error(m),
        };
        ok_json(&self.index.missing_for_deck(&col, &deck))
    }
}

fn load_collection() -> Result<Collection, String> {
    let path = Collection::default_path().ok_or_else(|| {
        "所持カードの保存先が分かりません。環境変数 PTCG_COLLECTION を設定してください".to_string()
    })?;
    Collection::load(&path)
        .map_err(|e| format!("所持カード（{}）を読めませんでした: {e}", path.display()))
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for CardServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("ptcg", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

/// 標準入出力で MCP サーバーを動かす。クライアントが接続を閉じるまで戻らない。
pub async fn serve_stdio(index: CardIndex) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let service = CardServer::new(index)
        .serve(rmcp::transport::stdio())
        .await?;
    service.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests;
