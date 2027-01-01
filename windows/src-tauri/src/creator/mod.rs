// Groovy Studio Edition (Beta): the Creator Studio (editions/studio/STUDIO_EDITION_BETA.md).
// Compiled only with the cargo feature `studio` (`npm run pack:studio`, CI's
// studio job): the standard edition has none of this. Not the Coding Studio
// (studio.rs), which is untouched.
//
//   planner.rs   item 1: the Planner (rules, manifests, availability, modes, scoring, limits, learning)
//   store.rs     Creator settings, the local spending log and what was learned, in the app's folder
//   catalogue.rs the Skills library: a curated list of agent skills, installed through the Skills manager
//   page.rs      the two native pages (Creator, Skills library), drawn by the native Settings
//   ui.rs        the glue on Windows: the plan card under the pill, Go / Cheaper / Better, installs
//   i18n.rs      Studio's own strings, in all ten languages
//
// Memory: nothing here runs at rest. The manifests and the catalogue are parsed
// the first time a Studio page or a plan needs them; the pages are native
// (no WebView2) and go when the Settings window closes.
//
// Licence: Studio code, licence TBD (STUDIO_EDITION_BETA.md item 5).

// Their callers are the Windows glue (ui.rs); elsewhere only the tests use them.
#[cfg_attr(not(windows), allow(dead_code))]
pub mod catalogue;
pub mod i18n;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod page;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod planner;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod store;
#[cfg(windows)]
pub mod ui;

use std::sync::{Mutex, OnceLock};

use planner::{Plan, Resource};

/// The plan on the Creator page and its card (one at a time; made when asked).
pub static PLAN: Mutex<Option<Plan>> = Mutex::new(None);

pub fn current_plan() -> Option<Plan> {
    PLAN.lock().unwrap().clone()
}

/// The built-in resource manifests (creator/resources/*.json), parsed once.
const MANIFESTS: &[&str] = &[
    include_str!("resources/groovy-motion.json"),
    include_str!("resources/groovy-thumbnail.json"),
    include_str!("resources/comfyui-flux-schnell.json"),
    include_str!("resources/comfyui-ltx-video.json"),
    include_str!("resources/gemini-image.json"),
    include_str!("resources/openai-gpt-image.json"),
    include_str!("resources/veo.json"),
    include_str!("resources/kling.json"),
    include_str!("resources/kokoro.json"),
    include_str!("resources/windows-voice.json"),
    include_str!("resources/elevenlabs.json"),
    include_str!("resources/ffmpeg-local.json"),
    include_str!("resources/filmcraft.json"),
    include_str!("resources/youtube-api.json"),
    include_str!("resources/brain.json"),
];

pub fn resources() -> &'static [Resource] {
    static ALL: OnceLock<Vec<Resource>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut v: Vec<Resource> = MANIFESTS.iter().filter_map(|m| serde_json::from_str(m).ok()).collect();
        // The user's and plugins' own manifests (the same format) beside the built-in ones.
        for r in store::user_resources() {
            if !v.iter().any(|b| b.id == r.id) {
                v.push(r);
            }
        }
        v
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_manifest_parses() {
        for m in super::MANIFESTS {
            let r: Result<super::Resource, _> = serde_json::from_str(m);
            assert!(r.is_ok(), "{m}: {r:?}");
        }
        assert_eq!(super::resources().len(), super::MANIFESTS.len());
    }
}
