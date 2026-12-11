//! デッキのテキストの読み込みと、ルールの検証。

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use serde::Serialize;

use crate::card::{Card, Category};
use crate::index::CardIndex;
use crate::search::{CardNumber, SearchQuery, Sort};
use crate::{roles, vocab};

pub const DECK_SIZE: u32 = 60;
pub const MAX_SAME_NAME: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ResolvedBy {
    Id,
    Number,
    Name,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeckEntry {
    pub card_id: u32,
    pub count: u32,
    pub resolved_by: ResolvedBy,
    pub line: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Deck {
    pub entries: Vec<DeckEntry>,
    pub warnings: Vec<String>,
}

impl Deck {
    pub fn total(&self) -> u32 {
        self.entries.iter().map(|e| e.count).sum()
    }

    pub fn counts(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.entries.iter().map(|e| (e.card_id, e.count))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line_no: usize,
    pub line: String,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} 行目「{}」: {}",
            self.line_no, self.line, self.message
        )
    }
}

/// デッキの読み込みエラーを、CLI と MCP で共通の文面にまとめる。
pub fn format_parse_errors(errors: &[ParseError]) -> String {
    let mut s = String::from("デッキを読み込めませんでした:");
    for e in errors {
        s.push_str("\n  ");
        s.push_str(&e.to_string());
    }
    s
}

