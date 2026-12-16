---
name: fix-issue
description:
    Guidelines for deeply exploring the problem space first and writing a lean, high-level
    directional task plan before implementing.
---

<!-- R3BL-MANAGED-SKILL: Canonical source in r3bl-vscode-extensions -->

# Issue Fix Workflow

This skill codifies the "slow and steady" approach to solving non-trivial issues or adding
features: explore the problem space deeply, align on architectural direction, and write a
lean directional task plan before touching source code.

## When to Use

Use this skill whenever you are:

- Creating a new task file for a non-trivial issue or feature.
- Asked by the user to "explore first", "design first", or "plan a task".
- Working on complex or architectural changes that span multiple components.

## The Directional Plan Workflow

The workflow consists of four distinct stages:

```
┌───────────────────┐      ┌───────────────────┐      ┌───────────────────┐      ┌───────────────────┐
│ 1. Deep Research  │ ───► │ 2. Directional    │ ───► │  3. User Review   │ ───► │ 4. Iterative      │
│ (No Code Written) │      │    Task Plan      │      │   & Approval      │      │    Implementation │
└───────────────────┘      └───────────────────┘      └───────────────────┘      └───────────────────┘
```

### Step 1: Deep Research

Before proposing changes or writing a task file, gather grounded context from the real
codebase:

1. Read the issue description (e.g., via `gh issue view <id>`).
2. Search the codebase to locate relevant crates, modules, types, and call paths.
3. Understand control flow, thread/lock boundaries, and lifecycle constraints.
4. Evaluate candidate directions. When multiple viable approaches or trade-offs exist,
   discuss them concisely with the user in chat to align on direction instead of dumping
   lengthy essays into the task file.
5. Do NOT write or modify any source code or run `cargo check` during this step.

### Step 2: Directional Task Plan

Create the task file under `task/task_issue_<id>_fix.md` or `task/task_<snake_case>.md`
(do NOT add a `mktoc` / `doctoc` table of contents; format with
`prettier --write <file>`). Create a new git branch for this task, push it, and open a
Draft PR using `gh pr create --draft --fill` to track the work.

> [!TIP] If creating a linked git worktree for the task, always use relative paths (or set
> `git config --global worktree.useRelativePaths true`) so the worktree remains portable
> across remote fleet machines (Linux and macOS):
>
> ```bash
> git worktree add --relative ../roc-<name> <branch_name>
> ```

**Directional Integrity Over Unverified Conjecture:** Because no code has been compiled or
tested yet, low-level details written upfront are unverified conjecture that quickly
decays into stale noise. Treat the task file as a **compass, not pre-written code**: lock
in the destination, architectural boundaries, invariants, and phase sequence, and leave
exact signatures and code details to be discovered and verified during implementation.

Make the first line plain text (`Task: <Short Name>`, NOT a `#` Heading 1) so `#` (`H1`)
through `######` (`H6`) remain available for body sections (`# Overview`,
`# Direction & Guardrails`, `# Implementation Plan`, and `## Phase 1: ...`). Keep all
headings short and meaningful (2-5 words), placing extra detail into the first sentence
immediately following the heading:

#### 1. Overview

- Clear statement of the destination (goal and observable success criteria).
- Context, issue/PR links, and concise root-cause summary when fixing a bug.

#### 2. Direction & Guardrails

- Chosen architectural direction and why it fits existing codebase patterns.
- Ownership boundaries (which crate or module owns which responsibility).
- Invariants and constraints (e.g., thread/lock safety, bounds safety, zero-allocation hot
  paths, platform compatibility).
- Explicit non-goals or rejected traps (1 to 2 lines when non-obvious; avoid multi-page
  alternative write-ups).
- Candidate modules or file areas expected to participate.
- Compact visual diagram only when data flow or ownership is non-obvious (use ASCII or
  Unicode box-drawing art, never Mermaid).
- **What to omit**: Do NOT include unverified Rust code blocks, speculative struct/trait
  definitions, guessed function signatures or trait bounds, or line-by-line edit scripts.

#### 3. Implementation Plan

Flat `[ ]` checklists grouped under concise `## Phase N: <Short Name>` headers, ordered by
dependency:

- Prefer one concise directional line per step describing the milestone outcome.
- Every phase MUST end with a **Mandatory manual review** checkbox list (populated and
  updated with actual modified file paths as each phase is implemented).

### Step 3: Review & Approval

Present the newly created task file to the user:

- Highlight the chosen direction, key guardrails, and phase milestones.
- Ask for feedback and wait for explicit approval before proceeding to implementation.

### Step 4: Iterative Implementation

Only after the task plan is approved, load the task (ideally in a fresh or `/compact`-ed
context if Step 1 read many unrelated files) and execute phase-by-phase:

- Fill in concrete details progressively as the compiler and codebase prove them out: keep
  step notes brief, update the phase's **Mandatory manual review** list with exact touched
  files, and put real code and API docs in `.rs` files and rustdoc rather than bloating
  `task/*.md`.
- If implementation uncovers a constraint that changes the agreed direction, pause and
  realign with the user before pivoting.
- Verify each step with the workspace's fast check command from `AGENTS.md` (e.g.,
  `./check.fish --quick` in Rust workspaces or `npm run compile` in TypeScript workspaces)
  and pause for manual reviews at each milestone.

### Step 5: Merge & Complete

Once the implementation is fully tested and manually reviewed:

- Remind the user to run the `/merge-pr` slash command to push the final code and merge
  the existing Pull Request into `main`.
