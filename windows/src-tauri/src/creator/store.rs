// What the Creator Studio keeps, in the app's own folder (…\Groovy\creator\):
// its settings, the local spending log (one JSON line per run, with the
// provider's reported cost where it gives one) and what it learned from keep /
// redo / delete. Never in settings.json: the standard edition's file is untouched.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::planner::{JobKind, Limits, Mode, Period, Resource};

pub fn dir() -> PathBuf {
    crate::platform::local_dir().join("creator")
}

// ── Settings ─────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CreatorSettings {
    pub mode: Mode,
    pub limits: Limits,
    /// The user's own ComfyUI (http://127.0.0.1:8188): offered only when set and the GPU fits.
    pub comfyui_url: String,
    /// Where the Skills library installs (a project folder); empty: Documents\Groovy Studio.
    pub skills_project: String,
}

pub fn load_settings() -> CreatorSettings {
    read_json(&dir().join("settings.json")).unwrap_or_default()
}

pub fn save_settings(s: &CreatorSettings) -> Result<(), String> {
    write_json(&dir().join("settings.json"), s)
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn write_json<T: Serialize>(path: &Path, v: &T) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// A limit typed as pounds ("0.10", "£5", "5,50"): None if it isn't one (0..1000).
pub fn pounds(text: &str) -> Option<f64> {
    let t = text.trim().trim_start_matches('£').trim().replace(',', ".");
    let v: f64 = t.parse().ok()?;
    (v.is_finite() && (0.0..=1000.0).contains(&v)).then_some((v * 100.0).round() / 100.0)
}

// ── The spending log ─────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spend {
    /// Unix seconds.
    pub at: i64,
    pub resource: String,
    pub job: JobKind,
    pub units: f64,
    pub gbp: f64,
    /// The provider said what it cost (else it is the planner's estimate).
    #[serde(default)]
    pub reported: bool,
}

pub fn log_path() -> PathBuf {
    dir().join("spending.jsonl")
}

pub fn append(path: &Path, s: &Spend) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| e.to_string())?;
    writeln!(f, "{}", serde_json::to_string(s).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// Every line that reads (a broken one is skipped, never the whole log).
pub fn read_log(path: &Path) -> Vec<Spend> {
    std::fs::read_to_string(path).map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

/// (year, month, day) of a Unix time, UTC.
pub fn civil(unix: i64) -> (i64, u32, u32) {
    // Howard Hinnant's days-to-civil.
    let z = unix.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn same(period: Period, a: i64, b: i64) -> bool {
    let (x, y) = (civil(a), civil(b));
    match period {
        Period::Month => (x.0, x.1) == (y.0, y.1),
        Period::Day => x == y,
    }
}

/// Spent this calendar month (UTC), in GBP.
pub fn month_total(log: &[Spend], now: i64) -> f64 {
    let t: f64 = log.iter().filter(|s| same(Period::Month, s.at, now)).map(|s| s.gbp).sum();
    (t * 10_000.0).round() / 10_000.0
}

/// Units each resource used in its quota's period (the planner's Env.used).
pub fn used(log: &[Spend], resources: &[Resource], now: i64) -> HashMap<String, f64> {
    let mut out = HashMap::new();
    for r in resources {
        let Some(q) = &r.free_quota else { continue };
        let u: f64 = log.iter().filter(|s| s.resource == r.id && same(q.per, s.at, now)).map(|s| s.units).sum();
        if u > 0.0 {
            out.insert(r.id.clone(), u);
        }
    }
    out
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

// ── Learning ─────────────────────────────────────────────────────────────────

pub fn load_learned() -> HashMap<String, f32> {
    read_json(&dir().join("learned.json")).unwrap_or_default()
}

pub fn save_learned(l: &HashMap<String, f32>) -> Result<(), String> {
    write_json(&dir().join("learned.json"), l)
}

// ── The user's and plugins' own manifests ────────────────────────────────────

/// creator\resources\*.json in the app's folder: the same format as the built-in ones.
pub fn user_resources() -> Vec<Resource> {
    if cfg!(test) {
        return Vec::new();
    }
    let Ok(rd) = std::fs::read_dir(dir().join("resources")) else { return Vec::new() };
    let mut v: Vec<Resource> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| read_json::<Resource>(&e.path()))
        // A user's manifest is never trusted to be paid-product safe unless it says so.
        .filter(|r| !r.id.is_empty() && r.speed > 0.0 && r.cost >= 0.0)
        .take(64)
        .collect();
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_totals() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(1_798_761_600), (2027, 1, 1));
        assert_eq!(civil(1_798_761_599), (2026, 12, 31));
        assert_eq!(civil(951_782_400), (2000, 2, 29));
        let s = |at, gbp, r: &str| Spend { at, resource: r.into(), job: JobKind::Image, units: 1.0, gbp, reported: false };
        let log = vec![s(1_798_761_599, 1.0, "veo"), s(1_798_761_600, 0.25, "veo"), s(1_798_800_000, 0.5, "kling")];
        assert_eq!(month_total(&log, 1_798_900_000), 0.75, "December's pound isn't January's");
        let mut r: Resource = serde_json::from_str(include_str!("resources/youtube-api.json")).unwrap();
        r.id = "veo".into();
        let used = used(&log, &[r], 1_798_761_700);
        assert_eq!(used.get("veo"), Some(&1.0), "a daily quota counts today only");
    }

    #[test]
    fn the_log_is_appended_and_read_back() {
        let d = std::env::temp_dir().join(format!("groovy-creator-test-{}", std::process::id()));
        let p = d.join("spending.jsonl");
        let _ = std::fs::remove_file(&p);
        let e = Spend { at: 5, resource: "veo".into(), job: JobKind::VideoClip, units: 5.0, gbp: 0.6, reported: true };
        append(&p, &e).unwrap();
        std::fs::OpenOptions::new().append(true).open(&p).unwrap().write_all(b"not json\n").unwrap();
        append(&p, &e).unwrap();
        assert_eq!(read_log(&p), vec![e.clone(), e]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn limits_typed_as_pounds() {
        assert_eq!(pounds("0.10"), Some(0.1));
        assert_eq!(pounds("£5"), Some(5.0));
        assert_eq!(pounds(" 2,5 "), Some(2.5));
        assert_eq!(pounds("-1"), None);
        assert_eq!(pounds("lots"), None);
        let s: CreatorSettings = serde_json::from_str("{}").unwrap();
        assert_eq!((s.mode, s.limits.auto_under, s.limits.monthly_cap), (Mode::Balanced, 0.10, 5.0));
    }
}
