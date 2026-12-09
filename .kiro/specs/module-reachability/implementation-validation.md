# module-reachability 実装検証

2026-11-07 JST。branchは`feat/module-reachability`（`module-imports`のPR #50の上に積む）。対象revisionは`146dd348f88f1a1c12d6e23d3f55366ae2e6cfec`。工程は[委任](workflow-delegation.md)に基づく仮決定で進めた。この判定はfeature検証であり、利用者の正式承認・merge・releaseを含まない。

環境はWindows 11 Home X64、PowerShell 7.6.9、Rust 1.99.1、MSYS2 UCRT64のGCC 16.2.0・Clang 23.1.3。gccを使う検証はBashツールから`pwsh`で起動した。

## 判定

- DECISION: GO
- 統合レビュー（Codex、読み取り専用、`9093e23`）はNO-GO。P1 1件（3.2で加えたmodule caseに比較基準の生成Cがなく、基準と比べるunit testが失敗する）とP2 1件（文書が使われる型の条件を実装より狭く説明している）が指摘された。`8cae539`で修正し、再レビューはGO。
- 検証一式の初回の実行（`8cae539`）では、float 2段がtimeout（exit -1）になり、追加したtestの書式の違反で`cargo fmt --check`が失敗した。書式を`146dd34`で直し、他のjobと重ならない状態で一式を再実行して全段が成功した。

## 検証結果

| 検査 | 結果 | 証拠 |
|---|---|---|
| 標準検証 `pwsh -NoProfile -File tests/run_compact.ps1`（`146dd34`） | 14段すべて成功、全体exit 0（Rust 1,194件、snapshot 120、arithmetic 9,564、gcc/clang E2E × O0/O2 各120、C23名前 各1、出力契約 1、matrix契約 140、matrix 4、float 18、float-release 47） | `target/reach-task34b/standard.log`、`target/test-logs/20261106T182627798Z-f099e2409ea94379bbae36a0edcdac21/` |
| `tests/modules/run_matrix.ps1`（`-Wall -Wextra -Werror`） | exit 0。11 case × 16構成でflat版と一致 | `target/test-logs/modules/20261106T184258341Z-52748/` |
| `tests/modules/run_matrix.ps1 -BaselineCompiler`（`9077957`との実行比較） | exit 0。11 case × 16構成で終了コード・標準出力が一致 | `target/test-logs/reach-baseline/20261106T184420959Z-57744/` |
| `tests/reachability/run_freestanding.ps1` | exit 0。32件（handlerなしのlink 16、保持する関数の検査が失敗したときにhandlerを呼ぶ 16） | `target/test-logs/reach-freestanding/20261106T184544996Z-53056/` |
| `tests/freestanding/run_matrix.ps1` | exit 0。構文960、実行64 | `target/test-logs/freestanding/20261106T184557020Z-14536/` |
| `tests/repr_c/run_matrix.ps1` | exit 0。16/16 | `target/test-logs/repr-c/20261106T184819715Z-12072/` |
| `cargo fmt --all -- --check`・`cargo clippy --all-targets -- -D warnings` | どちらもexit 0 | `target/reach-task34b/summary.txt` |
| cccc 1.8.0（変更Rust 9ファイル、`--no-cache`） | exit 0、1,145関数、解析エラー0 | `target/reach-task34b/cccc.json` |

cccc（認知/循環）: `codegen::generate` 24/20（`9077957`）→20/20、新規の`KeepSet::compute`は26/15、`used_type_closure`は5/6、`analyze_bodies`は8/8で不変。`compute`の値は、起点・走査・型の起点の収集の3段をまとめたためで、分けても責務は減らない。

## 要件の対応

