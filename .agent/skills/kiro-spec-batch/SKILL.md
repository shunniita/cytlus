---
name: kiro-spec-batch
description: Create complete specs (requirements, design, tasks) for all features in roadmap.md using parallel sub-agent dispatch by dependency wave.
---


# Spec Batch

<background_information>
- **Success Criteria**:
  - All features have complete spec files (spec.json, requirements.md, design.md, tasks.md)
  - Dependency ordering respected (upstream specs complete before downstream)
  - Independent features processed in parallel via sub-agent dispatch
  - Cross-spec consistency verified (data models, interfaces, naming)
  - Mixed roadmap context understood without breaking `## Specs (dependency order)` parsing
  - Controller context stays lightweight (sub-agents do the heavy work)
</background_information>

<instructions>

## Step 1: Read Roadmap and Validate

1. Read `.kiro/steering/roadmap.md`
2. Parse the `## Specs (dependency order)` section to extract:
   - Feature names
   - One-line descriptions
   - Dependencies for each feature
   - Completion status (`[x]` = done, `[ ]` = pending)
3. If present, also read for context:
   - `## Existing Spec Updates`
   - `## Direct Implementation Candidates`
   Do not include these in dependency-wave execution; they are awareness-only inputs for sequencing and consistency review.
4. For each pending feature in `## Specs (dependency order)`, verify `.kiro/specs/<feature>/brief.md` exists
5. If any brief.md is missing, stop and report: "Missing brief.md for: [list]. Run `/kiro-discovery` to generate briefs first."

6. Check the user's explicit authorization for `-y` or `--auto`. A batch request alone does not authorize auto-approval. Without it, run only phases whose prerequisites are approved, stop at each new approval boundary, and resume after approval of the exact revision and scope. Pass this authorization state to every worker.

## Step 2: Build Dependency Waves

Before treating a dependency as completed, verify its four spec files, phase review results, and approvals for the current revision and scope. A roadmap `[x]` or an existing `tasks.md` alone is insufficient. If that check fails, stop and report the prerequisite that must be completed or approved.

Group pending features into waves based on dependencies:

- **Wave 1**: Features with no dependencies (or all dependencies already completed `[x]`)
- **Wave 2**: Features whose dependencies are all in Wave 1 or already completed
- **Wave N**: Features whose dependencies are all in earlier waves or already completed

Display the execution plan:
```
Spec Batch Plan:
  Wave 1 (parallel): app-foundation
  Wave 2 (parallel): block-editor, page-management
  Wave 3 (parallel): sidebar-navigation, database-views
  Wave 4 (parallel): cli-integration
  Total: 6 specs across 4 waves
```

If roadmap contains `## Existing Spec Updates` or `## Direct Implementation Candidates`, mention them separately as non-batch items so the user can see the whole decomposition.

## Step 3: Execute Waves

For each wave, dispatch all features in the wave as **parallel sub-agents**.

Before dispatch, resolve `../kiro-spec-init/SKILL.md`, `../kiro-spec-requirements/SKILL.md`, `../kiro-spec-design/SKILL.md`, and `../kiro-spec-tasks/SKILL.md` relative to this skill’s installed directory. Pass their absolute paths in the prompt below so the worker does not need the parent’s skill-location context.

**For each feature in the wave**, spawn a sub-agent with this task:

