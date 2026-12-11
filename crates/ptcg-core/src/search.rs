//! カードの検索。

use crate::card::{Card, Category};
use crate::index::CardIndex;
use crate::text::normalize;

/// カード番号の指定（`139/108`、`SV9 12`、`SV9-012/100` など）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardNumber {
    /// 正規化（小文字）したエキスパンション記号。
    pub set: Option<String>,
    pub num: u32,
    pub total: Option<u32>,
}

impl CardNumber {
    pub fn parse(input: &str) -> Option<CardNumber> {
        let s = normalize(input);
        let s = s.trim();
        let (set, rest) = if let Some((a, b)) = s.split_once(char::is_whitespace) {
            (Some(a.to_string()), b.trim())
        } else if let Some((a, b)) = s.rsplit_once('-')
            && b.starts_with(|c: char| c.is_ascii_digit())
        {
            (Some(a.to_string()), b)
        } else {
            (None, s)
        };
        let (num, total) = match rest.split_once('/') {
            Some((a, b)) => (a, Some(b.trim().parse::<u32>().ok()?)),
            None => (rest, None),
        };
        let num = num.trim().parse::<u32>().ok()?;
        Some(CardNumber { set, num, total })
    }

    pub fn matches(&self, card: &Card) -> bool {
        let Some((num, total)) = card.number_parts else {
            return false;
        };
        num == self.num
            && self.total.is_none_or(|t| t == total)
            && self
                .set
                .as_ref()
                .is_none_or(|s| s.eq_ignore_ascii_case(&card.set))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Newest,
    Oldest,
    Hp,
    Damage,
}

impl Sort {
    pub fn parse(s: &str) -> Option<Sort> {
        match s {
            "newest" => Some(Sort::Newest),
            "oldest" => Some(Sort::Oldest),
            "hp" => Some(Sort::Hp),
            "damage" => Some(Sort::Damage),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    // カード全体
    pub name: Option<String>,
    pub text: Option<String>,
    pub category: Option<Category>,
    pub kind: Option<String>,
    pub set: Option<String>,
    pub number: Option<CardNumber>,
    pub rarity: Vec<String>,
    pub regulation: Option<String>,
    pub illustrator: Option<String>,
    /// 役割のコード（`roles::ROLES`）。すべてを持つカード。特性・トレーナーズの役割とワザの役割のどちらでもよい。
    pub roles: Vec<String>,
    // ポケモン
    pub ptype: Option<String>,
    pub stage: Option<String>,
    pub hp_min: Option<u32>,
    pub hp_max: Option<u32>,
    pub dex: Option<u32>,
    pub weakness: Option<String>,
    pub resistance: Option<String>,
    pub retreat_max: Option<u32>,
    pub ability: Option<String>,
    pub has_ability: Option<bool>,
    // ワザ
    pub attack: Option<String>,
    pub damage_min: Option<u32>,
    pub cost_max: Option<u32>,
    // 並びと範囲
    pub sort: Sort,
    /// 0 なら上限なし。
    pub limit: usize,
    pub offset: usize,
}

#[derive(Debug)]
pub struct SearchResult<'a> {
    pub total: usize,
    pub cards: Vec<&'a Card>,
}

/// 部分一致に使う文字列を 1 回だけ正規化したもの。
struct Prepared<'q> {
    q: &'q SearchQuery,
    name: Option<String>,
    text: Option<String>,
    illustrator: Option<String>,
    ability: Option<String>,
    attack: Option<String>,
}

impl<'q> Prepared<'q> {
    fn new(q: &'q SearchQuery) -> Self {
        let n = |s: &Option<String>| s.as_deref().map(normalize);
        Prepared {
            q,
            name: n(&q.name),
            text: n(&q.text),
            illustrator: n(&q.illustrator),
            ability: n(&q.ability),
            attack: n(&q.attack),
        }
    }

    fn wants_pokemon(&self) -> bool {
        let q = self.q;
        q.ptype.is_some()
            || q.stage.is_some()
            || q.hp_min.is_some()
            || q.hp_max.is_some()
            || q.dex.is_some()
            || q.weakness.is_some()
            || q.resistance.is_some()
            || q.retreat_max.is_some()
            || q.ability.is_some()
            || q.has_ability.is_some()
            || self.wants_attack()
    }

    fn wants_attack(&self) -> bool {
        self.q.attack.is_some() || self.q.damage_min.is_some() || self.q.cost_max.is_some()
    }

