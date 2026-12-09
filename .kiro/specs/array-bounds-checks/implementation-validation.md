# array-bounds-checks 実装検証

2026-11-09 JST。branchは`feat/array-bounds-checks`（PR #52の`fix/keyword-name-recovery`の上に積む）。開始commitは`847f506`、検証一式の対象revisionは`0f9d0e2bec5228875fb4cbc0070a957ce333d862`（作業ツリーはclean）。工程は[委任](workflow-delegation.md)に基づく仮決定で進めた。この判定はfeature検証であり、利用者の正式承認・merge・releaseを含まない。

環境はWindows 11 Home X64、PowerShell 7.6.9、Rust 1.99.1（cargo 1.99.1）、MSYS2 UCRT64のGCC 16.2.0・Clang 23.1.3、cccc 1.8.0（`target/abc-task33/host/provenance.log`）。gccを使う検証はBashツールから`pwsh`で起動した。検証一式は他のjobと重ならない状態で1担当が直列に実行した（`target/abc-task33/run.sh`、各段の終了コードと時刻は`target/abc-task33/host/summary.txt`）。

## 判定

- DECISION: GO
- 統合レビュー（Codex、読み取り専用、`847f506..0f9d0e2`）はGO。P1・P2はなく、P3 1件（`src/cnames.rs`に、評価計画と描画へ接続する前の「通常buildではまだ読まない」というコメントが残っている）。コメントを削除した。挙動は変わらないので、検証一式は`0f9d0e2`の結果を使い、削除後に`cargo fmt --check`・`cargo clippy --all-targets -- -D warnings`・`cargo test --lib cnames`（69件）を再実行して成功した（`target/abc-task33/p3/`）。
- 検証一式の初回の実行では、担当agentの比較scriptの誤り（相対pathの実行ファイルを起動できない、ccccへ渡すファイル一覧の改行）で`compare-e2e`と`cccc-before`の2段だけが失敗した。scriptを直してこの2段を同じrevisionで再実行し、成功した（`target/abc-task33/host/summary.txt`の末尾）。

## 検証結果

| 検査 | 結果 | 証拠 |
|---|---|---|
| 標準検証 `pwsh -NoProfile -File tests/run_compact.ps1` | 14段すべて成功、exit 0（Rust 1,225件、snapshot 120、arithmetic 9,564、gcc/clang E2E × O0/O2 各120、C23名前 各1、出力契約 1、matrix契約 140、matrix 4、float 18、float-release 47） | `target/abc-task33/host/standard.log`、`target/test-logs/20261108T164810065Z-ff5d6e77f51d4ecaa3f30f30b2ffb570/` |
| `tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23` | exit 0、16/16 | `target/test-logs/evaluation-order/matrix-20261108T170350208Z-40220/` |
| `tests/array_bounds/run_matrix.ps1` | exit 0。134 case × 16構成でhosted 2,144・freestanding 2,144、戻るhandler 3 case × 16構成で48 | `target/test-logs/array-bounds/20261108T171200563Z-47888/` |
| `tests/modules/run_matrix.ps1` | exit 0。11 case × 16構成 | `target/test-logs/modules/20261108T171519447Z-32140/` |
| `tests/reachability/run_freestanding.ps1` | exit 0。32件 | `target/test-logs/reach-freestanding/20261108T171634862Z-51976/` |
| `tests/freestanding/run_matrix.ps1` | exit 0。構文960、実行64 | `target/test-logs/freestanding/20261108T171645907Z-29784/` |
| `tests/repr_c/run_matrix.ps1` | exit 0。16/16 | `target/test-logs/repr-c/20261108T171900661Z-41472/` |
| `cargo fmt --all -- --check`・`cargo clippy --all-targets -- -D warnings` | どちらもexit 0 | `target/abc-task33/host/fmt.log`・`clippy.log` |
| cccc 1.8.0（`847f506..HEAD`で変わったRust 14ファイル、`--no-cache`） | exit 0、1,796関数、解析エラー0。変更前は12ファイル・1,736関数 | `target/abc-task33/host/cccc-after.log`・`cccc-before.log`・`cccc-diff.txt` |
| E2Eの変更前binaryとの比較（`tests/e2e/compare_baseline.ps1`。実行したのは同じ内容の`target/abc-task33/compare_e2e.ps1`） | exit 0。全120 caseを`847f506`（`target/wt-base`でbuild）と現行のbinaryで変換・build・実行し、gcc C11 O0とclang C11 O2の240件で終了コード・timeout・標準出力が一致。E2Eは終了コードで結果を返すので、標準出力は240件とも空（空どうしも比較した） | `target/abc-task33/compare-e2e/compare.json`、binaryのSHA256は`target/abc-task33/host/binaries.sha256` |

