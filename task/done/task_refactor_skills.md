Task: Consolidate & Standardize Agent Skills in R3BL Task Management

# Overview

Consolidate reusable `.agents/skills/` definitions inside the `r3bl-task-management` VS
Code extension (`~/github/r3bl-vscode-extensions`) so all R3BL and `AGENTS.md`-driven
workspaces automatically receive a unified, up-to-date skill set without cross-repo drift.
Standardize exclusively on `AGENTS.md`, `.agents/skills/`, and LLM coding agents
(`agy-cli`), removing all legacy Claude, Anthropic, Gemini CLI, `CLAUDE.md`, `GEMINI.md`,
`.claude`, `.gemini`, and `.agent` references across both `~/github/roc-binaries` and
`~/github/r3bl-vscode-extensions`.

# Direction & Guardrails

- **Single flat canonical bundle in `r3bl-task-management`**: Store all reusable skills
  (including supporting `.md` files) flat under
  `packages/r3bl-task-management/templates/skills/<skill-name>/` with no Core-vs-Rust pack
  split:
    - **26 unified skills**: `r3bl-task` (new skill replacing `r3bl-task-command.md`),
      `audit-task`, `fix-issue`, `review-pr`, `code-review`, `create-pr`, `merge-pr`,
      `create-commit-message`, `caveman`, `subagent`, `analyze-log-files`,
      `design-philosophy`, `design-cli-args`, `organize-modules`, `organize-tests`,
      `check-bounds-safety`, `concurrency-safety`, `fast-string-allocations`,
      `write-documentation`, `write-structured-tracing`, `remove-crate-prefix`,
      `run-clippy`, `check-code-quality`, `check-test-coverage`, `safe-renaming`, and
      `batch-refactor-with-sub-agents`.
    - **3 repo-local skills left solely in `roc-binaries/.agents/skills/`**:
      `release-crate`, `analyze-performance`, and `test-cross-platform` (private R3BL
      repos continue inheriting ROC skills via their own `.agents/skills.json`).
- **Portability & zero token waste across languages**:
    - Every Rust-specific skill includes `Rust` in its YAML frontmatter `description` so
      agents leave it dormant (zero body tokens loaded) in non-Rust repos.
    - Cross-language workflow skills (`r3bl-task`, `fix-issue`, `review-pr`,
      `code-review`, `subagent`) defer fast/full build commands to the workspace's
      `AGENTS.md` and scope `.rs` layout checks in `code-review` to `.rs` files.
    - Remove hardcoded repo paths (`~/github/roc` in `safe-renaming`; treat
      `/tmp/r3bl_tui/log.txt` as one example in `analyze-log-files`).