    fn matches(&self, card: &Card) -> bool {
        let q = self.q;
        if let Some(s) = &self.name
            && !card.name_key.contains(s.as_str())
        {
            return false;
        }
        if let Some(s) = &self.text
            && !card.text_key.contains(s.as_str())
        {
            return false;
        }
        if q.category.is_some_and(|c| c != card.category) {
            return false;
        }
        if let Some(k) = &q.kind
            && card.kind.as_ref() != Some(k)
        {
            return false;
        }
        if let Some(s) = &q.set
            && !s.eq_ignore_ascii_case(&card.set)
        {
            return false;
        }
        if let Some(n) = &q.number
            && !n.matches(card)
        {
            return false;
        }
        if !q.rarity.is_empty() {
            let Some(r) = &card.rarity else { return false };
            if !q.rarity.iter().any(|x| x.eq_ignore_ascii_case(r)) {
                return false;
            }
        }
        if let Some(r) = &q.regulation
            && !card.regulations.contains(r)
        {
            return false;
        }
        if let Some(s) = &self.illustrator {
            let Some(il) = &card.illustrator else {
                return false;
            };
            if !normalize(il).contains(s.as_str()) {
                return false;
            }
        }

        if !q
            .roles
            .iter()
            .all(|r| card.roles.contains(&r.as_str()) || card.attack_roles.contains(&r.as_str()))
        {
            return false;
        }

        if !self.wants_pokemon() {
            return true;
        }
        let Some(p) = &card.pokemon else {
            return false;
        };
        if let Some(t) = &q.ptype
            && &p.ptype != t
        {
            return false;
        }
        if let Some(s) = &q.stage
            && &p.stage != s
        {
            return false;
        }
        if q.hp_min.is_some_and(|m| p.hp < m) || q.hp_max.is_some_and(|m| p.hp > m) {
            return false;
        }
        if q.dex.is_some_and(|d| !p.has_dex(d)) {
            return false;
        }
        if let Some(t) = &q.weakness
            && p.weakness.as_ref().is_none_or(|w| &w.ptype != t)
        {
            return false;
        }
        if let Some(t) = &q.resistance
            && p.resistance.as_ref().is_none_or(|w| &w.ptype != t)
        {
            return false;
        }
        if let Some(m) = q.retreat_max
            && p.retreat.is_none_or(|r| r > m)
        {
            return false;
        }
        match q.has_ability {
            Some(true) if p.abilities.is_empty() => return false,
            Some(false) if !p.abilities.is_empty() => return false,
            _ => {}
        }
        if let Some(s) = &self.ability
            && !p
                .abilities
                .iter()
                .any(|a| normalize(&a.name).contains(s.as_str()))
        {
            return false;
        }
        if self.wants_attack() {
            let ok = p.attacks.iter().any(|a| {
                self.attack
                    .as_ref()
                    .is_none_or(|s| normalize(&a.name).contains(s.as_str()))
                    && q.damage_min
                        .is_none_or(|m| a.damage_value().is_some_and(|d| d >= m))
                    && q.cost_max
                        .is_none_or(|m| a.cost_count().is_some_and(|n| n <= m))
            });
            if !ok {
                return false;
            }
        }
        true
    }
}

impl SearchQuery {
    /// 1 枚だけを判定する。
    pub fn matches(&self, card: &Card) -> bool {
        Prepared::new(self).matches(card)
    }
}

impl CardIndex {
    pub fn search(&self, q: &SearchQuery) -> SearchResult<'_> {
        let prepared = Prepared::new(q);
        let mut cards: Vec<&Card> = self.cards.iter().filter(|c| prepared.matches(c)).collect();
        match q.sort {
            Sort::Oldest => {}
            Sort::Newest => cards.reverse(),
            Sort::Hp => cards.sort_by(|a, b| {
                let hp = |c: &Card| c.pokemon.as_ref().map_or(0, |p| p.hp);
                hp(b).cmp(&hp(a)).then(b.id.cmp(&a.id))
            }),
            Sort::Damage => cards.sort_by(|a, b| {
                let dmg = |c: &Card| c.pokemon.as_ref().and_then(|p| p.max_damage()).unwrap_or(0);
                dmg(b).cmp(&dmg(a)).then(b.id.cmp(&a.id))
            }),
        }
        let total = cards.len();
        let iter = cards.into_iter().skip(q.offset);
        let cards = if q.limit == 0 {
            iter.collect()
        } else {
            iter.take(q.limit).collect()
        };
        SearchResult { total, cards }
    }

