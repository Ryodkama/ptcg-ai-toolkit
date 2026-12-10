//! 公式サイトのデッキ構築との連携（デッキコードの読み込み、デッキの保存）。
//!
//! ネットワークに接続するのはこのクレートだけ。公式サイトの作りが変わると動かなくなることがある。

use std::fmt;
use std::time::Duration;

use ptcg_core::{Card, CardIndex, Category, Deck};
use serde_json::Value;
use ureq::Agent;

const USER_AGENT: &str = "Mozilla/5.0 (ptcg-ai-toolkit; personal use)";
const REGIST_URL: &str = "https://www.pokemon-card.com/deck/deckRegistCall.php";
const REFERER: &str = "https://www.pokemon-card.com/deck/deck.html";

/// デッキの欄。`deck_ajs`（調整用カード）はデッキに含まないので読まない。
const FIELDS: [&str; 7] = [
    "deck_pke",
    "deck_gds",
    "deck_tool",
    "deck_tech",
    "deck_sup",
    "deck_sta",
    "deck_ene",
];

#[derive(Debug)]
pub enum WebError {
    Http(String),
    NotFound(String),
    Rejected(Vec<String>),
    Unexpected(String),
}

impl fmt::Display for WebError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WebError::Http(e) => write!(f, "公式サイトに接続できませんでした: {e}"),
            WebError::NotFound(code) => {
                write!(f, "デッキコード {code} のデッキが見つかりませんでした")
            }
            WebError::Rejected(m) => write!(
                f,
                "公式サイトが保存を受け付けませんでした: {}",
                m.join("、")
            ),
            WebError::Unexpected(e) => write!(
                f,
                "公式サイトの応答を読めませんでした（仕組みが変わった可能性があります）: {e}"
            ),
        }
    }
}

impl std::error::Error for WebError {}

impl From<ureq::Error> for WebError {
    fn from(e: ureq::Error) -> Self {
        WebError::Http(e.to_string())
    }
}

/// デッキの表示ページ。
pub fn view_url(code: &str) -> String {
    format!("https://www.pokemon-card.com/deck/confirm.html/deckID/{code}/")
}

/// デッキの編集画面。
pub fn edit_url(code: &str) -> String {
    format!("https://www.pokemon-card.com/deck/deck.html?deckID={code}")
}

/// `J8xxc4-ouPvXp-D8GYxx` の形（英数字 6 文字 × 3）か。
pub fn is_deck_code(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| p.len() == 6 && p.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn agent() -> Agent {
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

/// HTML の中で最初の `name="欄名"` のタグの `value` を取り出す。
fn hidden_value<'a>(html: &'a str, field: &str) -> Option<&'a str> {
    let pos = html.find(&format!("name=\"{field}\""))?;
    let rest = &html[pos..];
    let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
    let v = &tag[tag.find("value=\"")? + 7..];
    Some(&v[..v.find('"')?])
}

/// 表示ページの隠しフィールドから `(カードID, 枚数)` を欄の順に読む。
fn parse_fields(html: &str) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for field in FIELDS {
        let Some(value) = hidden_value(html, field) else {
            continue;
        };
        for item in value.split('-').filter(|s| !s.is_empty()) {
            let mut parts = item.split('_');
            let id = parts.next().and_then(|s| s.parse().ok());
            let n = parts.next().and_then(|s| s.parse().ok());
            if let (Some(id), Some(n)) = (id, n) {
                out.push((id, n));
            }
        }
    }
    out
}

/// デッキの書式のテキストにする。
///
/// 索引に無いカード（公式の検索に出てこないカードなど）は、`lookup` で公式サイトのカード名を調べ、
/// 索引に同じ名前のカードがあれば名前で書く（検証や確率の計算にそのまま使えるようにするため）。
fn deck_text(
    index: &CardIndex,
    code: &str,
    cards: &[(u32, u32)],
    lookup: impl Fn(u32) -> Option<String>,
) -> String {
    let mut s = format!("# デッキコード {code}\n");
    for (id, n) in cards {
        if let Some(c) = index.get(*id) {
            s.push_str(&format!("id:{id} {n} # {}\n", c.name));
            continue;
        }
        match lookup(*id).filter(|name| !index.find_by_exact_name(name).is_empty()) {
            Some(name) => s.push_str(&format!(
                "{name} {n} # カードID {id} は索引に無いため、名前で指定しました\n"
            )),
            None => s.push_str(&format!("id:{id} {n} # （索引に無いカード）\n")),
        }
    }
    s
}