- **IDE spatial context synergy in `r3bl-task`**:
    - `create`: Writes a lean directional `task/{task,prd,content}_<name>.md` file
      (auto-picked up by the extension's `task/*.md` watcher) and reminds the user of
      <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd>.
    - `load`: Reads `task/<name>.md` plus any matching entry in `.vscode/task-spaces.json`
      (open/pinned `tabs` and `taskSpaceStackIds` `[HEAD]`) and `.vscode/jump-points.json`
      (<kbd>Alt</kbd>+<kbd>U</kbd> exploration trail).
    - `update`: Updates progress checkboxes and concise verified phase notes.
    - `done`: Checks `.vscode/task-spaces.json`; when linked or on the Task Stack, prompts
      the user to press <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> (_Finish Current
      Task_) in the IDE so archival to `task/done/`, jump-point pruning, and caller stack
      popping happen atomically.
- **Workspace-only, project-aware default-on sync (opt-out)**:
    - Never write to machine-global directories (`~/.gemini/`, `~/.claude/`). Scope all
      writes strictly to `<workspace>/.agents/skills/`.
    - Add setting `r3bl-task-management.autoSyncAgentSkills` (default `true`) plus manual
      command `"Task Management: Sync Coding Agent Skills"`.
    - When `autoSyncAgentSkills` is `true`, auto-install and SHA-256 sync
      `<workspace>/.agents/skills/` on IDE activation whenever the workspace contains
      `AGENTS.md`, `.agents/`, `task/`, or `.vscode/task-spaces.json`, and also trigger
      sync when creating a Task Space. Remove the legacy install prompt dialog.
    - Sync only the 26 managed skill folder names (leaving unmanaged repo-local skill
      folders untouched). Before modifying an existing skill folder, check
      `git status --porcelain -- .agents/skills/<name>`; skip that skill with a status bar
      warning if uncommitted local edits exist. Clean up legacy
      `.agent/commands/r3bl-task.md` when clean in git.
- **Consistent `task/` exclusion filter & `AGENTS.md` standardization**:
    - Centralize `["AGENTS.md", "README.md"]` exclusions across `getTaskFiles()`,
      `handleFileCreate()`, and `promptTaskSpaceDetails()` in `r3bl-task-management`.
    - Purge all `CLAUDE.md`, `GEMINI.md`, Claude, Anthropic, Gemini CLI, `.claude`,
      `.gemini`, and `.agent` references from code, `package.json` metadata, READMEs,
      obsolete screenshots, and `AGENTS.md` files in both repos.

# Implementation Plan

## Phase 0: Lean Planning Rules

Target repository: `~/github/roc-binaries`.

- [x] Replace exact-signature and verbose Design Doc mandates with lean directional task
      planning rules across `fix-issue`, `review-pr`, `audit-task`, root `AGENTS.md`, and
      `task/AGENTS.md`.
- [x] **Mandatory manual review:** Verify every file modified in this phase for correct
      implementation and ensure no regressions.
    - [x] `.agents/skills/fix-issue/SKILL.md`
    - [x] `.agents/skills/review-pr/SKILL.md`
    - [x] `.agents/skills/audit-task/SKILL.md`
    - [x] `AGENTS.md`
    - [x] `task/AGENTS.md`

## Phase 1: Portable Skill Set

Target repository: `~/github/roc-binaries`.

- [x] Author `.agents/skills/r3bl-task/SKILL.md` with `.vscode/task-spaces.json`,
      `.vscode/jump-points.json`, and <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd>
      integration, and map `/r3bl-task` to `r3bl-task` in root `AGENTS.md`.
- [x] Update Rust-specific skill frontmatter descriptions to explicitly mention `Rust`,
      generalize build-check commands in cross-language workflow skills to defer to
      `AGENTS.md`, and remove hardcoded `~/github/roc` path assumptions.
- [x] Remove remaining Claude / `.claude` references from `AGENTS.md`,
      `build-infra/AGENTS.md`, `rust-analyzer-mcp-server/AGENTS.md`, and
      `.agents/skills/release-crate/SKILL.md`.
- [x] **Mandatory manual review:** Verify every file modified in this phase for correct
      implementation and ensure no regressions.
    - [x] `.agents/skills/r3bl-task/SKILL.md`
    - [x] `.agents/skills/analyze-log-files/SKILL.md`
    - [x] `.agents/skills/batch-refactor-with-sub-agents/SKILL.md`
    - [x] `.agents/skills/check-bounds-safety/SKILL.md`
    - [x] `.agents/skills/check-test-coverage/SKILL.md`
    - [x] `.agents/skills/code-review/SKILL.md`
    - [x] `.agents/skills/concurrency-safety/SKILL.md`
    - [x] `.agents/skills/design-cli-args/SKILL.md`
    - [x] `.agents/skills/fast-string-allocations/SKILL.md`
    - [x] `.agents/skills/fix-issue/SKILL.md`
    - [x] `.agents/skills/organize-modules/SKILL.md`
    - [x] `.agents/skills/organize-tests/SKILL.md`
    - [x] `.agents/skills/release-crate/SKILL.md`
    - [x] `.agents/skills/remove-crate-prefix/SKILL.md`
    - [x] `.agents/skills/review-pr/SKILL.md`
    - [x] `.agents/skills/run-clippy/SKILL.md`
    - [x] `.agents/skills/safe-renaming/SKILL.md`
    - [x] `.agents/skills/subagent/SKILL.md`
    - [x] `.agents/skills/write-structured-tracing/SKILL.md`
    - [x] `AGENTS.md`
    - [x] `build-infra/AGENTS.md`
    - [x] `rust-analyzer-mcp-server/AGENTS.md`

## Phase 2: Extension Sync Engine

Target repository: `~/github/r3bl-vscode-extensions`.

- [x] Copy the 26 unified skill directories (with all supporting `.md` files) into
      `packages/r3bl-task-management/templates/skills/` and delete legacy
      `templates/r3bl-task-command.md` and `.agent/commands/r3bl-task.md`.
- [x] Rewrite `packages/r3bl-task-management/src/codingAgentIntegration.ts` for
      workspace-only `.agents/skills/` directory SHA-256 sync, project-aware default-on
      trigger (`AGENTS.md`, `.agents/`, `task/`, `.vscode/task-spaces.json`, or Task Space
      creation), `autoSyncAgentSkills` opt-out setting, dirty-tree guard, and legacy
      `.agent/commands/r3bl-task.md` cleanup.
- [x] Apply shared `["AGENTS.md", "README.md"]` exclusions in `taskSpaceManager.ts`
      (`getTaskFiles`, `handleFileCreate`) and `ui.ts` (`promptTaskSpaceDetails`), remove
      obsolete install-prompt calls, and wire startup/task-creation sync in `extension.ts`
      and `ui.ts`.
- [x] Add Jest unit tests covering default-on trigger rules, opt-out setting, directory
      SHA-256 sync, repo-local skill preservation, dirty-tree skip guard, and `task/` file
      exclusions.
- [x] **Mandatory manual review:** Verify every file modified in this phase for correct
      implementation and ensure no regressions.
    - [x] `packages/r3bl-task-management/src/codingAgentIntegration.ts`
    - [x] `packages/r3bl-task-management/src/extension.ts`
    - [x] `packages/r3bl-task-management/src/taskSpaceManager.ts`
    - [x] `packages/r3bl-task-management/src/ui.ts`
    - [x] `packages/r3bl-task-management/src/__tests__/codingAgentIntegration.test.ts`
    - [x] `packages/r3bl-task-management/templates/skills/` (26 unified skills; deleted
          `templates/r3bl-task-command.md` and `.agent/commands/r3bl-task.md`)

## Phase 3: Metadata & Docs

Target repository: `~/github/r3bl-vscode-extensions`.

- [x] Replace Claude / Gemini CLI keywords and command metadata in `package.json` across
      `r3bl-task-management`, `r3bl-copy-selection-path-and-range`, and
      `r3bl-extension-pack`.
- [x] Update root `AGENTS.md` (including lean directional planning alignment) plus package
      `README.md` and `AGENTS.md` files (`r3bl-task-management`, `r3bl-extension-pack`,
      `r3bl-copy-selection-path-and-range`, `r3bl-fuzzy-search`) to reference `AGENTS.md`,
      `.agents/skills/`, and LLM coding agents (`agy-cli`), and remove obsolete
      `install-claude-integration-*.png` and `smart-prompt-*.png` images.
- [x] Sync the 26 unified skills into `r3bl-vscode-extensions/.agents/skills/`.
- [x] **Mandatory manual review:** Verify every file modified in this phase for correct
      implementation and ensure no regressions.
    - [x] `AGENTS.md`
    - [x] `README.md`
    - [x] `CHANGELOG.md`
    - [x] `packages/r3bl-task-management/package.json`
    - [x] `packages/r3bl-task-management/README.md`
    - [x] `packages/r3bl-task-management/AGENTS.md`
    - [x] `packages/r3bl-copy-selection-path-and-range/package.json`
    - [x] `packages/r3bl-copy-selection-path-and-range/README.md`
    - [x] `packages/r3bl-fuzzy-search/README.md`
    - [x] `packages/r3bl-extension-pack/package.json`
    - [x] `packages/r3bl-extension-pack/README.md`
    - [x] `.agents/skills/` (26 synced unified skills; removed 5 obsolete .png files in
          `packages/r3bl-task-management/images/`)

## Phase 4: Build & Install

Target repository: `~/github/r3bl-vscode-extensions` (verifying parity against
`~/github/roc-binaries`).

- [x] Bump versions in modified extension `package.json` files (`r3bl-task-management`
      `1.7.0`, `r3bl-copy-selection-path-and-range` `1.5.1`, `r3bl-fuzzy-search` `1.4.5`,
      `r3bl-extension-pack` `1.6.9`).
- [x] Run `npm test` (239/239 tests passed, including `js-yaml` frontmatter and
      `R3BL-MANAGED-SKILL` provenance marker verification across all 42 bundled skill
      files), `./build.sh`, and `./install.sh` (installed and unpinned across VS Code, VS
      Code Insiders, VSCodium, VSCodium Insiders, and Antigravity IDE) in
      `~/github/r3bl-vscode-extensions`, and verified zero-diff parity across
      `packages/r3bl-task-management/templates/skills/`,
      `r3bl-vscode-extensions/.agents/skills/`, and the 26 managed skills in
      `roc-binaries/.agents/skills/`.
- [x] Commit (`24801bf`), push `origin/main`, and publish `r3bl-task-management` `1.7.0`,
      `r3bl-copy-selection-path-and-range` `1.5.1`, `r3bl-fuzzy-search` `1.4.5`, and
      `r3bl-extension-pack` `1.6.9` to both VS Marketplace and Open VSX.
- [x] **Mandatory manual review:** Verify every file modified in this phase for correct
      implementation and ensure no regressions.
    - [x] `packages/r3bl-task-management/package.json` (`1.7.0`) &
          `r3bl-task-management-1.7.0.vsix`
    - [x] `packages/r3bl-copy-selection-path-and-range/package.json` (`1.5.1`) &
          `r3bl-copy-selection-path-and-range-1.5.1.vsix`
    - [x] `packages/r3bl-fuzzy-search/package.json` (`1.4.5`) &
          `r3bl-fuzzy-search-1.4.5.vsix`
    - [x] `packages/r3bl-extension-pack/package.json` (`1.6.9`) &
          `r3bl-extension-pack-1.6.9.vsix`
    - [x] `package-lock.json` (updated workspace versions from `npm install`)
