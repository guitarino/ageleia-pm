use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

pub const CONFIG_FILE: &str = ".ageleia-pm.json";
pub const DEFAULT_NUMBER_PAD: usize = 4;

/// On-disk shape of `.ageleia-pm.json`; unknown fields are ignored so the
/// format can grow without breaking older executables.
#[derive(Deserialize)]
struct RawConfig {
    root: String,
    #[serde(default, rename = "number-pad")]
    number_pad: Option<usize>,
}

/// Project-management configuration, loaded from `.ageleia-pm.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Absolute path of the project-management root directory.
    pub root: PathBuf,
    /// Digit width used in `{pad}-{Name}` task directory names.
    pub number_pad: usize,
    /// Directory that contained `.ageleia-pm.json`; `None` means no config
    /// was found and the given start directory is the root.
    pub config_dir: Option<PathBuf>,
}

#[derive(Debug)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
impl std::error::Error for ConfigError {}

/// Walk upward from `start` and return the path of the first `.ageleia-pm.json` found.
pub fn find_config(start: &Path) -> Option<PathBuf> {
    let mut cur = start.canonicalize().ok()?;
    loop {
        let candidate = cur.join(CONFIG_FILE);
        if candidate.is_file() {
            return Some(candidate);
        }
        cur = cur.parent()?.to_path_buf();
    }
}

/// Load the configuration nearest to `start` (searching upward).
/// Without a config file, `start` itself is the root with default padding.
pub fn load(start: &Path) -> Result<Config, ConfigError> {
    let path = match find_config(start) {
        Some(p) => p,
        None => {
            let root = start
                .canonicalize()
                .map_err(|e| ConfigError(format!("cannot resolve {}: {e}", start.display())))?;
            return Ok(Config {
                root,
                number_pad: DEFAULT_NUMBER_PAD,
                config_dir: None,
            });
        }
    };
    let config_dir = path.parent().unwrap().to_path_buf();
    let src = fs::read_to_string(&path)
        .map_err(|e| ConfigError(format!("cannot read {}: {e}", path.display())))?;
    let raw: RawConfig = serde_json::from_str(&src).map_err(|e| {
        ConfigError(format!("invalid {}: {e}", path.display()))
    })?;
    let root = Path::new(&raw.root);
    let root = if root.is_absolute() {
        root.to_path_buf()
    } else {
        config_dir.join(root)
    };
    let number_pad = raw.number_pad.unwrap_or(DEFAULT_NUMBER_PAD);
    Ok(Config {
        root,
        number_pad,
        config_dir: Some(config_dir),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ageleia-pm-test-{name}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn no_config_uses_start_dir() {
        let dir = temp_dir("no-config");
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        let cfg = load(&dir).unwrap();
        assert_eq!(cfg.root, dir.canonicalize().unwrap());
        assert_eq!(cfg.number_pad, DEFAULT_NUMBER_PAD);
        assert_eq!(cfg.config_dir, None);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn finds_config_in_parent_and_resolves_root() {
        let base = temp_dir("find-config");
        fs::remove_dir_all(&base).ok();
        let pm = base.join("pm");
        fs::create_dir_all(pm.join("In-Progress")).unwrap();
        fs::write(
            base.join(CONFIG_FILE),
            r#"{ "root": "./pm/", "number-pad": 6 }"#,
        )
        .unwrap();
        let start = pm.join("In-Progress");
        let cfg = load(&start).unwrap();
        assert_eq!(cfg.config_dir, Some(base.canonicalize().unwrap()));
        assert_eq!(cfg.root, pm.canonicalize().unwrap());
        assert_eq!(cfg.number_pad, 6);
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn missing_root_is_an_error() {
        let base = temp_dir("missing-root");
        fs::remove_dir_all(&base).ok();
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join(CONFIG_FILE), r#"{ "number-pad": 4 }"#).unwrap();
        assert!(load(&base).is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn default_pad_when_field_absent() {
        let base = temp_dir("default-pad");
        fs::remove_dir_all(&base).ok();
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join(CONFIG_FILE), r#"{ "root": "." }"#).unwrap();
        let cfg = load(&base).unwrap();
        assert_eq!(cfg.number_pad, DEFAULT_NUMBER_PAD);
        assert_eq!(cfg.root, base.canonicalize().unwrap());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let base = temp_dir("unknown-fields");
        fs::remove_dir_all(&base).ok();
        fs::create_dir_all(&base).unwrap();
        fs::write(
            base.join(CONFIG_FILE),
            r#"{ "root": ".", "number-pad": 4, "future-option": true }"#,
        )
        .unwrap();
        let cfg = load(&base).unwrap();
        assert_eq!(cfg.number_pad, 4);
        fs::remove_dir_all(&base).ok();
    }
}