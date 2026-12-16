//! `ageleia-pm init`: idempotent setup of a project-management root.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{config, hook, skill};

const STATUS_DIRS: [&str; 2] = ["In-Progress", "Done"];

/// Tool-owned skill copy: target repos must not track or merge it; the source
/// of truth lives in the ageleia-pm repo. Ignoring the directory covers every
/// file under it.
const SKILL_IGNORE_ENTRY: &str = ".agents/skills/project-management/";

/// Run `init` starting from `start` (normally the cwd).
///
/// Without `root_name`, `start` itself is the PM root. With it, a `<name>/`
/// subdirectory becomes the PM root (git-initialized separately) and is added
/// to `start/.gitignore`. Every step is idempotent: completed steps are
/// skipped with a notice, so an interrupted run can simply be re-run.
/// Returns the notices for the steps taken/skipped.
pub fn run(
    start: &Path,
    root_name: Option<String>,
    number_pad: Option<usize>,
) -> Result<Vec<String>, String> {
    let mut notices = Vec::new();
    let start = start
        .canonicalize()
        .map_err(|e| format!("cannot resolve {}: {e}", start.display()))?;
    validate_root_name(root_name.as_deref())?;

    let pm_root: PathBuf = match &root_name {
        Some(n) => start.join(n),
        None => start.clone(),
    };

    ensure_config(&start, root_name.as_deref(), number_pad, &mut notices)?;
    ensure_dir(&pm_root, &mut notices)?;
    ensure_git_repo(&pm_root, &mut notices)?;
    ensure_status_dirs(&pm_root, &mut notices)?;
    ensure_skill_copy(&start, &mut notices)?;
    let mut ignore_entries = vec![SKILL_IGNORE_ENTRY.to_string()];
    if let Some(name) = root_name.as_deref() {
        ignore_entries.push(format!("{name}/"));
        // In --root mode the config lives in the outer directory, which may be
        // its own repo; keep it out of version control there.
        ignore_entries.push(config::CONFIG_FILE.to_string());
    }
    ensure_gitignore_entries(&start, &ignore_entries, &mut notices)?;
    ensure_hook(&pm_root, &mut notices)?;

    Ok(notices)
}

fn validate_root_name(name: Option<&str>) -> Result<(), String> {
    if let Some(name) = name
        && (name.is_empty() || name.contains('/') || name == "." || name == "..")
    {
        return Err(format!(
            "invalid --root name '{name}' (expected a single directory name)"
        ));
    }
    Ok(())
}

/// Create `dir` if missing (with a notice).
fn ensure_dir(dir: &Path, notices: &mut Vec<String>) -> Result<(), String> {
    if !dir.is_dir() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        notices.push(format!("created {}", dir.display()));
    }
    Ok(())
}

/// Step 1: config file in `start/`.
fn ensure_config(
    start: &Path,
    root_name: Option<&str>,
    number_pad: Option<usize>,
    notices: &mut Vec<String>,
) -> Result<(), String> {
    let config_path = start.join(config::CONFIG_FILE);
    if config_path.is_file() {
        notices.push(format!(
            "{} already exists - skipped",
            config_path.display()
        ));
        return Ok(());
    }
    let pad = number_pad.unwrap_or(config::DEFAULT_NUMBER_PAD);
    let root_value = match root_name {
        Some(n) => format!("./{n}/"),
        None => ".".to_string(),
    };
    let json = format!("{{\n  \"root\": \"{root_value}\",\n  \"number-pad\": {pad}\n}}\n");
    fs::write(&config_path, json)
        .map_err(|e| format!("cannot write {}: {e}", config_path.display()))?;
    notices.push(format!("wrote {}", config_path.display()));
    Ok(())
}

/// Step 2: the PM root's git repository.
fn ensure_git_repo(pm_root: &Path, notices: &mut Vec<String>) -> Result<(), String> {
    if pm_root.join(".git").exists() {
        notices.push("git repository already present - skipped".to_string());
        return Ok(());
    }
    git_init(pm_root)?;
    notices.push(format!(
        "initialized git repository in {}",
        pm_root.display()
    ));
    Ok(())
}