/// 公式サイトの詳細ページから、カード名（最初の `<h1>` の中身）を読む。
fn card_name_from_page(html: &str) -> Option<String> {
    let start = html.find("<h1")?;
    let rest = &html[start..];
    let body = &rest[rest.find('>')? + 1..];
    let name = ptcg_core::text::unescape_html(body[..body.find("</h1>")?].trim());
    (!name.is_empty() && !name.contains('<')).then_some(name)
}

fn fetch_card_name(agent: &Agent, id: u32) -> Option<String> {
    let url = format!("https://www.pokemon-card.com/card-search/details.php/card/{id}");
    let html = agent
        .get(&url)
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()?;
    card_name_from_page(&html)
}

/// デッキコードのデッキを読み込み、デッキの書式のテキストにする。
pub fn fetch_deck(index: &CardIndex, code: &str) -> Result<String, WebError> {
    let code = code.trim();
    if !is_deck_code(code) {
        return Err(WebError::NotFound(code.to_string()));
    }
    let agent = agent();
    let html = agent
        .get(&view_url(code))
        .call()?
        .body_mut()
        .read_to_string()?;
    let cards = parse_fields(&html);
    if cards.is_empty() {
        return Err(WebError::NotFound(code.to_string()));
    }
    Ok(deck_text(index, code, &cards, |id| {
        fetch_card_name(&agent, id)
    }))
}

/// カードを入れる公式サイトの欄。
fn field_of(card: &Card) -> &'static str {
    match card.category {
        Category::Pokemon => "deck_pke",
        Category::Energy => "deck_ene",
        Category::Trainer => {
            if card.name.contains("わざマシン") {
                return "deck_tech";
            }
            let kind = match card.kind.as_deref() {
                Some("ace") => card.base_kind.as_deref(),
                k => k,
            };
            match kind {
                Some("tool") => "deck_tool",
                Some("sp") => "deck_sup",
                Some("st") => "deck_sta",
                _ => "deck_gds",
            }
        }
    }
}

/// 保存のフォームの中身（送る順）。
fn deck_form(index: &CardIndex, deck: &Deck) -> Vec<(&'static str, String)> {
    let mut form = vec![
        ("deckSize", "60".to_string()),
        ("deckView", "2".to_string()),
        ("regulation_deck_itm", "XY".to_string()),
        ("deck_ajs", String::new()),
        ("saveDeckID", String::new()),
    ];
    for field in FIELDS {
        let items: Vec<String> = deck
            .counts()
            .filter_map(|(id, n)| {
                let c = index.get(id)?;
                (field_of(c) == field).then(|| format!("{id}_{n}_1"))
            })
            .collect();
        form.push((field, items.join("-")));
    }
    form
}

/// 保存の応答からデッキコードを取り出す。
fn parse_register_response(v: &Value) -> Result<String, WebError> {
    let ok = match v.get("result") {
        Some(Value::Number(n)) => n.as_i64() == Some(1),
        Some(Value::String(s)) => s == "1",
        _ => false,
    };
    if ok
        && let Some(code) = v.get("deckID").and_then(Value::as_str)
        && !code.is_empty()
    {
        return Ok(code.to_string());
    }
    let msgs: Vec<String> = v
        .get("errMsg")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|m| m.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if msgs.is_empty() {
        Err(WebError::Unexpected(v.to_string()))
    } else {
        Err(WebError::Rejected(msgs))
    }
}

