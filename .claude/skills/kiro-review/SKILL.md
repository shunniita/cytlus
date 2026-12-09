---
name: kiro-review
description: Review a Kiro task implementation against its approved spec and verification evidence.
allowed-tools: Read, Bash, Grep, Glob
argument-hint: <task-id>
---

# Kiro task review

Review the actual change against the approved requirement/design sections and task `_Boundary:_`. Read these sources yourself; the implementer's summary is a locator, not proof. Use original spec section numbers.

## Inputs and scope

Use the task text, spec paths, approval scope, exact diff or commit range, relevant validation commands/logs, and implementation notes. Inspect the task's diff and relevant code. Separate pre-existing and other-agent changes from the assigned change.

The review is read-only unless fixes or a saved report were requested. Reject concrete contract violations; keep optional improvements and out-of-scope discoveries separate. Do not invent requirements from personal design preferences.

## Checks

- Compare observable behavior, failure paths, structures, interfaces, and dependency direction with the approved spec. Reject silent substitutions for mandated design choices.
- Check acceptance criteria beyond the happy path. Confirm the delivered path is usable rather than an unrequested stub or placeholder.
- Inspect changed code for unfinished work and actual credentials. Search hits are candidates: compiler variables named `token`, legitimate fixtures, and existing comments are not findings by themselves.
- Check task boundaries, ownership, hidden dependencies, downstream workarounds in upstream code, and any required adjacent-spec revalidation.
- Inspect test assertions and inputs. They must distinguish the required behavior from a plausible broken implementation. Use a targeted counterexample or negative control when that distinction is uncertain.
- For behavioral implementation under TDD, inspect recorded `RED_PHASE_OUTPUT` and its relation to acceptance criteria. For documentation/configuration or behavior-preserving refactoring, RED may be `N/A` with the appropriate direct check. Never invent a failure or add a temporary production flag just to manufacture RED evidence.
- Review task-relevant test/static-check logs under [completion evidence rules](../kiro-verify-completion/SKILL.md). Run missing or contradicted checks; reuse matching full logs. Independent review does not require a duplicate full-suite run.

## Verdict

Use `Critical` for broken behavior, invalid evidence, security risk, or major scope violation; `Important` for required fixes; `Suggestion` and `FYI` for non-blocking items.

An ambiguous correctness-critical contract, technically impossible design, missing mandatory evidence, or unclear ownership prevents approval. Identify the specific decision or evidence needed. Routine implementation choices within the approved contract do not require a new approval.

Preserve the exact handoff fields below. `APPROVED` means the assigned implementation review passed; it does not approve a spec phase or release.

```md
## Review Verdict
- VERDICT: APPROVED | REJECTED
- TASK: <task-id>
- MECHANICAL_RESULTS:
  - Tests: PASS | FAIL | NOT_RUN (command, exit code, log, scope; reused or newly run)
  - TBD/TODO grep: CLEAN | <assessed findings>
  - Secrets grep: CLEAN | <assessed findings without secret values>
  - Static checks: PASS | FAIL | SPOT_CHECKED | N/A
  - Boundary: WITHIN | <task-owned files outside boundary>
  - Boundary audit: CLEAN | <spillover or hidden dependencies>
  - RED phase: VERIFIED | MISSING | N/A
- FINDINGS:
  1. <severity, exact file/spec reference, trigger and consequence>
- REMEDIATION: <concrete required action for each rejection>
- SUMMARY: <one sentence>
```
