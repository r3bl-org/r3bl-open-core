---
name: audit-task
description:
    Launch a subagent to audit a task plan markdown file for directional integrity,
    architectural soundness against the codebase, and lean signal-to-noise (trimming
    unverified conjecture).
---

<!-- R3BL-MANAGED-SKILL: Canonical source in r3bl-vscode-extensions -->

# Audit Task

This skill is invoked when the user runs the `/audit-task <file>` slash command.

## Procedure

1. Read the provided `<file>` (typically a Markdown file in the `task/` folder).
2. Launch a subagent using `invoke_subagent` with `Model: "inherit"` (e.g., `research`).
3. The prompt for the subagent MUST instruct it to:
    - Read `<file>` and cross-check its claims against actual workspace modules, types,
      and `AGENTS.md` conventions.
    - Audit **directional integrity**: verify that the goal, crate/module ownership
      boundaries, architectural invariants (concurrency, bounds safety, error handling,
      cross-platform rules), and phase ordering will arrive at the right destination.
    - Identify **false, dangerous, or contradictory assumptions** (wrong module owners,
      broken lifecycle/lock invariants, missing prerequisite phases).
    - Flag **unverified conjecture and verbose noise for trimming**: task files are
      directional compasses, not uncompiled code dumps. Flag speculative Rust code blocks,
      guessed low-level type/function signatures, or bloated prose that should be reduced
      to concise guardrails. Do **not** demand speculative low-level implementation
      details that belong in iterative coding.
    - Report findings clearly under two buckets: **Directional & Architectural Issues**
      and **Conjecture & Bloat to Trim**.
4. Wait for the subagent to complete its analysis.
5. Present the subagent's findings to the user in a concise, structured report.
