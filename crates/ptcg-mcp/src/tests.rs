use super::*;

const INDEX: &str = r#"{
  "v": 1, "built": "2026-11-26", "imgBase": "https://img/", "sets": {"SV1": 100}, "dex": {},
  "cards": [
    [1, "ピカチュウ", "SV1", "000001_P_PIKACHU.jpg"],
    [2, "ナンジャモ", "SV1", "000002_T_NANJAMO.jpg"],
    [3, "基本雷エネルギー", "ENE", "000003_E_KAMINARI.jpg"]
  ],
  "det": {"1": ["electric", "たね", 60, 25, "001/100", [], [["でんきショック", "20"], ["しっぽをふる", ""]]]},
  "rar": {"C": [1]},
  "tk": {"sp": [2]}
}"#;

const REGS: &str =
    r#"{"built": "2026-12-10", "standard": [1, 2, 3], "extra": [1, 2, 3], "hall": [1, 2, 3]}"#;

fn server() -> CardServer {
    CardServer::new(CardIndex::from_sources(INDEX, None, Some(REGS)).unwrap())
}

fn text(r: &CallToolResult) -> String {
    let v = serde_json::to_value(&r.content[0]).unwrap();
    v["text"].as_str().unwrap().to_string()
}

fn json_of(r: &CallToolResult) -> Value {
    assert_ne!(r.is_error, Some(true), "{}", text(r));
    serde_json::from_str(&text(r)).unwrap()
}

#[tokio::test]
async fn search_returns_summaries() {
    let s = server();
    let p = SearchParams {
        ptype: Some("雷".into()),
        ..Default::default()
    };
    let v = json_of(&s.search_cards(Parameters(p)).await.unwrap());
    assert_eq!(v["total"], 1);
    assert_eq!(v["count"], 1);
    let c = &v["cards"][0];
    assert_eq!(c["name"], "ピカチュウ");
    assert_eq!(c["attacks"], json!(["でんきショック 20", "しっぽをふる"]));
    assert!(c.get("image_url").is_none());
}

#[tokio::test]
async fn bad_value_is_a_tool_error_not_a_protocol_error() {
    let s = server();
    let p = SearchParams {
        ptype: Some("ひこう".into()),
        ..Default::default()
    };
    let r = s.search_cards(Parameters(p)).await.unwrap();
    assert_eq!(r.is_error, Some(true));
    assert_eq!(
        text(&r),
        "タイプ \"ひこう\" は使えません。list_values (field: type) で使える値を確認してください"
    );
}

#[tokio::test]
async fn limit_out_of_range_is_a_tool_error() {
    let s = server();
    for limit in [0, 101] {
        let p = SearchParams {
            limit,
            ..Default::default()
        };
        let r = s.search_cards(Parameters(p)).await.unwrap();
        assert_eq!(r.is_error, Some(true));
        assert!(text(&r).contains("1〜100"));
    }
}

#[tokio::test]
async fn get_cards_reports_missing_ids() {
    let s = server();
    let v = json_of(
        &s.get_cards(Parameters(GetCardsParams {
            ids: vec![2, 99, 1],
        }))
        .await
        .unwrap(),
    );
    assert_eq!(v["not_found"], json!([99]));
    assert_eq!(v["cards"][0]["name"], "ナンジャモ");
    assert_eq!(v["cards"][1]["id"], 1);
    let r = s
        .get_cards(Parameters(GetCardsParams { ids: vec![] }))
        .await
        .unwrap();
    assert_eq!(r.is_error, Some(true));
    let r = s
        .get_cards(Parameters(GetCardsParams {
            ids: (1..=21).collect(),
        }))
        .await
        .unwrap();
    assert_eq!(text(&r), "ids は 1〜20 件で指定してください");
}

#[tokio::test]
async fn list_values_and_index_info() {
    let s = server();
    let v = json_of(
        &s.list_values(Parameters(ListValuesParams {
            field: FieldArg::Regulation,
        }))
        .await
        .unwrap(),
    );
    assert_eq!(v[0], json!({"value": "standard", "label": "スタンダード"}));
    let r = s.get_index_info().await.unwrap();
    assert!(text(&r).starts_with(r#"{"built":"2026-11-26","texts_built":"","#));
}

#[tokio::test]
async fn check_deck_returns_check_and_mulligan_rate() {
    let s = server();
    let p = CheckDeckParams {
        deck: "ピカチュウ 4\nナンジャモ 4\n基本雷エネルギー 52".into(),
        regulation: DeckRegulationArg::Standard,
    };
    let v = json_of(&s.check_deck(Parameters(p)).await.unwrap());
    assert_eq!(v["check"]["ok"], true);
    assert!(v["mulligan_rate"].as_f64().unwrap() > 0.0);
    let p = CheckDeckParams {
        deck: "ナンジャモ 4".into(),
        regulation: DeckRegulationArg::Any,
    };
    let v = json_of(&s.check_deck(Parameters(p)).await.unwrap());
    assert_eq!(v["mulligan_rate"], Value::Null);
    assert!(v["check"].get("regulation").is_none());
}

#[tokio::test]
async fn deck_errors_are_tool_errors() {
    let s = server();
    let p = CheckDeckParams {
        deck: "ピカチュ 1".into(),
        regulation: DeckRegulationArg::Standard,
    };
    let r = s.check_deck(Parameters(p)).await.unwrap();
    assert_eq!(r.is_error, Some(true));
    assert!(text(&r).starts_with("デッキを読み込めませんでした:\n  1 行目「ピカチュ 1」"));
    let r = s
        .deck_odds(Parameters(DeckOddsParams {
            deck: "ナンジャモ 4".into(),
            seen: 8,
        }))
        .await
        .unwrap();
    assert_eq!(r.is_error, Some(true));
}

#[tokio::test]
async fn calc_odds_and_errors() {
    let s = server();
    let p = CalcOddsParams {
        copies: 4,
        draw: 7,
        deck_size: 60,
        at_least: 1,
    };
    let v = json_of(&s.calc_odds(Parameters(p)).await.unwrap());
    assert!((v["probability"].as_f64().unwrap() - 0.3994996257446656).abs() < 1e-12);
    let p = CalcOddsParams {
        copies: 61,
        draw: 7,
        deck_size: 60,
        at_least: 1,
    };
    let r = s.calc_odds(Parameters(p)).await.unwrap();
    assert_eq!(r.is_error, Some(true));
}

#[test]
fn params_reject_unknown_fields_and_use_defaults() {
    let p: SearchParams = serde_json::from_value(json!({})).unwrap();
    assert_eq!(p.limit, 20);
    assert!(serde_json::from_value::<SearchParams>(json!({"nmae": "x"})).is_err());
    let p: CalcOddsParams = serde_json::from_value(json!({"copies": 4, "draw": 7})).unwrap();
    assert_eq!((p.deck_size, p.at_least), (60, 1));
}
