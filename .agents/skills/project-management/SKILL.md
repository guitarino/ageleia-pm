---
name: project-management
description: Manage project tasks as markdown files in a git-tracked {In-Progress,Done} directory tree. Use when creating, planning, starting, updating, or completing tasks, or when the user mentions tasks, tickets, or project status.
---

# Project management

Tasks live in a directory tree of markdown files, tracked by git.

## Find the root

Read `.ageleia-pm.json` (search upward from cwd) for `"root"` — the project-management root is relative to the file's directory. If no config exists, cwd is the root. Note: the root may or may not have its own `.git` (the user may track it inside the main repo instead); always work with paths relative to the root.

## Directory structure

```
{root}/
├── In-Progress/           # tasks with status: not started, in progress, acceptance
│   └── ####-{Feature}/    # e.g. 0001-Permissions-Menu
│       └── ####-{Task}/   # any depth of subtasks; each level has a Plan.md
│           └── Plan.md
└── Done/                  # tasks with status: done (same structure)
```

- Directory names: `{number-pad digits}-{Name}` (default pad 4, see `"number-pad"` in `.ageleia-pm.json`).
- Besides `In-Progress/` and `Done/`, the root may only contain tool-owned entries: `.git`, `.ageleia-pm.json`, `.agents/`, `.gitignore`.
- `{Name}` uses Hyphenated Train-Case: each word capitalized, joined with hyphens (e.g. `0001-Ageleia-PM-CLI`, `0002-Validate-Command`). Acronyms stay uppercase.
- Numbers are unique among siblings and are never reused for a different task under the same parent. Never renumber when moving between `In-Progress/` and `Done/` — use `git mv`.
- A task's **ID** is its numeric path without names (e.g. `0001/0002`); it identifies exactly one task project-wide, in both trees.
- When a task moves to `Done/` but its parent stays in `In-Progress/`, the parent may appear as a container under `Done/` too (no `Plan.md` there — the record stays with the parent's tree). Exactly one directory per ID path holds the `Plan.md`.
- A `done` task means all its subtasks are done: everything under a done task's ID must be under `Done/`. An in-progress task may have subtasks already done under `Done/`.
- Only `In-Progress/` and `Done/` may exist at the top level.

## Plan.md format

Every task directory contains a `Plan.md`:

```md
- Name: very short task name.
- Type: bug, feature or maintenance.
- Progress status: not started, in progress, acceptance or done.

---

# Description

One or more short paragraphs. Link designs/valuable assets here (use "N/A" if none).

# Implementation hints

Pointers for implementation: files to look into or change, design ideas. Initial brainstorming, not set in stone.

# Acceptance requirements

Tests that should pass (unit/integration/e2e) and screenshots/videos/gifs or validation steps the user should perform.

---

- Blocked-by: comma-separated direct blockers as numeric ID paths (e.g. `0001/0002`), or `none`.
```

Rules:
- Mandatory fields: `Name`, `Type`, `Progress status`, `Blocked-by`. Extra trailing fields (e.g. `Priority:`, `Severity:`) are allowed.
- All three sections must be present and non-empty (write `N/A` if there is nothing to say).
- `Blocked-by` lists only direct dependencies (one level) as numeric ID paths. Remove an entry as soon as that blocker is done. A blocker must exist.
- Status `done` ⇔ task lives under `Done/`; any other status ⇔ under `In-Progress/`.

## Workflow

1. **Create**: write the task under `In-Progress/` with `Progress status: not started`, then commit.
2. **Start**: user asks to start → set `in progress`, commit.
3. **Finish**:
   - No user acceptance needed → set `done`, `git mv` the task subtree to `Done/`, and remove any `Blocked-by` references to this task from other tasks — all landing in one commit. The validator runs on the whole working tree at every commit, so status and directory must match *at commit time*; a mismatched intermediate state blocks unrelated commits. The same rule applies when a feature completes: `git mv` its `Plan.md` and remaining tasks into the existing `Done/<feature>/` container and remove the empty `In-Progress/<feature>/`, in one commit.
   - Acceptance needed → set `acceptance`, add an `Acceptance-Assets/` subdirectory with screenshots/videos/gifs and an `Acceptance.md` next to `Plan.md` describing what the user should verify and how, link the assets there, commit. Keep the original Acceptance requirements in Plan.md unchanged.
4. **Accepted**: user confirms → set `done`, `git mv` to `Done/`, clear satisfied `Blocked-by` references, commit.

Evidence (terminal transcripts, checklists) may be stored in a task's `Acceptance-Assets/` at any time, including after completion — the validator ignores that directory.

## Committing

- Commit on every task change (create, status change, move, content edit). Suggested message: `task: <create|update|move|complete> <task-path>`.
- A native pre-commit hook runs `ageleia-pm validate`, which enforces the format and structure rules above. If it fails, fix the problem and commit again — never bypass with `--no-verify`.
- On success the hook prints `OK: <root> is valid`. When committing in the PM repo (output not suppressed, e.g. no `--quiet`), expect to see that line; if it is missing, the hook may not be installed — flag it to the user and suggest `ageleia-pm update --hooks` (or `init` for a fresh setup).
- If the root has no `.git` (tracked in the main repo), hooks are the user's responsibility; still keep every change committed.

## Maintenance

- `ageleia-pm update` refreshes this skill file and the pre-commit hook(s); `update --hooks` / `update --skill` do each individually.