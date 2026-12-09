# Validation Record

## Baseline

- **基準commit**: `be8c882d0d7b51419150302f349b0175aac13e8e`
- **実行日時**: 2026-09-09 01:23:51–01:25:51 JST（2026-09-08 16:23:51–16:25:51 UTC）
- **実行command**: `pwsh -NoProfile -File tests/run_compact.ps1`
- **終了code**: `0`
- **完全log directory**: `target/test-logs/20260908T162351041Z-9e8f735b135e481cb783c76b9a726fb1/`
- **production codeの状態**: 実行前のworktreeはcleanで、`src`に基準commitとの差分はなかった。
- **判定**: 全step成功。失敗、skip、timeoutはない。

### 基準検証集合

基準検証集合は、上記commitで標準compact入口が実行した次の入力と期待結果で固定する。

1. Rustの全test target
2. リポジトリ内のsnapshot入力と期待C出力
3. 算術harness入力
4. gccとclangによるE2E入力（`-O0`、`-O2`）
5. gccとclangによるC23名前安全入力
6. test output contract

### Step Results

| Step | Result | Summary | Exit code |
|---|---|---:|---:|
| Rust test | 成功 | passed=576, failed=0, ignored=0 | 0 |
| Snapshot | 成功 | total=56, passed=56, failed=0, skipped=0 | 0 |
| Arithmetic harness | 成功 | total=544, passed=544, failed=0, skipped=0 | 0 |
| gcc E2E (`-O0`) | 成功 | total=56, passed=56, failed=0, skipped=0 | 0 |
| clang E2E (`-O0`) | 成功 | total=56, passed=56, failed=0, skipped=0 | 0 |
| gcc E2E (`-O2`) | 成功 | total=56, passed=56, failed=0, skipped=0 | 0 |
| clang E2E (`-O2`) | 成功 | total=56, passed=56, failed=0, skipped=0 | 0 |
| gcc C23 name safety | 成功 | total=1, passed=1, failed=0, skipped=0 | 0 |
| clang C23 name safety | 成功 | total=1, passed=1, failed=0, skipped=0 | 0 |
| Test output contract | 成功 | total=1, passed=1, failed=0, skipped=0 | 0 |

完全log directoryには、各stepの標準出力と標準エラーを分けた20ファイルがある。この記録と完全logを、以降の段階検証および最終検証の比較対象とする。

### Independent Review

- **判定**: APPROVED
- **再実行command**: `pwsh -NoProfile -File tests/run_compact.ps1`
- **終了code**: `0`
- **完全log directory**: `target/test-logs/20260908T162846959Z-50394264afca469a958fe06ba2609cea/`
- **結果**: 独立reviewerの再実行でも同じ10 stepと件数がすべて成功し、production `src`と依存fileの差分はなかった。

## Task 2.1: Unit Test Module

- **変更**: inline test 68件を`src/codegen/tests.rs`へ移し、親を`#[cfg(test)] mod tests;`へ置換した。
- **境界確認**: baselineのproduction部分771行は一致し、公開API、runner、Cargo依存に差分はない。
- **実装時検証**: `cargo test --all-targets` 576件、完全修飾harness test 1件、算術harness 544件が成功した。
- **独立review**: APPROVED。reviewerの再実行でも同件数が成功し、旧/newのtest 68件、文字列literal、comment、意味token列が一致した。

## Task 2.2: Cast Helper Module

- **変更**: `range_checks`と`cast_helper`をprivateな`src/codegen/casts.rs`へ移した。
- **境界確認**: 親が生成順序、`CNames`、helper名を所有する。親から呼ぶ子entryだけを`pub(super)`とし、子から使う親補助はprivateのままである。test、snapshot、Cargo依存に差分はない。
- **実装時検証**: `cargo test --all-targets` 576件、snapshot 56件が成功した。
- **独立review**: APPROVED。reviewerの再実行でも同件数が成功し、移動した関数本体はvisibilityとformat以外baselineと一致した。

## Task 2.3: Checked Arithmetic Module

- **変更**: `checked_helper`をprivateな`src/codegen/arithmetic.rs`へ移した。
- **境界確認**: 親がhelper名、生成順序、`CNames`を所有し、子は状態を持たない。test、cast、snapshot、runner、Cargo依存に差分はない。
- **実装時検証**: `cargo test --all-targets` 576件、完全修飾harness 1件、算術harness 544件が成功した。
- **独立review**: APPROVED。reviewerの再実行でも同件数が成功し、helper本文はvisibilityとformatの正規化後に移動前と一致した。

