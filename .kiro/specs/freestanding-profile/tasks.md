# Implementation Plan

工程進行は`workflow-delegation.md`に基づく仮決定。正式な利用者承認は保留する。作業ツリーの編集担当は常に1つとし、重い検証も1担当が直列実行する。gccを使う検証はBashツールから`pwsh`で起動する。

- [x] 1. profileとfreestanding出力
- [x] 1.1 handler名を名前安全化に加える
  - `RUNTIME_DEPENDENCIES`の隣に`TRAP_HANDLER`（`cytlus_trap_handler`）を置き、`is_remapped`がFileScopeでだけそれをtrueにする例外を加える。`RULES`には加えない。moduleのdocに例外を1行で書く。
  - `runtime_dependencies_are_remapped_at_file_scope`を`TRAP_HANDLER`にも広げ、BlockScope・Memberでは改名されないtestを加える。`fn cytlus_trap_handler`が生成Cで`cytlus_cytlus_trap_handler`になり、`extern "C"`・`#[export]`・`#[repr(C)]`の同名が名前の位置で拒否されること、同名のstructも改名されること、同名の仮引数・localは改名されないこと、導入名がhandler名を避けることを、既存の`compile`（hosted）を使う新規`tests/freestanding_profile.rs`で確かめる（REDを保存）。
  - `cargo test --all-targets`（既存の`external_linkage_rules_cover_every_expected_subclause`を含む）、fmt、clippyが成功する。hostedの出力は`cytlus_trap_handler`を使う入力を除いて変わらない。
  - _Boundary: PreludeManifest, ContractTests_
  - _Requirements: 4.1, 4.2, 6.4_

- [x] 1.2 profile別の出力とcompile APIを実装する
  - `creserved::PreludeHeader`へ`freestanding: bool`を加える（stdint・stdboolがtrue、stdio・stdlibがfalse）。`TargetProfile`（`Hosted`・`Freestanding`）と`compile_with_profile`を`src/lib.rs`へ加え、`compile`をhostedの委譲にする。`CodeGenerator::with_profile`を加え、headerを`freestanding`の値で選び、`runtime::trap_entry`をprofile別（freestandingは`void cytlus_trap_handler(void);`と`static void <trap>(void) { cytlus_trap_handler(); for (;;) {} }`）にする。`needs_trap`の判定と出力位置は共有する。
  - freestanding出力にstdio・stdlib・`abort`が含まれないことを求めるtestのREDを保存してから実装する。検査あり・なしの代表入力で、hosted出力が`compile`と同一であること、freestanding出力との差がheader・handler宣言・停止の入口の本体だけであること、検査なしの入力ではhandlerの宣言も停止の入口も出ないこと、診断（内容・位置・件数）がprofile間で一致すること、`abort`・`EOF`などstdio/stdlib由来の名前の改名・拒否がprofile間で同じことを`tests/freestanding_profile.rs`で確かめる。
  - hostedのsnapshot 120件が変わらず、`cargo test --all-targets`・fmt・clippyが成功する。
  - _Boundary: PreludeManifest, ProfileSelection, TrapEntry, ContractTests_
  - _Depends: 1.1_
  - _Requirements: 1.4, 2.1, 2.2, 2.3, 3.1, 3.2, 3.3, 3.4, 3.5, 4.3, 6.4_

- [x] 1.3 CLIに`--freestanding`を加える
  - `src/main.rs`でdesignのCLIの判定順を実装する。要件1.3の誤り（`--freestanding`のみ、余分な引数、第1引数以外の位置・繰り返し）は`Usage: {prog} [--freestanding] <source_file>`をstderrへ出し、stdoutへCを出さず、終了コード1。引数なしの文言・終了コードは変えない。
  - `tests/cli.rs`の方式で、`--freestanding <source>`の出力がAPIのfreestanding出力と同じこと、各誤りの拒否、flagなしの余分な引数の無視が従来どおりであることを確かめる。
  - 既存の`tests/cli.rs`が変更なしで成功し、新しいCLI testが成功する。
  - _Boundary: ProfileSelection, ContractTests_
  - _Depends: 1.2_
  - _Requirements: 1.1, 1.2, 1.3, 6.4_

- [x] 2. 実compilerでの検証と文書
- [x] 2.1 freestandingの検査・実行の入口を追加する
  - `tests/freestanding/run_matrix.ps1`にdesignのFreestandingMatrixの1–3を実装し、`tests/freestanding/cases/*.cyt`（失敗するcase、失敗しないcase、非復帰のcaseと対照）、`handler.c`、`returning_handler.c`を追加する。記録は`target/test-logs/freestanding/<run-id>/`。
  - 構文検査は全E2E入力×8構成（960回）、handlerの実行と非復帰は16構成。handlerの印が1回、失敗前の記録がhosted出力の実行と一致、失敗しないcaseはhandlerなし、戻るhandlerは2000msで`TimedOut`かつ`2`・`3`が出ない、対照は全記録と終了コード0。
  - `pwsh -NoProfile -File tests/repr_c/run_matrix.ps1`と同じ規約（完全command・両stream・終了コード・compiler version・hash、欠けた構成の失敗）で、Bashから実行して全項目が成功し、意図的にhandlerの印を出さない変更（run dir内の写し）で失敗することを1回確かめる。
  - _Boundary: FreestandingMatrix_
  - _Depends: 1.3_
  - _Requirements: 2.4, 3.1, 3.2, 3.4, 6.1, 6.2, 6.3_

- [x] 2.2 利用手順と前提を文書化する
  - `docs/LANGUAGE_SPEC.md`へ「freestanding向けの出力」の節を加え、`--freestanding`、生成Cのheader、handlerの定義例（`[[noreturn]]`・`_Noreturn`を付けない理由）、`-ffreestanding`でのcompile command、5.2・5.4の前提、5.3の対象外を示す。例を実際に変換・compile・実行して確かめる。
  - `README.md`・`README.ja.md`・`.kiro/steering/product.md`・`tech.md`・`roadmap.md`の状態を同期する。
  - 例の実行がexit 0で、記述が実装と一致する。
  - _Boundary: UsageAndEvidence_
  - _Depends: 1.3_
  - _Requirements: 5.1, 5.2, 5.3, 5.4_

- [x] 2.3 全体回帰と統合検証を完了する（統合task）
  - 1担当が`tests/run_compact.ps1`の14段と`tests/freestanding/run_matrix.ps1`をBashから直列実行し、fmt・clippy・変更Rustファイルのcccc（変更前後）を確認する。
  - 全ACを実装・test・実行の証拠・文書へ対応付け、承認対象hashとtaskのレビューを照合し、統合レビューを受ける。
  - 全必須検証の成功と`implementation-validation.md`を成果とする。正式な利用者承認・merge・releaseは含めない。
  - _Boundary: PreludeManifest, ProfileSelection, TrapEntry, ContractTests, FreestandingMatrix, UsageAndEvidence_
  - _Depends: 1.1, 1.2, 1.3, 2.1, 2.2_
  - _Requirements: 6.5_

## Implementation Notes

- 編集担当は1つなので並行の印は付けない。
- 標準の`run_compact.ps1`には段を加えない。
