//! カード名からの図鑑番号の推定。
//!
//! ex・V・VMAX・GX などのカードは公式のデータの図鑑番号が 0 なので、
//! カード名に含まれるポケモンの名前から番号を推定する。

/// 直前にカタカナがあっても名前の始まりとして認める前置き。
pub const PREFIXES: &[&str] = &[
    "メガ",
    "ゲンシ",
    "ダーク",
    "ガラル",
    "ヒスイ",
    "アローラ",
    "パルデア",
    "ブラック",
    "ホワイト",
    "オリジン",
    "サトシ",
    "アーマード",
    "ウルトラ",
    "ヒート",
    "ウォッシュ",
    "フロスト",
    "スピン",
    "カット",
    "マリオ",
    "ルイージ",
];

/// 全角の英数字・記号（U+FF01〜U+FF5E）だけを半角にする。ひらがなはそのまま。
fn fold_width(s: &str) -> String {
    s.chars()
        .map(|c| {
            let code = c as u32;
            if (0xFF01..=0xFF5E).contains(&code) {
                char::from_u32(code - 0xFEE0).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

fn is_katakana(c: char) -> bool {
    ('\u{30A1}'..='\u{30FA}').contains(&c) || c == 'ー'
}

#[derive(Debug, Clone, Default)]
pub struct DexNames {
    /// (図鑑番号, fold_width した名前の文字列) を図鑑番号順に持つ。
    entries: Vec<(u32, Vec<char>)>,
}

#[derive(Clone, Copy)]
struct Hit {
    dex: u32,
    start: usize,
    end: usize,
}

impl DexNames {
    pub fn new<I, S>(entries: I) -> DexNames
    where
        I: IntoIterator<Item = (u32, S)>,
        S: AsRef<str>,
    {
        let mut entries: Vec<(u32, Vec<char>)> = entries
            .into_iter()
            .filter(|(_, name)| !name.as_ref().is_empty())
            .map(|(n, name)| (n, fold_width(name.as_ref()).chars().collect()))
            .collect();
        entries.sort_by_key(|(n, _)| *n);
        DexNames { entries }
    }

    /// カード名から図鑑番号を推定する。昇順で重複なし。見つからなければ空。
    pub fn infer(&self, card_name: &str) -> Vec<u32> {
        let name: Vec<char> = fold_width(card_name).chars().collect();

        // 1. すべての出現。直後にカタカナが続くものは別のポケモンとして除く。
        let mut hits = Vec::new();
        for (dex, pat) in &self.entries {
            if pat.len() > name.len() {
                continue;
            }
            for start in 0..=name.len() - pat.len() {
                if name[start..start + pat.len()] != pat[..] {
                    continue;
                }
                let end = start + pat.len();
                if name.get(end).is_some_and(|&c| is_katakana(c)) {
                    continue;
                }
                hits.push(Hit {
                    dex: *dex,
                    start,
                    end,
                });
            }
        }

        // 2. ほかの出現の範囲に含まれ、それより短い出現を除く。
        let kept: Vec<Hit> = hits
            .iter()
            .filter(|h| {
                !hits.iter().any(|o| {
                    o.start <= h.start && h.end <= o.end && (o.end - o.start) > (h.end - h.start)
                })
            })
            .copied()
            .collect();

        // 3. 直前がカタカナなら、前置きで終わるときだけ認める。
        let mut result: Vec<u32> = kept
            .into_iter()
            .filter(|h| {
                if h.start == 0 || !is_katakana(name[h.start - 1]) {
                    return true;
                }
                let before: String = name[..h.start].iter().collect();
                PREFIXES.iter().any(|p| before.ends_with(p))
            })
            .map(|h| h.dex)
            .collect();
        result.sort_unstable();
        result.dedup();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> DexNames {
        DexNames::new([
            (5, "リザード"),
            (6, "リザードン"),
            (25, "ピカチュウ"),
            (81, "コイル"),
            (82, "レアコイル"),
            (137, "ポリゴン"),
            (150, "ミュウツー"),
            (151, "ミュウ"),
            (172, "ピチュー"),
            (233, "ポリゴン２"),
            (483, "ディアルガ"),
            (644, "ゼクロム"),
            (868, "マホミル"),
            (869, "マホイップ"),
        ])
    }

    #[test]
    fn infers_from_card_names() {
        let d = names();
        assert_eq!(d.infer("マホイップex"), vec![869]);
        assert_eq!(d.infer("マホイップVMAX"), vec![869]);
        assert_eq!(d.infer("メガリザードンXex"), vec![6]);
        assert_eq!(d.infer("MリザードンEX"), vec![6]);
        assert_eq!(d.infer("オリジンディアルガVSTAR"), vec![483]);
        assert_eq!(d.infer("ピカチュウ&ゼクロムGX"), vec![25, 644]);
    }

    #[test]
    fn avoids_wrong_matches() {
        let d = names();
        assert_eq!(d.infer("ミュウツーV"), vec![150]);
        assert_eq!(d.infer("ミュウex"), vec![151]);
        assert_eq!(d.infer("レアコイル"), vec![82]);
        assert_eq!(d.infer("ロケット団のポリゴン2"), vec![233]);
        assert_eq!(d.infer("ナンジャモ"), Vec::<u32>::new());
    }
}
