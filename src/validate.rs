use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const STATUS_DIRS: [&str; 2] = ["In-Progress", "Done"];
const TASK_TYPES: [&str; 3] = ["bug", "feature", "maintenance"];
const PROGRESS_STATUSES: [&str; 4] = ["not started", "in progress", "acceptance", "done"];
const SECTIONS: [&str; 3] = [
    "Description",
    "Implementation hints",
    "Acceptance requirements",
];
const ASSETS_DIR: &str = "Acceptance-Assets";

/// Non-task entries allowed at the PM root: the status trees plus tool-owned
/// files/directories (plain `init` puts them at the root level).
const ALLOWED_TOP_LEVEL: [&str; 6] = [
    ".git",
    ".ageleia-pm.json",
    ".agents",
    ".gitignore",
    "In-Progress",
    "Done",
];

/// One directory occurrence of a task ID path (the same ID may exist under
/// both status trees: the record plus a mirror container).
struct Occurrence {
    tree: &'static str,
    dir: PathBuf,
    has_plan: bool,
}

/// Validate the whole project-management tree under `root`.
/// Returns one entry per problem; an empty vector means the tree is valid.
pub fn validate(root: &Path, number_pad: usize) -> Vec<String> {
    let root = match root.canonicalize() {
        Ok(r) => r,
        Err(e) => return vec![format!("cannot resolve root {}: {e}", root.display())],
    };
    let mut errors = Vec::new();
    if let Err(e) = check_top_level(&root, &mut errors) {
        errors.push(e);
    }
    let groups = collect_groups(&root, number_pad, &mut errors);
    let record_trees = check_id_paths(&groups, number_pad, &mut errors);
    check_done_descendants(&groups, &record_trees, number_pad, &mut errors);
    check_records(&groups, &record_trees, number_pad, &mut errors);
    errors
}

/// Top-level entries must be the status trees or tool-owned files (.git,
/// .ageleia-pm.json, .agents/, .gitignore); anything else is an error.
fn check_top_level(root: &Path, errors: &mut Vec<String>) -> Result<(), String> {
    let entries =
        fs::read_dir(root).map_err(|e| format!("cannot read root {}: {e}", root.display()))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if ALLOWED_TOP_LEVEL.contains(&name.as_str()) {
            continue;
        }
        errors.push(format!(
            "unexpected top-level entry '{name}': only In-Progress/, Done/ and tool-owned files are allowed"
        ));
    }
    Ok(())
}

/// Collect every task directory, grouped by its numeric ID path.
fn collect_groups(
    root: &Path,
    number_pad: usize,
    errors: &mut Vec<String>,
) -> HashMap<Vec<usize>, Vec<Occurrence>> {
    let mut groups: HashMap<Vec<usize>, Vec<Occurrence>> = HashMap::new();
    for status in STATUS_DIRS {
        let status_dir = root.join(status);
        if status_dir.is_dir() {
            walk(&status_dir, status, &[], &mut groups, number_pad, errors);
        }
    }
    groups
}

/// Per-ID-path rules: consistent name and exactly one Plan.md record.
/// Returns the tree each single-record ID path lives in.
fn check_id_paths(
    groups: &HashMap<Vec<usize>, Vec<Occurrence>>,
    number_pad: usize,
    errors: &mut Vec<String>,
) -> HashMap<Vec<usize>, &'static str> {
    let mut record_trees: HashMap<Vec<usize>, &'static str> = HashMap::new();
    let mut ids: Vec<Vec<usize>> = groups.keys().cloned().collect();
    ids.sort();
    for id in ids {
        let Some(occurrences) = groups.get(&id) else {
            continue;
        };
        let id_str = format_id(&id, number_pad);

        let names: HashSet<String> = occurrences.iter().map(|o| task_name(&o.dir)).collect();
        if names.len() > 1 {
            let mut list: Vec<String> = names.into_iter().collect();
            list.sort();
            errors.push(format!(
                "task id '{id_str}' is used for different names ({})",
                list.join(", ")
            ));
        }

        let records: Vec<&Occurrence> = occurrences.iter().filter(|o| o.has_plan).collect();
        match records.len() {
            0 => errors.push(format!(
                "task '{id_str}' ({}) has no Plan.md",
                occurrences[0].dir.display()
            )),
            1 => {
                record_trees.insert(id, records[0].tree);
            }
            _ => errors.push(format!(
                "task '{id_str}' has a Plan.md in more than one place (duplicate record)"
            )),
        }
    }
    record_trees
}

