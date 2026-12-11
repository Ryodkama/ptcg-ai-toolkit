//! deck・odds・collection のコマンド。

use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use ptcg_core::{CardIndex, Collection, Deck, DeckCheck, format_parse_errors, odds, vocab};
use serde_json::json;

use crate::output::print_json;
use crate::{CollectionCmd, OddsArgs, browser};

/// ファイルか、`-` なら標準入力を読む。
fn read_input(file: &str) -> Result<String> {
    if file == "-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s)?;
        Ok(s)
    } else {
        std::fs::read_to_string(file).with_context(|| format!("{file} を読めませんでした"))
    }
}

fn parse(index: &CardIndex, text: &str, regulation: Option<&str>) -> Result<Deck> {
    index
        .parse_deck(text, regulation)
        .map_err(|e| anyhow!(format_parse_errors(&e)))
}

fn regulation_arg(r: &str) -> Result<Option<&'static str>> {
    if r == "any" {
        return Ok(None);
    }
    vocab::resolve(vocab::REGULATIONS, r)
        .map(Some)
        .ok_or_else(|| {
            anyhow!("レギュレーション {r} は使えません（standard / extra / hall / any）")
        })
}

fn print_check(c: &DeckCheck) {
    let s = &c.summary;
    println!(
        "{} 枚（ポケモン {}（たね {}）、トレーナーズ {}、エネルギー {}）",
        s.total, s.pokemon, s.basic_pokemon, s.trainer, s.energy
    );
    if c.ok {
        println!("ルール違反はありません");
    }
    for e in &c.errors {
        println!("× {}", e.message);
    }
    for w in &c.warnings {
        println!("注意: {w}");
    }
    if !c.roles.is_empty() {
        println!("役割の内訳（トレーナーズ・エネルギーと特性。ワザは数えない）:");
        for r in &c.roles {
            println!("  {} {} 枚: {}", r.label, r.count, r.cards.join("、"));
        }
    }
}

pub fn check(index: &CardIndex, file: &str, regulation: &str, json: bool) -> Result<()> {
    let reg = regulation_arg(regulation)?;
    let deck = parse(index, &read_input(file)?, reg)?;
    let c = index.check_deck(&deck, reg);
    if json {
        print_json(&c)?;
    } else {
        print_check(&c);
    }
    if !c.ok {
        std::process::exit(1);
    }
    Ok(())
}

pub fn import(index: &CardIndex, code: &str, output: Option<&str>) -> Result<()> {
    let text = ptcg_web::fetch_deck(index, code)?;
    match output {
        None => print!("{text}"),
        Some(path) => {
            std::fs::write(path, &text).with_context(|| format!("{path} に書けませんでした"))?;
            println!("書き出しました: {path}");
        }
    }
    Ok(())
}

pub fn register(index: &CardIndex, file: &str, open: bool, json: bool) -> Result<()> {
    let deck = parse(index, &read_input(file)?, Some("standard"))?;
    let check = index.check_deck(&deck, Some("standard"));
    let code = ptcg_web::register_deck(index, &deck)?;
    let edit = ptcg_web::edit_url(&code);
    let view = ptcg_web::view_url(&code);
    if json {
        print_json(&json!({"check": check, "code": code, "edit_url": edit, "view_url": view}))?;
    } else {
        println!("デッキコード: {code}");
        println!("編集画面: {edit}");
        println!("表示: {view}");
        for e in &check.errors {
            println!("注意（ルール違反）: {}", e.message);
        }
    }
    if open {
        browser::open(&edit)?;
    }
    Ok(())
}

pub fn open(code: &str) -> Result<()> {
    let code = code.trim();
    if !ptcg_web::is_deck_code(code) {
        bail!("デッキコード {code} の形が正しくありません（例: J8xxc4-ouPvXp-D8GYxx）");
    }
    let url = ptcg_web::edit_url(code);
    println!("開きます: {url}");
    browser::open(&url)
}

fn pct(p: f64) -> String {
    format!("{:.1}%", p * 100.0)
}

