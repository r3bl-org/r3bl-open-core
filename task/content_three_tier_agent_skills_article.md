Content: Three-Tier Coding Agent Skills Architecture

# Overview

This task file holds the blueprint and authoring plan for a
[developerlife.com](https://developerlife.com) article on organizing LLM coding agent
skills (`AGENTS.md`, `.agents/skills/`, global skills, and rules-only plugins) across
multiple repositories, git worktrees, and fleet machines.

**Real-World Origin:** Anchor the article in our experience scaling coding agent workflows
across [`r3bl-open-core`](https://github.com/r3bl-org/r3bl-open-core) (plus git worktrees
like `roc-binaries`),
[`r3bl-vscode-extensions`](https://github.com/r3bl-org/r3bl-vscode-extensions), and
private monorepos (`r3bl-base`). Initially, bundling all 26 reusable skills inside the
`r3bl-task-management` VS Code extension and syncing them into every repo's
`.agents/skills/` seemed convenient. At multi-repo and worktree scale, that single-bucket
approach caused skill drift between worktrees, brittle cross-repo pointers
(`.agents/skills.json`), and noisy repository diffs for workflows unrelated to the repo or
extension.

**Target Audience:** Developers using Antigravity (`agy-cli`, `agy-ide`) or
`AGENTS.md`-compatible coding agents across multiple repositories, git worktrees, or
workstations.

# Narrative Arc

Follow a five-stage progression grounded in real operational constraints rather than
abstract theory:

```text
┌──────────────────────┐    ┌──────────────────────┐    ┌──────────────────────┐
│ 1. Single-Bucket     │───►│ 2. Scaling Pressures │───►│ 3. Three-Tier Model  │
│    Convenience       │    │ (Worktree drift,     │    │ (Extension, Global,  │
│ (26 bundled skills)  │    │  repo noise, silos)  │    │  Repo-local scopes)  │
└──────────────────────┘    └──────────────────────┘    └──────────┬───────────┘
                                                                   │
                            ┌──────────────────────┐    ┌──────────▼───────────┐
                            │ 5. Fleet Sync & UX   │◄───│ 4. Empirical Traps   │
                            │ (rsync --delete &    │    │ (Slash prefixes,     │
                            │  decision checklist) │    │  read prompts, rules)│
                            └──────────────────────┘    └──────────────────────┘
```

# Tone & Style Rules

- **Constructive engineering voice:** Frame earlier choices ("bundling everything into one
  extension") as natural prototyping steps that outgrew their boundaries at scale.
- **Formatting guardrails:**
    - Use ASCII or Unicode box-drawing diagrams (never Mermaid).
    - Never add `mktoc`/`doctoc` table of contents blocks inside `task/`.
    - Keep technical claims strictly verified against `r3bl-task-management` v1.8.0 and
      Antigravity (`agy-cli` / `agy-ide`) customization behavior.

# Article Blueprint

## Section 1: Real-World Origin

- Explain how `r3bl-task-management` evolved from a single `.agent/commands/r3bl-task.md`
  file to SHA-256 directory sync of `.agents/skills/` with `R3BL-MANAGED-SKILL` provenance
  markers and git dirty-tree protection.
- Show why bundling 26 general-purpose skills (Rust modules, documentation, clippy, PR
  lifecycle, communication style) inside a task-management VS Code extension blurred
  domain ownership.

## Section 2: Four Pressures at Scale

- **Git worktree drift:** Separate worktrees (`roc` vs. `roc-binaries`) diverged in
  `.agents/skills/` and `AGENTS.md`.
- **Cross-repo pointer fragility:** Sharing skills across distinct repos (`r3bl-base`
  pointing at `../roc/.agents/skills/` via `.agents/skills.json`) broke when layouts or
  tooling shifted.
- **Extension scope bloat:** External IDE users installing a task-management extension
  shouldn't receive opinionated Rust or personal workflow skills inside every project.
- **Duplicated routing rules:** Repeating "how to edit skills" inside every repo's
  `AGENTS.md` created stale documentation across repositories.

## Section 3: The Three-Tier Model

- **Tier 1 — Extension-Synced Domain Skills (`R3BL-MANAGED-SKILL`):** Narrow
  `r3bl-task-management` strictly to task-lifecycle skills (`r3bl-task`, `audit-task`,
  `fix-issue`) synced into `<workspace>/.agents/skills/` for both our fleet and external
  IDE users.
- **Tier 2 — Machine-Global Skills (`~/.gemini/antigravity-cli/skills/`) + Rules-Only
  Plugin (`~/.gemini/config/plugins/`):** Keep shared cross-repo skills flat on the
  machine, paired with a zero-skill global rules plugin
  (`r3bl-skill-routing-rules/rules/AGENTS.md`) injected into every `agy-cli` and `agy-ide`
  session.
- **Tier 3 — Repo-Local Skills (`<workspace>/.agents/skills/`):** Unmanaged
  project-specific skills (e.g., `release-crate`, `analyze-performance`,
  `test-cross-platform`) stay in git alongside the codebase.

## Section 4: Three Empirical Traps We Hit

- **Trap 1 — Plugin skill slash-command prefixing:** Bundling skills inside a plugin
  caused `agy-cli` autocomplete to namespace them as `/<plugin>:<skill>`, whereas flat
  `~/.gemini/antigravity-cli/skills/` preserves un-prefixed commands (`/caveman`,
  `/subagent`).
- **Trap 2 — External `plugins.json` permission prompts:** Pointing
  `~/.gemini/config/plugins.json` outside `~/.gemini/` triggered `agy-ide` read-access
  permission prompts; keeping both skills and the rules-only plugin inside `~/.gemini/`
  avoided prompts completely.
- **Trap 3 — Progressive disclosure vs. `always_on` rules:** A `manage-skills` skill is
  unreliable when a prompt says _"change how rustdocs are written"_ without mentioning
  "skill"; a tiny ~15-line `rules/AGENTS.md` inside a zero-skill plugin guarantees global
  enforcement.

## Section 5: Fleet Sync & Decision Reference

- Show why `rsync -a --delete` (not plain `cp -r`) matters in backup/restore scripts
  (`agent-backup` / `agent-restore`) so retired skills do not linger on secondary hosts.
- Conclude with an ASCII decision tree and lookup table mapping any new or edited skill to
  Tier 1, Tier 2, or Tier 3.

# Implementation Plan

## Phase 1: Align Scope & Outline

- [x] Capture real-world origin, 3-tier boundaries, and empirical traps observed during
      migration
- [ ] **Mandatory manual review:** Review article blueprint and confirm target publication
      structure
    - [ ] `task/content_three_tier_agent_skills_article.md`

## Phase 2: Draft & Verify Article

- [ ] Draft full article sections with verified paths, ASCII diagrams, and
      redacted/portable examples (`~/` instead of host-specific paths)
- [ ] Cross-check every command, plugin schema (`plugin.json`, `rules/AGENTS.md`), and
      `r3bl-task-management` v1.8.0 behavior
- [ ] **Mandatory manual review:** Review completed article draft before publishing to
      `developerlife.com`
    - [ ] `task/content_three_tier_agent_skills_article.md`