/// A done task must not have occurrences or descendants under In-Progress/.
fn check_done_descendants(
    groups: &HashMap<Vec<usize>, Vec<Occurrence>>,
    record_trees: &HashMap<Vec<usize>, &'static str>,
    number_pad: usize,
    errors: &mut Vec<String>,
) {
    let mut done_ids: Vec<&Vec<usize>> = record_trees
        .iter()
        .filter(|(_, tree)| **tree == "Done")
        .map(|(id, _)| id)
        .collect();
    done_ids.sort();
    for id in done_ids {
        for occ in groups.get(id).into_iter().flatten() {
            if occ.tree != "Done" {
                errors.push(format!(
                    "task '{}' is done but also exists under {}/",
                    format_id(id, number_pad),
                    occ.tree
                ));
            }
        }
        for other in groups
            .keys()
            .filter(|o| o.len() > id.len() && o.starts_with(id.as_slice()))
        {
            if groups
                .get(other)
                .into_iter()
                .flatten()
                .any(|o| o.tree == "In-Progress")
            {
                errors.push(format!(
                    "task '{}' is a subtask of done task '{}' and must be under Done/",
                    format_id(other, number_pad),
                    format_id(id, number_pad)
                ));
            }
        }
    }
}

/// Content checks on every task record.
fn check_records(
    groups: &HashMap<Vec<usize>, Vec<Occurrence>>,
    record_trees: &HashMap<Vec<usize>, &'static str>,
    number_pad: usize,
    errors: &mut Vec<String>,
) {
    let mut ids: Vec<Vec<usize>> = groups.keys().cloned().collect();
    ids.sort();
    for id in ids {
        let Some(record) = groups.get(&id).into_iter().flatten().find(|o| o.has_plan) else {
            continue;
        };
        validate_record(
            &record.dir,
            &id,
            record.tree,
            record_trees,
            number_pad,
            errors,
        );
    }
}

/// The Name portion of a `{pad digits}-{Name}` directory (after the first hyphen).
fn task_name(dir: &Path) -> String {
    let name = dir.file_name().unwrap().to_string_lossy().to_string();
    name.split('-').skip(1).collect::<Vec<_>>().join("-")
}

fn format_id(id: &[usize], number_pad: usize) -> String {
    id.iter()
        .map(|n| format!("{n:0width$}", width = number_pad))
        .collect::<Vec<_>>()
        .join("/")
}

/// Recursively collect task directories below a status dir.
/// `parent_id` is the numeric ID path of the parent (empty at the top).
fn walk(
    dir: &Path,
    tree: &'static str,
    parent_id: &[usize],
    groups: &mut HashMap<Vec<usize>, Vec<Occurrence>>,
    number_pad: usize,
    errors: &mut Vec<String>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ASSETS_DIR {
            continue;
        }
        let (num, _name_part) = match split_name(&name, number_pad) {
            Some(v) => v,
            None => {
                errors.push(format!(
                    "directory '{}' does not match the pattern '{pad}-{{Name}}' (number-pad={number_pad})",
                    entry.path().display(),
                    pad = "0".repeat(number_pad)
                ));
                continue;
            }
        };
        let mut id = parent_id.to_vec();
        id.push(num);
        groups.entry(id.clone()).or_default().push(Occurrence {
            tree,
            dir: entry.path(),
            has_plan: entry.path().join("Plan.md").is_file(),
        });
        walk(&entry.path(), tree, &id, groups, number_pad, errors);
    }
}

