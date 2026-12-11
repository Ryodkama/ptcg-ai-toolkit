//! 日本語版ポケモンカードゲームのカードのデータ、検索、デッキの検証、引きの確率、所持カード。
//!
//! 通信はしません。

pub mod card;
pub mod catalog;
pub mod collection;
pub mod deck;
pub mod dexname;
pub mod index;
pub mod odds;
pub mod roles;
pub mod search;
pub mod text;
pub mod vocab;

pub use card::{Ability, Attack, Card, Category, PokemonInfo, WeakResist};
pub use catalog::{IndexInfo, ValueEntry, ValueField};
pub use collection::Collection;
pub use deck::{Deck, DeckCheck, ParseError, RoleCount, format_parse_errors};
pub use index::CardIndex;
pub use odds::DeckOdds;
pub use search::{CardNumber, SearchQuery, SearchResult, Sort};
