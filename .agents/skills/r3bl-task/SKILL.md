---
name: r3bl-task
description: >-
    Manage task lifecycle files in task/ (create, load, update, done) integrated with the
    R3BL Task Management VS Code extension (.vscode/task-spaces.json,
    .vscode/jump-points.json, and Task Stack). Use via /r3bl-task.
---

<!-- R3BL-MANAGED-SKILL: Canonical source in r3bl-vscode-extensions -->

# R3BL Task Management

Manage `task/*.md` plans across their lifecycle (`create`, `load`, `update`, `done`) while
staying synchronized with the R3BL Task Management VS Code extension (`task/*.md`
auto-pickup, `.vscode/task-spaces.json`, and `.vscode/jump-points.json`).

## Arguments

`/r3bl-task <action> [name]`

- `<action>`: `create`, `load`, `update`, or `done`.
- `[name]`: Task stem or filename (e.g., `task_feature_auth` or `task_feature_auth.md`),
  resolved to `task/<name>.md`. When omitted on `load`, `update`, or `done`, inspect
  `.vscode/task-spaces.json` (`taskSpaceStackIds` head) or list active `task/*.md` files.

## Task File Guardrails

Follow the workspace's `AGENTS.md` and `task/AGENTS.md` conventions:

- **Naming**: Use `snake_case` with semantic prefixes (`task_*.md`, `prd_*.md`,
  `content_*.md`).
- **Structure**: Plain-text first line (`Task: <Short Name>`, never `#`), short 2-5 word
  headings (`# Overview`, `# Direction & Guardrails`, `# Implementation Plan`,
  `## Phase N: ...`), flat `[ ]`/`[x]` checkboxes, and zero TOC blocks (`mktoc`/`doctoc`).
- **Directional integrity**: Lock in destination, ownership boundaries, invariants,
  candidate modules, and ordered phases upfront. Omit speculative code blocks and
  unverified type/function signatures; refine verified notes and modified-file checklists
  as each phase executes.
- **Manual review checkboxes**: Every phase ends with a **Mandatory manual review**
  checkbox list populated with touched files. Leave those boxes `[ ]` until the user
  explicitly approves them.
- **Formatting**: Run `prettier --write task/<name>.md` after creating or updating if
  `prettier` is available in the workspace.

## Actions

### 1. `create <name>`

1. Confirm a directional plan is aligned with the user (if no plan exists yet, research
   the problem space and align before writing).
2. Write `task/<name>.md` (appending `.md` if omitted) following the guardrails above.
3. Run `prettier --write task/<name>.md` when available.
4. Present the file for explicit user approval before editing code. Note in one line that
   `r3bl-task-management` auto-picks up `task/<name>.md` into **Available Task Spaces**;
   press <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> in the IDE to switch to it or push
   it onto the Task Stack.

### 2. `load [name]`

1. Resolve `task/<name>.md`. If `[name]` is omitted, check `.vscode/task-spaces.json` for
   the current Task Stack head (`taskSpaceStackIds` last entry) and resolve its
   `taskFile`; otherwise list active `task/*.md` files (excluding `AGENTS.md` and
   `README.md`) and ask which task to load.
2. Verify `task/<name>.md` exists. Read it and identify the first unchecked (`[ ]`) step.
3. **Load IDE spatial context (when present)**:
    - If `.vscode/task-spaces.json` exists and contains an entry whose `taskFile` matches
      `task/<name>.md`, inspect its `tabs` (open and pinned files) and check whether its
      `id` is on `taskSpaceStackIds`.
    - Using that entry's `id`, check `.vscode/jump-points.json` (`tasks[id].points` and
      `currentIndex`) to read the developer's recorded <kbd>Alt</kbd>+<kbd>U</kbd>
      exploration trail (`relativePath`, `line`, `symbolLabel`, `linePreview`).
4. Summarize the next unchecked step along with any loaded IDE tabs or jump points, then
   confirm with the user before starting implementation.

### 3. `update [name]`

1. Verify which steps in `task/<name>.md` have been implemented and validated using the
   workspace's fast check command from `AGENTS.md` (e.g., `./check.fish --quick` or
   `npm run compile`).
2. Mark completed implementation steps `[x]`, update brief verified notes if helpful, and
   record exact modified file paths as unchecked `[ ]` entries under the phase's
   **Mandatory manual review** list.
3. Run `prettier --write task/<name>.md` when available.
4. Once all implementation steps and manual review checkboxes are `[x]`, suggest running
   `/r3bl-task done <name>`.

### 4. `done [name]`

1. Verify that all implementation steps and **Mandatory manual review** checkboxes in
   `task/<name>.md` are marked `[x]`. If unchecked items remain, report them and stop.
2. Check `.vscode/task-spaces.json` for a Task Space linked to `task/<name>.md`:
    - **Linked or on the Task Stack (recommended IDE archival)**: Do NOT blindly move the
      file from the shell, because external deletion triggers `onDidDelete` without
      popping the IDE window back to a paused caller frame on `taskSpaceStackIds`.
      Instruct the user to press <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> (_Finish
      Current Task_) in the IDE so `r3bl-task-management` archives `task/<name>.md` to
      `task/done/`, prunes its jump points in `.vscode/jump-points.json`, and pops cleanly
      back to the parent task.
    - **Unlinked or user requests direct move**: Ensure `task/done/` exists and move
      `task/<name>.md` into `task/done/` (use `git mv` when tracked, adding a numeric
      suffix if a filename collision exists).
