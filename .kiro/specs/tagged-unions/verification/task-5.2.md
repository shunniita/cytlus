# Task 5.2 Verification Evidence

- Feature: `tagged-unions`
- Task: `5.2 観察対象と参照検査の実行段階を統合する`
- Status: Complete (`VERDICT: APPROVED`)
- Baseline revision: `7b81e08f8438043d47555252a107701e617f0417`
- Evidence directory: `target/tagged-unions/task-5.2`
- Independent reviewer: `5a2e7e02-d041-4e95-89b4-dac64c524e5a` (`VERDICT: APPROVED`, Blocking: 0, Important: 0, Minor: 0)

## Implemented Scope

- `src/semantic/typing.rs`: Extracted `type_reference_place` from `type_reference_argument` so shared observed `match (&place)` subjects reuse place/projection/bounds-anchor checks without inserting non-call expressions into `references.arguments`.
- `src/semantic/tagged_unions.rs` & `src/semantic.rs`:
  - Added `MatchMode::{Owned, Observe}` and tracked mode on `MatchArmTracker` and `MatchSite`.
  - Updated `check_match_scrutinee` to accept `match (&place)` (shared place) and direct `&T`/`&mut T` reference parameters (including parenthesized `(f)`) as `MatchMode::Observe`, while rejecting `&mut` reference expressions and temporaries without cascade.
  - Enforced copy-only pattern bindings (`_`-ignore required for move payloads) during observed matches via `bind_pattern_payloads`.
- `src/semantic/references.rs`: Updated `collect_uses` and `check_full_expression` with `separated_by_match` so subject capture, arm execution, and mutually exclusive arms are checked as separate phases while external sibling call/full-expression overlaps remain rejected.
- `src/semantic/moves/flow.rs`: Wired `MatchMode::Observe` to `UseMode::PlaceRead` in `check_match_arms` and `check_match_inputs`, expanded `match_tests` with acceptance/rejection pairs covering shared places, direct `&`/`&mut` params, array elements, nested `match`, completed-observation arm updates vs outer call overlaps, and removed the unused Task 5.1 draft string.

## Gate Results (`inputManifestSha256: 1b8cf1611ed7c0331900c653c701b36144ac59c652413965af87cf0f10ba2e29`, `taskDiffSha256: 3f6aa30eda5a5cc37144046706cc81166a01935177fcbc4891bff70860d5cda6`)

- `red`: `cargo test --all-targets` exited 101 with the 3 new Task 5.2 observed-match tests failing prior to implementation.
- `fmt-verified`: `cargo fmt --all -- --check` (exit 0)
- `clippy-verified`: `cargo clippy --all-targets -- -D warnings` (exit 0)
- `rust-final`: `cargo test --all-targets` (exit 0, 1448 passed / 0 failed / 0 ignored)
- `build-final`: `cargo build --bin cytlusc --target-dir target/tagged-unions/task-5.2/build` (exit 0, binary sha256 `42848cc9a51a60f51e3fc997395ed3d2f0e89569b5cac209ff27c3bff4fb84a0`)
- `compatibility-final`: `40/40` byte/exit parity matches against Task 1 manifest (exit 0)
- `cccc-after-final`: `file_count: 41`, `function_count: 2700` (before: `2685`), `parse_error_count: 0`, `cognitive max: 71` (unchanged), `cyclomatic max: 53` (unchanged) (exit 0)