    /// 名前（正規化して完全一致）のカードを新しい順に返す。
    pub fn find_by_exact_name(&self, spec: &str) -> Vec<&Card> {
        let key = normalize(spec.trim());
        self.cards
            .iter()
            .rev()
            .filter(|c| c.name_key == key)
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const INDEX: &str = r#"{
      "v": 1, "built": "2026-11-26", "source": "www.pokemon-card.com",
      "imgBase": "https://img/",
      "sets": {"SV1": 100, "SV2": 80},
      "dex": {"6": "リザードン", "25": "ピカチュウ", "643": "レシラム"},
      "cards": [
        [1, "ピカチュウ", "SV1", "000001_P_PIKACHU.jpg"],
        [2, "カメックス", "SV1", "000002_P_KAMEX.jpg"],
        [3, "博士の研究", "SV2", "000003_T_HAKASE.jpg"],
        [4, "ピカチュウex", "SV2", "000004_P_PIKACHUEX.jpg"],
        [5, "基本雷エネルギー", "ENE", "000005_E_KAMINARI.jpg"],
        [6, "レシラム&amp;リザードンGX", "SM10", "000006_P_RESHIRAMU.jpg"]
      ],
      "det": {
        "1": ["electric", "たね", 60, 25, "", [], [["でんきショック", "20"]]],
        "2": ["water", "2進化", 180, 9, "", ["げきりゅうポンプ"], [["ハイドロポンプ", "120"]]],
        "4": ["electric", "たね", 200, 0, "", ["ゆうかんなこころ"], [["ちょっとでんき", "30"], ["トパーズボルト", "300"]]],
        "6": ["fire", "たね", 270, 0, "", [], [["ダブルブレイズ", "200+"]]]
      },
      "rar": {"C": [1], "RR": [2, 4], "U": [3]},
      "tk": {"sp": [3]}
    }"#;