/// Split `{pad digits}-{Name}` into (number, name).
fn split_name(name: &str, number_pad: usize) -> Option<(usize, String)> {
    let digits: String = name.chars().take(number_pad).collect();
    if digits.len() != number_pad || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let rest = name[number_pad..].strip_prefix('-')?;
    if rest.is_empty() {
        return None;
    }
    Some((digits.parse().ok()?, rest.to_string()))
}

fn validate_record(
    dir: &Path,
    id: &[usize],
    tree: &str,
    record_trees: &HashMap<Vec<usize>, &'static str>,
    number_pad: usize,
    errors: &mut Vec<String>,
) {
    let id_str = format_id(id, number_pad);
    let content = match fs::read_to_string(dir.join("Plan.md")) {
        Ok(c) => c,
        Err(_) => return, // presence already checked
    };

    // Fields: first occurrence of `- Key: value` lines anywhere in the document.
    let mut fields: HashMap<String, String> = HashMap::new();
    for line in content.lines() {
        let Some(rest) = line.strip_prefix("- ") else {
            continue;
        };
        let Some((key, value)) = rest.split_once(':') else {
            continue;
        };
        fields
            .entry(key.trim().to_string())
            .or_insert_with(|| value.trim().to_string());
    }
    for key in ["Name", "Type", "Progress status", "Blocked-by"] {
        if !fields.contains_key(key) {
            errors.push(format!("task '{id_str}': missing mandatory field '{key}'"));
        }
    }
    if let Some(t) = fields.get("Type") {
        if !TASK_TYPES.contains(&t.as_str()) {
            errors.push(format!(
                "task '{id_str}': invalid Type '{t}' (expected bug, feature or maintenance)"
            ));
        }
    }
    if let Some(p) = fields.get("Progress status") {
        if !PROGRESS_STATUSES.contains(&p.as_str()) {
            errors.push(format!(
                "task '{id_str}': invalid Progress status '{p}' (expected not started, in progress, acceptance or done)"
            ));
        }
    }

    // Sections must exist and be non-empty.
    let mut current: Option<usize> = None;
    let mut has_content = [false; 3];
    for line in content.lines() {
        if let Some(section) = line.strip_prefix("# ") {
            current = SECTIONS.iter().position(|s| *s == section.trim());
            continue;
        }
        if let Some(idx) = current {
            if !line.trim().is_empty() {
                has_content[idx] = true;
            }
        }
    }
    for (i, section) in SECTIONS.iter().enumerate() {
        if !content.lines().any(|l| l.trim() == format!("# {section}")) {
            errors.push(format!("task '{id_str}': missing section '# {section}'"));
        } else if !has_content[i] {
            errors.push(format!(
                "task '{id_str}': section '# {section}' is empty (write N/A if there is nothing to say)"
            ));
        }
    }

    // Progress status must match the status directory.
    if let Some(p) = fields.get("Progress status") {
        let expected = if p == "done" { "Done" } else { "In-Progress" };
        if tree != expected {
            errors.push(format!(
                "task '{id_str}': progress status '{p}' requires the task to live under {expected}/ (currently under {tree}/)"
            ));
        }
    }

    // Blocked-by: comma-separated numeric ID paths.
    if let Some(blocked) = fields.get("Blocked-by") {
        if blocked != "none" {
            for blocker in blocked.split(',').map(|b| b.trim()) {
                if blocker.is_empty() {
                    errors.push(format!("task '{id_str}': empty entry in Blocked-by"));
                    continue;
                }
                match parse_id(blocker, number_pad) {
                    None => errors.push(format!(
                        "task '{id_str}': invalid Blocked-by entry '{blocker}' (expected numeric ID path like 0001/0002)"
                    )),
                    Some(bid) => match record_trees.get(&bid).copied() {
                        None => errors.push(format!(
                            "task '{id_str}': Blocked-by references unknown task '{blocker}'"
                        )),
                        Some("Done") => errors.push(format!(
                            "task '{id_str}': blocker '{blocker}' is done; remove it from Blocked-by"
                        )),
                        Some(_) => {}
                    },
                }
            }
        }
    }

    // Acceptance status requires Acceptance.md next to Plan.md.
    if fields.get("Progress status").map(|p| p == "acceptance") == Some(true)
        && !dir.join("Acceptance.md").is_file()
    {
        errors.push(format!(
            "task '{id_str}': status 'acceptance' requires Acceptance.md next to Plan.md"
        ));
    }
}

