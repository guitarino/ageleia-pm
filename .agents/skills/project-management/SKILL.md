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
- `{Name}` uses Hyphenated Train-Case: each word capitalized, joined with hyphens (e.g. `0001-Ageleia-PM-CLI`, `0002-Validate-Command`). Acronyms stay uppercase.
- Numbers are unique among siblings; top-level feature numbers are unique across the whole project (both trees). Never renumber when moving between `In-Progress/` and `Done/` — use `git mv`.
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

- Blocked-by: comma-separated direct blockers as paths relative to the root without status prefix (e.g. `0001-Ageleia-PM-CLI/0002-Validate-Command`), or `none`.
```

Rules:
- Mandatory fields: `Name`, `Type`, `Progress status`, `Blocked-by`. Extra trailing fields (e.g. `Priority:`, `Severity:`) are allowed.
- All three sections must be present and non-empty (write `N/A` if there is nothing to say).
- `Blocked-by` lists only direct dependencies (one level). Remove an entry as soon as that blocker is done. A blocker must exist.
- Status `done` ⇔ task lives under `Done/`; any other status ⇔ under `In-Progress/`.

## Workflow

1. **Create**: write the task under `In-Progress/` with `Progress status: not started`, then commit.
2. **Start**: user asks to start → set `in progress`, commit.
3. **Finish**:
   - No user acceptance needed → set `done`, `git mv` the task subtree to `Done/`, commit.
   - Acceptance needed → set `acceptance`, add an `Acceptance-Assets/` subdirectory with screenshots/videos/gifs and an `Acceptance.md` next to `Plan.md` describing what the user should verify and how, link the assets there, commit. Keep the original Acceptance requirements in Plan.md unchanged.
4. **Accepted**: user confirms → set `done`, `git mv` to `Done/`, commit.

## Committing

- Commit on every task change (create, status change, move, content edit). Suggested message: `task: <create|update|move|complete> <task-path>`.
- A native pre-commit hook runs `ageleia-pm validate`, which enforces the format and structure rules above. If it fails, fix the problem and commit again — never bypass with `--no-verify`.
- If the root has no `.git` (tracked in the main repo), hooks are the user's responsibility; still keep every change committed.

## Maintenance

- `ageleia-pm update` refreshes this skill file and the pre-commit hook(s); `update --hooks` / `update --skill` do each individually.