/// Step 3: status directories inside the PM root.
fn ensure_status_dirs(pm_root: &Path, notices: &mut Vec<String>) -> Result<(), String> {
    for status in STATUS_DIRS {
        ensure_dir(&pm_root.join(status), notices)?;
    }
    Ok(())
}

/// Step 4: ignore tool-owned and PM-subdirectory entries in the repo that
/// contains `start`. Creates `.gitignore` when absent; de-duplicates entries.
fn ensure_gitignore_entries(
    start: &Path,
    entries: &[String],
    notices: &mut Vec<String>,
) -> Result<(), String> {
    let ignore_path = start.join(".gitignore");
    let mut content = fs::read_to_string(&ignore_path).unwrap_or_default();
    let mut changed = false;
    for entry in entries {
        if content.lines().any(|l| l.trim() == entry) {
            notices.push(format!(".gitignore already contains '{entry}' - skipped"));
            continue;
        }
        if !content.is_empty() && !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(entry);
        content.push('\n');
        changed = true;
        notices.push(format!("added '{entry}' to .gitignore"));
    }
    if changed {
        fs::write(&ignore_path, content)
            .map_err(|e| format!("cannot write {}: {e}", ignore_path.display()))?;
    }
    Ok(())
}

/// Step 5: skill copy in the directory the command runs in.
fn ensure_skill_copy(start: &Path, notices: &mut Vec<String>) -> Result<(), String> {
    let written = skill::ensure(start)?;
    if written {
        notices.push("wrote skill copy (SKILL.md)".to_string());
    } else {
        notices.push("skill copy already up to date - skipped".to_string());
    }
    Ok(())
}

/// Step 6: pre-commit hook in the PM root's git directory.
fn ensure_hook(pm_root: &Path, notices: &mut Vec<String>) -> Result<(), String> {
    let hook_path = hook::git_dir(pm_root)?.join("hooks/pre-commit");
    if hook_path.is_file() && !hook::is_ours(&hook_path) {
        notices.push(format!(
            "existing non-ageleia-pm hook at {} - skipped (use `update` to replace it)",
            hook_path.display()
        ));
        return Ok(());
    }
    hook::install(pm_root, false)?;
    notices.push(format!(
        "installed pre-commit hook ({})",
        hook_path.display()
    ));
    Ok(())
}

