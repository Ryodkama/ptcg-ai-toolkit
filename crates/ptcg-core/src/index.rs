//! 埋め込んだデータの読み込みと索引の組み立て。

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::card::{Ability, Attack, Card, Category, PokemonInfo, WeakResist};
use crate::dexname::DexNames;
use crate::roles;
use crate::text::{clean_name, normalize};

macro_rules! data_file {
    ($name:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/", $name))
    };
}

static EMBEDDED_INDEX: &str = data_file!("pkhof-cards.json");
static EMBEDDED_TEXTS: &str = data_file!("card-texts.json");
static EMBEDDED_REGULATIONS: &str = data_file!("regulations.json");

const PAGE_BASE: &str = "https://www.pokemon-card.com/card-search/details.php/card/";

/// 複数の種類に入るカードの種類を決める優先順（先が高い）。
const KIND_PRIORITY: &[&str] = &["ace", "eace", "sp", "st", "tool", "tr", "esp"];

#[derive(Debug, Clone, Serialize)]
pub struct SetInfo {
    pub code: String,
    pub official: u32,
    pub cards: usize,
}

#[derive(Debug, Clone)]
pub struct CardIndex {
    pub built: String,
    pub texts_built: String,
    pub regulations_built: String,
    pub cards: Vec<Card>,
    pub sets: Vec<SetInfo>,
    pub dex: HashMap<u32, String>,
}

// ---- 読み込み用の型 ----

/// `[タイプ, 進化段階, HP, 図鑑番号, カード番号, [特性名...], [[ワザ名, ダメージ]...]]`
type RawDet = (
    String,
    String,
    u32,
    u32,
    String,
    Vec<String>,
    Vec<(String, String)>,
);

