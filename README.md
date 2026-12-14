# ageleia-pm

Project management in markdown and git, built for agent-assisted workflows. A coding agent creates tasks as directories with a `Plan.md` record, updates their status, moves finished work to `Done/`, and commits every change. The CLI checks the tree is well-formed, and a pre-commit hook runs that check on each commit.

The agent workflow is documented in [SKILL.md](.agents/skills/project-management/SKILL.md); read it for a quick overview of how tasks are created, moved, and completed.

## Install

With cargo (needs a Rust toolchain):

```console
$ cargo install ageleia-pm
```

Or download a prebuilt binary from the [Releases](https://github.com/guitarino/ageleia-pm/releases) page; no toolchain required.

## Usage

Set up project management in a repository:

```console
$ cd my-project
$ ageleia-pm init --root project-management
note: wrote /home/you/my-project/.ageleia-pm.json
note: created /home/you/my-project/project-management
note: initialized git repository in /home/you/my-project/project-management
note: created /home/you/my-project/project-management/In-Progress
note: created /home/you/my-project/project-management/Done
note: wrote skill copy (SKILL.md)
note: added '.agents/skills/project-management/' to .gitignore
note: added 'project-management/' to .gitignore
note: installed pre-commit hook (/home/you/my-project/project-management/.git/hooks/pre-commit)
init complete
```

Check the tree by hand, or let the hook check it for you:

```console
$ ageleia-pm validate
OK: /home/you/my-project/project-management is valid
```

Refresh the agent skill copy and the hook after upgrading the binary:

```console
$ ageleia-pm update          # skill and hooks
$ ageleia-pm update --skill  # only the skill copy
$ ageleia-pm update --hooks  # only the pre-commit hook
```

`init` without `--root` treats the current directory as the task root and writes `"root": "."` to the config. `init` is idempotent: steps that already ran are skipped with a notice, so re-running an interrupted setup finishes it.

## The task tree

`init --root project-management` creates this layout:

```
project-management/
├── In-Progress/              # not started, in progress, acceptance
│   └── 0001-Ageleia-PM-CLI/
│       ├── Plan.md           # the feature record
│       └── 0002-Validate-Command/
│           └── Plan.md       # a task record
└── Done/                     # finished tasks, same shape
```

A directory named `<number>-<Name>` holds one task. Pad numbers with leading zeros to the `number-pad` width, which defaults to 4. Names use Hyphenated Train-Case; acronyms stay uppercase. A task's ID is its numeric path without names, so `0001/0002` identifies exactly one task across both trees.

Move a task when its status changes: `git mv` the directory between `In-Progress/` and `Done/`, and set `Progress status` in the record to match. The validator rejects any mismatch, and a finished task must have all of its subtasks finished too.

## Task records

Every task directory holds a `Plan.md`:

```markdown
- Name: Validate command
- Type: feature
- Progress status: in progress

---

# Description

What the task does and why it exists.

# Implementation hints

Pointers for whoever picks the task up. Write N/A if there is nothing to add.

# Acceptance requirements

What proves the task is done. Write N/A if there is nothing to add.

---

- Blocked-by: 0001/0001
```

`Type` is one of `bug`, `feature`, or `maintenance`. `Progress status` is one of `not started`, `in progress`, `acceptance`, or `done`. The three sections must exist and be non-empty; `N/A` is a valid body. `Blocked-by` lists the numeric ID paths this task waits for. Write `none` when there are no dependencies, and remove an entry once that blocker is done. A task in `acceptance` status needs an `Acceptance.md` next to its `Plan.md`.

## The pre-commit hook

`init` and `update --hooks` install `.git/hooks/pre-commit`, a small POSIX script that runs `ageleia-pm validate`. A failing validation blocks the commit. If the hook is missing or stale, run `ageleia-pm update --hooks`; never bypass it with `--no-verify`. The script is plain sh, so it works on Linux, macOS, WSL, and Git for Windows (exe paths inside it are translated to forward slashes).

## Configuration

`.ageleia-pm.json` lives in the directory where you ran `init`:

```json
{
  "root": "./project-management/",
  "number-pad": 4
}
```

`root` is relative to this file. The CLI finds the config by searching upward from the current directory, so nested setups work: a repo can carry the config while the task tree lives in its own git repository.

## Agent skill

`init` and `update` copy an embedded SKILL.md to `.agents/skills/project-management/SKILL.md`. It teaches coding agents the workflow: create tasks under `In-Progress/`, commit on every change, move tasks to `Done/` when they finish, clear satisfied blockers. The copy compiled into the binary is the source of truth; run `update --skill` after upgrading. The copy is tool-owned: `init` adds `.agents/skills/project-management/` to your `.gitignore` so target repos never track or merge it. The ageleia-pm repo itself keeps its copy tracked.

## Building from source

```console
$ cargo build --release
$ cargo test
```

The release binary lands at `target/release/ageleia-pm`.