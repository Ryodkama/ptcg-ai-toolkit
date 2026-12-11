//! カードの型。

use serde::Serialize;

use crate::text;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Pokemon,
    Trainer,
    Energy,
}

impl Category {
    /// `pokemon` / `p` / `ポケモン` などを受け付ける。
    pub fn parse(s: &str) -> Option<Category> {
        match s.trim().to_lowercase().as_str() {
            "pokemon" | "p" | "ポケモン" => Some(Category::Pokemon),
            "trainer" | "t" | "トレーナーズ" => Some(Category::Trainer),
            "energy" | "e" | "エネルギー" => Some(Category::Energy),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Category::Pokemon => "ポケモン",
            Category::Trainer => "トレーナーズ",
            Category::Energy => "エネルギー",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Category::Pokemon => "pokemon",
            Category::Trainer => "trainer",
            Category::Energy => "energy",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Card {
    pub id: u32,
    pub name: String,
    pub set: String,
    pub category: Category,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub regulations: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub illustrator: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pokemon: Option<PokemonInfo>,
    /// 役割（`roles::ROLES` のコード）。トレーナーズ・エネルギーの効果文と特性から判定する。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<&'static str>,
    /// ワザの効果文から判定した役割。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attack_roles: Vec<&'static str>,
    pub image_url: String,
    pub page_url: String,
    /// ACE SPEC で上書きする前の種類。
    #[serde(skip)]
    pub base_kind: Option<String>,
    #[serde(skip)]
    pub(crate) name_key: String,
    #[serde(skip)]
    pub(crate) text_key: String,
    #[serde(skip)]
    pub(crate) number_parts: Option<(u32, u32)>,
}

impl Card {
    /// 基本エネルギー（大分類がエネルギーで種類が無い）か。
    pub fn is_basic_energy(&self) -> bool {
        self.category == Category::Energy && self.kind.is_none()
    }

    /// たねポケモンか。
    pub fn is_basic_pokemon(&self) -> bool {
        self.pokemon.as_ref().is_some_and(|p| p.stage == "たね")
    }

    /// `記号 番号`（番号が無ければ記号だけ）。
    pub fn set_and_number(&self) -> String {
        match &self.number {
            Some(n) => format!("{} {}", self.set, n),
            None => self.set.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PokemonInfo {
    #[serde(rename = "type")]
    pub ptype: String,
    pub stage: String,
    pub hp: u32,
    pub dex: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dex_from_name: Vec<u32>,
    pub abilities: Vec<Ability>,
    pub attacks: Vec<Attack>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weakness: Option<WeakResist>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resistance: Option<WeakResist>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retreat: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl PokemonInfo {
    pub fn has_dex(&self, n: u32) -> bool {
        self.dex == n || self.dex_from_name.contains(&n)
    }

    pub fn max_damage(&self) -> Option<u32> {
        self.attacks.iter().filter_map(Attack::damage_value).max()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Ability {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Attack {
    pub name: String,
    /// `None` はコストが分からない（効果文が未取得）、`Some(vec![])` はコスト 0 個。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost: Option<Vec<String>>,
    pub damage: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

impl Attack {
    pub fn damage_value(&self) -> Option<u32> {
        text::leading_number(&self.damage)
    }

    /// `plus` を除いたコストの数。
    pub fn cost_count(&self) -> Option<u32> {
        self.cost
            .as_ref()
            .map(|c| c.iter().filter(|x| x.as_str() != "plus").count() as u32)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WeakResist {
    #[serde(rename = "type")]
    pub ptype: String,
    pub value: String,
}
