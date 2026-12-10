//! 所持カードの管理。

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::deck::{Deck, effect_signature};
use crate::index::CardIndex;

fn default_version() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    #[serde(default = "default_version")]
    pub v: u32,
    #[serde(default)]
    pub cards: BTreeMap<u32, u32>,
}

impl Default for Collection {
    fn default() -> Self {
        Collection {
            v: 1,
            cards: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Shortage {
    pub name: String,
    pub id: u32,
    pub need: u32,
    pub have: u32,
    pub missing: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct MissingReport {
    pub missing_total: u32,
    pub cards: Vec<Shortage>,
}

impl Collection {
    /// 環境変数 `PTCG_COLLECTION`、無ければ `~/.ptcg/collection.json`。
    pub fn default_path() -> Option<PathBuf> {
        if let Some(p) = std::env::var_os("PTCG_COLLECTION") {
            return Some(PathBuf::from(p));
        }
        std::env::home_dir().map(|h| h.join(".ptcg").join("collection.json"))
    }

    /// ファイルが無ければ空の所持カードを返す。
    pub fn load(path: &Path) -> io::Result<Collection> {
        match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Collection::default()),
            Err(e) => Err(e),
        }
    }

    /// 一時ファイルに書いてから置き換える。
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent()
            && !dir.as_os_str().is_empty()
        {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let mut s = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        s.push('\n');
        std::fs::write(&tmp, s)?;
        std::fs::rename(&tmp, path)
    }

    pub fn add(&mut self, deck: &Deck) {
        for (id, n) in deck.counts() {
            *self.cards.entry(id).or_default() += n;
        }
    }

    pub fn remove(&mut self, deck: &Deck) {
        for (id, n) in deck.counts() {
            if let Some(have) = self.cards.get_mut(&id) {
                *have = have.saturating_sub(n);
                if *have == 0 {
                    self.cards.remove(&id);
                }
            }
        }
    }

    pub fn total(&self) -> u32 {
        self.cards.values().sum()
    }
}

impl CardIndex {
    /// デッキを組むのに足りないカード。名前と効果が同じカード（再録など）は合わせて数える。
    pub fn missing_for_deck(&self, collection: &Collection, deck: &Deck) -> MissingReport {
        let mut have: BTreeMap<(String, String), u32> = BTreeMap::new();
        for (id, n) in &collection.cards {
            if let Some(c) = self.get(*id) {
                *have
                    .entry((c.name.clone(), effect_signature(c)))
                    .or_default() += n;
            }
        }
        // ((名前, 署名), 代表の ID, 必要数) を最初に出てきた順に
        let mut need: Vec<((String, String), u32, u32)> = Vec::new();
        for (id, n) in deck.counts() {
            let Some(c) = self.get(id) else { continue };
            let key = (c.name.clone(), effect_signature(c));
            match need.iter_mut().find(|x| x.0 == key) {
                Some(x) => x.2 += n,
                None => need.push((key, id, n)),
            }
        }
        let cards: Vec<Shortage> = need
            .into_iter()
            .filter_map(|(key, id, need)| {
                let h = have.get(&key).copied().unwrap_or(0);
                (h < need).then(|| Shortage {
                    name: key.0,
                    id,
                    need,
                    have: h,
                    missing: need - h,
                })
            })
            .collect();
        MissingReport {
            missing_total: cards.iter().map(|s| s.missing).sum(),
            cards,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_remove_and_missing() {
        let idx = crate::deck::tests::index();
        let mut col = Collection::default();
        // 旧版のナンジャモ（3）と、効果の違う旧版のピカチュウ（1）を持っている
        col.add(&idx.parse_deck("id:3 4\nid:1 2", None).unwrap());
        assert_eq!(col.total(), 6);
        let deck = idx.parse_deck("id:4 4\nid:2 3", None).unwrap();
        let r = idx.missing_for_deck(&col, &deck);
        assert_eq!(r.missing_total, 3);
        assert_eq!(r.cards.len(), 1);
        assert_eq!(
            (r.cards[0].id, r.cards[0].have, r.cards[0].missing),
            (2, 0, 3)
        );

        col.remove(&idx.parse_deck("id:1 5\nid:9 1", None).unwrap());
        assert_eq!(col.cards.get(&1), None);
        assert_eq!(col.cards.get(&3), Some(&4));
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("ptcg-col-test-{}", std::process::id()));
        let path = dir.join("sub").join("collection.json");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Collection::load(&path).unwrap(), Collection::default());
        let mut col = Collection::default();
        col.cards.insert(45806, 2);
        col.save(&path).unwrap();
        assert_eq!(Collection::load(&path).unwrap(), col);
        assert!(!path.with_extension("json.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
