// Tailscale for the iPhone app (docs/IPHONE_WEB.md, "Away from home"). Tailscale is free for
// personal use and gives the phone https://<pc>.<tailnet>.ts.net, a real certificate, inside the
// owner's own tailnet only. Groovy never turns on Funnel (the public internet) and never opens a
// port on the router: `tailscale serve` forwards the tailnet's HTTPS to 127.0.0.1 here.

use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tailscale {
    /// The CLI was found.
    pub installed: bool,
    /// Logged in and connected.
    pub running: bool,
    /// This computer's MagicDNS name, without the trailing dot.
    pub dns_name: String,
    /// HTTPS certificates are on for the tailnet (CertDomains lists this name).
    pub https: bool,
    /// `tailscale serve` already forwards HTTPS to Groovy's port.
    pub served: bool,
    /// A page the owner must open to allow HTTPS or Serve, as the CLI printed it.
    pub enable_url: Option<String>,
}

impl Tailscale {
    pub fn url(&self) -> Option<String> {
        (self.running && !self.dns_name.is_empty()).then(|| format!("https://{}", self.dns_name))
    }
}

/// `tailscale status --json`, read.
pub fn parse_status(json: &str) -> Tailscale {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return Tailscale { installed: true, ..Default::default() } };
    let dns = v["Self"]["DNSName"].as_str().unwrap_or("").trim_end_matches('.').to_string();
    let certs: Vec<&str> = v["CertDomains"].as_array().map(|a| a.iter().filter_map(|d| d.as_str()).collect()).unwrap_or_default();
    Tailscale {
        installed: true,
        running: v["BackendState"] == "Running",
        https: !dns.is_empty() && certs.iter().any(|c| c.eq_ignore_ascii_case(&dns)),
        dns_name: dns,
        served: false,
        enable_url: None,
    }
}

/// `tailscale serve status --json`: whether :443 goes to our port on loopback.
pub fn parse_served(json: &str, port: u16) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return false };
    let want = [format!("http://127.0.0.1:{port}"), format!("http://localhost:{port}"), format!("127.0.0.1:{port}")];
    v["Web"].as_object().is_some_and(|web| {
        web.iter().any(|(host, conf)| {
            host.ends_with(":443")
                && conf["Handlers"].as_object().is_some_and(|h| h.values().any(|x| x["Proxy"].as_str().is_some_and(|p| want.iter().any(|w| p.trim_end_matches('/') == w))))
        })
    }) && !v["AllowFunnel"].as_object().is_some_and(|f| f.values().any(|x| x == true))
}

/// The first https:// link in what the CLI printed (the page that enables HTTPS or Serve).
pub fn find_url(out: &str) -> Option<String> {
    out.split_whitespace().find(|w| w.starts_with("https://login.tailscale.com/") || w.starts_with("https://tailscale.com/")).map(|w| w.trim_end_matches(['.', ',']).to_string())
}

fn cli() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        for base in [std::env::var("ProgramFiles").ok(), std::env::var("ProgramFiles(x86)").ok()].into_iter().flatten() {
            let p = std::path::Path::new(&base).join("Tailscale").join("tailscale.exe");
            if p.exists() {
                return Some(p);
            }
        }
    }
    crate::brains::signin::find(if cfg!(windows) { "tailscale.exe" } else { "tailscale" })
}

fn run(args: &[&str], timeout: std::time::Duration) -> Option<(bool, String)> {
    let exe = cli()?;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < timeout => std::thread::sleep(std::time::Duration::from_millis(100)),
            _ => {
                // Waiting on a page to be opened: stop waiting, keep what it printed.
                let _ = child.kill();
                break;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    Some((out.status.success(), text))
}

/// What Tailscale says now. Runs the CLI (a few hundred ms): only when Settings asks.
pub fn detect(port: u16) -> Tailscale {
    let Some((_, out)) = run(&["status", "--json"], std::time::Duration::from_secs(5)) else { return Tailscale::default() };
    let mut t = parse_status(&out);
    if t.running {
        if let Some((_, s)) = run(&["serve", "status", "--json"], std::time::Duration::from_secs(5)) {
            t.served = parse_served(&s, port);
        }
    }
    t
}

/// `tailscale serve --bg http://127.0.0.1:<port>`: HTTPS on the tailnet only, never Funnel.
pub fn serve(port: u16) -> Tailscale {
    let target = format!("http://127.0.0.1:{port}");
    let printed = run(&["serve", "--bg", &target], std::time::Duration::from_secs(15)).map(|(_, out)| out).unwrap_or_default();
    let mut t = detect(port);
    if !t.served {
        t.enable_url = find_url(&printed);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_status() {
        let s = r#"{"BackendState":"Running","Self":{"DNSName":"sam-laptop.tail1234.ts.net."},"CertDomains":["sam-laptop.tail1234.ts.net"]}"#;
        let t = parse_status(s);
        assert!(t.running && t.https);
        assert_eq!(t.url().as_deref(), Some("https://sam-laptop.tail1234.ts.net"));
        let off = parse_status(r#"{"BackendState":"NeedsLogin","Self":{"DNSName":""}}"#);
        assert!(!off.running && off.url().is_none());
        assert!(!parse_status(r#"{"BackendState":"Running","Self":{"DNSName":"a.b.ts.net."}}"#).https, "no CertDomains: HTTPS is off");
    }

    #[test]
    fn reads_serve_and_refuses_funnel() {
        let s = r#"{"TCP":{"443":{"HTTPS":true}},"Web":{"sam-laptop.tail1234.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:47830"}}}}}"#;
        assert!(parse_served(s, 47830));
        assert!(!parse_served(s, 1));
        let funnel = r#"{"Web":{"x.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:47830"}}}},"AllowFunnel":{"x.ts.net:443":true}}"#;
        assert!(!parse_served(funnel, 47830), "public on the internet: not accepted");
    }

    #[test]
    fn finds_the_enable_link() {
        let out = "Serve is not enabled on your tailnet.\nTo enable, visit:\n\n         https://login.tailscale.com/f/serve?node=abc123\n";
        assert_eq!(find_url(out).as_deref(), Some("https://login.tailscale.com/f/serve?node=abc123"));
    }
}
