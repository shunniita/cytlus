# Task 2.5 複数ファイルのC名の規則を実装するの完了検証

- STATUS: VERIFIED
- CLAIM: 複数ファイル入力向けに design の ModuleCNames 規則 2–5 を実装した（単一ファイル入力は既存の割り当てと byte-identical C を維持）。
  - 固定名（`extern "C"`, `#[export]`, `#[repr(C)]`）が全 module にわたって自身の綴りを優先確保し、同シグネチャで統合された extern は 1 つの C 名を共有してプロトタイプを 1 つだけ出力。
  - 通常の関数・struct を読み込み順に割り当て、綴りが固定名、読み込み順で先の宣言、別 module で使われている綴り（params, locals, fields）、または 31 文字プレフィックス衝突に該当する場合に `NameRegistry` で `cytlus_` プレフィックスの別名を割り当て、それ以外は元の綴りを維持。
  - 別の module で宣言された固定名と同じ綴りの params / locals に `cytlus_` 名を割り当て、C のブロック内シャドウイングを防止。
  - `QualifiedName` 呼び出しおよび修飾付き構造体リテラルの C 生成を実装し、到達不能（`unreachable!`）アームを解消。
  - `compile_program` 内の一時ガード（「modules are not supported yet」）を削除。
  - module をまたぐ struct 型定義が依存順に出力されることを確認。
- EVIDENCE: RED/GREEN ログおよび終了コードを `target/mod-task25/`（red.log, red_exit_code.txt: 101, green.log, green_exit_code.txt: 0, cargo-build.log, cargo-build.exit_code.txt: 0, cargo-test.log, cargo-test.exit_code.txt: 0, cargo-fmt.log, cargo-fmt.exit_code.txt: 0, cargo-clippy.log, cargo-clippy.exit_code.txt: 0, snapshot.log, snapshot.exit_code.txt: 0, cccc.log, cccc.exit_code.txt: 0）に保存。
- EVIDENCE: `cargo build`、`cargo test --all-targets`（全テスト成功、Task 2.5 の検証テスト 6 件を追加し `tests/modules.rs` 66 件パス、gcc および clang による `-std=c11 -c` コンパイル成功を検証）、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`pwsh -NoProfile -File tests/snapshot/run_snapshot.ps1`（全 120 件 PASS）、`cccc --no-cache --table src/cnames.rs src/codegen.rs src/lib.rs`（新設関数は Cognitive 15 以下、Cyclomatic 10 以下、`allocate_module_names` は Cognitive 0 / Cyclomatic 1）がすべて exit 0。
- NOTES（担当agent）: 本タスク完了により、複数ファイル入力の修飾呼び出し・構造体リテラルを含むプログラムから GCC / Clang 準拠の C コードが生成可能となった。既存の単一ファイル入力に対する生成 C はスナップショットテスト 120 件で byte-identical に維持されていることを確認した。

- EVIDENCE（担当agent）: Gemini reviewer（agy）がapprove、指摘0件。担当agentも全test・clippy・snapshot 120件を再実行して確認した。