## Task 2.4: Hosted Runtime Module

- **変更**: `trap_entry`をprivateな`src/codegen/runtime.rs`へ移した。
- **境界確認**: trapの必要性と配置順序は親に残り、子のproduction依存は`creserved::RUNTIME_DEPENDENCIES`だけである。公開API、backend trait、freestanding選択は追加していない。
- **実装時検証**: `cargo test --all-targets`、snapshot 56件、算術harness 544件、trap関連4 testが成功した。
- **独立review**: APPROVED。reviewerの再実行でも同じ検証が成功し、trap本文はvisibilityとformat以外に移動前との差分がなかった。

## Final Validation

- **検証対象HEAD**: `9f640536c0d524c1918168489f2f155512742734`
- **実行日時**: 2026-09-09 02:15:20–02:17:21 JST（2026-09-08 17:15:20–17:17:21 UTC）
- **基準commit**: `be8c882d0d7b51419150302f349b0175aac13e8e`
- **標準検証command**: `pwsh -NoProfile -File tests/run_compact.ps1`
- **終了code**: `0`
- **完全log directory**: `target/test-logs/20260908T171520703Z-44290a4efc6940fb86c52ce0f6a705f8/`
- **完全log**: 10 stepの標準出力と標準エラー、計20ファイルを保存した。
- **判定**: APPROVED。失敗、skip、timeoutはなく、全stepの件数はbaselineと一致した。

### Final Step Results

| Step | Final | Baseline | Exit code |
|---|---:|---:|---:|
| Rust test | passed=576, failed=0, ignored=0 | passed=576, failed=0, ignored=0 | 0 |
| Snapshot | total=56, passed=56, failed=0, skipped=0 | total=56, passed=56, failed=0, skipped=0 | 0 |
| Arithmetic harness | total=544, passed=544, failed=0, skipped=0 | total=544, passed=544, failed=0, skipped=0 | 0 |
| gcc E2E (`-O0`) | total=56, passed=56, failed=0, skipped=0 | total=56, passed=56, failed=0, skipped=0 | 0 |
| clang E2E (`-O0`) | total=56, passed=56, failed=0, skipped=0 | total=56, passed=56, failed=0, skipped=0 | 0 |
| gcc E2E (`-O2`) | total=56, passed=56, failed=0, skipped=0 | total=56, passed=56, failed=0, skipped=0 | 0 |
| clang E2E (`-O2`) | total=56, passed=56, failed=0, skipped=0 | total=56, passed=56, failed=0, skipped=0 | 0 |
| gcc C23 name safety | total=1, passed=1, failed=0, skipped=0 | total=1, passed=1, failed=0, skipped=0 | 0 |
| clang C23 name safety | total=1, passed=1, failed=0, skipped=0 | total=1, passed=1, failed=0, skipped=0 | 0 |
| Test output contract | total=1, passed=1, failed=0, skipped=0 | total=1, passed=1, failed=0, skipped=0 | 0 |

### CLI Smoke

- **command**: `cargo run --quiet --bin cyanc -- examples/hello.cyan`
- **終了code**: `0`
- **結果**: stdoutへ864 byteのCを生成し、`#include <stdint.h>`、basic type definitions、`main(void)`、末尾の閉じ波括弧を確認した。workspace fileへの出力は行っていない。
- **stderr**: 環境由来の`warn: could not canonicalize path C:\build`が1行出た。コンパイラの終了codeと生成Cには影響しない。

### Boundary and Coverage Audit