/// 枚数の語なら、その数を返す（`4`、`×4`、`4枚`、`x4` など）。
fn count_word(w: &str) -> Option<u32> {
    let is_x = |c: char| matches!(c, 'x' | 'X' | '×');
    let s = w.trim_start_matches(is_x);
    let s = s.strip_suffix('枚').unwrap_or(s);
    let s = s.trim_end_matches(is_x);
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// 行をカードの指定と枚数に分ける。
pub fn split_count(line: &str) -> (String, u32) {
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.len() >= 2 {
        if let Some(n) = count_word(words[words.len() - 1]) {
            return (words[..words.len() - 1].join(" "), n);
        }
        if let Some(n) = count_word(words[0]) {
            return (words[1..].join(" "), n);
        }
    }
    for ch in ['×', 'x', 'X'] {
        if let Some((left, right)) = line.rsplit_once(ch) {
            let left = left.trim();
            if let Some(n) = count_word(right.trim())
                && !left.is_empty()
            {
                return (left.to_string(), n);
            }
        }
    }
    (line.trim().to_string(), 1)
}

/// 名寄せの注意と所持カードの照合で使う、効果の署名。
pub fn effect_signature(card: &Card) -> String {
    let mut s = String::new();
    if card.category == Category::Pokemon
        && let Some(p) = &card.pokemon
    {
        s.push_str(&format!("{}|{}|", p.hp, p.stage));
        for a in &p.abilities {
            s.push_str(&format!("{}:{};", a.name, a.text));
        }
        for a in &p.attacks {
            let cost = a.cost.as_ref().map(|c| c.join(",")).unwrap_or_default();
            s.push_str(&format!("{}:{}:{}:{};", a.name, cost, a.damage, a.text));
        }
    }
    s.push_str(&card.texts.join("|"));
    s.push_str(&card.rules.join("|"));
    s
}

#[derive(Debug, Clone, Serialize)]
pub struct DeckSummary {
    pub total: u32,
    pub pokemon: u32,
    pub basic_pokemon: u32,
    pub trainer: u32,
    pub energy: u32,
}

/// デッキの中の、1 つの役割を持つカードの枚数。
#[derive(Debug, Clone, Serialize)]
pub struct RoleCount {
    pub role: String,
    pub label: String,
    /// その役割を持つカードの合計枚数。
    pub count: u32,
    /// `名前×枚数` の一覧。
    pub cards: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckedEntry {
    pub id: u32,
    pub name: String,
    pub count: u32,
    pub set: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    pub category: Category,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    pub legal: bool,
    pub resolved_by: ResolvedBy,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attack_roles: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeckCheck {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub regulation: Option<String>,
    pub summary: DeckSummary,
    pub errors: Vec<Issue>,
    pub warnings: Vec<String>,
    /// 役割の内訳（トレーナーズ・エネルギーの効果文と特性から判定したもの。ワザの役割は数えない）。
    pub roles: Vec<RoleCount>,
    pub cards: Vec<CheckedEntry>,
}

fn issue(code: &str, message: String) -> Issue {
    Issue {
        code: code.to_string(),
        message,
    }
}

impl CardIndex {
    /// デッキのテキストを読み込む。名前の解決には `regulation` で使える版を優先する。
    pub fn parse_deck(
        &self,
        text: &str,
        regulation: Option<&str>,
    ) -> Result<Deck, Vec<ParseError>> {
        let mut deck = Deck::default();
        let mut errors = Vec::new();
        for (i, raw) in text.lines().enumerate() {
            let line = match raw.find(" #") {
                Some(p) => &raw[..p],
                None => raw,
            }
            .trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let err = |message: String| ParseError {
                line_no: i + 1,
                line: line.to_string(),
                message,
            };
            let (spec, count) = split_count(line);
            if count == 0 {
                errors.push(err("枚数が 0 です".to_string()));
                continue;
            }
            match self.resolve_spec(&spec, regulation, &mut deck.warnings) {
                Ok((card_id, resolved_by)) => {
                    if let Some(e) = deck.entries.iter_mut().find(|e| e.card_id == card_id) {
                        e.count += count;
                    } else {
                        deck.entries.push(DeckEntry {
                            card_id,
                            count,
                            resolved_by,
                            line: line.to_string(),
                        });
                    }
                }
                Err(m) => errors.push(err(m)),
            }
        }
        if errors.is_empty() {
            Ok(deck)
        } else {
            Err(errors)
        }
    }

    fn resolve_spec(
        &self,
        spec: &str,
        regulation: Option<&str>,
        warnings: &mut Vec<String>,
    ) -> Result<(u32, ResolvedBy), String> {
        let spec = spec.trim();

        // カードID
        if let Some(rest) = spec
            .strip_prefix("id:")
            .or_else(|| spec.strip_prefix("ID:"))
        {
            let id: u32 = rest
                .trim()
                .parse()
                .map_err(|_| format!("カードID「{rest}」を読めません"))?;
            if self.get(id).is_none() {
                return Err(format!("カードID {id} は索引にありません"));
            }
            return Ok((id, ResolvedBy::Id));
        }

        // カード番号（スラッシュを含むときだけ）
        if (spec.contains('/') || spec.contains('／'))
            && let Some(number) = CardNumber::parse(spec)
        {
            let q = SearchQuery {
                number: Some(number),
                sort: Sort::Newest,
                ..Default::default()
            };
            let r = self.search(&q);
            return match r.cards.as_slice() {
                [] => Err(format!("カード番号「{spec}」のカードが見つかりません")),
                [c] => Ok((c.id, ResolvedBy::Number)),
                [first, ..] => Err(format!(
                    "カード番号「{spec}」に当てはまるカードが {} 枚あります。エキスパンション記号を付けてください（例: {} {}）",
                    r.total,
                    first.set,
                    first.number.as_deref().unwrap_or("")
                )),
            };
        }

        // 名前
        let candidates = self.find_by_exact_name(spec);
        if candidates.is_empty() {
            let q = SearchQuery {
                name: Some(spec.to_string()),
                sort: Sort::Newest,
                limit: 50,
                ..Default::default()
            };
            let mut names: Vec<&str> = Vec::new();
            for c in self.search(&q).cards {
                if !names.contains(&c.name.as_str()) {
                    names.push(&c.name);
                }
            }
            names.truncate(5);
            return Err(if names.is_empty() {
                format!("「{spec}」という名前のカードが見つかりません")
            } else {
                format!(
                    "「{spec}」という名前のカードが見つかりません。候補: {}",
                    names.join("、")
                )
            });
        }
        let chosen = regulation
            .and_then(|r| {
                candidates
                    .iter()
                    .find(|c| c.regulations.iter().any(|x| x == r))
            })
            .unwrap_or(&candidates[0]);
        let kinds: HashSet<String> = candidates.iter().map(|c| effect_signature(c)).collect();
        if kinds.len() >= 2 && !chosen.is_basic_energy() {
            let w = format!(
                "「{spec}」には効果の違うカードが {} 種類あります。カードID {}（{}）として扱いました。違う場合は id:カードID かカード番号で指定してください",
                kinds.len(),
                chosen.id,
                chosen.set_and_number()
            );
            if !warnings.contains(&w) {
                warnings.push(w);
            }
        }
        Ok((chosen.id, ResolvedBy::Name))
    }

    /// デッキのルールを検証する。`regulation` が `None` ならレギュレーションは確かめない。
    pub fn check_deck(&self, deck: &Deck, regulation: Option<&str>) -> DeckCheck {
        let mut summary = DeckSummary {
            total: 0,
            pokemon: 0,
            basic_pokemon: 0,
            trainer: 0,
            energy: 0,
        };
        let mut cards = Vec::new();
        let mut by_name: BTreeMap<&str, u32> = BTreeMap::new();
        let mut aces: Vec<String> = Vec::new();
        let mut ace_count = 0;
        let mut radiants: Vec<String> = Vec::new();
        let mut radiant_count = 0;
        let mut illegal: Vec<String> = Vec::new();

        for e in &deck.entries {
            let Some(c) = self.get(e.card_id) else {
                continue;
            };
            summary.total += e.count;
            match c.category {
                Category::Pokemon => summary.pokemon += e.count,
                Category::Trainer => summary.trainer += e.count,
                Category::Energy => summary.energy += e.count,
            }
            if c.is_basic_pokemon() {
                summary.basic_pokemon += e.count;
            }
            if !c.is_basic_energy() {
                *by_name.entry(&c.name).or_default() += e.count;
            }
            if matches!(c.kind.as_deref(), Some("ace" | "eace")) {
                ace_count += e.count;
                aces.push(format!("{}×{}", c.name, e.count));
            }
            if c.name.starts_with("かがやく") {
                radiant_count += e.count;
                radiants.push(format!("{}×{}", c.name, e.count));
            }
            let legal = regulation.is_none_or(|r| c.regulations.iter().any(|x| x == r));
            if !legal {
                illegal.push(format!("{}（{}）", c.name, c.set_and_number()));
            }
            cards.push(CheckedEntry {
                id: c.id,
                name: c.name.clone(),
                count: e.count,
                set: c.set.clone(),
                number: c.number.clone(),
                category: c.category,
                kind: c.kind.clone(),
                stage: c.pokemon.as_ref().map(|p| p.stage.clone()),
                legal,
                resolved_by: e.resolved_by,
                roles: c.roles.clone(),
                attack_roles: c.attack_roles.clone(),
            });
        }

        let mut errors = Vec::new();
        if summary.total != DECK_SIZE {
            errors.push(issue(
                "deck_size",
                format!(
                    "デッキは 60 枚ちょうどにします（今は {} 枚）",
                    summary.total
                ),
            ));
        }
        for (name, n) in &by_name {
            if *n > MAX_SAME_NAME {
                errors.push(issue(
                    "same_name",
                    format!("同じ名前のカードは 4 枚までです: {name}（{n} 枚）"),
                ));
            }
        }
        if ace_count > 1 {
            errors.push(issue(
                "ace_spec",
                format!("ACE SPEC はデッキに 1 枚までです: {}", aces.join("、")),
            ));
        }
        if radiant_count > 1 {
            errors.push(issue(
                "radiant",
                format!(
                    "かがやくポケモンはデッキに 1 枚までです: {}",
                    radiants.join("、")
                ),
            ));
        }
        if summary.basic_pokemon == 0 {
            errors.push(issue(
                "no_basic",
                "たねポケモンを 1 枚以上入れます".to_string(),
            ));
        }
        if let Some(r) = regulation
            && !illegal.is_empty()
        {
            errors.push(issue(
                "regulation",
                format!(
                    "{}で使えないカードがあります: {}",
                    vocab::label(vocab::REGULATIONS, r),
                    illegal.join("、")
                ),
            ));
        }

        let roles = roles::ROLES
            .iter()
            .filter_map(|(code, label)| {
                let with: Vec<&CheckedEntry> =
                    cards.iter().filter(|e| e.roles.contains(code)).collect();
                (!with.is_empty()).then(|| RoleCount {
                    role: code.to_string(),
                    label: label.to_string(),
                    count: with.iter().map(|e| e.count).sum(),
                    cards: with
                        .iter()
                        .map(|e| format!("{}×{}", e.name, e.count))
                        .collect(),
                })
            })
            .collect();

        DeckCheck {
            ok: errors.is_empty(),
            regulation: regulation.map(str::to_string),
            summary,
            errors,
            warnings: deck.warnings.clone(),
            roles,
            cards,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const INDEX: &str = r#"{
      "v": 1, "built": "2026-11-26", "source": "www.pokemon-card.com",
      "imgBase": "https://img/",
      "sets": {"SV1": 100, "SV2": 80},
      "dex": {"25": "ピカチュウ", "26": "ライチュウ", "6": "リザードン"},
      "cards": [
        [1, "ピカチュウ", "SV1", "000001_P_PIKACHU.jpg"],
        [2, "ピカチュウ", "SV2", "000002_P_PIKACHU.jpg"],
        [3, "ナンジャモ", "SV1", "000003_T_NANJAMO.jpg"],
        [4, "ナンジャモ", "SV2", "000004_T_NANJAMO.jpg"],
        [5, "マスターボール", "SV2", "000005_T_MASTERBALL.jpg"],
        [6, "プライムキャッチャー", "SV2", "000006_T_PRIME.jpg"],
        [7, "かがやくリザードン", "SV2", "000007_P_KAGAYAKU.jpg"],
        [8, "基本雷エネルギー", "ENE", "000008_E_KAMINARI.jpg"],
        [9, "ライチュウ", "SV2", "000009_P_RAICHU.jpg"]
      ],
      "det": {
        "1": ["electric", "たね", 60, 25, "001/100", [], [["でんきショック", "20"]]],
        "2": ["electric", "たね", 70, 25, "010/080", [], [["10まんボルト", "90"]]],
        "7": ["fire", "たね", 160, 6, "020/080", ["もえつきる"], [["かがやくほのお", "250"]]],
        "9": ["electric", "1進化", 120, 26, "030/080", [], [["サンダー", "140"]]]
      },
      "rar": {"C": [1, 2], "U": [3, 4], "ACE": [5, 6]},
      "tk": {"ace": [5, 6], "sp": [3, 4], "tr": [5, 6]}
    }"#;

    const TEXTS: &str = r#"{
      "v": 1, "built": "2026-12-10",
      "cards": {
        "3": {"number": "050/100", "texts": ["おたがいのプレイヤーは、それぞれ手札をすべて山札の下にもどす。"]},
        "4": {"number": "040/080", "texts": ["おたがいのプレイヤーは、それぞれ手札をすべて山札の下にもどす。"]},
        "5": {"number": "050/080", "texts": ["自分の山札から好きなポケモンを1枚選び、手札に加える。"]},
        "6": {"number": "060/080", "texts": ["相手のベンチポケモンを1匹選び、バトルポケモンと入れ替える。"]}
      }
    }"#;

    const REGS: &str = r#"{"built": "2026-12-10", "standard": [1, 4, 5, 6, 7, 8, 9], "extra": [1, 2, 3, 4, 5, 6, 7, 8, 9], "hall": [1, 2, 3, 4, 5, 6, 7, 8, 9]}"#;

    pub(crate) fn index() -> CardIndex {
        CardIndex::from_sources(INDEX, Some(TEXTS), Some(REGS)).unwrap()
    }

    fn codes(c: &DeckCheck) -> Vec<&str> {
        c.errors.iter().map(|e| e.code.as_str()).collect()
    }

    #[test]
    fn split_count_formats() {
        let s = |l: &str| {
            let (a, n) = split_count(l);
            (a, n)
        };
        assert_eq!(s("ピカチュウ 2"), ("ピカチュウ".into(), 2));
        assert_eq!(s("2 ピカチュウ"), ("ピカチュウ".into(), 2));
        assert_eq!(s("ボスの指令 ×2"), ("ボスの指令".into(), 2));
        assert_eq!(s("ボスの指令×2"), ("ボスの指令".into(), 2));
        assert_eq!(s("基本雷エネルギー 10枚"), ("基本雷エネルギー".into(), 10));
        assert_eq!(s("SV9 012/100 2"), ("SV9 012/100".into(), 2));
        assert_eq!(s("ナンジャモ"), ("ナンジャモ".into(), 1));
        assert_eq!(s("ピカチュウex"), ("ピカチュウex".into(), 1));
    }

    #[test]
    fn parse_by_name_id_and_number_and_merge_lines() {
        let idx = index();
        let deck = idx
            .parse_deck(
                "# コメント\nナンジャモ 2\nナンジャモ×1\nid:9 2 # ライチュウ\nSV2 030/080 1\n050/100 1\n",
                Some("standard"),
            )
            .unwrap();
        let got: Vec<(u32, u32, ResolvedBy)> = deck
            .entries
            .iter()
            .map(|e| (e.card_id, e.count, e.resolved_by))
            .collect();
        assert_eq!(
            got,
            vec![
                (4, 3, ResolvedBy::Name),
                (9, 3, ResolvedBy::Id),
                (3, 1, ResolvedBy::Number)
            ]
        );
        assert_eq!(deck.entries[0].line, "ナンジャモ 2");
        assert_eq!(deck.total(), 7);
    }

    #[test]
    fn name_with_different_effects_warns_and_prefers_legal() {
        let idx = index();
        let deck = idx
            .parse_deck("ピカチュウ 2\nピカチュウ 1\nナンジャモ 1", Some("standard"))
            .unwrap();
        assert_eq!(deck.entries[0].card_id, 1);
        assert_eq!(deck.entries[0].count, 3);
        assert_eq!(deck.warnings.len(), 1);
        assert!(deck.warnings[0].contains("効果の違うカードが 2 種類"));
        assert!(deck.warnings[0].contains("カードID 1（SV1 001/100）"));
        // レギュレーションを指定しなければ最も新しい版
        let deck = idx.parse_deck("ピカチュウ 1", None).unwrap();
        assert_eq!(deck.entries[0].card_id, 2);
    }

    #[test]
    fn unknown_name_suggests_candidates() {
        let idx = index();
        let errs = idx
            .parse_deck("ピカチュ 1\nナンジャモ 0", None)
            .unwrap_err();
        assert_eq!(errs.len(), 2);
        assert_eq!(
            errs[0].to_string(),
            "1 行目「ピカチュ 1」: 「ピカチュ」という名前のカードが見つかりません。候補: ピカチュウ"
        );
        assert_eq!(errs[1].message, "枚数が 0 です");
        assert!(format_parse_errors(&errs).starts_with("デッキを読み込めませんでした:\n  1 行目"));
        let errs = idx.parse_deck("id:abc 1\nid:99 1", None).unwrap_err();
        assert_eq!(errs[0].message, "カードID「abc」を読めません");
        assert_eq!(errs[1].message, "カードID 99 は索引にありません");
    }

    #[test]
    fn check_finds_all_rule_violations() {
        let idx = index();
        let deck = idx
            .parse_deck(
                "id:1 3\nid:2 2\nかがやくリザードン 2\nマスターボール 1\nプライムキャッチャー 1\nナンジャモ 4\n基本雷エネルギー 30",
                Some("standard"),
            )
            .unwrap();
        let c = idx.check_deck(&deck, Some("standard"));
        assert!(!c.ok);
        assert_eq!(
            codes(&c),
            vec![
                "deck_size",
                "same_name",
                "ace_spec",
                "radiant",
                "regulation"
            ]
        );
        assert_eq!(c.summary.total, 43);
        assert_eq!(c.summary.basic_pokemon, 7);
        assert_eq!(
            c.errors[1].message,
            "同じ名前のカードは 4 枚までです: ピカチュウ（5 枚）"
        );
        assert_eq!(
            c.errors[4].message,
            "スタンダードで使えないカードがあります: ピカチュウ（SV2 010/080）"
        );
        assert!(!c.cards[1].legal);
    }

    #[test]
    fn valid_deck_passes() {
        let idx = index();
        let deck = idx
            .parse_deck(
                "id:1 4\nナンジャモ 4\nマスターボール 1\nかがやくリザードン 1\nライチュウ 4\n基本雷エネルギー 46",
                Some("standard"),
            )
            .unwrap();
        let c = idx.check_deck(&deck, Some("standard"));
        assert!(c.ok, "{:?}", c.errors);
        let deck = idx
            .parse_deck("ナンジャモ 4\n基本雷エネルギー 56", Some("standard"))
            .unwrap();
        assert_eq!(
            codes(&idx.check_deck(&deck, Some("standard"))),
            vec!["no_basic"]
        );
    }
}