E2Eの期待の終了コードとの照合は、標準検証のgcc/clang × C11 × O0/O2の4構成で行った。変更前binaryとの比較は上の2構成で、16構成ではない。

cccc（認知/循環）: `codegen::generate` 20/20→22/23、`semantic::evaluation::access` 10/13→16/19、`validate_completeness` 12/11→13/13、`typing::type_index_access` 5/8→11/12、`sequencing::render_read_access` 7/7→10/8、新規の`codegen::bounds::array_index`は5/4。増加は、範囲の検査を停止しうる演算として読み出しの段・代入のanchor・完全性の検査に加えた分岐で、設計のBoundsPlanningの各点に対応する。`tests/array_bounds/harness.c`の`main`は21/62で、40件の関数を平たく並べた`switch`による。

## 要件の対応

| AC | 実装 | test | 実行の証拠 | 文書 |
|---|---|---|---|---|
| 1.1–1.3、1.5、1.6、1.8 | `src/semantic/typing.rs` `type_index_access`（`eval_integer_const`と長さの比較、添字の位置への診断） | `tests/array_bounds.rs`（`(5)`・`-(1)`の診断の位置と件数、`a[2]`・`a[1 + 2]`の受理、代入先、C不出力） | 標準検証 | LANGUAGE_SPEC「配列アクセス」 |
| 1.4 | 入口と出口の診断の件数の差で判定 | `existing_index_errors_do_not_gain_a_bounds_diagnostic`（`a[1 / 0]`・`a[256u8]`）、`earlier_unrelated_error_does_not_suppress_either_bounds_error` | — | 同上 |
| 1.7 | `Constant`は描画を変えない | `constant_indices_keep_direct_reads_and_writes_without_helpers`、snapshot 108件の不変 | 標準検証 | 同上 |
| 1.9 | 意味解析は全関数を検査 | `unreachable_non_root_function_is_still_checked` | — | 同上 |
| 2.1–2.6 | `src/codegen/bounds.rs`のhelper、`src/codegen.rs`と`render_rooted_projection`の2つの描画点 | `runtime_helper_calls_do_not_cast_through_shadowed_c_typedefs`、`codegen::bounds`のunit test | `tests/array_bounds/` A・B（各型の境界値、長さ300、2^63） | 同上 |
| 2.7–2.14 | `src/semantic/evaluation.rs`（読み出しの段の捕捉、`AssignmentPlace`と`ArrayAssignPlan.anchors`、完全性の検査）、`src/codegen/sequencing.rs` | `runtime_read_checks_each_stage_once_before_the_next_index`、`identifier_assignment_checks_place_before_scalar_or_array_rhs`、`aggregate_root_is_completed_before_the_runtime_check`、`runtime_prefix_stays_inside_short_circuit_right_operand`、`tests/evaluation_order.rs` | `tests/array_bounds/` C・D・E、評価順序の16構成 | LANGUAGE_SPEC「配列アクセス」の評価の順序 |
| 2.15 | for文も同じ描画を通る | — | `tests/array_bounds/`のfor文の各節 | 同上 |
| 2.16–2.17 | 既存の停止の入口 | — | `tests/array_bounds/`のfreestanding（exit 42、印1行）と戻るhandler（timeout、後続なし） | LANGUAGE_SPEC「配列アクセス」・「freestanding向けの出力」 |
| 2.18–2.19 | 保持するsiteの符号からhelperと`needs_trap`を選ぶ（`src/cnames.rs`の名前の割当て） | `helpers_and_trap_follow_kept_runtime_signs`、`cnames`のunit test | reachabilityのfreestanding lane（32件） | — |
| 3.1 | `Constant`は従来の描画 | `runtime_index_output_still_matches_existing_snapshots`、snapshot | 標準検証のsnapshot 120件（更新は非定数の添字を含む12件だけ） | — |
| 3.2–3.3 | — | — | E2Eの変更前binaryとの比較240件、`tests/array_bounds/`の範囲内のcase | — |
| 3.4–3.6 | `str`の添字の実装は変更なし | `tests/string_literals.rs` | 標準検証、E2Eの`string_*` | LANGUAGE_SPEC「文字列」は変更なし |
| 3.7–3.8 | 添字の型と代入先の受理は変更なし | 既存のtype diagnosticsのtest | 標準検証 | — |
| 4.1–4.4 | — | — | 文書の例の実行（`target/abc-task32/mine/examples.log`） | LANGUAGE_SPEC、README×2、steering（[task 3.2](verification/task-3.2.md)） |
| 5.1–5.3 | — | `tests/array_bounds.rs` | 標準検証 | — |
| 5.4–5.12 | `tests/array_bounds/` | — | 上記のmatrix（[task 3.1](verification/task-3.1.md)） | `tech.md`「Array Bounds Matrix」 |
| 5.13 | — | snapshot | 標準検証 | — |
| 5.14–5.15 | — | — | E2Eの変更前binaryとの比較240件、標準検証のE2E 4構成 | — |
| 5.16–5.17 | — | — | 本書の検証結果と`target/abc-task33/` | — |

