---
name: kiro-spec-status
description: Report recorded Kiro progress, blockers, and next actions.
allowed-tools: Read, Glob, Grep
argument-hint: <feature-name>
---

# Specification status

Report recorded progress and the next actionable step. This workflow is read-only; it does not run implementation validation or change approval/task state.

## Read what answers the request

- For one feature, start with `spec.json` and `tasks.md`. Read the latest referenced validation or approval record when needed to explain completion or a blocker.
- For an overview, list spec metadata and task counts first. Open full documents only for the features needed to answer the question.
- Read relevant roadmap entries for ordering or dependency questions. Read requirement, design, or brief sections only when status records disagree or a boundary needs explaining.
- Use code discovery only when the request needs a claim about actual implementation. Document existence or a checked box alone does not establish implementation correctness.

## Report

State the current phase, recorded approvals, completed/remaining actionable tasks, blockers, and next action. Distinguish leaf tasks from grouping headings when counting. Do not invent percentage completion for prose phases.

Separate recorded completion from verification performed now. Include the date/revision and any known limitations of referenced validation. Surface conflicting records without choosing whichever looks more complete.

An approval request alone ends with recording that approval; a status request does not authorize starting the next phase.

If no feature is named, report the overview. If the requested feature is missing, list matching spec names and explain the missing input. Missing later-phase documents usually indicate the next phase, not a broken repository.
