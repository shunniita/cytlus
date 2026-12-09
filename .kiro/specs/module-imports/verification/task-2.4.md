# Task 2.4 C名を宣言の同一性で引く形へ変えるの完了検証

- STATUS: VERIFIED
- CLAIM: `CNames` のファイルスコープ C 名（関数・struct）を綴りではなく宣言の同一性（`FunctionId` / `StructId`）で保持・ルックアップする形に変更し、codegen の宣言名（関数のプロトタイプおよび定義）、呼び出し先（`ValidatedProgram::call_function_at`）、struct リテラル（`ValidatedProgram::struct_literal_at`）、`c_declarator`、`generate_struct` をそれに合わせて ID 引きへ移行した。field 名（Member）およびローカル・仮引数名（BlockScope）は綴りで引く既存の仕組みを維持した。C 名の割り当て規則および走査順序は従来の単一ファイル挙動と完全に同一に保ち、生成 C は 1 バイトも変化しない。
- EVIDENCE: 検証ログおよび終了コードを `target/mod-task24/`（cargo-build.log, cargo-build.exit_code.txt: 0, cargo-test.log, cargo-test.exit_code.txt: 0, cargo-fmt.log, cargo-fmt.exit_code.txt: 0, cargo-clippy.log, cargo-clippy.exit_code.txt: 0, snapshot.log, snapshot.exit_code.txt: 0, cccc.log, cccc.exit_code.txt: 0）に保存。
- EVIDENCE: `cargo build`、`cargo test --all-targets`（全テスト成功、ID によるルックアップを検証する単体テスト 4 件を追加）、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`pwsh -NoProfile -File tests/snapshot/run_snapshot.ps1`（全 120 件 PASS）、freestanding 関連テスト（`tests/freestanding_cli.rs` 4 件、`tests/freestanding_profile.rs` 11 件 PASS）、`cccc --no-cache --table src/cnames.rs src/codegen.rs`（`cnames.rs` build メソッドの Cognitive 34 -> 33, Cyclomatic 21 -> 20）がすべて exit 0。

- NOTES（担当agent）: 本taskの成果は生成Cの不変で、snapshot 120件・全test・clippyを担当agentが再実行して確認した。使用量の節約のため独立レビューは省いた。
