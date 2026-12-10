//! URL をブラウザで開く。

use std::process::Command;

use anyhow::{Result, anyhow, bail};

fn run(program: &str, args: &[&str], check_status: bool) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .status()
        .map_err(|_| anyhow!("{program} を起動できませんでした"))?;
    if check_status && !status.success() {
        bail!("{program} が失敗しました（{status}）");
    }
    Ok(())
}

pub fn open(url: &str) -> Result<()> {
    if cfg!(target_os = "macos") {
        run("open", &[url], true)
    } else if cfg!(target_os = "windows") {
        // cmd /C start は & などを cmd が解釈するので使わない
        run("rundll32", &["url.dll,FileProtocolHandler", url], true)
    } else if std::env::var_os("WSL_DISTRO_NAME").is_some() {
        // explorer.exe は開けたときも終了コード 1 を返すことがあるので、起動できたかだけを見る
        run("wslview", &[url], true).or_else(|_| run("explorer.exe", &[url], false))
    } else {
        run("xdg-open", &[url], true)
    }
}
