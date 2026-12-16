# Rules for managing tasks

Tasks are instructions and plans that guide developers and AI coding agents to implement
features, document architectures, and draft content. One task per `.md` file.

## Document Naming Conventions

All documents in `task/` MUST use `snake_case` (underscores, no dashes) with one of the
following semantic prefixes:

| Prefix          | Document Type        | Description                                                                                                                      |
| :-------------- | :------------------- | :------------------------------------------------------------------------------------------------------------------------------- |
| **`prd_*`**     | Product Requirements | Architectural designs, product specs, roadmaps (e.g., `prd_cmdr_core_utilities.md`).                                             |
| **`content_*`** | Content & Media      | Articles, blog posts, video scripts, conference presentations (e.g., `content_error_design_pattern_article.md`).                 |
| **`task_*`**    | Engineering Tasks    | Concrete engineering plans, refactors, bug fixes, meta-tasks (e.g., `task_remove_tokio.md`, `task_prepare_v0_8_0_meta_task.md`). |

## Structure of a task file

```md
Task: [Short Name]

# Overview

Why this task exists and what it accomplishes. Include architectural context only if
non-obvious from the code.

# Implementation plan

## Phase 1: [Phase name]

- [x] Completed step
- [ ] Pending step
- [ ] Another pending step

## Phase 2: [Phase name]

- [ ] Step with brief technical note if needed
- [ ] Another step
- [ ] **Mandatory manual review:** Verify every file modified in this phase for correct
      implementation and ensure no regressions.
    - [ ] `path/to/modified_file_1.rs`
    - [ ] `path/to/modified_file_2.rs`
```

Keep it concise:

- **Plain-Text First Line (No `#` H1 Title)**: Make the first line plain text (e.g.,
  `Task: [Short Name]`, `PRD: [Short Name]`, or `Content: [Short Name]`), NOT a `#`
  Heading 1. Avoiding `#` on line 1 preserves `#` through `######` (`H1`..`H6`) for the
  actual document sections (`# Overview`, `# Implementation plan`, `## Phase 1: ...`).
- Use `[x]`/`[ ]` checkboxes, not status codes on headings.
- Use `##` phase headers to group related steps under `# Implementation plan`. Only add
  phases when steps naturally cluster.
- **Short, Meaningful Headings**: Keep headings concise (typically 2-5 words, e.g.,
  `## Phase 1: RRT Broadcast Channel` instead of
  `## Phase 1: Resilient Reactor Thread (RRT) Synchronous Channel Layer (std::sync::mpsc + Waker)`).
  This keeps the document easy to scan. Move any extra detail or type lists into the first
  sentence immediately following the heading.
- **Mandatory Manual Review**: Every task, phase, and sub-phase MUST end with a "Mandatory
  manual review" step containing a checkbox for each modified file (populated and updated
  as files are actually modified during that phase). **CRITICAL:** These checkboxes MUST
  be left as `[ ]` by the agent. Only the user may check them after their manual review is
  complete.
- Prefer one line per step. A brief technical note or sub-bullet is fine for clarity.
- Do NOT add a table of contents (`mktoc` or `doctoc`) to `task/*.md` files — it only adds
  noise. Avoid numbered step headings (`Step 0.0`) or per-step detail blocks.
- **Directional Integrity Over Unverified Conjecture**: Treat the task file as a compass,
  not pre-written code. Lock in the destination (goal/root cause), crate/module ownership
  boundaries, invariants, candidate modules, and phase order upfront. Do NOT write
  unverified Rust signatures, guessed trait bounds, speculative code blocks, or lengthy
  alternative essays before coding begins. Fill in verified notes and exact modified-file
  review lists progressively as each phase compiles and passes checks.
- Technical notes and context belong in the Overview, not repeated per step.
- **Formatting**: Always run `prettier --write <file>` on any `task/*.md` files after
  creating or editing them to ensure they are properly formatted and easy to review in the
  user's IDE.

## Folder structure

This repository uses a streamlined **2-folder lifecycle**:

- `task/` — All active and upcoming tasks, PRDs, and content plans. Everything in this
  folder is currently planned, active, or on the plate.
- `task/done/` — Completed milestones and finalized artifacts. Once all steps of a task
  are completed and manually reviewed by the user, move the file here. (Legacy filenames
  already in `task/done/` may be left as-is.)
