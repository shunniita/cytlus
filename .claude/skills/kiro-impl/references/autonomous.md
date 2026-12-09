# Autonomous task execution

Read only for a run with no task numbers. Shared scope, approval and evidence rules remain in [SKILL.md](../SKILL.md). Template paths below are relative to the skill directory, not this references directory.

#### Autonomous Mode (subagent dispatch)

**Iteration discipline**: Process exactly ONE sub-task (e.g., 1.1) per iteration. Do NOT batch multiple sub-tasks into a single subagent dispatch. Each iteration follows the full cycle: dispatch implementer → review → commit → re-read tasks.md → next.

**Context management**: At the start of each iteration, re-read `tasks.md` to determine the next actionable sub-task. Do NOT rely on accumulated memory of previous iterations. After completing each iteration, retain only a one-line summary (e.g., "1.1: READY_FOR_REVIEW, 3 files changed") while retaining links to the structured verdict, tested revision/diff and full validation logs needed by later gates.

**Delegation scope**: Use native task-local subagents with focused inputs, not the full parent conversation. Preserve original task context and selected skill guidance on every re-dispatch.

For each task (one at a time):

**a) Dispatch implementer**:
- Capture the per-task baseline described in Preflight before dispatch; retain it through review and repair rounds.
- Read `templates/implementer-prompt.md` from this skill's directory
- Construct a prompt by combining the template with task-specific context:
  - Task description and boundary scope
  - Baseline references and pre-existing changes to preserve, including overlapping files/hunks
  - Paths to spec files: requirements.md, design.md, tasks.md
  - Exact requirement and design section numbers this task must satisfy (using source numbering, NOT invented `REQ-*` aliases)
  - Task-relevant steering context and parent-discovered validation commands (tests/build/smoke as relevant)
  - Selected skill/playbook paths and concise required guidance; inline necessary guidance when the worker cannot access the paths
  - Whether the task changes behavior and which RED or direct-check evidence is required
  - **Previous learnings**: Include any `## Implementation Notes` entries from tasks.md that are relevant to this task's boundary or dependencies (e.g., "snapshot fixtures must keep LF line endings"). This prevents the same mistakes from recurring.
- The implementer subagent will read the spec files and build its own Task Brief (acceptance criteria, completion definition, design constraints, verification method) before implementation
- Dispatch via **Agent tool** as a fresh subagent with `subagent_type: "kiro-implementer"`

**b) Handle implementer status**:
- Parse implementer status only from the exact `## Status Report` block and `- STATUS:` field.
- If `STATUS` is missing, ambiguous, or replaced with prose, re-dispatch the implementer once requesting the exact structured status block only. Do NOT proceed to review without a parseable `READY_FOR_REVIEW | BLOCKED | NEEDS_CONTEXT` value.
- **READY_FOR_REVIEW** → proceed to review
- **BLOCKED** → dispatch debug subagent (see section below); do NOT immediately skip
- **NEEDS_CONTEXT** → re-dispatch once with the requested additional context; if still unresolved → dispatch debug subagent

**c) Dispatch reviewer**:
- Read `templates/reviewer-prompt.md` from this skill's directory
- Resolve `../kiro-review/SKILL.md` relative to the skill directory and pass its absolute path as `REVIEW_PROTOCOL_PATH`
- Construct a review prompt with:
  - The task description and relevant spec section numbers
  - Paths to spec files (requirements.md, design.md) so the reviewer can read them directly
  - The implementer's status report (for reference only — reviewer must verify independently)
  - Preflight and per-task baseline references (HEAD, status, content snapshots/diffs), exact task-only diff or commit range and review endpoint, and pre-existing changes/hunks to exclude. Include staged, unstaged, and untracked task changes; a file list is insufficient.
- The reviewer must apply the `kiro-review` protocol to this task-local review.
- Preserve the existing task-specific context: task text, spec refs, `_Boundary:_` scope, validation commands, implementer report, and the actual task-only diff against the preserved baseline as the primary source of truth.
- The reviewer independently verifies the supplied comparison against the baseline and current files. Plain worktree `git diff` is not the review scope when existing changes are present. If baseline or exclusions are missing or ambiguous, restore those inputs before dispatch.
- Dispatch via **Agent tool** as a fresh subagent with `subagent_type: "kiro-reviewer"`

