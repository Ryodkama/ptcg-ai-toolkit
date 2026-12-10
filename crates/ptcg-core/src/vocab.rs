//! コードと日本語名の表。

pub type Table = &'static [(&'static str, &'static str)];

pub const TYPES: Table = &[
    ("grass", "草"),
    ("fire", "炎"),
    ("water", "水"),
    ("electric", "雷"),
    ("psychic", "超"),
    ("fighting", "闘"),
    ("dark", "悪"),
    ("steel", "鋼"),
    ("dragon", "ドラゴン"),
    ("fairy", "フェアリー"),
    ("none", "無色"),
];

pub const KINDS: Table = &[
    ("tr", "グッズ"),
    ("tool", "ポケモンのどうぐ"),
    ("sp", "サポート"),
    ("st", "スタジアム"),
    ("ace", "ACE SPEC"),
    ("esp", "特殊エネルギー"),
    ("eace", "ACE SPEC（エネルギー）"),
];

pub const REGULATIONS: Table = &[
    ("standard", "スタンダード"),
    ("extra", "エクストラ"),
    ("hall", "殿堂"),
];

/// コード（ASCII の大文字・小文字を区別しない）か日本語名（完全一致）からコードを返す。
pub fn resolve(table: Table, input: &str) -> Option<&'static str> {
    let s = input.trim();
    table
        .iter()
        .find(|(code, label)| code.eq_ignore_ascii_case(s) || *label == s)
        .map(|(code, _)| *code)
}

/// コードから日本語名を返す。表に無ければコードをそのまま返す。
pub fn label(table: Table, code: &str) -> &str {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_accepts_code_and_label() {
        assert_eq!(resolve(TYPES, "fire"), Some("fire"));
        assert_eq!(resolve(TYPES, "FIRE"), Some("fire"));
        assert_eq!(resolve(TYPES, "炎"), Some("fire"));
        assert_eq!(resolve(TYPES, "無色"), Some("none"));
        assert_eq!(resolve(TYPES, "ひこう"), None);
    }
}