```
Create a complete specification for feature "{feature-name}".
Bind the feature argument in each phase to "{feature-name}" (including `$1` or `{feature}` references). Only when the user explicitly authorized fast-track mode, supply `-y` to design and tasks before their approval checks. Otherwise omit `-y` and stop for missing phase approvals. Required phase review gates still apply.

1. Read the brief at .kiro/specs/{feature-name}/brief.md for feature context
2. Read the roadmap at .kiro/steering/roadmap.md for project context
3. Resume from the first unfinished phase. Reuse generated artifacts and valid approvals; do not regenerate earlier phases merely because the batch was resumed. If an existing artifact is awaiting approval, report it without regenerating it. For each phase that needs execution, read the corresponding skill's SKILL.md for complete instructions (templates, rules, review gates):
   a. Initialize: If spec.json already exists, reuse that spec without reinitializing or renaming it. Otherwise read {spec-init-skill-path}; use the brief as the project description and initialize spec.json and requirements.md in the existing brief directory. Later phases may update their own artifacts.
   b. Generate requirements: Read {spec-requirements-skill-path} and execute for feature "{feature-name}"
   c. Generate design: Read {spec-design-skill-path} and execute for "{feature-name}" (add `-y` only with explicit fast-track authorization), including required design review
   d. Generate tasks: Read {spec-tasks-skill-path} and execute for "{feature-name}" (add `-y` only with explicit fast-track authorization), including required task review
4. Let each successful phase record approvals through its documented flow and the supplied authorization; never infer human approval from a review verdict. If a phase review fails or needs human input, stop this feature and report the blocker; do not force its approvals to true
5. Report status: COMPLETE, WAITING_FOR_APPROVAL, or FAILED. Include feature, last completed phase, file list, task count when available, and any blocker. For WAITING_FOR_APPROVAL, identify the document revision and scope requiring approval and the next phase. COMPLETE requires all four files, successful required phase reviews, and requirements/design/tasks approvals valid for the current artifacts; generated but unapproved tasks remain WAITING_FOR_APPROVAL.
```

If native subagent tools are unavailable or disabled in the current Antigravity session, execute features in the wave sequentially in the main context and report that no parallel subagents were used. Stop dispatch at the first approval wait or failure.

**Handle wave results before advancing**:
1. On WAITING_FOR_APPROVAL, stop dispatching new work. Let already-running workers reach their own completion or approval boundary and collect their results; never authorize additional phases to finish the wave.
2. Classify approval waits before checking for missing downstream files. Approval waits are a batch pause, not feature failures. Save a resumable checkpoint in the batch report: wave, each feature status, completed phases/artifact paths, exact revisions/scopes awaiting approval, and next phases. Preserve generated files and approval records. Report `BATCH_PAUSED`; do not start later waves, Step 4, or Step 5.
3. For features reporting COMPLETE, verify spec.json, requirements.md, design.md, tasks.md, required phase reviews, and approvals for the current revision/scope. Any failure or incomplete result blocks advancement; report `BATCH_BLOCKED` and the affected features after collecting running workers.
4. Only when every feature in the wave is verified COMPLETE, display "Wave N complete: [features]. Files and approvals verified." and proceed to the next wave.
5. On a request to resume, re-read the checkpoint, spec.json, artifacts, and approval evidence. Resume the paused wave at its first unfinished phases, skipping verified complete features. Approval must cover the exact current revision/scope; approval-record-only requests do not authorize resuming generation.

## Step 4: Cross-Spec Review

Only after every planned feature and upstream dependency is verified COMPLETE, with no approval waits, failures, or missing files, perform a cross-spec consistency review. This is the highest-value quality gate -- it catches issues that per-spec review gates cannot.

Read ALL generated specs and check for consistency across the entire project:
- `.kiro/specs/*/design.md` (primary: contains interfaces, data models, architecture)
- `.kiro/specs/*/requirements.md` (for scope and acceptance criteria)
- `.kiro/specs/*/tasks.md` (for boundary annotations only -- read _Boundary:_ lines, skip task descriptions)
- `.kiro/steering/roadmap.md`

Reading priority: Focus on design.md files (they contain interfaces, data models, architecture). For requirements.md, focus on section headings and acceptance criteria. For tasks.md, focus on _Boundary:_ annotations.

