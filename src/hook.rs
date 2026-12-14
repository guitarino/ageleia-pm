//! Pre-commit hook generation and installation (used by `init` and `update`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Marker line identifying a hook script we installed, so `update` can safely
/// replace it without confirmation.
pub const MARKER: &str = "# Installed by ageleia-pm";

/// Generate the pre-commit hook script. `exe` is the recorded absolute path of
/// the ageleia-pm executable, used as fallback when it is not on PATH.
/// This template is the single source of truth: manual installs must copy it
/// verbatim (the `update` command regenerates installed copies).
pub fn script(exe: &Path) -> String {
    let exe = to_sh_path(exe);
    format!(
        r#"#!/bin/sh
{MARKER} - validates the project-management tree before each commit.
set -e
if command -v ageleia-pm >/dev/null 2>&1; then
    exec ageleia-pm validate
fi
exec "{exe}" validate
"#
    )
}

/// Convert an executable path to a form POSIX sh (including Git for Windows'
/// bundled sh) can exec safely. Windows drive paths use backslashes, which sh
/// treats as escapes, so they become forward slashes. The extended-length
/// prefix (`\\?\`) is stripped, and UNC paths (`\\server\share`,
/// `\\?\UNC\server\share`) become `//server/share` forms. Unix paths are
/// returned unchanged (a backslash is a legal Unix filename character).
pub fn to_sh_path(exe: &Path) -> String {
    let s = exe.to_string_lossy();
    let mut s = s.as_ref();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        s = rest;
        if let Some(unc) = s.strip_prefix(r"UNC\") {
            return format!("//{}", unc.replace('\\', "/"));
        }
    }
    if is_windows_drive_path(s) || s.starts_with(r"\\") {
        return s.replace('\\', "/");
    }
    s.to_string()
}

/// True for `C:\...` / `c:/...` style paths (drive letter + colon + separator).
fn is_windows_drive_path(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

/// Resolve the git directory for `dir` via `git rev-parse --git-dir`.
pub fn git_dir(dir: &Path) -> Result<PathBuf, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .arg("rev-parse")
        .arg("--git-dir")
        .output()
        .map_err(|e| format!("cannot run git in {}: {e}", dir.display()))?;
    if !out.status.success() {
        return Err(format!(
            "{} is not a git repository (git rev-parse --git-dir failed)",
            dir.display()
        ));
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let path = Path::new(&raw);
    Ok(if path.is_absolute() {
        path.to_path_buf()
    } else {
        dir.join(path)
    })
}

/// True when `path` exists and carries our install marker.
pub fn is_ours(path: &Path) -> bool {
    fs::read_to_string(path)
        .map(|s| s.contains(MARKER))
        .unwrap_or(false)
}

/// Write the hook script into `<hooks_dir>/pre-commit` (chmod +x), overwriting.
pub fn write_hook(hooks_dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(hooks_dir)
        .map_err(|e| format!("cannot create {}: {e}", hooks_dir.display()))?;
    let path = hooks_dir.join("pre-commit");
    let exe =
        std::env::current_exe().map_err(|e| format!("cannot determine executable path: {e}"))?;
    fs::write(&path, script(&exe)).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("cannot make {} executable: {e}", path.display()))?;
    }
    Ok(path)
}