    pub(crate) const TEXTS: &str = r#"{
      "v": 1, "built": "2026-12-10",
      "cards": {
        "1": {"number": "001/100", "illustrator": "Mitsuhiro Arita / nishida",
              "weakness": {"type": "fighting", "value": "×2"}, "resistance": null, "retreat": 1,
              "attacks": [{"name": "でんきショック", "text": "コインを1回投げオモテなら、相手のバトルポケモンをマヒにする。", "cost": ["electric"], "damage": "20"}]},
        "2": {"number": "002/100", "illustrator": "kawayoo",
              "weakness": {"type": "electric", "value": "×2"}, "resistance": null, "retreat": 3,
              "abilities": [{"name": "げきりゅうポンプ", "text": "自分の番に1回使える。"}],
              "attacks": [{"name": "ハイドロポンプ", "text": "", "cost": ["water", "none"], "damage": "120"}]},
        "3": {"number": "010/080", "illustrator": "Naoki Saito",
              "texts": ["自分の手札をすべて山札にもどして切る。その後、山札を7枚引く。"]},
        "4": {"number": "020/080", "illustrator": "PLANETA",
              "weakness": {"type": "water", "value": "×2"}, "resistance": null, "retreat": 1,
              "abilities": [{"name": "ゆうかんなこころ", "text": "このポケモンは強い。"}],
              "attacks": [{"name": "ちょっとでんき", "text": "", "cost": ["electric"], "damage": "30"},
                          {"name": "トパーズボルト", "text": "", "cost": ["grass", "electric", "metal"], "damage": "300"}],
              "rules": ["ポケモンexがきぜつしたとき、相手はサイドを2枚とる。"]}
      }
    }"#;

    pub(crate) const REGS: &str = r#"{"built": "2026-12-10", "standard": [2, 3, 4], "extra": [1, 2, 3, 4, 5], "hall": [1, 2, 3, 4, 5, 6]}"#;

    pub(crate) fn index() -> CardIndex {
        CardIndex::from_sources(INDEX, Some(TEXTS), Some(REGS)).unwrap()
    }

    fn ids(idx: &CardIndex, q: SearchQuery) -> Vec<u32> {
        idx.search(&q).cards.iter().map(|c| c.id).collect()
    }

    #[test]
    fn name_matches_hiragana_newest_first() {
        let idx = index();
        let q = SearchQuery {
            name: Some("ぴかちゅう".into()),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![4, 1]);
    }

    #[test]
    fn name_html_entity_is_unescaped() {
        let idx = index();
        assert_eq!(idx.get(6).unwrap().name, "レシラム&リザードンGX");
        let q = SearchQuery {
            name: Some("&リザードン".into()),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![6]);
    }

    #[test]
    fn combines_type_and_hp() {
        let idx = index();
        let q = SearchQuery {
            ptype: Some("electric".into()),
            hp_min: Some(100),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![4]);
    }

    #[test]
    fn pokemon_conditions_exclude_trainers() {
        let idx = index();
        let q = SearchQuery {
            hp_max: Some(1000),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![6, 4, 2, 1]);
    }

    #[test]
    fn has_ability_and_damage() {
        let idx = index();
        let q = SearchQuery {
            has_ability: Some(true),
            damage_min: Some(200),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![4]);
        let q = SearchQuery {
            has_ability: Some(false),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![6, 1]);
    }

    #[test]
    fn kind_rarity_and_category() {
        let idx = index();
        let q = SearchQuery {
            kind: Some("sp".into()),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![3]);
        let q = SearchQuery {
            rarity: vec!["rr".into()],
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![4, 2]);
        let q = SearchQuery {
            category: Some(Category::Energy),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![5]);
    }

    #[test]
    fn full_text_search_covers_attacks_rules_and_trainers() {
        let idx = index();
        for (text, want) in [
            ("まひ", vec![1]),
            ("サイドを2枚", vec![4]),
            ("手札をすべて山札に", vec![3]),
        ] {
            let q = SearchQuery {
                text: Some(text.into()),
                ..Default::default()
            };
            assert_eq!(ids(&idx, q), want, "{text}");
        }
    }

    #[test]
    fn attack_conditions_apply_to_the_same_attack() {
        let idx = index();
        let q = SearchQuery {
            cost_max: Some(2),
            damage_min: Some(100),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![2]);
        let q = SearchQuery {
            cost_max: Some(1),
            damage_min: Some(100),
            ..Default::default()
        };
        assert!(ids(&idx, q).is_empty());
        // 6 は効果文が無くコストが分からないので一致しない
        let q = SearchQuery {
            cost_max: Some(10),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![4, 2, 1]);
    }

    #[test]
    fn weakness_retreat_regulation_illustrator() {
        let idx = index();
        let q = SearchQuery {
            weakness: Some("water".into()),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![4]);
        let q = SearchQuery {
            retreat_max: Some(1),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![4, 1]);
        let q = SearchQuery {
            regulation: Some("standard".into()),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![4, 3, 2]);
        let q = SearchQuery {
            illustrator: Some("nishida".into()),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![1]);
    }

    #[test]
    fn dex_matches_official_and_inferred() {
        let idx = index();
        let q = SearchQuery {
            dex: Some(25),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![4, 1]);
        assert_eq!(
            idx.get(6).unwrap().pokemon.as_ref().unwrap().dex_from_name,
            vec![6, 643]
        );
    }

    #[test]
    fn card_number_parse() {
        let p = CardNumber::parse;
        let n = |set: Option<&str>, num, total| CardNumber {
            set: set.map(str::to_string),
            num,
            total,
        };
        assert_eq!(p("139/108"), Some(n(None, 139, Some(108))));
        assert_eq!(p("１３９／１０８"), Some(n(None, 139, Some(108))));
        assert_eq!(p("SV9 12"), Some(n(Some("sv9"), 12, None)));
        assert_eq!(p("SV9-012/100"), Some(n(Some("sv9"), 12, Some(100))));
        assert_eq!(p("S8a-P-005"), Some(n(Some("s8a-p"), 5, None)));
        assert_eq!(p("12"), Some(n(None, 12, None)));
        assert_eq!(p("SV9"), None);

        let idx = index();
        let q = SearchQuery {
            number: p("sv2 20"),
            ..Default::default()
        };
        assert_eq!(ids(&idx, q), vec![4]);
        let q = SearchQuery {
            number: p("020/100"),
            ..Default::default()
        };
        assert!(ids(&idx, q).is_empty());
    }

    #[test]
    fn sort_and_paging() {
        let idx = index();
        let all = |sort| SearchQuery {
            sort,
            ..Default::default()
        };
        assert_eq!(ids(&idx, all(Sort::Oldest)), vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(ids(&idx, all(Sort::Newest)), vec![6, 5, 4, 3, 2, 1]);
        assert_eq!(ids(&idx, all(Sort::Hp)), vec![6, 4, 2, 1, 5, 3]);
        assert_eq!(ids(&idx, all(Sort::Damage)), vec![4, 6, 2, 1, 5, 3]);
        let q = SearchQuery {
            offset: 2,
            limit: 3,
            ..Default::default()
        };
        let r = idx.search(&q);
        assert_eq!(r.total, 6);
        assert_eq!(
            r.cards.iter().map(|c| c.id).collect::<Vec<_>>(),
            vec![4, 3, 2]
        );
    }

    #[test]
    fn get_by_id_and_sets() {
        let idx = index();
        assert_eq!(idx.get(3).unwrap().name, "博士の研究");
        assert!(idx.get(99).is_none());
        let sets: Vec<(&str, u32, usize)> = idx
            .sets
            .iter()
            .map(|s| (s.code.as_str(), s.official, s.cards))
            .collect();
        assert_eq!(
            sets,
            vec![
                ("SV1", 100, 2),
                ("SV2", 80, 2),
                ("ENE", 0, 1),
                ("SM10", 0, 1)
            ]
        );
    }
}
