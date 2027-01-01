// Studio's own strings (strings.json beside this file: English keys, the nine
// other languages), looked up by crate::i18n's tf() in the Studio edition only
// (its table is merged there under the `studio` feature). ct()/ctf() are the
// creator's spelling of t()/tf(), so the standard edition's string tables and
// their tests never see Studio's keys.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde_json::{Map, Value};

static STRINGS: &str = include_str!("strings.json");

pub fn table() -> &'static HashMap<String, Map<String, Value>> {
    static T: OnceLock<HashMap<String, Map<String, Value>>> = OnceLock::new();
    T.get_or_init(|| {
        let Ok(Value::Object(root)) = serde_json::from_str::<Value>(STRINGS) else { return HashMap::new() };
        let Some(Value::Object(strings)) = root.get("strings") else { return HashMap::new() };
        strings.iter().filter_map(|(k, v)| v.as_object().map(|m| (k.clone(), m.clone()))).collect()
    })
}

pub fn ct(key: &str) -> String {
    crate::i18n::tf(key, &[])
}

pub fn ctf(key: &str, vars: &[(&str, &str)]) -> String {
    crate::i18n::tf(key, vars)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every ct("…") / ctf("…") key in the creator's code, and the data words and nav titles.
    fn keys() -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for src in [include_str!("page.rs"), include_str!("ui.rs"), include_str!("mod.rs")] {
            let code = src.split("#[cfg(test)]\nmod tests").next().unwrap_or(src);
            for pat in ["ct(\"", "ctf(\""] {
                let mut rest = code;
                while let Some(i) = rest.find(pat) {
                    let after = &rest[i + pat.len()..];
                    let mut end = 0;
                    let b = after.as_bytes();
                    while end < b.len() && !(b[end] == b'"' && (end == 0 || b[end - 1] != b'\\')) {
                        end += 1;
                    }
                    out.push(after[..end].replace("\\\"", "\""));
                    rest = &after[end..];
                }
            }
        }
        out.extend(super::super::page::DATA_WORDS.iter().map(|s| s.to_string()));
        for (a, b) in [super::super::page::CREATOR, super::super::page::LIBRARY] {
            out.push(a.into());
            out.push(b.into());
        }
        out.push(super::super::page::SECTION.into());
        out.push("a picture".into());
        out.push("per 1k words".into());
        out.push("a post".into());
        out.push("a second".into());
        out.push("a day".into());
        out.push("a month".into());
        out.sort();
        out.dedup();
        out
    }

    #[test]
    fn every_studio_word_is_in_all_ten_languages() {
        let t = table();
        let keys = keys();
        assert!(keys.len() > 100, "{}", keys.len());
        let mut missing = Vec::new();
        for k in &keys {
            for lang in crate::i18n::LANGUAGES.iter().filter(|l| **l != "en") {
                if !t.get(k).is_some_and(|m| m.get(*lang).and_then(Value::as_str).is_some_and(|s| !s.is_empty())) {
                    missing.push(format!("{lang}: {k}"));
                }
            }
        }
        assert!(missing.is_empty(), "{} missing, first: {:?}", missing.len(), &missing[..missing.len().min(12)]);
        // Placeholders survive translation.
        for (k, m) in t {
            for (lang, v) in m {
                let v = v.as_str().unwrap_or("");
                for ph in k.split('{').skip(1).filter_map(|p| p.split('}').next()) {
                    assert!(v.contains(&format!("{{{ph}}}")), "{lang}: {k} lost {{{ph}}}");
                }
            }
        }
        // And nothing unused is kept.
        let unused: Vec<&String> = t.keys().filter(|k| !keys.contains(k)).collect();
        assert!(unused.is_empty(), "{unused:?}");
    }

    #[test]
    fn studio_words_show_in_the_chosen_language_and_arabic_is_mirrored() {
        crate::i18n::set_for_test("ar");
        assert_ne!(ct("Plan"), "Plan");
        assert_eq!(crate::i18n::current(), "ar", "the native windows mirror when the language is Arabic");
        crate::i18n::set_for_test("es");
        assert_eq!(ctf("{n} min", &[("n", "3")]), "3 min");
        assert_ne!(ct("Cheaper"), "Cheaper");
        crate::i18n::set_for_test("en");
        assert_eq!(ct("Cheaper"), "Cheaper");
    }
}