- `CodeGenerator::new(&ValidatedProgram).generate()`の公開signatureと`src/lib.rs`の呼出方法はbaselineから不変である。
- `validate_program`がsemantic解析済みの`ValidatedProgram`を構築し、それをcodegenが読む依存方向は不変である。codegenに受理・拒否判断を追加していない。
- 出力buffer、生成順序、helper名の確定、単一の`CNames`は親`src/codegen.rs`が引き続き所有する。
- `arithmetic`、`casts`、`runtime`、`tests`はprivate child moduleである。親から呼ぶproduction childのentryだけが`pub(super)`で、子から参照する親補助はprivateのままであり、新しい公開APIはない。
- `src/codegen/tests.rs`はunit testと`emit_arith_harness`、`src/codegen/casts.rs`は整数変換、`src/codegen/arithmetic.rs`は検査付き整数演算、`src/codegen/runtime.rs`はhosted trapだけを所有する。
- 宣言子、expression、statement生成は親に残り、追加分割はない。backend trait、freestanding handler、shift、C target fidelity、semantic挙動も追加していない。
- `tests/arith/run_arith.ps1`の完全修飾pathは`codegen::tests::emit_arith_harness`のままで、標準検証内の算術544件が成功した。
- baselineからのfile差分を監査し、Cargo依存、snapshot、検証runnerに変更がないことを確認した。`cargo fmt --all -- --check`、`git diff be8c882d0d7b51419150302f349b0175aac13e8e..HEAD --check`、`git diff --check`は成功した。
- requirementsの35 acceptance criteriaはdesignのtraceabilityにすべて存在する。Task 3は最終確認対象の33 criteriaを列挙し、5.1と5.2はTask 1およびTask 2の段階記録で確認済みである。
- Codebase Memory Tier 2の索引（generation 2026-09-08T17:13:09Z、5396 nodes / 13795 edges、partial/skipped 0）は5つの対象pathに記録上の欠落を報告しなかった。ただし全pathが`metadata_changed`だったため、否定・完全性の根拠にはせず、親と3 production childの実ソース、baseline差分、およびtest抽出時の全文・意味token照合結果で補完した。

### Baseline Comparison

標準10 stepの件数と合否はbaselineから差分がなく、snapshot更新、runner変更、Cargo依存変更もない。既存testが検査する診断、CLI/library出力、生成C、gcc/clangでの実行結果、名前割当、評価順序、trap結果に回帰は検出されなかった。構造差分は承認済みのprivate source file分割と検証記録に限定される。

### Independent Final Review

- **判定**: APPROVED / GO
- **標準検証**: `pwsh -NoProfile -File tests/run_compact.ps1`、終了code `0`、10/10 step成功、全件数がbaselineと一致した。
- **完全log directory**: `target/test-logs/20260908T172711256Z-722f9f6ea7bb4711a30f90bc49b9a170/`（20 files）
- **CLI smoke**: exit `0`。生成C 43行にheader、`main(void)`、終端を確認した。
- **監査結果**: 35/35 acceptance criteriaに根拠があり、Critical/Important finding、blocked task、公開API追加、依存・snapshot・runner・意味論の変更はない。

## Post-validation External Review Remediation (2026-09-10)

- **対応commit**: `d14ffda` (`fix(codegen): tighten modular split boundaries`)
- **即時修正**: 親moduleの`integer_bits`と`integer_is_signed`から不要な`pub(super)`を除き、test専用の`ArithmeticPlan`、`CastPlan`、`CheckedOp` importを`src/codegen/tests.rs`へ移した。
- **記録訂正**: visibilityの仕組みとrequirements 1.5、2.2–2.6の所有先を`design.md`、`tasks.md`、本書で訂正した。意味論、生成C、診断、公開APIは変更していない。
- **残件の扱い**: 後続作業、今回採用しない提案、その理由と再検討条件は[review-follow-ups.md](review-follow-ups.md)に記録した。
- **標準検証**: `pwsh -NoProfile -File tests/run_compact.ps1`は終了code `0`、10/10 step成功。Rust 576、snapshot 56、arithmetic 544、gcc/clang E2Eの`-O0`/`-O2`各56、C23各1、contract 1がすべて成功した。
- **完全log directory**: `target/test-logs/20260909T152015042Z-88d1db903db044839a3cf578d4a6c027/`
- **独立review**: APPROVED。reviewerも同じstandard runnerを再実行し、10/10 step、format、diff、placeholder/secret scan、boundary auditがすべて成功した。Critical、Important、Minor findingはない。
- **Codebase Memory**: full再索引は5423 nodes / 13845 edges、parse partial・skipped・not-indexed fileは0だった。変更後の`search_graph`と`get_code_snippet`はprivate化後の行と本文を返し、実ソースと一致した。一方、`check_index_coverage`は再索引後も古いgeneration時刻と全対象pathの`metadata_changed`を返したため、完全性の根拠には使わず、実ソース、差分、compile、標準検証で補完した。