/// Parse a numeric ID path like `0001/0002` (each component exactly `number_pad` digits).
fn parse_id(s: &str, number_pad: usize) -> Option<Vec<usize>> {
    s.split('/')
        .map(|part| {
            if part.len() == number_pad && part.chars().all(|c| c.is_ascii_digit()) {
                part.parse().ok()
            } else {
                None
            }
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;

    pub fn fixture(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ageleia-pm-validate-{name}"));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub fn plan(name: &str, task_type: &str, progress: &str, blocked_by: &str) -> String {
        format!(
            "- Name: {name}\n- Type: {task_type}\n- Progress status: {progress}\n\n---\n\n# Description\n\nN/A\n\n# Implementation hints\n\nN/A\n\n# Acceptance requirements\n\nN/A\n\n---\n\n- Blocked-by: {blocked_by}\n"
        )
    }

    pub fn task(root: &Path, status: &str, rel: &str, plan: String) -> PathBuf {
        let dir = root.join(status).join(rel);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Plan.md"), plan).unwrap();
        dir
    }

    pub fn errors_of(root: &Path) -> String {
        validate(root, 4).join("\n")
    }

    #[test]
    fn valid_tree_passes() {
        let root = fixture("valid");
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            plan("Feat", "feature", "in progress", "none"),
        );
        task(
            &root,
            "In-Progress",
            "0001-Feat/0001-Sub",
            plan("Sub", "bug", "not started", "0001"),
        );
        task(
            &root,
            "Done",
            "0002-Old",
            plan("Old", "maintenance", "done", "none"),
        );
        fs::create_dir_all(root.join(".git")).unwrap(); // ignored
        fs::write(root.join(".ageleia-pm.json"), "{}").unwrap(); // tool-owned, allowed
        fs::create_dir_all(root.join(".agents")).unwrap(); // tool-owned, allowed
        fs::write(root.join(".gitignore"), "target/\n").unwrap(); // tool-owned, allowed
        assert_eq!(errors_of(&root), "");
    }

    #[test]
    fn mirror_container_is_valid() {
        let root = fixture("mirror");
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            plan("Feat", "feature", "in progress", "none"),
        );
        task(
            &root,
            "In-Progress",
            "0001-Feat/0002-X",
            plan("X", "feature", "not started", "none"),
        );
        // Done-side container without Plan.md, holding a done subtask.
        task(
            &root,
            "Done",
            "0001-Feat/0003-Y",
            plan("Y", "feature", "done", "none"),
        );
        fs::create_dir_all(root.join("Done/0001-Feat")).unwrap();
        assert_eq!(errors_of(&root), "");
    }

    #[test]
    fn invalid_type_and_status() {
        let root = fixture("bad-enums");
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            plan("Feat", "chore", "wip", "none"),
        );
        let errors = errors_of(&root);
        assert!(errors.contains("invalid Type 'chore'"));
        assert!(errors.contains("invalid Progress status 'wip'"));
    }

    #[test]
    fn missing_mandatory_field() {
        let root = fixture("missing-field");
        fs::create_dir_all(root.join("In-Progress/0001-Feat")).unwrap();
        fs::write(
            root.join("In-Progress/0001-Feat/Plan.md"),
            "- Name: Feat\n- Type: feature\n- Progress status: not started\n\n---\n\n# Description\n\nN/A\n\n# Implementation hints\n\nN/A\n\n# Acceptance requirements\n\nN/A\n",
        )
        .unwrap();
        assert!(errors_of(&root).contains("missing mandatory field 'Blocked-by'"));
    }

    #[test]
    fn empty_section_fails() {
        let root = fixture("empty-section");
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            plan("Feat", "feature", "not started", "none")
                .replace("# Description\n\nN/A", "# Description\n\n"),
        );
        assert!(errors_of(&root).contains("section '# Description' is empty"));
    }

    #[test]
    fn status_directory_mismatch() {
        let root = fixture("mismatch");
        task(
            &root,
            "Done",
            "0001-Feat",
            plan("Feat", "feature", "in progress", "none"),
        );
        task(
            &root,
            "In-Progress",
            "0002-Other",
            plan("Other", "feature", "done", "none"),
        );
        let errors = errors_of(&root);
        assert!(errors.contains("requires the task to live under Done/"));
        assert!(errors.contains("requires the task to live under In-Progress/"));
    }

    #[test]
    fn id_used_for_different_names() {
        let root = fixture("name-clash");
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            plan("Feat", "feature", "not started", "none"),
        );
        task(
            &root,
            "Done",
            "0001-Dup",
            plan("Dup", "feature", "done", "none"),
        );
        assert!(errors_of(&root).contains("used for different names"));
    }

    #[test]
    fn done_parent_with_in_progress_child() {
        let root = fixture("done-parent");
        task(
            &root,
            "Done",
            "0001-Old",
            plan("Old", "feature", "done", "none"),
        );
        task(
            &root,
            "In-Progress",
            "0001-Old/0002-Sub",
            plan("Sub", "feature", "not started", "none"),
        );
        let errors = errors_of(&root);
        assert!(errors.contains("is done but also exists under In-Progress/"));
        assert!(errors.contains("must be under Done/"));
    }

    #[test]
    fn bad_name_pattern() {
        let root = fixture("bad-name");
        task(
            &root,
            "In-Progress",
            "1-NoPad",
            plan("NoPad", "feature", "not started", "none"),
        );
        assert!(errors_of(&root).contains("does not match the pattern"));
    }

    #[test]
    fn blocked_by_numeric_checks() {
        let root = fixture("blocked");
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            plan("Feat", "feature", "not started", "none"),
        );
        task(
            &root,
            "In-Progress",
            "0002-Other",
            plan("Other", "feature", "not started", "0001, 9999"),
        );
        task(
            &root,
            "Done",
            "0003-Old",
            plan("Old", "feature", "done", "none"),
        );
        task(
            &root,
            "In-Progress",
            "0004-Stale",
            plan("Stale", "feature", "not started", "0003"),
        );
        let errors = errors_of(&root);
        assert!(errors.contains("unknown task '9999'"));
        assert!(errors.contains("blocker '0003' is done"));
    }

    #[test]
    fn acceptance_requires_acceptance_md() {
        let root = fixture("acceptance");
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            plan("Feat", "feature", "acceptance", "none"),
        );
        assert!(errors_of(&root).contains("requires Acceptance.md"));
        fs::write(
            root.join("In-Progress/0001-Feat/Acceptance.md"),
            "# Acceptance\n\nN/A\n",
        )
        .unwrap();
        assert_eq!(errors_of(&root), "");
    }

    #[test]
    fn missing_plan_and_junk_top_level() {
        let root = fixture("junk");
        fs::create_dir_all(root.join("In-Progress/0001-Feat/0001-Sub")).unwrap(); // leaf without Plan.md
        fs::create_dir_all(root.join("Notes")).unwrap();
        let errors = errors_of(&root);
        assert!(errors.contains("has no Plan.md"));
        assert!(errors.contains("unexpected top-level entry 'Notes'"));
    }

    #[test]
    fn duplicate_record_across_trees() {
        let root = fixture("dup-record");
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            plan("Feat", "feature", "not started", "none"),
        );
        task(
            &root,
            "Done",
            "0001-Feat",
            plan("Feat", "feature", "done", "none"),
        );
        assert!(errors_of(&root).contains("duplicate record"));
    }
}

