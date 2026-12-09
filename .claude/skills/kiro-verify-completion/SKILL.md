---
name: kiro-verify-completion
description: Verify evidence for Kiro task completion or feature GO claims.
allowed-tools: Read, Bash, Grep, Glob
argument-hint: <claim-type> <claim>
---

# Kiro completion evidence

Verify a Kiro task or feature claim against its approved scope. This is an evidence gate, not a request to run every check again. Ordinary edits and read-only progress reports use the repository's normal validation rules.

## Evidence that can be reused

Accept an existing run when its command, exit code, full log, tested revision or relevant diff, and required environment are available and still match the claim. Read the actual evidence; a delegate's success summary alone is insufficient.

- Check failures, skipped cases, missing lanes, and requirement coverage.
- A reviewer can inspect the same logs independently. Assign one owner to heavy test execution; do not run the same suite concurrently.
- Rerun affected checks after relevant code, tests, configuration, toolchain, or runtime changes, or when the evidence is incomplete or contradicted.
- A commit or documentation-only update does not invalidate otherwise unchanged execution evidence. Record the relationship between tested files and the final revision.
- Historical records and user-supplied output may support a status report if labeled as such. Do not describe them as checks you ran.

## Claim boundaries

| Claim | Required evidence |
|---|---|
| TASK | Task acceptance checks, approved requirement/design alignment, and no unresolved blocking review findings |
| FIX | Original symptom resolved and relevant regression checks |
| TEST_OR_BUILD | Actual command, output, exit code, and tested scope |
| FEATURE_GO | Required full suite, real artifact execution, requirements coverage, design alignment, integration, and blocked-task assessment |

For Cytlus, compiling a fixture and running the generated C in the existing E2E suite can provide artifact execution evidence. Do not add an unrelated app boot check or assume the CLI implements `--help`.

Check the approval record's revision and scope when making a task or feature completion claim. A review verdict or passing suite does not grant human approval, change `spec.json`, or authorize release/publication.

## Result

Use `NOT_VERIFIED` for failed, stale, partial, or scope-mismatched evidence. Use `MANUAL_VERIFY_REQUIRED` when a mandatory check cannot be performed in the available environment. Report the exact gap and continue independent authorized work.

Keep these fields for controller handoffs, in the language of `spec.json`:

```md
## Verification Result
- STATUS: VERIFIED | NOT_VERIFIED | MANUAL_VERIFY_REQUIRED
- CLAIM_TYPE: TASK | FIX | TEST_OR_BUILD | FEATURE_GO
- CLAIM: <exact claim>
- EVIDENCE: <commands/checklists, revision or diff, environment, log paths and results>
- GAPS: <missing or mismatched scope>
- NOTES: <next action if needed>
```
