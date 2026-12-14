//! The embedded SKILL.md (source of truth: this repo's skill file) and its
//! distribution to project directories.

use std::fs;
use std::path::Path;

pub const SKILL_REL_PATH: &str = ".agents/skills/project-management/SKILL.md";

pub const SKILL_MD: &str = include_str!("../.agents/skills/project-management/SKILL.md");

/// Ensure `<dir>/.agents/skills/project-management/SKILL.md` matches the
/// embedded version. Returns `Ok(true)` when the file was written or updated,
/// `Ok(false)` when it was already up to date.
pub fn ensure(dir: &Path) -> Result<bool, String> {
    let path = dir.join(SKILL_REL_PATH);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    if fs::read_to_string(&path).is_ok_and(|existing| existing == SKILL_MD) {
        return Ok(false);
    }
    fs::write(&path, SKILL_MD).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_writes_then_reports_up_to_date() {
        let dir = std::env::temp_dir().join("ageleia-pm-skill-test");
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        assert!(ensure(&dir).unwrap());
        assert!(!ensure(&dir).unwrap()); // second run: no change
        let path = dir.join(SKILL_REL_PATH);
        assert_eq!(fs::read_to_string(&path).unwrap(), SKILL_MD);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ensure_replaces_stale_copy() {
        let dir = std::env::temp_dir().join("ageleia-pm-skill-stale");
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(dir.join(".agents/skills/project-management")).unwrap();
        fs::write(dir.join(SKILL_REL_PATH), "old content").unwrap();
        assert!(ensure(&dir).unwrap());
        assert_eq!(
            fs::read_to_string(dir.join(SKILL_REL_PATH)).unwrap(),
            SKILL_MD
        );
        fs::remove_dir_all(&dir).ok();
    }
}
