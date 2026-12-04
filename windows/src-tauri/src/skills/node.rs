// Node.js, only if the user wants it (owner, 2 Dec): the Skills page works
// without it; the skills CLI it runs is used only to update skills the CLI
// added from outside GitHub. Two guided ways, each after the user's click:
// Windows Package Manager (winget, Windows asks for approval), or the
// official installer from nodejs.org, downloaded to a file (never held in
// memory), checked against nodejs.org's SHA-256 list, then opened for the
// user to click through.

use serde_json::Value;

#[cfg_attr(not(windows), allow(dead_code))]
pub const INDEX_URL: &str = "https://nodejs.org/dist/index.json";

#[cfg_attr(not(windows), allow(dead_code))]
/// The newest LTS release in nodejs.org's index ("v22.21.1"), new enough for
/// the skills CLI.
pub fn pick_lts(index: &Value) -> Option<String> {
    index.as_array()?.iter().find_map(|r| {
        let lts = r.get("lts").is_some_and(|l| l.as_str().is_some() || l.as_bool() == Some(true));
        let v = r.get("version")?.as_str()?;
        let ok = lts && super::cli::parse_node_version(v).is_some_and(super::cli::node_new_enough);
        let safe = v.starts_with('v') && v[1..].chars().all(|c| c.is_ascii_digit() || c == '.');
        (ok && safe).then(|| v.to_string())
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
/// The Windows installer's file name for a version and processor.
pub fn msi_name(version: &str, arm: bool) -> String {
    format!("node-{version}-{}.msi", if arm { "arm64" } else { "x64" })
}

#[cfg_attr(not(windows), allow(dead_code))]
/// The SHA-256 of `file` in nodejs.org's SHASUMS256.txt.
pub fn sha_of(shasums: &str, file: &str) -> Option<String> {
    shasums.lines().find_map(|l| {
        let mut parts = l.split_whitespace();
        let (sum, name) = (parts.next()?, parts.next()?);
        (name == file && sum.len() == 64 && sum.chars().all(|c| c.is_ascii_hexdigit())).then(|| sum.to_lowercase())
    })
}

/// Whether Windows Package Manager is on this PC.
pub fn winget_available() -> bool {
    cfg!(windows) && super::cli::which("winget").is_some()
}

#[cfg(windows)]
pub async fn with_winget() -> Result<(), String> {
    let out = tauri::async_runtime::spawn_blocking(|| {
        let mut c = std::process::Command::new("winget");
        c.args(["install", "--id", "OpenJS.NodeJS.LTS", "-e", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"]);
        crate::platform::no_console(&mut c).output().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    if out.status.success() {
        Ok(())
    } else {
        let text = String::from_utf8_lossy(&out.stdout);
        let last = text.lines().map(str::trim).filter(|l| !l.is_empty()).last().unwrap_or("").to_string();
        Err(if last.is_empty() { "Windows Package Manager could not install Node.js.".into() } else { format!("Windows Package Manager: {last}") })
    }
}

/// Downloads the official installer, checks it, and runs it with its own
/// window; returns when the user closes it.
#[cfg(windows)]
pub async fn with_official_installer() -> Result<(), String> {
    use std::io::Write;
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(600)).user_agent("Groovy").build().map_err(|e| e.to_string())?;
    let index: Value = client.get(INDEX_URL).send().await.map_err(|e| format!("nodejs.org could not be reached: {e}"))?.json().await.map_err(|e| e.to_string())?;
    let version = pick_lts(&index).ok_or("nodejs.org lists no suitable version.")?;
    let arm = std::env::var("PROCESSOR_ARCHITECTURE").is_ok_and(|a| a.eq_ignore_ascii_case("ARM64"));
    let file = msi_name(&version, arm);
    let base = format!("https://nodejs.org/dist/{version}");
    let sums = client.get(format!("{base}/SHASUMS256.txt")).send().await.map_err(|e| e.to_string())?.text().await.map_err(|e| e.to_string())?;
    let want = sha_of(&sums, &file).ok_or("nodejs.org's checksum list has no entry for the installer.")?;
    let path = std::env::temp_dir().join(&file);
    let mut resp = client.get(format!("{base}/{file}")).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("nodejs.org answered {} for the installer.", resp.status().as_u16()));
    }
    let mut out = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        ctx.update(&chunk);
        out.write_all(&chunk).map_err(|e| e.to_string())?;
    }
    drop(out);
    if super::hex(ctx.finish().as_ref()) != want {
        let _ = std::fs::remove_file(&path);
        return Err("The downloaded installer didn't match nodejs.org's checksum, so it was deleted.".into());
    }
    let p = path.clone();
    let status = tauri::async_runtime::spawn_blocking(move || std::process::Command::new("msiexec").arg("/i").arg(&p).status().map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())??;
    let _ = std::fs::remove_file(&path);
    // 1602: the user cancelled.
    match status.code() {
        Some(0) | Some(3010) => Ok(()),
        Some(1602) => Err("The installer was closed before it finished.".into()),
        c => Err(format!("The installer ended with code {}.", c.unwrap_or(-1))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_suitable_lts_is_picked() {
        let index = serde_json::json!([
            { "version": "v25.2.0", "lts": false },
            { "version": "v24.11.1", "lts": "Krypton" },
            { "version": "v22.21.1", "lts": "Jod" }
        ]);
        assert_eq!(pick_lts(&index).as_deref(), Some("v24.11.1"));
        let old = serde_json::json!([{ "version": "v20.19.0", "lts": "Iron" }, { "version": "v22.19.0", "lts": "Jod" }]);
        assert_eq!(pick_lts(&old), None, "older than the CLI needs");
        assert_eq!(pick_lts(&serde_json::json!([{ "version": "v24.0.0/../x", "lts": "K" }])), None);
        assert_eq!(pick_lts(&serde_json::json!({})), None);
    }

    #[test]
    fn the_installer_is_checked_against_nodejs_orgs_list() {
        let sums = "aa  node-v24.11.1-x64.zip\n0123456789abcdef0123456789abcdef0123456789abcdef0123456789ABCDEF  node-v24.11.1-x64.msi\n";
        assert_eq!(msi_name("v24.11.1", false), "node-v24.11.1-x64.msi");
        assert_eq!(msi_name("v24.11.1", true), "node-v24.11.1-arm64.msi");
        assert_eq!(sha_of(sums, "node-v24.11.1-x64.msi").as_deref(), Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"));
        assert_eq!(sha_of(sums, "node-v24.11.1-x64.zip"), None, "not a real checksum");
        assert_eq!(sha_of(sums, "node-v24.11.1-arm64.msi"), None);
    }
}
