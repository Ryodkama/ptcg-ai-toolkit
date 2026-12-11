//! 役割の判定がどれだけの効果文に付くかを数える（開発用）。
//!
//!   cargo run -p ptcg-core --example roles_report -- [索引] [効果文] [件数]
//!
//! 効果文は data/card-texts.json か .cache/card-texts.json（取得の途中のキャッシュ）。
//! 役割の付かなかった効果文を、出てくる回数の多い順に表示する。
//! 環境変数 NO_ATTACKS を付けるとワザの効果文を除く。ROLE に役割のコードを入れると、その役割の付いた効果文を表示する（誤判定の確認用）。

use std::collections::BTreeMap;

use ptcg_core::roles::{ROLES, classify, is_rule_text};
use ptcg_core::{CardIndex, Category};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let index_path = args.first().map_or("data/pkhof-cards.json", String::as_str);
    let texts_path = args.get(1).map_or(".cache/card-texts.json", String::as_str);
    let show: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(40);

    let mut index: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(index_path)?)?;
    // 取得の途中で索引に det がまだ無ければ、キャッシュの詳細を使う
    if index
        .get("det")
        .is_none_or(|d| d.as_object().is_none_or(|m| m.is_empty()))
        && let Ok(s) = std::fs::read_to_string(".cache/details.json")
    {
        let det: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str::<serde_json::Map<_, _>>(&s)?
                .into_iter()
                .filter(|(_, v)| !v.is_null())
                .collect();
        index["det"] = serde_json::Value::Object(det);
    }
    let index = index.to_string();
    let mut texts: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(texts_path)?)?;
    if texts.get("cards").is_none() {
        // キャッシュは {ID: 解析結果 | null}
        let cards: serde_json::Map<_, _> = texts
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, v)| !v.is_null())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        texts = serde_json::json!({"built": "cache", "cards": cards});
    }
    let idx = CardIndex::from_sources(&index, Some(&texts.to_string()), None)?;

    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut unlabeled: BTreeMap<String, usize> = BTreeMap::new();
    let want = std::env::var("ROLE").ok();
    let mut with_role: BTreeMap<String, usize> = BTreeMap::new();
    let (mut total, mut labeled) = (0, 0);
    for c in &idx.cards {
        let mut effect_texts: Vec<&str> = Vec::new();
        if c.category != Category::Pokemon {
            effect_texts.extend(c.texts.iter().map(String::as_str));
        }
        if let Some(p) = &c.pokemon {
            effect_texts.extend(p.abilities.iter().map(|a| a.text.as_str()));
            if std::env::var("NO_ATTACKS").is_err() {
                effect_texts.extend(p.attacks.iter().map(|a| a.text.as_str()));
            }
        }
        for t in effect_texts.into_iter().filter(|t| !t.is_empty()) {
            let r = classify(t);
            if is_rule_text(t) {
                continue;
            }
            total += 1;
            if r.is_empty() {
                *unlabeled.entry(t.replace('\n', " ")).or_default() += 1;
            } else {
                labeled += 1;
            }
            if want.as_deref().is_some_and(|w| r.contains(&w)) {
                *with_role.entry(t.replace('\n', " ")).or_default() += 1;
            }
            for code in r {
                *counts.entry(code).or_default() += 1;
            }
        }
    }
    println!("効果文 {total} 件のうち、役割の付いたもの {labeled} 件");
    for (code, label) in ROLES {
        println!(
            "  {label}（{code}）: {}",
            counts.get(code).copied().unwrap_or(0)
        );
    }
    if want.is_some() {
        unlabeled = with_role;
    }
    let mut list: Vec<_> = unlabeled.into_iter().collect();
    list.sort_by_key(|x| std::cmp::Reverse(x.1));
    match &want {
        Some(w) => println!("役割 {w} の付いた効果文（{} 種類）", list.len()),
        None => println!("役割の付かなかった効果文（{} 種類）", list.len()),
    }
    for (t, n) in list.into_iter().take(show) {
        println!("  {n:>4} {t}");
    }
    Ok(())
}
