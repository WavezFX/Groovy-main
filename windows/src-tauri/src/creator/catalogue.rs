// The Skills library: agent skills (SKILL.md folders, the format Vercel's
// skills CLI and Groovy's Skills manager use) that help with creator work,
// found on GitHub and checked one by one (skills-catalogue.json: licence,
// last update, what it does, and a skim of every file in its folder for piped
// installers, prompt injection, exfiltration and obfuscated code; the ones
// that failed are listed under "excluded" with the reason). None of their
// files are in the installer: Download installs one through the Skills manager
// (skills/manage.rs) from the pinned commit, after its SKILL.md was shown.

use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Skill {
    pub id: String,
    /// Its folder's name: what it is installed as.
    pub name: String,
    pub repo: String,
    /// github.com/<owner>/<repo>/tree/<commit>/<folder>: what the Skills manager installs.
    pub source: String,
    pub commit: String,
    pub licence: String,
    pub updated: String,
    pub description: String,
    pub category: String,
    pub recommended: bool,
    #[serde(default)]
    pub needs: String,
    /// A reviewer's note on a flag the skim raised and cleared.
    #[serde(default)]
    pub review: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Excluded {
    pub repo: String,
    pub skills: String,
    pub count: u32,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Catalogue {
    pub checked: String,
    #[cfg_attr(not(test), allow(dead_code))]
    pub categories: Vec<String>,
    pub skills: Vec<Skill>,
    pub excluded: Vec<Excluded>,
}

pub fn get() -> &'static Catalogue {
    static C: OnceLock<Catalogue> = OnceLock::new();
    C.get_or_init(|| serde_json::from_str(include_str!("skills-catalogue.json")).expect("skills-catalogue.json"))
}

/// A category's name on the page (keys of ct()).
pub fn category_name(id: &str) -> &'static str {
    match id {
        "motion" => "Motion design",
        "video" => "Video editing",
        "ffmpeg" => "ffmpeg",
        "image" => "Images & thumbnails",
        "script" => "Scriptwriting",
        "captions" => "Captions & subtitles",
        "social" => "YouTube & social",
        "seo" => "SEO & titles",
        "audio" => "Audio & voiceover",
        "design" => "Design systems",
        "brand" => "Brand",
        "notes" => "Obsidian & notes",
        "research" => "Research",
        "recommended" => "Recommended",
        "installed" => "Installed",
        _ => "All",
    }
}

/// The skills a filter shows: a category, "recommended", "installed" or "all".
pub fn filter<'a>(c: &'a Catalogue, by: &str, installed: &[String]) -> Vec<&'a Skill> {
    c.skills
        .iter()
        .filter(|s| match by {
            "all" => true,
            "recommended" => s.recommended,
            "installed" => installed.contains(&s.name),
            cat => s.category == cat,
        })
        .collect()
}

/// owner/repo of a github.com link.
pub fn slug(repo: &str) -> &str {
    repo.trim_start_matches("https://github.com/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_is_whole_and_every_entry_installs_from_a_pinned_commit() {
        let c = get();
        assert!(c.skills.len() >= 60, "{}", c.skills.len());
        let recommended = c.skills.iter().filter(|s| s.recommended).count();
        assert!((15..=40).contains(&recommended), "{recommended}");
        let mut names = std::collections::HashSet::new();
        for s in &c.skills {
            assert!(names.insert(s.name.clone()), "{} twice: installs would clash", s.name);
            assert!(crate::skills::cli::valid_skill(&s.name), "{}", s.name);
            assert!(crate::skills::cli::valid_source(&s.source), "{}", s.source);
            assert_eq!(s.commit.len(), 40, "{}", s.id);
            let repo = crate::skills::native::parse_repo(&s.source).unwrap_or_else(|| panic!("{}", s.source));
            assert_eq!(repo.reference, s.commit, "{}: pinned", s.id);
            assert_eq!(format!("https://github.com/{}", repo.slug()), s.repo);
            assert!(c.categories.contains(&s.category), "{}", s.category);
            assert!(["MIT", "Apache-2.0", "CC0-1.0", "BSD", "ISC"].contains(&s.licence.as_str()), "{}: {}", s.id, s.licence);
            assert!(!s.description.is_empty() && s.updated.len() == 10);
            assert_ne!(category_name(&s.category), "All");
        }
        // Every category has something, and Remotion / non-commercial licences are only in the excluded list.
        for cat in &c.categories {
            assert!(!filter(c, cat, &[]).is_empty(), "{cat}");
        }
        assert!(c.skills.iter().all(|s| !s.name.contains("remotion") && !s.repo.contains("remotion-dev")));
        assert!(c.excluded.iter().any(|e| e.reason.contains("curl")));
        assert!(c.excluded.iter().all(|e| e.count > 0 && !e.reason.is_empty()));
        assert_eq!(filter(c, "installed", &["ffmpeg".into()]).len(), 1);
    }
}