Check:
1. **Data model consistency**: Same entities defined consistently across specs (field names, types, relationships)
2. **Interface alignment**: Where spec A outputs what spec B consumes, do contracts match exactly?
3. **No duplicate functionality**: Any capability specified in more than one spec?
4. **Dependency completeness**: Every design.md references correct upstream specs? Implicit dependencies not in roadmap?
5. **Naming conventions**: Component names, file paths, API routes, table names consistent across specs?
6. **Shared infrastructure**: Shared concerns (auth, error handling, logging) handled in one spec and correctly referenced?
7. **Task boundary alignment**: Task _Boundary:_ annotations partition codebase cleanly? No files claimed by multiple specs?
8. **Roadmap boundary continuity**: If roadmap includes `Existing Spec Updates` or `Direct Implementation Candidates`, do the generated new specs avoid absorbing that work by accident?
9. **Architecture boundary integrity**: Do the specs preserve clean responsibility seams, avoid shared ownership, keep dependency direction coherent, and include enough revalidation triggers to catch downstream impact?
10. **Change-friendly decomposition**: Has any spec absorbed multiple independent seams that should probably be split instead of kept together?

Output: CONSISTENT areas + ISSUES with (which specs, what's inconsistent, suggested fix).

**After the review completes**:
- **Critical/important issues found**: Fix each affected spec to apply the suggested fixes. If the issue is really a decomposition problem (for example boundary overlap or one spec carrying multiple independent seams), stop and return to roadmap/discovery instead of papering over it locally. Re-run cross-spec review after fixes (max 3 remediation rounds).
- **Minor issues only**: Report them for user awareness, proceed to Step 5.
- **No issues**: Proceed to Step 5.

## Step 5: Finalize

1. Scan `.kiro/specs/*/tasks.md` to verify all specs exist
2. For each completed spec, read spec.json to confirm phase and approvals
3. Update roadmap.md: mark completed specs as `[x]`
4. If roadmap.md includes `Existing Spec Updates` or `Direct Implementation Candidates`, leave them untouched and mention them as remaining follow-up items unless already explicitly completed elsewhere

Display final summary:
```
Spec Batch Complete:
  ✓ app-foundation: X requirements, Y design components, Z tasks
  ✓ block-editor: ...
  ✓ page-management: ...
  ...
  Total: N specs created, M tasks generated
  Cross-spec review: PASSED / N issues found (M fixed)
  Existing spec updates pending: <count or none>
  Direct implementation candidates pending: <count or none>

Next: Review generated specs, then start implementation with /kiro-impl <feature>
```

</instructions>

## Critical Constraints
- **Controller context**: When delegating, keep per-spec generation in workers. In inline fallback, read the phase instructions and spec inputs needed to perform their checks in the main context.
- **Wave ordering is strict**: Never start a wave until all features in previous waves are complete.
- **Parallel within waves**: All features in the same wave should be dispatched in parallel if multi-agent is available.
- **Paused or blocked waves**: Collect already-running workers, preserve their artifacts, and stop before any later wave or cross-spec review.
- **Skip completed specs**: Skip only after checking files, required reviews, and current approvals; `[x]` or `tasks.md` alone does not establish completion.
- **`## Specs (dependency order)` remains authoritative for batch execution**: Other roadmap sections are context, not wave inputs.

## Safety & Fallback

**Sub-agent failure**:
- Log the error and collect already-running workers; do not dispatch new work.
- Report `BATCH_BLOCKED` with failed features and the next repair/resume step. Do not advance to later waves, cross-spec review, or finalization.
- Preserve successful artifacts for resumption. Do not suggest or apply `--auto` unless explicitly authorized.
- Missing human approval is handled as `BATCH_PAUSED` under Step 3, not as a sub-agent failure.

**Circular dependencies**:
- If dependency graph has cycles, report the cycle and stop
- Suggest: "Fix dependency ordering in roadmap.md"

**Roadmap not found**:
- Stop and report: "No roadmap.md found. Run `/kiro-discovery` first."

**All specs already complete**:
- Report: "All specs in roadmap.md are already complete. Nothing to do."
