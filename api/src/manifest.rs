//! A mod's `mod.toml`, read by larp (what to load, and the settings it
//! hands the mod) and by the launcher (what to show on its Mods page).
//!
//! ```toml
//! id = "criminal-profile"
//! name = "Criminal profile"
//! version = "0.1.0"
//! author = "..."
//! description = "Crimes stop changing Jason's and Lucia's criminal profile."
//! dll = "criminal_profile.dll"
//! api = 1
//! # The title builds (BLAKE3 of the executable) it is made for; none: any.
//! builds = ["b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93"]
//!
//! [[settings]]
//! key = "mode"
//! label = "Criminal profile"
//! about = "Whether crimes change the criminal profile."
//! kind = "choice"
//! default = "1"
//! choices = [
//!     { value = "0", label = "Game's own" },
//!     { value = "1", label = "Crimes don't count" },
//!     { value = "2", label = "Frozen" },
//! ]
//!
//! [[settings]]
//! key = "verbose"
//! label = "Log every change"
//! kind = "toggle"   # values "0" and "1"
//! default = "0"
//! ```

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The file in each mod's folder.
pub const FILE: &str = "mod.toml";

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Lower-case letters, digits and `-`; unique in the mods folder.
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    /// The DLL's file name, in the mod's folder (no path).
    pub dll: String,
    /// The [`crate::API_VERSION`] it is built for.
    pub api: u32,
    /// The title builds it is made for (BLAKE3 hex); empty: any.
    #[serde(default)]
    pub builds: Vec<String>,
    #[serde(default)]
    pub settings: Vec<SettingDef>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SettingDef {
    /// Letters, digits and `_`; unique in the mod.
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub about: String,
    pub kind: Kind,
    /// One of the choices' values; `"0"` or `"1"` for a toggle.
    pub default: String,
    /// A choice setting's values, in order; none for a toggle.
    #[serde(default)]
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Choice,
    Toggle,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

impl Manifest {
    /// Parses and checks a manifest's text.
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let m: Manifest = toml::from_str(text).map_err(|e| e.to_string())?;
        m.check()?;
        Ok(m)
    }

    fn check(&self) -> Result<(), String> {
        let id_ok = !self.id.is_empty()
            && self.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !id_ok {
            return Err(format!("id {:?}: lower-case letters, digits and '-' only", self.id));
        }
        let dll = Path::new(&self.dll);
        let bare = dll.file_name().is_some_and(|f| f == dll.as_os_str()) && !self.dll.contains(['/', '\\', ':']);
        if !bare || !self.dll.to_ascii_lowercase().ends_with(".dll") {
            return Err(format!("dll {:?}: a .dll file name in the mod's folder, with no path", self.dll));
        }
        for (i, s) in self.settings.iter().enumerate() {
            if s.key.is_empty() || !s.key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return Err(format!("setting key {:?}: letters, digits and '_' only", s.key));
            }
            if self.settings[..i].iter().any(|o| o.key == s.key) {
                return Err(format!("setting key {:?} appears twice", s.key));
            }
            match s.kind {
                Kind::Toggle if !s.choices.is_empty() => {
                    return Err(format!("setting {:?}: a toggle has no choices", s.key));
                }
                Kind::Choice if s.choices.is_empty() => {
                    return Err(format!("setting {:?}: a choice needs choices", s.key));
                }
                _ => {}
            }
            if !s.accepts(&s.default) {
                return Err(format!("setting {:?}: default {:?} is not one of its values", s.key, s.default));
            }
        }
        Ok(())
    }

    /// Whether it is made for the title build `build` (BLAKE3 hex).
    pub fn supports(&self, build: &str) -> bool {
        self.builds.is_empty() || self.builds.iter().any(|b| b.eq_ignore_ascii_case(build))
    }

    pub fn setting(&self, key: &str) -> Option<&SettingDef> {
        self.settings.iter().find(|s| s.key == key)
    }
}

impl SettingDef {
    /// Whether `value` is one of the setting's values.
    pub fn accepts(&self, value: &str) -> bool {
        match self.kind {
            Kind::Toggle => value == "0" || value == "1",
            Kind::Choice => self.choices.iter().any(|c| c.value == value),
        }
    }
}

/// A mod found in the mods folder.
#[derive(Debug, Clone)]
pub struct Found {
    /// Its folder.
    pub dir: PathBuf,
    pub manifest: Manifest,
}

impl Found {
    pub fn dll_path(&self) -> PathBuf {
        self.dir.join(&self.manifest.dll)
    }
}

/// Every mod in `mods_dir` (each folder with a [`FILE`]), by id, and the
/// folders whose manifest could not be read or repeats an id, with why.
/// A missing folder has none.
pub fn scan(mods_dir: &Path) -> (Vec<Found>, Vec<(PathBuf, String)>) {
    let mut found: Vec<Found> = Vec::new();
    let mut bad = Vec::new();
    let Ok(entries) = std::fs::read_dir(mods_dir) else {
        return (found, bad);
    };
    let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for dir in dirs {
        let file = dir.join(FILE);
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        match Manifest::parse(&text) {
            Ok(manifest) if found.iter().any(|f| f.manifest.id == manifest.id) => {
                bad.push((dir, format!("id {:?} is already used by another mod", manifest.id)));
            }
            Ok(manifest) => found.push(Found { dir, manifest }),
            Err(why) => bad.push((dir, why)),
        }
    }
    found.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
    (found, bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
id = "criminal-profile"
name = "Criminal profile"
version = "0.1.0"
dll = "criminal_profile.dll"
api = 1
builds = ["B99F"]

[[settings]]
key = "mode"
label = "Criminal profile"
kind = "choice"
default = "1"
choices = [{ value = "0", label = "Game's own" }, { value = "1", label = "Crimes don't count" }]

[[settings]]
key = "verbose"
label = "Log"
kind = "toggle"
default = "0"
"#;

    #[test]
    fn parses_a_good_manifest() {
        let m = Manifest::parse(GOOD).unwrap();
        assert_eq!(m.id, "criminal-profile");
        assert!(m.supports("b99f"));
        assert!(!m.supports("0000"));
        assert_eq!(m.setting("mode").unwrap().choices.len(), 2);
        assert!(m.setting("verbose").unwrap().accepts("1"));
        assert!(!m.setting("verbose").unwrap().accepts("2"));
    }

    #[test]
    fn refuses_bad_manifests() {
        let bad = |from: &str, to: &str| Manifest::parse(&GOOD.replacen(from, to, 1)).unwrap_err();
        assert!(bad("criminal-profile", "Criminal Profile").contains("id"));
        assert!(bad("criminal_profile.dll", "../x.dll").contains("dll"));
        assert!(bad("criminal_profile.dll", "C:x.dll").contains("dll"));
        assert!(bad("criminal_profile.dll", "x.exe").contains("dll"));
        assert!(bad("default = \"1\"", "default = \"7\"").contains("default"));
        assert!(bad("key = \"verbose\"", "key = \"mode\"").contains("twice"));
        assert!(bad("api = 1", "api = 1\nextra = 2").contains("extra"));
    }
}
