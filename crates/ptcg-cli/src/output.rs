//! 表と JSON の出力。

use anyhow::Result;
use ptcg_core::{Card, CardIndex, SearchQuery, ValueField, roles, vocab};
use serde::Serialize;
use serde_json::json;

pub fn print_json<T: Serialize + ?Sized>(value: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

pub fn search(index: &CardIndex, q: &SearchQuery, json: bool) -> Result<()> {
    let r = index.search(q);
    if json {
        return print_json(&json!({
            "cards": r.cards,
            "count": r.cards.len(),
            "offset": q.offset,
            "total": r.total,
        }));
    }
    if r.cards.is_empty() {
        println!("条件に合うカードはありませんでした（全 {} 件）", r.total);
        return Ok(());
    }
    for c in &r.cards {
        println!("{}", summary_line(c));
    }
    let end = q.offset + r.cards.len();
    println!("--- 全 {} 件中 {}〜{} 件目", r.total, q.offset + 1, end);
    if end < r.total {
        println!("    続きは --offset {end} で表示できます");
    }
    Ok(())
}

fn summary_line(c: &Card) -> String {
    let number = c
        .number
        .as_ref()
        .map(|n| format!(" {n}"))
        .unwrap_or_default();
    let mut s = format!(
        "{:>6}  {}{} {}  {}",
        c.id,
        c.set,
        number,
        c.rarity.as_deref().unwrap_or("-"),
        c.name
    );
    if let Some(p) = &c.pokemon {
        s.push_str(&format!(
            "  {} {} HP{}",
            vocab::label(vocab::TYPES, &p.ptype),
            p.stage,
            p.hp
        ));
    } else if let Some(k) = &c.kind {
        s.push_str(&format!("  {}", vocab::label(vocab::KINDS, k)));
    }
    s
}

fn indent_text(text: &str) {
    for line in text.lines() {
        println!("        {line}");
    }
}

fn cost_label(cost: &[String]) -> String {
    cost.iter()
        .map(|c| {
            if c == "plus" {
                "[+]".to_string()
            } else {
                format!("[{}]", vocab::label(vocab::TYPES, c))
            }
        })
        .collect()
}

pub fn show(c: &Card, json: bool) -> Result<()> {
    if json {
        return print_json(c);
    }
    println!("{}（カードID {}）", c.name, c.id);
    println!("  分類: {}", c.category.label());
    if let Some(k) = &c.kind {
        println!("  種類: {}", vocab::label(vocab::KINDS, k));
    }
    println!("  エキスパンション: {}", c.set_and_number());
    if let Some(r) = &c.rarity {
        println!("  レアリティ: {r}");
    }
    if !c.regulations.is_empty() {
        let labels: Vec<&str> = c
            .regulations
            .iter()
            .map(|r| vocab::label(vocab::REGULATIONS, r))
            .collect();
        println!("  レギュレーション: {}", labels.join("、"));
    }
    if let Some(p) = &c.pokemon {
        println!(
            "  タイプ: {}  進化段階: {}  HP: {}",
            vocab::label(vocab::TYPES, &p.ptype),
            p.stage,
            p.hp
        );
        if p.dex > 0 {
            println!("  図鑑番号: {}", p.dex);
        }
        for n in &p.notes {
            println!("  {n}");
        }
        for a in &p.abilities {
            println!("  {}: {}", a.section.as_deref().unwrap_or("特性"), a.name);
            indent_text(&a.text);
        }
        for a in &p.attacks {
            let cost = a.cost.as_deref().map(cost_label).unwrap_or_default();
            let head = [cost.as_str(), a.name.as_str(), a.damage.as_str()]
                .iter()
                .filter(|s| !s.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" ");
            println!("  {}: {head}", a.section.as_deref().unwrap_or("ワザ"));
            indent_text(&a.text);
        }
        if let Some(r) = p.retreat {
            let wr = |w: &Option<ptcg_core::WeakResist>| match w {
                Some(w) => format!("{}{}", vocab::label(vocab::TYPES, &w.ptype), w.value),
                None => "なし".to_string(),
            };
            println!(
                "  弱点: {}  抵抗力: {}  にげる: {r}",
                wr(&p.weakness),
                wr(&p.resistance)
            );
        }
    }
    for t in &c.texts {
        indent_text(t);
    }
    let role_labels = |codes: &[&str]| {
        codes
            .iter()
            .map(|r| vocab::label(roles::ROLES, r))
            .collect::<Vec<_>>()
            .join("、")
    };
    if !c.roles.is_empty() {
        println!("  役割: {}", role_labels(&c.roles));
    }
    if !c.attack_roles.is_empty() {
        println!("  ワザの役割: {}", role_labels(&c.attack_roles));
    }
    for r in &c.rules {
        println!("  特別なルール: {r}");
    }
    if let Some(i) = &c.illustrator {
        println!("  イラストレーター: {i}");
    }
    println!("  画像: {}", c.image_url);
    println!("  詳細: {}", c.page_url);
    Ok(())
}

pub fn values(index: &CardIndex, field: ValueField, json: bool) -> Result<()> {
    let list = index.values(field);
    if json {
        return print_json(&list);
    }
    for v in &list {
        let desc = match (&v.label, v.cards, v.official) {
            (Some(l), Some(n), _) => format!("{l}（{n} 枚）"),
            (Some(l), None, _) => l.clone(),
            (None, Some(n), Some(o)) => format!("{n} 枚（公式の枚数 {o}）"),
            (None, Some(n), None) => format!("{n} 枚"),
            _ => String::new(),
        };
        println!("{}\t{desc}", v.value);
    }
    Ok(())
}

pub fn info(index: &CardIndex, json: bool) -> Result<()> {
    let i = index.info();
    if json {
        return print_json(&i);
    }
    let or_none = |s: &str| {
        if s.is_empty() {
            "未取得".to_string()
        } else {
            s.to_string()
        }
    };
    println!("索引の作成日: {}", i.built);
    println!("効果文の取得日: {}", or_none(&i.texts_built));
    println!(
        "レギュレーションの取得日: {}",
        or_none(&i.regulations_built)
    );
    println!(
        "カード: {} 枚（詳細のあるポケモン {} 枚、効果文のあるカード {} 枚、レギュレーションで使えるカード {} 枚）",
        i.cards, i.pokemon_with_detail, i.cards_with_text, i.cards_with_regulation
    );
    println!("エキスパンション: {} 種類", i.sets);
    Ok(())
}