fn git_init(dir: &Path) -> Result<(), String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .arg("init")
        .arg("-q")
        .output()
        .map_err(|e| format!("cannot run git init in {}: {e}", dir.display()))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git init failed in {}: {}",
            dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ageleia-pm-init-{name}"));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn plain_init_creates_everything() {
        let dir = temp("plain");
        let notices = run(&dir, None, None).unwrap();
        assert!(!notices.is_empty());
        let cfg = fs::read_to_string(dir.join(config::CONFIG_FILE)).unwrap();
        assert!(cfg.contains("\"root\": \".\""), "{cfg}");
        assert!(cfg.contains("\"number-pad\": 4"), "{cfg}");
        assert!(dir.join(".git").is_dir());
        assert!(dir.join("In-Progress").is_dir());
        assert!(dir.join("Done").is_dir());
        let ignore = fs::read_to_string(dir.join(".gitignore")).unwrap();
        assert!(ignore.contains(SKILL_IGNORE_ENTRY), "{ignore}");
        assert!(dir.join(skill::SKILL_REL_PATH).is_file());
        assert!(hook::is_ours(&dir.join(".git/hooks/pre-commit")));
    }

    #[test]
    fn plain_init_rerun_skips() {
        let dir = temp("plain-rerun");
        run(&dir, None, None).unwrap();
        let before = fs::read_to_string(dir.join(config::CONFIG_FILE)).unwrap();
        let notices = run(&dir, None, None).unwrap();
        assert!(notices.iter().any(|n| n.contains("already exists")));
        assert_eq!(
            fs::read_to_string(dir.join(config::CONFIG_FILE)).unwrap(),
            before
        );
        // The hook is re-installed (refreshing the recorded exe path) and stays ours.
        assert!(hook::is_ours(&dir.join(".git/hooks/pre-commit")));
    }

    #[test]
    fn root_mode_nested_setup() {
        let dir = temp("root-mode");
        run(&dir, Some("pm".to_string()), Some(6)).unwrap();
        let cfg = fs::read_to_string(dir.join(config::CONFIG_FILE)).unwrap();
        assert!(cfg.contains("\"root\": \"./pm/\""), "{cfg}");
        assert!(cfg.contains("\"number-pad\": 6"), "{cfg}");
        let ignore = fs::read_to_string(dir.join(".gitignore")).unwrap();
        assert!(ignore.lines().any(|l| l == "pm/"), "{ignore}");
        assert!(ignore.contains(SKILL_IGNORE_ENTRY), "{ignore}");
        assert!(ignore.contains(config::CONFIG_FILE), "{ignore}");
        assert!(dir.join("pm/.git").is_dir());
        assert!(dir.join("pm/In-Progress").is_dir());
        assert!(dir.join("pm/Done").is_dir());
        assert!(dir.join(skill::SKILL_REL_PATH).is_file());
        assert!(hook::is_ours(&dir.join("pm/.git/hooks/pre-commit")));
    }

    #[test]
    fn gitignore_entry_not_duplicated() {
        let dir = temp("gitignore-dup");
        fs::write(dir.join(".gitignore"), "target/\npm/\n").unwrap();
        run(&dir, Some("pm".to_string()), None).unwrap();
        let ignore = fs::read_to_string(dir.join(".gitignore")).unwrap();
        assert_eq!(ignore.lines().filter(|l| *l == "pm/").count(), 1);
        assert_eq!(
            ignore.lines().filter(|l| *l == SKILL_IGNORE_ENTRY).count(),
            1
        );
    }

    #[test]
    fn foreign_hook_is_skipped_not_replaced() {
        let dir = temp("foreign-hook");
        Command::new("git")
            .arg("-C")
            .arg(&dir)
            .arg("init")
            .arg("-q")
            .output()
            .unwrap();
        fs::create_dir_all(dir.join(".git/hooks")).unwrap();
        fs::write(dir.join(".git/hooks/pre-commit"), "#!/bin/sh\nexit 0\n").unwrap();
        let notices = run(&dir, None, None).unwrap();
        assert!(notices.iter().any(|n| n.contains("non-ageleia-pm hook")));
        assert!(!hook::is_ours(&dir.join(".git/hooks/pre-commit")));
    }

    #[test]
    fn invalid_root_name_rejected() {
        let dir = temp("bad-name");
        assert!(run(&dir, Some("a/b".to_string()), None).is_err());
        assert!(run(&dir, Some("..".to_string()), None).is_err());
        assert!(run(&dir, Some(String::new()), None).is_err());
    }

    #[test]
    fn plain_init_honors_number_pad() {
        let dir = temp("plain-pad");
        run(&dir, None, Some(2)).unwrap();
        let cfg = fs::read_to_string(dir.join(config::CONFIG_FILE)).unwrap();
        assert!(cfg.contains("\"number-pad\": 2"), "{cfg}");
    }

    #[test]
    fn gitignore_without_trailing_newline() {
        let dir = temp("gitignore-no-newline");
        fs::write(dir.join(".gitignore"), "target/").unwrap(); // no trailing \n
        run(&dir, Some("pm".to_string()), None).unwrap();
        let ignore = fs::read_to_string(dir.join(".gitignore")).unwrap();
        assert_eq!(
            ignore,
            "target/\n.agents/skills/project-management/\npm/\n.ageleia-pm.json\n",
            "{ignore}"
        );
    }

    #[test]
    fn resumes_from_partial_state() {
        // Simulate an interrupted run: git repo present, but no config and no
        // status directories. Re-running must complete everything.
        let dir = temp("partial-resume");
        Command::new("git")
            .arg("-C")
            .arg(&dir)
            .arg("init")
            .arg("-q")
            .output()
            .unwrap();
        let notices = run(&dir, None, None).unwrap();
        assert!(
            notices
                .iter()
                .any(|n| n.contains("git repository already present"))
        );
        assert!(dir.join(config::CONFIG_FILE).is_file());
        assert!(dir.join("In-Progress").is_dir());
        assert!(dir.join("Done").is_dir());
        assert!(hook::is_ours(&dir.join(".git/hooks/pre-commit")));
        // And the result is now stable under a further re-run.
        assert!(run(&dir, None, None).is_ok());
    }
}
