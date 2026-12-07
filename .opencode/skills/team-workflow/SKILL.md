---
name: Team workflow
description: How the agent team coordinates in this repo - coordinator, single-ask coders, reviewer passes, file ownership, small-context prompts, and evidence rules.
---

# Team workflow

## Roles
- **Coordinator** (the main session): plans waves, assigns file ownership, integrates results, runs the full verification, commits and opens PRs.
- **Coder** (one subagent per single ask): does exactly one narrow task, reports a diff + evidence. It never commits, pushes or opens PRs.
- **Reviews** (code-reviewer subagent): reviews each coder output via `git diff` before anything is committed. A coder fix is not done until Reviews approves it.

## Rules
1. One ask per agent. Small, fast, parallel where possible.
2. Parallel agents must have **disjoint file ownership** (never two writers on one file). Read-only agents may overlap.
3. Every agent prompt is self-contained and small: repo path, branch, the one task, owned files, references, and the exact test command. No whole-audit context dumps.
4. Every agent must use the tools it has: Graphify MCP (`tessie1993/bass-synth-dyneq`) to navigate, Context7 for library docs, and project skills (`rust-dsp`, `serum-parity`, `team-workflow`) when its session offers the skill tool.
5. Workers leave changes uncommitted in the worktree; the coordinator reviews, integrates, and commits.
6. Reports are PR-ready: summary, root cause, diff, test evidence, leftovers.