/// Install the hook into `<git-dir>/hooks/pre-commit` (chmod +x).
///
/// An existing hook that carries our marker is always replaced. A foreign
/// hook is refused unless `force` is set (the interactive confirmation flow
/// lives in the `update` command). `.sample` files are separate names and thus
/// never conflict.
pub fn install(pm_root: &Path, force: bool) -> Result<PathBuf, String> {
    let hooks_dir = git_dir(pm_root)?.join("hooks");
    let path = hooks_dir.join("pre-commit");
    if path.is_file() && !force && !is_ours(&path) {
        return Err(format!(
            "refusing to overwrite existing hook {} (it is not an ageleia-pm hook)",
            path.display()
        ));
    }
    write_hook(&hooks_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) -> std::process::Output {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap()
    }

    fn git_repo(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ageleia-pm-hook-{name}"));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q"]);
        // Local identity for the throwaway repo only (never in the PM repo).
        git(&dir, &["config", "user.name", "Test"]);
        git(&dir, &["config", "user.email", "test@example.com"]);
        dir
    }

    #[test]
    fn script_contains_recorded_path() {
        let s = script(Path::new("/some/where/ageleia-pm"));
        assert!(s.starts_with("#!/bin/sh\n"));
        assert!(s.contains("/some/where/ageleia-pm"));
        assert!(s.contains("command -v ageleia-pm"));
        assert!(s.contains(MARKER));
    }

    #[test]
    fn to_sh_path_converts_windows_drive_paths() {
        assert_eq!(
            to_sh_path(Path::new("C:\\Program Files\\ageleia-pm\\ageleia-pm.exe")),
            "C:/Program Files/ageleia-pm/ageleia-pm.exe"
        );
        // Already-forward-slash Windows path stays as-is.
        assert_eq!(
            to_sh_path(Path::new("c:/tools/ageleia-pm.exe")),
            "c:/tools/ageleia-pm.exe"
        );
        // Unix paths are untouched, including backslash-named files.
        assert_eq!(
            to_sh_path(Path::new("/home/user/ageleia-pm")),
            "/home/user/ageleia-pm"
        );
        assert_eq!(
            to_sh_path(Path::new("./rel/weird\\name")),
            "./rel/weird\\name"
        );
    }

    #[test]
    fn to_sh_path_handles_windows_prefixes_and_unc() {
        // Extended-length prefix is stripped, drive path converts.
        assert_eq!(
            to_sh_path(Path::new(r"\\?\C:\Users\x\ageleia-pm.exe")),
            "C:/Users/x/ageleia-pm.exe"
        );
        // Both UNC spellings become //server/share forms.
        assert_eq!(
            to_sh_path(Path::new(r"\\?\UNC\server\share\app.exe")),
            "//server/share/app.exe"
        );
        assert_eq!(
            to_sh_path(Path::new(r"\\server\share\app.exe")),
            "//server/share/app.exe"
        );
        // A single leading backslash stays Unix (legal filename char).
        assert_eq!(to_sh_path(Path::new(r"\weird")), r"\weird");
    }

    #[test]
    fn script_uses_sh_safe_path() {
        let s = script(Path::new("C:\\dir\\ageleia-pm.exe"));
        assert!(s.contains("exec \"C:/dir/ageleia-pm.exe\" validate"), "{s}");
    }

    #[test]
    fn install_creates_executable_hook() {
        let repo = git_repo("install");
        let path = install(&repo, false).unwrap();
        assert!(path.is_file());
        assert!(is_ours(&path));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert!(mode & 0o111 != 0, "hook is not executable");
        }
    }

    #[test]
    fn sample_hook_does_not_block() {
        let repo = git_repo("sample");
        fs::create_dir_all(repo.join(".git/hooks")).unwrap();
        fs::write(
            repo.join(".git/hooks/pre-commit.sample"),
            "#!/bin/sh\nexit 0\n",
        )
        .unwrap();
        assert!(install(&repo, false).is_ok());
    }

    #[test]
    fn foreign_hook_blocks_without_force() {
        let repo = git_repo("foreign");
        fs::create_dir_all(repo.join(".git/hooks")).unwrap();
        let path = repo.join(".git/hooks/pre-commit");
        fs::write(&path, "#!/bin/sh\nexit 1\n").unwrap();
        assert!(install(&repo, false).is_err());
        assert!(install(&repo, true).is_ok());
        assert!(is_ours(&path));
    }

    #[test]
    fn our_hook_is_replaced_without_force() {
        let repo = git_repo("reinstall");
        install(&repo, false).unwrap();
        install(&repo, false).unwrap(); // idempotent reinstall
        assert!(is_ours(&repo.join(".git/hooks/pre-commit")));
    }

    #[test]
    fn non_repo_is_an_error() {
        let dir = std::env::temp_dir().join("ageleia-pm-hook-notrepo");
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        assert!(install(&dir, false).is_err());
    }

    #[cfg(unix)]
    fn make_executable(path: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        fs::write(path, body).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn script_prefers_path_when_available() {
        let dir = std::env::temp_dir().join("ageleia-pm-hook-dispatch-path");
        fs::remove_dir_all(&dir).ok();
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        make_executable(
            &bin.join("ageleia-pm"),
            "#!/bin/sh\necho PATH-HIT\nexit 7\n",
        );
        let hook = dir.join("pre-commit");
        make_executable(&hook, &script(Path::new("/nonexistent/ageleia-pm")));
        let out = Command::new("/bin/sh")
            .arg(&hook)
            .env("PATH", &bin)
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("PATH-HIT"));
        assert_eq!(out.status.code(), Some(7)); // exit code propagates
    }

    #[test]
    #[cfg(unix)]
    fn script_falls_back_to_recorded_exe() {
        let dir = std::env::temp_dir().join("ageleia-pm-hook-dispatch-fallback");
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("fake-exe.sh");
        make_executable(&exe, "#!/bin/sh\necho FALLBACK-HIT\nexit 3\n");
        let hook = dir.join("pre-commit");
        make_executable(&hook, &script(&exe));
        let empty_bin = dir.join("empty-bin");
        fs::create_dir_all(&empty_bin).unwrap();
        let out = Command::new("/bin/sh")
            .arg(&hook)
            .env("PATH", &empty_bin)
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("FALLBACK-HIT"));
        assert_eq!(out.status.code(), Some(3));
    }
}
