# Task 6.2 Verification Evidence

- **Task**: `6.2 式matchと文matchの実行を成立させる`
- **Baseline HEAD**: `04b2ca3b4519cd0ff47a269b11c0cefb52dc8dc9`
- **Input Manifest SHA-256**: `d4c949ad3f790a6e26c5d0ec52eb900ac1b507e2455c0270ba66eb32bf727acc`
- **Task Diff SHA-256**: `858f79208ca3c77defc5112574475018c97f93f27f31791d86087024d98f6b86`
- **Review Verdict**: `APPROVED` (`d53f59fa-20d9-4055-ac26-2b2416d27bfb`, see `target/tagged-unions/task-6.2/review-verdict.md`)

## Checks Executed
| Check | Command | Exit | Result |
|---|---|---|---|
| `fmt-verified` | `cargo fmt --check` | 0 | pass |
| `clippy-verified` | `cargo clippy --all-targets -- -D warnings` | 0 | pass |
| `rust-final` | `cargo test --all-targets` | 0 | `1464 passed; 0 failed; 0 ignored` (29 test suites; `tests/tagged_unions_codegen.rs`: 7/7 compiled & executed under `gcc` and `clang` with `-std=c99 -Wall -Wextra -Werror -pedantic-errors`) |
| `build-final` | `cargo build --target-dir target/tagged-unions/task-6.2/build` | 0 | `cytlusc.exe` (`320910418c0cfd7b0b742097e6bfd5ad3bc440f460fef1de56310c79da40586c`) |
| `compatibility-final` | `node target/tagged-unions/task-1/compatibility.cjs compare target/tagged-unions/task-6.2/build/debug/cytlusc.exe` | 0 | `40/40` byte & exit match (`203 artifacts, 12 cases`) |
| `cccc-after-final` | `cccc.exe --no-cache --lang rust src` | 0 | `40 files, 2741 functions, 0 parse errors` (`cognitive sum 3730, max 71; cyclomatic sum 6013, max 53`) |
