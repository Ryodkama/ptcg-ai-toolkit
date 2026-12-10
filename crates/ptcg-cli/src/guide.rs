//! AI 向けの説明（SKILL.md）。

pub static SKILL_MD: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../skills/ptcg/SKILL.md"
));

/// 先頭の frontmatter（`---\n` 〜 `\n---\n`）を除く。無ければそのまま。
pub fn strip_frontmatter(s: &str) -> &str {
    if let Some(rest) = s.strip_prefix("---\n")
        && let Some(end) = rest.find("\n---\n")
    {
        return rest[end + 5..].trim_start();
    }
    s
}

pub fn body() -> &'static str {
    strip_frontmatter(SKILL_MD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cli;
    use clap::CommandFactory;

    #[test]
    fn every_search_option_is_documented() {
        let cmd = Cli::command();
        let search = cmd
            .find_subcommand("card")
            .and_then(|c| c.find_subcommand("search"))
            .unwrap();
        for arg in search.get_arguments() {
            let Some(long) = arg.get_long() else { continue };
            if long == "help" {
                continue;
            }
            assert!(
                SKILL_MD.contains(&format!("--{long}")),
                "SKILL.md に --{long} がありません"
            );
        }
    }

    #[test]
    fn every_subcommand_is_documented() {
        let cmd = Cli::command();
        for sub in cmd.get_subcommands() {
            let name = sub.get_name();
            if name == "help" {
                continue;
            }
            let children: Vec<_> = sub
                .get_subcommands()
                .filter(|c| c.get_name() != "help")
                .collect();
            if children.is_empty() {
                let s = format!("ptcg {name}");
                assert!(SKILL_MD.contains(&s), "SKILL.md に {s} がありません");
            }
            for c in children {
                let s = format!("ptcg {name} {}", c.get_name());
                assert!(SKILL_MD.contains(&s), "SKILL.md に {s} がありません");
            }
        }
    }

    #[test]
    fn body_has_no_frontmatter() {
        assert!(SKILL_MD.starts_with("---\nname: ptcg\n"));
        assert!(body().starts_with("# ptcg"));
    }

    #[test]
    fn strips_frontmatter() {
        assert_eq!(strip_frontmatter("---\na: 1\n---\n\n# x\n"), "# x\n");
        assert_eq!(strip_frontmatter("# x\n"), "# x\n");
        assert_eq!(strip_frontmatter("---\na: 1\n# x\n"), "---\na: 1\n# x\n");
    }
}