/// デッキを公式サイトに保存し、デッキコードを返す。ルール違反があっても送る。
pub fn register_deck(index: &CardIndex, deck: &Deck) -> Result<String, WebError> {
    let form = deck_form(index, deck);
    let v: Value = agent()
        .post(REGIST_URL)
        .header("X-Requested-With", "XMLHttpRequest")
        .header("Referer", REFERER)
        .send_form(form.iter().map(|(k, v)| (*k, v.as_str())))?
        .body_mut()
        .read_json()?;
    parse_register_response(&v)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"{
      "v": 1, "built": "2026-11-26", "imgBase": "https://img/", "sets": {}, "dex": {},
      "cards": [
        [1, "ピカチュウex", "SV8", "000001_P_PIKACHUEX.jpg"],
        [2, "マスターボール", "SV5", "000002_T_MASTERBALL.jpg"],
        [3, "マキシマムベルト", "SV5", "000003_T_BELT.jpg"],
        [4, "博士の研究", "SV1", "000004_T_HAKASE.jpg"],
        [5, "ボウルタウン", "SV2", "000005_T_BOWL.jpg"],
        [6, "基本雷エネルギー", "ENE", "000006_E_KAMINARI.jpg"],
        [7, "わざマシン エヴォリューション", "SV4", "000007_T_TM.jpg"],
        [8, "ネオアッパーエネルギー", "SV5", "000008_E_NEO.jpg"]
      ],
      "det": {"1": ["electric", "たね", 200, 0, "", [], []]},
      "tk": {"ace": [2, 3], "tr": [2], "tool": [3, 7], "sp": [4], "st": [5], "eace": [8], "esp": [8]}
    }"#;

    #[test]
    fn deck_code_shape() {
        assert!(is_deck_code("J8xxc4-ouPvXp-D8GYxx"));
        assert!(!is_deck_code("J8xxc4-ouPvXp"));
        assert!(!is_deck_code("J8xxc4-ouPvX!-D8GYxx"));
        assert!(!is_deck_code("J8xxc4-ouPvXpp-D8GYxx"));
    }

    #[test]
    fn parses_hidden_fields_and_skips_adjustment_cards() {
        let html = r#"<form><input type="hidden" name="deck_pke" id="deck_pke" value="1_4_1-">
<input type="hidden" name="deck_gds" value="2_1_1">
<input type="hidden" name="deck_tool" value="">
<input type="hidden" name="deck_sup" value="4_4_1-x_y">
<input type="hidden" name="deck_ene" value="6_10_1">
<input type="hidden" name="deck_ajs" value="5_2_1"></form>"#;
        let cards = parse_fields(html);
        assert_eq!(cards, vec![(1, 4), (2, 1), (4, 4), (6, 10)]);
        let idx = CardIndex::from_json(INDEX).unwrap();
        let lookup = |id| match id {
            98 => Some("博士の研究".to_string()),
            _ => Some("知らないカード".to_string()),
        };
        let text = deck_text(
            &idx,
            "J8xxc4-ouPvXp-D8GYxx",
            &[(1, 4), (98, 2), (99, 1)],
            lookup,
        );
        assert_eq!(
            text,
            "# デッキコード J8xxc4-ouPvXp-D8GYxx\nid:1 4 # ピカチュウex\n博士の研究 2 # カードID 98 は索引に無いため、名前で指定しました\nid:99 1 # （索引に無いカード）\n"
        );
        assert!(idx.parse_deck(&text.replace("id:99 1", ""), None).is_ok());
        assert_eq!(
            card_name_from_page(r#"<h1 class="Heading1 mt20">セレビィ&amp;フシギバナGX</h1>"#)
                .as_deref(),
            Some("セレビィ&フシギバナGX")
        );
    }

    #[test]
    fn form_puts_cards_into_official_fields() {
        let idx = CardIndex::from_json(INDEX).unwrap();
        let deck = idx
            .parse_deck(
                "id:1 4\nid:2 1\nid:3 1\nid:4 4\nid:5 2\nid:6 10\nid:7 1\nid:8 1\nid:99 1",
                None,
            )
            .unwrap_err();
        assert_eq!(deck.len(), 1); // id:99 は索引に無い
        let deck = idx
            .parse_deck(
                "id:1 4\nid:2 1\nid:3 1\nid:4 4\nid:5 2\nid:6 10\nid:7 1\nid:8 1",
                None,
            )
            .unwrap();
        let form = deck_form(&idx, &deck);
        let get = |k: &str| form.iter().find(|(f, _)| *f == k).unwrap().1.as_str();
        assert_eq!(get("deckSize"), "60");
        assert_eq!(get("deck_pke"), "1_4_1");
        assert_eq!(get("deck_gds"), "2_1_1");
        assert_eq!(get("deck_tool"), "3_1_1");
        assert_eq!(get("deck_tech"), "7_1_1");
        assert_eq!(get("deck_sup"), "4_4_1");
        assert_eq!(get("deck_sta"), "5_2_1");
        assert_eq!(get("deck_ene"), "6_10_1-8_1_1");
        assert_eq!(form.len(), 12);

        assert_eq!(
            parse_register_response(&serde_json::json!({"result": "1", "deckID": "abc"})).unwrap(),
            "abc"
        );
        assert!(matches!(
            parse_register_response(&serde_json::json!({"result": 0, "errMsg": ["x"]})),
            Err(WebError::Rejected(_))
        ));
        assert!(matches!(
            parse_register_response(&serde_json::json!({"result": 0})),
            Err(WebError::Unexpected(_))
        ));
    }
}
