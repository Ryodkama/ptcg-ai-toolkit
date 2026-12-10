//! 引きの確率（超幾何分布）。u128 の整数で厳密に計算し、最後の割り算だけ f64 で行う。

use std::fmt;

use serde::Serialize;

use crate::deck::Deck;
use crate::index::CardIndex;

pub const OPENING_HAND: u32 = 7;
pub const PRIZES: u32 = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OddsError(pub String);

impl fmt::Display for OddsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for OddsError {}

pub fn binom(n: u32, k: u32) -> u128 {
    if k > n {
        return 0;
    }
    let k = k.min(n - k);
    let mut r: u128 = 1;
    for i in 0..k {
        r = r * (n - i) as u128 / (i + 1) as u128;
    }
    r
}

/// `population` 枚の山札に `copies` 枚あるカードを、`draws` 枚引いて `at_least` 枚以上引く確率。
pub fn prob_at_least(
    population: u32,
    copies: u32,
    draws: u32,
    at_least: u32,
) -> Result<f64, OddsError> {
    if population == 0 {
        return Err(OddsError("山札の枚数は 1 枚以上にしてください".into()));
    }
    if copies > population {
        return Err(OddsError(format!(
            "目的のカードの枚数（{copies}）が山札の枚数（{population}）より多いです"
        )));
    }
    if draws > population {
        return Err(OddsError(format!(
            "引く枚数（{draws}）が山札の枚数（{population}）より多いです"
        )));
    }
    let upper = copies.min(draws);
    if at_least > upper {
        return Ok(0.0);
    }
    let num: u128 = (at_least..=upper)
        .map(|x| binom(copies, x) * binom(population - copies, draws - x))
        .sum();
    Ok(num as f64 / binom(population, draws) as f64)
}

fn prob_none(population: u32, excluded: u32, draws: u32) -> f64 {
    binom(population - excluded, draws) as f64 / binom(population, draws) as f64
}

/// 初手 7 枚にたねポケモンが無い確率。
pub fn mulligan_rate(deck_size: u32, basics: u32) -> f64 {
    prob_none(deck_size, basics, OPENING_HAND)
}

/// マリガンしなかったときに、目的のカードが初手に 1 枚以上ある確率。
pub fn opening_hand_given_no_mulligan(
    deck_size: u32,
    basics: u32,
    target: u32,
    target_basic: u32,
) -> f64 {
    let p0 = |k: u32| prob_none(deck_size, k, OPENING_HAND);
    let union = target + basics - target_basic;
    let both = 1.0 - p0(target) - p0(basics) + p0(union);
    let no_mulligan = 1.0 - p0(basics);
    if no_mulligan == 0.0 {
        0.0
    } else {
        both / no_mulligan
    }
}

/// 目的のカードがすべてサイドの 6 枚に入る確率。
pub fn all_prized(deck_size: u32, copies: u32) -> f64 {
    if copies == 0 || copies > PRIZES {
        return 0.0;
    }
    binom(deck_size - copies, PRIZES - copies) as f64 / binom(deck_size, PRIZES) as f64
}