| AC | 実装 | test | 実行の証拠 | 文書 |
|---|---|---|---|---|
| 1.1–1.6 | `src/reachability.rs` `KeepSet::compute`、`src/codegen.rs`のprototype・本体のfilter | `reachability::tests`（到達できない再帰、呼ばれないexport、実行されない枝の呼び出し、後の宣言だけが呼ばれる統合extern） | matrix `unused_library_code`・`export_called_from_c_only` | LANGUAGE_SPEC「生成Cに含まれる宣言」 |
| 2.1–2.3 | UsedTypes（`src/semantic.rs`・`typing.rs`）、型の閉包、`type_definitions()`のfilter | `used_types_*`、`reachability::tests`（externのsignatureだけが使うstruct、入れ子の配列、`str`のfield） | 同上 | 同上 |
| 3.1–3.10 | `src/codegen.rs`のhelperのfilter、停止の入口、`codegen/strings.rs`の要否 | `codegen::reachability_tests`（除いたhelper・停止の入口・`str`の型定義が生成Cにないこと、生成C 74件のgcc `-Werror=unused-function`でのcompile） | freestanding lane、matrix | 同上 |
| 4.1–4.3 | 意味解析・診断は変更なし | `tests/reachability.rs`（manifest 30件の受理・診断の完全一致・C不出力） | — | 同上 |
| 4.4–4.7 | 従来の全体の出力の列をfilter、`CNames`は全宣言のまま | `tests/reachability.rs`・`codegen::reachability_tests`（宣言・定義・helperの単位ごとのbyte一致・順序・空の見出しなし、全caseの基準の存在） | — | — |
| 4.8 | `import`なしは`KeepSet::All` | snapshot 120件 | 標準検証14段 | LANGUAGE_SPEC「生成Cに含まれる宣言」 |
| 4.9 | 同じ`KeepSet`をprofileによらず使う | hostedとfreestandingの選択の一致 | freestanding matrix | — |
| 5.1–5.2 | — | — | 基準との実行比較 11 case × 16構成 | — |
| 5.3–5.6 | — | — | matrix（実装のないexternのlink、別TUのCからexportを呼ぶ）、freestanding lane | 同上 |
| 6.1–6.11 | — | — | 文書の例の実行（`target/reach-task33/run.log`） | LANGUAGE_SPEC、README×2、steering |
| 7.1–7.15 | `tests/reachability/`、`tests/modules/run_matrix.ps1`、`tests/reachability/run_freestanding.ps1` | 上記 | 上記 | `tests/reachability/README.md` |

## 記録上の差異（コードに従った）

- 設計のTesting Strategyは、受理・診断のmanifestに「`tests/modules.rs`・`tests/modules_cli.rs`・E2E・snapshotの入力」を列挙するとしたが、実装のmanifestは全module case（11件）と本specの追加入力4件だけを持つ。単一ファイルの入力に対する出力の不変は、既存のsnapshot 120件とE2Eで確かめている。
- `tests/freestanding/run_matrix.ps1`の「handlerなし」というコメントは、実際にはhandlerを渡している（既存の食い違い。本specはhandlerなしのlinkを別のlaneで確かめた）。
- task 3.1の最初の実装では`serde_json`をdev-dependencyに加えていた。steeringの「外部crateを追加しない」に従い、stdだけの小さなJSON readerへ置き換えた。
- 比較基準の作成は、Codexのsandboxで`.git`へ書けず`git worktree add`が失敗したため、`target/`内のローカル複製から`9077957`をcheckoutしてbuildした。
- tasks.mdは承認後に完了のチェックボックスだけが変わった。
- 実装はCodex、文書はGeminiへ委譲した。担当agentが差分を読み、Codexの環境に`pwsh`がないため、snapshotと各matrixの段は担当agentが実行した。

- 要件は実装後の3回目のレビュー（Codex）で文言を直した（`import`を含む入力だけへの適用範囲の明記、module-imports AC 5.3の読み替え、外部関数のprototypeの説明、6.x・7.xの分割、7.2・7.4の対象をmodule caseと追加入力に限定）。実装の挙動は変えていない。Requirement 6・7の番号が増えたため、design.mdとtasks.mdは旧番号（6.1–6.9、7.1–7.14）で書かれている。

## 未確認

- 大小文字を区別するファイルシステム（Linux）での実機の実行。PRのCI（Ubuntu）では`cargo test`を含めて成功した。
- symlinkを含むdirectory。この環境ではsymlinkの作成に管理者権限が要り、作れなかった。
- 関数pointerなど、関数を値として扱う構文が入った場合の、到達可能性の辺（後続のspecへの申し送り）。
- 利用者の逐語レビュー。`human_reviewed=false`のまま。