## 記録上の差異（コードに従った）

- 設計とtasksは、非定数の添字を含むsnapshotを11件とした。実際には`string_values`も配列の非定数の添字を含み、12件を更新した（[task 2.2](verification/task-2.2.md)）。
- 既存の`docs/LANGUAGE_SPEC.md`の配列宣言の例`let empty: [i32; 0] = [];`は、実装では``error: an array type cannot declare zero elements``で拒否される。task 3.2で例を削除し、長さ0は宣言できないと書いた。
- `eo_aggregate_order`・`eo_place_order`・`eo_read_order`の生成Cは、`-Wall -Wextra -Werror`で未使用の引数の警告が出る。変更前のCでも同じで、本featureの変更ではない。
- `tests/array_bounds/`のcase表は、Geminiのレビューを受けて120件から134件にした（`a[i].f`・`s.items[i]`の読み出しと書き込みの分離、形のcaseの負の添字、`make_arr()[f(i)]`）。
- E2Eのrunnerは「abortの終了状態は環境依存なので値を固定しない」方針だが、`tests/array_bounds/`のharnessは`SIGABRT`を受けて印とexit 43に変える。終了状態の値を環境に依存させずに、abortを経た停止と、SEGVやharnessの引数の誤り（exit 2）を区別するため（C11 7.14.1.1p5により、abortから上がったsignalのhandlerは標準libraryを呼べる）。
- task 2.2の最初の標準検証では、float 2段が並行jobとの競合でtimeoutした。同じrevisionで単独に再実行して成功した（[task 2.2](verification/task-2.2.md)）。
- tasks.mdは承認後に完了のチェックボックスだけが変わった。
- 実装と修正はCodex、文書の下書きとcase表のレビューはGeminiへ委譲した。Codexの環境に`pwsh`とgccがないため、各matrixと検証一式は担当agentが実行した。

## 未確認

- Linux（Ubuntu）上の実行。PRのCIでの結果は未確認。
- 長さが`u32`を超える配列での検査（`cytlus_index_*`は`uint64_t`で長さを受けるが、そのような配列を実際に確保して実行してはいない）。
- 要件文面は実装時点で2回目のNEEDS_FIXES修正後の再レビューを省略した。2026-11-10の[最終文書監査](verification/final-document-audit-20261110.md)で解消と技術的PASSを確認済み。人間承認は引き続き保留する。
- 利用者の逐語レビュー。`human_reviewed=false`のまま。
