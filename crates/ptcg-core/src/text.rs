//! 文字列の正規化と小さな補助関数。

/// 検索の比較に使う形にする。
///
/// 全角の英数字・記号（U+FF01〜U+FF5E）を半角に、ひらがなをカタカナに、
/// 全角の空白を半角の空白にしてから、小文字にする。
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let code = c as u32;
        let mapped = match code {
            0xFF01..=0xFF5E => char::from_u32(code - 0xFEE0).unwrap_or(c),
            0x3041..=0x3096 => char::from_u32(code + 0x60).unwrap_or(c),
            0x3000 => ' ',
            _ => c,
        };
        out.extend(mapped.to_lowercase());
    }
    out
}

/// カード名に残っている HTML の文字参照を戻す。
///
/// `&amp;` は最後に置き換える（`&amp;lt;` を `<` にしないため）。
pub fn unescape_html(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// 公式のデータのカード名を表示用の文字列にする。
///
/// 文字参照を戻し、名前に残っているアイコンのタグを文字にする
/// （M マーク → `M`、プリズムスター → `◇`。ほかのタグは消す）。
pub fn clean_name(s: &str) -> String {
    let s = unescape_html(s);
    if !s.contains('<') {
        return s;
    }
    let s = s
        .replace(r#"<span class="pcg pcg-megamark"></span>"#, "M")
        .replace(r#"<span class="pcg pcg-prismstar"></span>"#, "◇");
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// 先頭の ASCII 数字の並びを数にする（`"30+"` → 30、`""` や `"×"` → None）。
pub fn leading_number(s: &str) -> Option<u32> {
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_kana_and_width() {
        assert_eq!(normalize("ぴかちゅうＶ"), "ピカチュウv");
    }

    #[test]
    fn clean_name_replaces_icons() {
        assert_eq!(
            clean_name(r#"<span class="pcg pcg-megamark"></span>リザードンEX"#),
            "MリザードンEX"
        );
        assert_eq!(
            clean_name(r#"ネクロズマ<span class="pcg pcg-prismstar"></span>"#),
            "ネクロズマ◇"
        );
        assert_eq!(
            clean_name("セレビィ&amp;フシギバナGX"),
            "セレビィ&フシギバナGX"
        );
        assert_eq!(clean_name("<b>ピカチュウ</b>"), "ピカチュウ");
    }

    #[test]
    fn leading_number_reads_digits() {
        assert_eq!(leading_number("30+"), Some(30));
        assert_eq!(leading_number("120"), Some(120));
        assert_eq!(leading_number(""), None);
        assert_eq!(leading_number("×"), None);
    }
}
