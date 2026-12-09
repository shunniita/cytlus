# Task 5.1 Verification Evidence

- Feature: `tagged-unions`
- Task: `5.1 全体消費とarmごとの所有状態を検査する`
- Status: Complete (`VERDICT: APPROVED`)
- Baseline revision: `e7f79fa1c83d3433877d90ffa42b04d06c28b294`
- Evidence directory: `target/tagged-unions/task-5.1`
- Independent reviewer: `b74c0356-15b4-4dc5-94a5-3c1164bcac2f` (`VERDICT: APPROVED`, Blocking: 0, Important: 0, Minor: 2)

## Implemented Scope

- `src/semantic/tagged_unions.rs`: Added `MatchSite`, `MatchTable`, and `type_match_expression` match recording (`result_type`), preserving the Task 4.2 `"match expressions and statements are not yet supported by compilation"` compilation guard.
- `src/semantic/typing.rs` & `src/semantic.rs`: Wired `matches` through `TypingContext`, `BodyOutputs`, `AnalyzedBodies`, `Statement::Match`, and `moves::FlowInputs`.
- `src/semantic/moves/flow.rs`:
  - Connected `Expression::Match` and `Statement::Match` in `expression_uses`, `statement_uses`, `check_statement_inputs`, `check_expression_inputs`, and `aggregate_type`.
  - Implemented `bind_pattern_moves` and `check_match_arms` shared across statement and expression `match` for whole scrutinee consumption (`UseMode::Value`), per-arm ownership isolation, move pattern binding re-ownership, `FlowExit::join` / `intersect` propagation across reachable arms, diverging-arm exclusion, loop fixed-point integration, short-circuit `&&`/`||` integration, move-result discard recording, and sibling call argument root conflict detection.
  - Added `with_typed_match` and 4 `match_tests` verifying all ownership contracts including incomplete `MatchTable` fail-safe behavior.

## Gate Results (`inputManifestSha256: 30204d6aa409adfa688950cae4e23751de32b27d037b8b12008a2155e3204c25`, `taskDiffSha256: f722da879d660dfebd14abe894472978474415b004809b794c24858effb5e97c`)

- `red`: `cargo test --all-targets` exited 101 with only the 4 new Task 5.1 `match_tests` failing prior to implementation.
- `fmt-verified`: `cargo fmt --all -- --check` (exit 0)
- `clippy-verified`: `cargo clippy --all-targets -- -D warnings` (exit 0)
- `rust-final`: `cargo test --all-targets` (exit 0, 1445 passed / 0 failed / 0 ignored)
- `build-final`: `cargo build --bin cytlusc --target-dir target/tagged-unions/task-5.1/build` (exit 0, binary sha256 `32efa237b143d0baa08b4f01dd2cc0666b9242134a4948cc5b7ad761a3fe0eae`)
- `compatibility-final`: `40/40` byte/exit parity matches against Task 1 manifest (exit 0)
- `cccc-after-final`: `file_count: 41`, `function_count: 2685` (before: `2653`), `parse_error_count: 0`, `cognitive max: 71` (unchanged), `cyclomatic max: 53` (unchanged) (exit 0)