**d) Handle reviewer verdict**:
- Parse reviewer verdict only from the exact `## Review Verdict` block and `- VERDICT:` field.
- If `VERDICT` is missing, ambiguous, or replaced with prose, re-dispatch the reviewer once requesting the exact structured verdict only. Do NOT mark the task complete, commit, or continue to the next task without a parseable `APPROVED | REJECTED` value.
- **APPROVED** → before marking the task `[x]` or making any success claim, apply `kiro-verify-completion` using fresh evidence from the current code state; then mark task `[x]` in tasks.md and perform selective git commit
- **Missing review inputs**: The controller restores baseline/diff/exclusion evidence and re-dispatches review. Do not send this input failure to an implementer as a code repair request.
- **REJECTED (round 1-2)** → re-dispatch implementer with review feedback
- **REJECTED (round 3)** → dispatch debug subagent (see section below)

**e) Commit** (parent-only, selective staging):
- Stage only the files actually changed for this task, plus tasks.md
- **NEVER** use `git add -A` or `git add .`
- Use `git add <file1> <file2> ...` only for files wholly attributable to this task. For mixed files or a pre-populated index, isolate task hunks and verify the staged diff against the task baseline before committing; preserve unrelated staged and unstaged changes.
- Commit message format: `feat(<feature-name>): <task description>`

**f) Record learnings**:
- If this task revealed cross-cutting insights, append a one-line note to the `## Implementation Notes` section at the bottom of tasks.md

**g) Debug subagent** (triggered by BLOCKED, NEEDS_CONTEXT unresolved, or REJECTED after 2 remediation rounds):

Read `templates/debugger-prompt.md` from this skill's directory. Resolve `../kiro-debug/SKILL.md` relative to the skill directory and pass its absolute path as `DEBUG_PROTOCOL_PATH`.
Supply the task brief/boundary, exact spec references, failure output, reviewer findings, original task baseline, current task-only diff and endpoint, excluded pre-existing changes/hunks, relevant Implementation Notes, and runtime constraints.
Include attempted fixes and observed results concisely, without copying failed workers' conversation history. Dispatch via **Agent tool** as a fresh subagent with `subagent_type: "kiro-debugger"` and these inputs; it reads the canonical debug procedure itself.

**Handle debug report**:
- Require `## Debug Report` and parse its exact `- NEXT_ACTION:` field (`RETRY_TASK | BLOCK_TASK | STOP_FOR_HUMAN`). If the protocol or a valid report is missing, stop this feature and report the missing input; do not guess or dispatch another implementer.
- If `NEXT_ACTION: STOP_FOR_HUMAN` → append `_Blocked: <ROOT_CAUSE>_` to tasks.md, stop the feature run, and report that human review is required before continuing
- If `NEXT_ACTION: BLOCK_TASK` → append `_Blocked: <ROOT_CAUSE>_` to tasks.md, skip to next task
- If `NEXT_ACTION: RETRY_TASK` → preserve the current worktree; do NOT reset or discard unrelated changes. Spawn a **new** implementer subagent with the original task context (including selected skill guidance), the debug report's `FIX_PLAN`, `NOTES`, and the current task-only diff, original task baseline and exclusions, and require it to repair the task with explicit edits only
  - If the new implementer succeeds (READY_FOR_REVIEW → reviewer APPROVED) → normal flow
  - If the new implementer also fails → repeat debug cycle (max 2 debug rounds total). After 2 failed debug rounds → append `_Blocked: debug attempted twice, still failing — <ROOT_CAUSE>_` to tasks.md, skip
- **Max 2 debug rounds per task**. Each round: fresh debug subagent → fresh implementer. If still failing after 2 rounds, the task is blocked.
- Record debug findings in `## Implementation Notes` (this helps subsequent tasks avoid the same issue)

**`(P)` markers**: Tasks marked `(P)` in tasks.md indicate they have no inter-dependencies and could theoretically run in parallel. However, kiro-impl processes them sequentially (one at a time) to avoid git conflicts and simplify review. The `(P)` marker is informational for task planning, not an execution directive.

**Completion check**: If all remaining tasks are BLOCKED, stop and report blocked tasks with reasons to the user.