pub fn deck_odds(index: &CardIndex, file: &str, seen: u32, json: bool) -> Result<()> {
    let deck = parse(index, &read_input(file)?, None)?;
    let o = index.deck_odds(&deck, seen)?;
    if json {
        return print_json(&o);
    }
    println!(
        "{} 枚、たねポケモン {} 枚、マリガン率 {}",
        o.deck_size,
        o.basic_pokemon,
        pct(o.mulligan_rate)
    );
    println!(
        "枚数  初手に引ける  {}枚目までに引ける  すべてサイド落ち  カード",
        o.seen
    );
    for c in &o.cards {
        println!(
            "{:>4}  {:>12}  {:>18}  {:>16}  {}",
            c.count,
            pct(c.in_opening_hand),
            pct(c.within_seen),
            pct(c.all_prized),
            c.name
        );
    }
    println!("（初手に引ける確率は、マリガンしなかった場合のもの）");
    Ok(())
}

pub fn odds(a: &OddsArgs) -> Result<()> {
    let p = odds::prob_at_least(a.deck_size, a.copies, a.draw, a.at_least)?;
    if a.json {
        return print_json(&json!({
            "at_least": a.at_least,
            "copies": a.copies,
            "deck_size": a.deck_size,
            "draw": a.draw,
            "probability": p,
        }));
    }
    println!(
        "{} 枚の山札に {} 枚あるカードを、{} 枚引いて {} 枚以上引ける確率: {}",
        a.deck_size,
        a.copies,
        a.draw,
        a.at_least,
        pct(p)
    );
    Ok(())
}

fn save(col: &Collection, path: &Path) -> Result<()> {
    col.save(path)
        .with_context(|| format!("{} に保存できませんでした", path.display()))?;
    println!("保存しました: {}（全 {} 枚）", path.display(), col.total());
    Ok(())
}

pub fn collection(index: &CardIndex, cmd: CollectionCmd) -> Result<()> {
    let path = Collection::default_path().ok_or_else(|| {
        anyhow!("所持カードの保存先が分かりません。環境変数 PTCG_COLLECTION でファイルを指定してください")
    })?;
    if let CollectionCmd::Path = cmd {
        println!("{}", path.display());
        return Ok(());
    }
    let mut col = Collection::load(&path)
        .with_context(|| format!("{} を読めませんでした", path.display()))?;
    match cmd {
        CollectionCmd::Add { entries } => {
            col.add(&parse(index, &entries.join("\n"), None)?);
            save(&col, &path)
        }
        CollectionCmd::Remove { entries } => {
            col.remove(&parse(index, &entries.join("\n"), None)?);
            save(&col, &path)
        }
        CollectionCmd::Import { file } => {
            col.add(&parse(index, &read_input(&file)?, None)?);
            save(&col, &path)
        }
        CollectionCmd::List { json } => {
            let known: Vec<_> = col
                .cards
                .iter()
                .filter_map(|(id, n)| index.get(*id).map(|c| (c, *n)))
                .collect();
            let total: u32 = known.iter().map(|(_, n)| n).sum();
            let unknown = col.cards.len() - known.len();
            if json {
                let cards: Vec<_> = known
                    .iter()
                    .map(|(c, n)| {
                        json!({"count": n, "id": c.id, "name": c.name, "number": c.number, "set": c.set})
                    })
                    .collect();
                return print_json(
                    &json!({"cards": cards, "total": total, "unknown_ids": unknown}),
                );
            }
            for (c, n) in &known {
                println!(
                    "{:>6}  {} {}  {}  ×{n}",
                    c.id,
                    c.set,
                    c.number.as_deref().unwrap_or(""),
                    c.name
                );
            }
            println!("--- 全 {total} 枚（{} 種類）", known.len());
            if unknown > 0 {
                println!(
                    "    索引に無いカードID が {unknown} 件あります（データが古いか、ファイルを直接編集した可能性があります）"
                );
            }
            Ok(())
        }
        CollectionCmd::Missing { file, json } => {
            let deck = parse(index, &read_input(&file)?, None)?;
            let r = index.missing_for_deck(&col, &deck);
            if json {
                return print_json(&r);
            }
            if r.cards.is_empty() {
                println!("デッキのカードはすべて揃っています");
                return Ok(());
            }
            for s in &r.cards {
                println!(
                    "{}  あと {} 枚（必要 {}、所持 {}、カードID {}）",
                    s.name, s.missing, s.need, s.have, s.id
                );
            }
            println!("--- 足りないカードは合わせて {} 枚", r.missing_total);
            Ok(())
        }
        CollectionCmd::Path => unreachable!(),
    }
}