#[derive(Deserialize)]
struct RawIndex {
    #[serde(default)]
    built: String,
    #[serde(rename = "imgBase", default)]
    img_base: String,
    #[serde(default)]
    sets: HashMap<String, u32>,
    #[serde(default)]
    dex: HashMap<String, String>,
    cards: Vec<(u32, String, String, String)>,
    #[serde(default)]
    det: HashMap<String, RawDet>,
    #[serde(default)]
    rar: BTreeMap<String, Vec<u32>>,
    #[serde(default)]
    tk: BTreeMap<String, Vec<u32>>,
    /// 公式の検索に出てこない別の刷り（ミラー版など）→ 代表のカードID。
    #[serde(default)]
    alt: BTreeMap<String, u32>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawTexts {
    built: String,
    cards: HashMap<String, RawText>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawText {
    number: Option<String>,
    illustrator: Option<String>,
    weakness: Option<RawWeakResist>,
    resistance: Option<RawWeakResist>,
    retreat: Option<u32>,
    notes: Vec<String>,
    abilities: Vec<RawItem>,
    attacks: Vec<RawItem>,
    rules: Vec<String>,
    texts: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawItem {
    name: String,
    text: String,
    cost: Vec<String>,
    damage: String,
    section: Option<String>,
}

#[derive(Deserialize)]
struct RawWeakResist {
    #[serde(rename = "type")]
    ptype: String,
    value: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawRegulations {
    built: String,
    standard: Vec<u32>,
    extra: Vec<u32>,
    hall: Vec<u32>,
}

fn kind_rank(kind: &str) -> usize {
    KIND_PRIORITY
        .iter()
        .position(|k| *k == kind)
        .unwrap_or(KIND_PRIORITY.len())
}

/// `tk` から、カードごとに最も優先順位の高い種類を決める。
fn pick_kinds<'a>(tk: &'a BTreeMap<String, Vec<u32>>, skip: &[&str]) -> HashMap<u32, &'a str> {
    let mut map: HashMap<u32, &str> = HashMap::new();
    for (kind, ids) in tk {
        if skip.contains(&kind.as_str()) {
            continue;
        }
        for id in ids {
            match map.get(id) {
                Some(cur) if kind_rank(cur) <= kind_rank(kind) => {}
                _ => {
                    map.insert(*id, kind.as_str());
                }
            }
        }
    }
    map
}

fn is_empty_det(d: &RawDet) -> bool {
    d.0.is_empty() && d.2 == 0
}

fn weak_resist(w: &Option<RawWeakResist>) -> Option<WeakResist> {
    w.as_ref().map(|w| WeakResist {
        ptype: w.ptype.clone(),
        value: w.value.clone(),
    })
}

fn to_pokemon_info(det: &RawDet, text: Option<&RawText>) -> PokemonInfo {
    let from_text = text.filter(|t| !t.abilities.is_empty() || !t.attacks.is_empty());
    let (abilities, attacks) = match from_text {
        Some(t) => (
            t.abilities
                .iter()
                .map(|a| Ability {
                    name: a.name.clone(),
                    text: a.text.clone(),
                    section: a.section.clone(),
                })
                .collect(),
            t.attacks
                .iter()
                .map(|a| Attack {
                    name: a.name.clone(),
                    cost: Some(a.cost.clone()),
                    damage: a.damage.clone(),
                    text: a.text.clone(),
                    section: a.section.clone(),
                })
                .collect(),
        ),
        None => (
            det.5
                .iter()
                .map(|name| Ability {
                    name: name.clone(),
                    text: String::new(),
                    section: None,
                })
                .collect(),
            det.6
                .iter()
                .map(|(name, damage)| Attack {
                    name: name.clone(),
                    cost: None,
                    damage: damage.clone(),
                    text: String::new(),
                    section: None,
                })
                .collect(),
        ),
    };
    PokemonInfo {
        ptype: det.0.clone(),
        stage: det.1.clone(),
        hp: det.2,
        dex: det.3,
        dex_from_name: Vec::new(),
        abilities,
        attacks,
        weakness: text.and_then(|t| weak_resist(&t.weakness)),
        resistance: text.and_then(|t| weak_resist(&t.resistance)),
        retreat: text.and_then(|t| t.retreat),
        notes: text.map(|t| t.notes.clone()).unwrap_or_default(),
    }
}

fn parse_number_parts(number: &str) -> Option<(u32, u32)> {
    let (a, b) = number.split_once('/')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

fn build_text_key(pokemon: Option<&PokemonInfo>, rules: &[String], texts: &[String]) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if let Some(p) = pokemon {
        parts.extend(p.notes.iter().map(String::as_str));
        for a in &p.abilities {
            parts.push(&a.name);
            parts.push(&a.text);
        }
        for a in &p.attacks {
            parts.push(&a.name);
            parts.push(&a.text);
        }
    }
    parts.extend(rules.iter().map(String::as_str));
    parts.extend(texts.iter().map(String::as_str));
    normalize(&parts.join("\n"))
}

impl CardIndex {
    /// 埋め込んだ 3 つの JSON から読み込む。
    pub fn embedded() -> Result<CardIndex, serde_json::Error> {
        CardIndex::from_sources(
            EMBEDDED_INDEX,
            Some(EMBEDDED_TEXTS),
            Some(EMBEDDED_REGULATIONS),
        )
    }

    /// 索引だけから読み込む（効果文・レギュレーションは無し）。
    pub fn from_json(index: &str) -> Result<CardIndex, serde_json::Error> {
        CardIndex::from_sources(index, None, None)
    }

    pub fn from_sources(
        index: &str,
        texts: Option<&str>,
        regulations: Option<&str>,
    ) -> Result<CardIndex, serde_json::Error> {
        let raw: RawIndex = serde_json::from_str(index)?;
        let texts: RawTexts = match texts {
            Some(s) => serde_json::from_str(s)?,
            None => RawTexts::default(),
        };
        let regs: RawRegulations = match regulations {
            Some(s) => serde_json::from_str(s)?,
            None => RawRegulations::default(),
        };

        // 1. レアリティ
        let mut rarity: HashMap<u32, &str> = HashMap::new();
        for (r, ids) in &raw.rar {
            for id in ids {
                rarity.insert(*id, r.as_str());
            }
        }

        // 2. 種類と元の種類
        let mut kinds = pick_kinds(&raw.tk, &[]);
        let mut base_kinds = pick_kinds(&raw.tk, &["ace", "eace"]);

        // 3. 図鑑
        let dex: HashMap<u32, String> = raw
            .dex
            .iter()
            .filter_map(|(k, v)| k.parse::<u32>().ok().map(|n| (n, v.clone())))
            .collect();
        let dex_names = DexNames::new(dex.iter().map(|(n, s)| (*n, s.as_str())));

        // 4. レギュレーション
        let mut reg_map: HashMap<u32, Vec<String>> = HashMap::new();
        for (code, ids) in [
            ("standard", &regs.standard),
            ("extra", &regs.extra),
            ("hall", &regs.hall),
        ] {
            for id in ids {
                reg_map.entry(*id).or_default().push(code.to_string());
            }
        }

        // 別の刷りは、レアリティ・種類・レギュレーションを代表のカードから引き継ぐ
        // （公式の検索に出てこないので、検索から作る rar・tk・レギュレーションに入らないため）
        for (alt, rep) in &raw.alt {
            let Ok(alt) = alt.parse::<u32>() else {
                continue;
            };
            if let Some(r) = rarity.get(rep).copied() {
                rarity.entry(alt).or_insert(r);
            }
            if let Some(k) = kinds.get(rep).copied() {
                kinds.entry(alt).or_insert(k);
            }
            if let Some(k) = base_kinds.get(rep).copied() {
                base_kinds.entry(alt).or_insert(k);
            }
            if let Some(r) = reg_map.get(rep).cloned() {
                reg_map.entry(alt).or_insert(r);
            }
        }

        // 5. カードごと
        let mut cards = Vec::with_capacity(raw.cards.len());
        let mut set_order: Vec<String> = Vec::new();
        let mut set_counts: HashMap<String, usize> = HashMap::new();
        for (id, name, set, file) in &raw.cards {
            let id = *id;
            let key = id.to_string();
            let name = clean_name(name);
            let det = raw.det.get(&key).filter(|d| !is_empty_det(d));
            let category = if file.contains("_T_") {
                Category::Trainer
            } else if file.contains("_E_") || (det.is_none() && name.ends_with("エネルギー")) {
                // 画像ファイル名が _P_ の基本エネルギーは、詳細が無く名前がエネルギーで終わる
                Category::Energy
            } else {
                Category::Pokemon
            };
            let text = texts.cards.get(&key);
            let pokemon = match (category, det) {
                (Category::Pokemon, Some(d)) => {
                    let mut info = to_pokemon_info(d, text);
                    if info.dex == 0 {
                        info.dex_from_name = dex_names.infer(&name);
                    }
                    Some(info)
                }
                _ => None,
            };
            let number = text
                .and_then(|t| t.number.clone())
                .filter(|n| !n.is_empty())
                .or_else(|| det.map(|d| d.4.clone()).filter(|n| !n.is_empty()));
            let number_parts = number.as_deref().and_then(parse_number_parts);
            let rules = text.map(|t| t.rules.clone()).unwrap_or_default();
            let card_texts = text.map(|t| t.texts.clone()).unwrap_or_default();
            let text_key = build_text_key(pokemon.as_ref(), &rules, &card_texts);
            let abilities = pokemon.iter().flat_map(|p| &p.abilities);
            let roles = roles::classify_all(
                card_texts
                    .iter()
                    .map(String::as_str)
                    .chain(abilities.map(|a| a.text.as_str())),
            );
            let attack_roles = roles::classify_all(
                pokemon
                    .iter()
                    .flat_map(|p| &p.attacks)
                    .map(|a| a.text.as_str()),
            );

            if !set_counts.contains_key(set) {
                set_order.push(set.clone());
            }
            *set_counts.entry(set.clone()).or_default() += 1;

            cards.push(Card {
                id,
                name_key: normalize(&name),
                name,
                set: set.clone(),
                category,
                number,
                rarity: rarity.get(&id).map(|s| s.to_string()),
                kind: kinds.get(&id).map(|s| s.to_string()),
                regulations: reg_map.remove(&id).unwrap_or_default(),
                texts: card_texts,
                rules,
                illustrator: text.and_then(|t| t.illustrator.clone()),
                pokemon,
                roles,
                attack_roles,
                image_url: format!("{}{}/{}", raw.img_base, set, file),
                page_url: format!("{PAGE_BASE}{id}"),
                base_kind: base_kinds.get(&id).map(|s| s.to_string()),
                text_key,
                number_parts,
            });
        }

        // 6. 仕上げ
        cards.sort_by_key(|c| c.id);
        let sets = set_order
            .into_iter()
            .map(|code| SetInfo {
                official: raw.sets.get(&code).copied().unwrap_or(0),
                cards: set_counts[&code],
                code,
            })
            .collect();

        Ok(CardIndex {
            built: raw.built,
            texts_built: texts.built,
            regulations_built: regs.built,
            cards,
            sets,
            dex,
        })
    }

    /// カードID で 1 枚を返す。
    pub fn get(&self, id: u32) -> Option<&Card> {
        self.cards
            .binary_search_by_key(&id, |c| c.id)
            .ok()
            .map(|i| &self.cards[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternate_prints_inherit_from_representative() {
        let index = r#"{
          "built": "2026-12-10", "imgBase": "https://img/", "sets": {}, "dex": {},
          "cards": [
            [1, "ズバット", "SV2a", "000001_P_ZUBATTO.jpg"],
            [2, "<span class=\"pcg pcg-megamark\"></span>リザードンEX", "XY2", "000002_P_MRIZADON.jpg"],
            [3, "ズバット", "SV2a", "000003_P_ZUBATTO.jpg"],
            [4, "ハイパーボール", "SV2a", "000004_T_HYPER.jpg"],
            [5, "ハイパーボール", "SV2a", "000005_T_HYPER.jpg"]
          ],
          "rar": {"C": [1], "U": [4]},
          "tk": {"tr": [4]},
          "alt": {"3": 1, "5": 4}
        }"#;
        let regs = r#"{"built": "x", "standard": [1, 4], "extra": [1, 4], "hall": [1, 2, 4]}"#;
        let idx = CardIndex::from_sources(index, None, Some(regs)).unwrap();
        let z = idx.get(3).unwrap();
        assert_eq!(z.rarity.as_deref(), Some("C"));
        assert_eq!(z.regulations, vec!["standard", "extra", "hall"]);
        let h = idx.get(5).unwrap();
        assert_eq!(
            (h.kind.as_deref(), h.base_kind.as_deref()),
            (Some("tr"), Some("tr"))
        );
        assert_eq!(idx.get(2).unwrap().name, "MリザードンEX");
    }

    #[test]
    fn roles_are_used_by_search_and_deck_check() {
        let index = r#"{
          "built": "2026-12-11", "imgBase": "https://img/", "sets": {}, "dex": {},
          "cards": [
            [1, "ボスの指令", "SV1", "000001_T_BOSS.jpg"],
            [2, "博士の研究", "SV1", "000002_T_HAKASE.jpg"],
            [3, "ピカチュウ", "SV1", "000003_P_PIKACHU.jpg"]
          ],
          "det": {"3": ["electric", "たね", 60, 25, "", [], [["でんき", "20"]]]}
        }"#;
        let texts = r#"{"built": "2026-12-11", "cards": {
          "1": {"texts": ["相手のベンチポケモンを1匹選び、バトルポケモンと入れ替える。", "サポートは、自分の番に1枚しか使えない。"]},
          "2": {"texts": ["自分の手札をすべてトラッシュし、山札を7枚引く。"]},
          "3": {"attacks": [{"name": "でんき", "text": "相手をマヒにする。", "cost": ["electric"], "damage": "20"}]}
        }}"#;
        let idx = CardIndex::from_sources(index, Some(texts), None).unwrap();
        assert_eq!(idx.get(1).unwrap().roles, vec!["gust"]);
        assert_eq!(idx.get(3).unwrap().attack_roles, vec!["status"]);
        assert!(idx.get(3).unwrap().roles.is_empty());

        let q = crate::SearchQuery {
            roles: vec!["draw".into()],
            ..Default::default()
        };
        let found: Vec<u32> = idx.search(&q).cards.iter().map(|c| c.id).collect();
        assert_eq!(found, vec![2]);

        let deck = idx
            .parse_deck("ボスの指令 2\n博士の研究 4\nピカチュウ 4", None)
            .unwrap();
        let check = idx.check_deck(&deck, None);
        let roles: Vec<(&str, u32)> = check
            .roles
            .iter()
            .map(|r| (r.role.as_str(), r.count))
            .collect();
        assert_eq!(roles, vec![("draw", 4), ("gust", 2)]);
    }
}
