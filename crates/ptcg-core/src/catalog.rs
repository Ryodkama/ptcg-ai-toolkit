//! データの情報と、検索条件に指定できる値の一覧。CLI と MCP で共有する。

use std::collections::HashMap;

use serde::Serialize;

use crate::card::Category;
use crate::index::CardIndex;
use crate::{roles, vocab};

#[derive(Debug, Clone, Serialize)]
pub struct IndexInfo {
    pub built: String,
    pub texts_built: String,
    pub regulations_built: String,
    pub cards: usize,
    pub pokemon_with_detail: usize,
    pub cards_with_text: usize,
    pub cards_with_regulation: usize,
    pub sets: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueField {
    Category,
    Type,
    Stage,
    Kind,
    Rarity,
    Regulation,
    Set,
    Role,
}

impl ValueField {
    pub const ALL: [ValueField; 8] = [
        ValueField::Category,
        ValueField::Type,
        ValueField::Stage,
        ValueField::Kind,
        ValueField::Rarity,
        ValueField::Regulation,
        ValueField::Set,
        ValueField::Role,
    ];

    pub fn code(self) -> &'static str {
        match self {
            ValueField::Category => "category",
            ValueField::Type => "type",
            ValueField::Stage => "stage",
            ValueField::Kind => "kind",
            ValueField::Rarity => "rarity",
            ValueField::Regulation => "regulation",
            ValueField::Set => "set",
            ValueField::Role => "role",
        }
    }

    pub fn parse(s: &str) -> Option<ValueField> {
        ValueField::ALL.into_iter().find(|f| f.code() == s)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ValueEntry {
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cards: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub official: Option<u32>,
}

fn labeled(table: vocab::Table) -> Vec<ValueEntry> {
    table
        .iter()
        .map(|(code, label)| ValueEntry {
            value: code.to_string(),
            label: Some(label.to_string()),
            cards: None,
            official: None,
        })
        .collect()
}

/// 枚数の多い順（同数は値の辞書順）に並べる。空文字は除く。
fn counted<'a>(values: impl Iterator<Item = &'a str>) -> Vec<ValueEntry> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for v in values.filter(|v| !v.is_empty()) {
        *counts.entry(v).or_default() += 1;
    }
    let mut list: Vec<(&str, usize)> = counts.into_iter().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    list.into_iter()
        .map(|(v, n)| ValueEntry {
            value: v.to_string(),
            label: None,
            cards: Some(n),
            official: None,
        })
        .collect()
}

impl CardIndex {
    pub fn info(&self) -> IndexInfo {
        IndexInfo {
            built: self.built.clone(),
            texts_built: self.texts_built.clone(),
            regulations_built: self.regulations_built.clone(),
            cards: self.cards.len(),
            pokemon_with_detail: self.cards.iter().filter(|c| c.pokemon.is_some()).count(),
            cards_with_text: self
                .cards
                .iter()
                .filter(|c| {
                    c.illustrator.is_some()
                        || !c.texts.is_empty()
                        || c.pokemon
                            .as_ref()
                            .is_some_and(|p| p.attacks.iter().any(|a| a.cost.is_some()))
                })
                .count(),
            cards_with_regulation: self
                .cards
                .iter()
                .filter(|c| !c.regulations.is_empty())
                .count(),
            sets: self.sets.len(),
        }
    }

    pub fn values(&self, field: ValueField) -> Vec<ValueEntry> {
        match field {
            ValueField::Category => [Category::Pokemon, Category::Trainer, Category::Energy]
                .into_iter()
                .map(|c| ValueEntry {
                    value: c.code().to_string(),
                    label: Some(c.label().to_string()),
                    cards: None,
                    official: None,
                })
                .collect(),
            ValueField::Type => labeled(vocab::TYPES),
            ValueField::Kind => labeled(vocab::KINDS),
            ValueField::Regulation => labeled(vocab::REGULATIONS),
            ValueField::Stage => counted(
                self.cards
                    .iter()
                    .filter_map(|c| c.pokemon.as_ref().map(|p| p.stage.as_str())),
            ),
            ValueField::Rarity => counted(self.cards.iter().filter_map(|c| c.rarity.as_deref())),
            ValueField::Role => roles::ROLES
                .iter()
                .map(|(code, label)| ValueEntry {
                    value: code.to_string(),
                    label: Some(label.to_string()),
                    cards: Some(
                        self.cards
                            .iter()
                            .filter(|c| c.roles.contains(code) || c.attack_roles.contains(code))
                            .count(),
                    ),
                    official: None,
                })
                .collect(),
            ValueField::Set => self
                .sets
                .iter()
                .map(|s| ValueEntry {
                    value: s.code.clone(),
                    label: None,
                    cards: Some(s.cards),
                    official: Some(s.official),
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::tests::index;

    #[test]
    fn values_and_info() {
        let idx = index();
        let cat = idx.values(ValueField::Category);
        assert_eq!(cat[0].value, "pokemon");
        assert_eq!(cat[0].label.as_deref(), Some("ポケモン"));
        let stage = idx.values(ValueField::Stage);
        assert_eq!(stage[0].value, "たね");
        assert_eq!(stage[0].cards, Some(3));
        let info = idx.info();
        assert_eq!(info.cards, 9);
        assert_eq!(info.cards_with_regulation, 9);
        let json = serde_json::to_string(&idx.values(ValueField::Set)[0]).unwrap();
        assert_eq!(json, r#"{"value":"SV1","cards":2,"official":100}"#);
    }
}