#[derive(Debug, Clone, Serialize)]
pub struct CardOdds {
    pub name: String,
    pub count: u32,
    pub in_opening_hand: f64,
    pub within_seen: f64,
    pub all_prized: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeckOdds {
    pub deck_size: u32,
    pub basic_pokemon: u32,
    pub mulligan_rate: f64,
    pub seen: u32,
    pub cards: Vec<CardOdds>,
}

impl CardIndex {
    pub fn deck_odds(&self, deck: &Deck, seen: u32) -> Result<DeckOdds, OddsError> {
        let size = deck.total();
        if size < OPENING_HAND {
            return Err(OddsError(format!(
                "デッキが {size} 枚です。初手の確率を計算するには 7 枚以上必要です"
            )));
        }
        if seen > size {
            return Err(OddsError(format!(
                "見る枚数（{seen}）がデッキの枚数（{size}）より多いです"
            )));
        }
        // (名前, 枚数, たねの枚数) を名前が最初に出てきた順に
        let mut groups: Vec<(String, u32, u32)> = Vec::new();
        let mut basics = 0;
        for (id, count) in deck.counts() {
            let Some(c) = self.get(id) else { continue };
            let basic = if c.is_basic_pokemon() { count } else { 0 };
            basics += basic;
            match groups.iter_mut().find(|g| g.0 == c.name) {
                Some(g) => {
                    g.1 += count;
                    g.2 += basic;
                }
                None => groups.push((c.name.clone(), count, basic)),
            }
        }
        let cards = groups
            .into_iter()
            .map(|(name, count, basic)| CardOdds {
                in_opening_hand: opening_hand_given_no_mulligan(size, basics, count, basic),
                within_seen: prob_at_least(size, count, seen, 1).unwrap_or(0.0),
                all_prized: all_prized(size, count),
                name,
                count,
            })
            .collect();
        Ok(DeckOdds {
            deck_size: size,
            basic_pokemon: basics,
            mulligan_rate: mulligan_rate(size, basics),
            seen,
            cards,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn binom_values() {
        assert_eq!(binom(5, 2), 10);
        assert_eq!(binom(60, 7), 386206920);
        assert_eq!(binom(60, 30), 118264581564861424);
        assert_eq!(binom(3, 5), 0);
    }

    #[test]
    fn at_least_matches_hand_calculation() {
        let p = prob_at_least(60, 4, 7, 1).unwrap();
        let hand = 1.0 - binom(56, 7) as f64 / binom(60, 7) as f64;
        assert!(close(p, hand));
        assert!(close(p, 0.399500));
        assert_eq!(prob_at_least(60, 4, 7, 0).unwrap(), 1.0);
        assert!(prob_at_least(0, 0, 0, 1).is_err());
        assert_eq!(
            prob_at_least(60, 61, 7, 1).unwrap_err().to_string(),
            "目的のカードの枚数（61）が山札の枚数（60）より多いです"
        );
        assert!(prob_at_least(60, 4, 61, 1).is_err());
    }

    #[test]
    fn mulligan_and_prizes() {
        assert!(close(mulligan_rate(60, 10), 0.258629));
        assert!(close(all_prized(60, 1), 0.1));
        assert_eq!(all_prized(60, 7), 0.0);
    }

    #[test]
    fn opening_hand_conditional() {
        assert!(close(
            opening_hand_given_no_mulligan(60, 10, 4, 4),
            0.538866
        ));
        assert!(close(
            opening_hand_given_no_mulligan(60, 10, 4, 0),
            0.376952
        ));
        assert!(close(
            opening_hand_given_no_mulligan(60, 60, 4, 4),
            prob_at_least(60, 4, 7, 1).unwrap()
        ));
    }

    #[test]
    fn deck_odds_groups_by_name() {
        let idx = crate::deck::tests::index();
        let deck = idx
            .parse_deck("id:1 2\nid:2 2\nナンジャモ 4\n基本雷エネルギー 52", None)
            .unwrap();
        let o = idx.deck_odds(&deck, 8).unwrap();
        assert_eq!(o.deck_size, 60);
        assert_eq!(o.basic_pokemon, 4);
        assert_eq!(o.cards[0].name, "ピカチュウ");
        assert_eq!(o.cards[0].count, 4);
        assert!(close(o.cards[0].in_opening_hand, 1.0));
        assert!(close(
            o.cards[1].within_seen,
            prob_at_least(60, 4, 8, 1).unwrap()
        ));
        assert!(idx.deck_odds(&deck, 61).is_err());
        let small = idx.parse_deck("ナンジャモ 4", None).unwrap();
        assert_eq!(
            idx.deck_odds(&small, 1).unwrap_err().to_string(),
            "デッキが 4 枚です。初手の確率を計算するには 7 枚以上必要です"
        );
    }
}