#[cfg(test)]
mod extra_tests {
    use super::tests::*;
    use super::*;

    #[test]
    fn missing_section_heading() {
        let root = fixture("missing-section");
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            "- Name: Feat\n- Type: feature\n- Progress status: not started\n\n---\n\n# Implementation hints\n\nN/A\n\n# Acceptance requirements\n\nN/A\n\n---\n\n- Blocked-by: none\n".to_string(),
        );
        assert!(errors_of(&root).contains("missing section '# Description'"));
    }

    #[test]
    fn blocked_by_malformed_and_empty() {
        let root = fixture("blocked-malformed");
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            plan("Feat", "feature", "not started", "none"),
        );
        task(
            &root,
            "In-Progress",
            "0002-Bad",
            plan("Bad", "feature", "not started", "0001/02"),
        );
        task(
            &root,
            "In-Progress",
            "0003-Names",
            plan("Names", "feature", "not started", "0001-Feat/0002-Bad"),
        );
        task(
            &root,
            "In-Progress",
            "0004-Empty",
            plan("Empty", "feature", "not started", "0001, "),
        );
        let errors = errors_of(&root);
        assert!(errors.contains("invalid Blocked-by entry '0001/02'"));
        assert!(errors.contains("invalid Blocked-by entry '0001-Feat/0002-Bad'"));
        assert!(errors.contains("empty entry in Blocked-by"));
    }

    #[test]
    fn custom_number_pad() {
        let root = fixture("pad-6");
        task(
            &root,
            "In-Progress",
            "000001-Feat",
            plan("Feat", "feature", "not started", "none"),
        );
        task(
            &root,
            "In-Progress",
            "000001-Feat/000002-Sub",
            plan("Sub", "bug", "in progress", "000001"),
        );
        assert_eq!(validate(&root, 6).join("\n"), "");
        // The same tree must fail under the default pad of 4.
        assert!(
            validate(&root, 4)
                .iter()
                .any(|e| e.contains("does not match the pattern"))
        );
    }

    #[test]
    fn acceptance_assets_are_skipped() {
        let root = fixture("assets");
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            plan("Feat", "feature", "acceptance", "none"),
        );
        fs::write(
            root.join("In-Progress/0001-Feat/Acceptance.md"),
            "# Acceptance\n\nN/A\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("In-Progress/0001-Feat/Acceptance-Assets")).unwrap();
        fs::write(
            root.join("In-Progress/0001-Feat/Acceptance-Assets/shot.png"),
            "fake png",
        )
        .unwrap();
        assert_eq!(errors_of(&root), "");
    }

    #[test]
    fn deep_nesting() {
        let root = fixture("deep");
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            plan("Feat", "feature", "in progress", "none"),
        );
        task(
            &root,
            "In-Progress",
            "0001-Feat/0001-A",
            plan("A", "feature", "in progress", "0001"),
        );
        task(
            &root,
            "In-Progress",
            "0001-Feat/0001-A/0001-B",
            plan("B", "bug", "not started", "0001/0001"),
        );
        assert_eq!(errors_of(&root), "");
    }

    #[test]
    fn empty_root_and_top_level_files() {
        let root = fixture("empty-root");
        assert_eq!(errors_of(&root), "");
        fs::write(root.join("README.md"), "hi").unwrap();
        assert!(errors_of(&root).contains("unexpected top-level entry 'README.md'"));
    }
}

#[cfg(test)]
mod top_level_tests {
    use super::tests::*;
    use super::*;

    #[test]
    fn tool_owned_top_level_entries_allowed() {
        let root = fixture("tool-top-level");
        fs::write(root.join(".ageleia-pm.json"), r#"{"root": "."}"#).unwrap();
        fs::create_dir_all(root.join(".agents/skills/project-management")).unwrap();
        fs::write(root.join(".gitignore"), "/target\n").unwrap();
        task(
            &root,
            "In-Progress",
            "0001-Feat",
            plan("Feat", "feature", "not started", "none"),
        );
        assert_eq!(errors_of(&root), "");
    }
}
