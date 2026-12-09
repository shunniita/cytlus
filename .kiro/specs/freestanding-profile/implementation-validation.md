# freestanding-profile 実装検証

2026-11-05 JST。branchは`feat/freestanding-profile`（PR #44の`651af0fa9fa8c5a4fb4d620390e957a5331004ea`の上に積む）。工程は[委任](workflow-delegation.md)に基づく仮決定で進めた。この判定はfeature検証であり、利用者の正式承認・merge・releaseを含まない。

環境はWindows 11 Home X64、PowerShell 7.6.9、Rust 1.99.1、MSYS2 UCRT64のGCC 16.2.0・Clang 23.1.3。gccを使う検証はBashツールから`pwsh`で起動した。

## 判定

- DECISION: GO
- 独立native reviewer（kiro-validator、opus、読み取り専用）の統合レビューはGO。必須の修正はなく、軽微な記録の指摘は本書と関連ファイルで反映した。

## 検証結果

| 検査 | 結果 | 証拠 |
|---|---|---|
| 標準検証 `pwsh -NoProfile -File tests/run_compact.ps1`（`6bc6ea4`） | 14段すべて成功、全体exit 0（Rust 1,066件、snapshot 120、arithmetic 9,564、gcc/clang E2E × O0/O2 各120、C23名前 各1、出力契約 1、matrix契約 140、matrix 4、float 18、float-release 47） | `target/fs-task23/compact.log`、`target/test-logs/20261104T191112075Z-2cbeee6bc845474c8ed429d4c73e2e56/` |
| fmt・clippy（`-D warnings`）・cccc | すべてexit 0 | `target/fs-task23/exitcodes.txt`、`fmt.log`、`clippy.log`、`cccc.txt` |
| `pwsh -NoProfile -File tests/freestanding/run_matrix.ps1 -NegativeControl` | exit 0。形の検査120、構文960（120入力×gcc/clang×C99/C11/C17/C23）、変換5、handlerの実行と非復帰を16構成×5（陰性対照を含む）で失敗0 | `target/test-logs/freestanding/20261104T190500805Z-43200/summary.json` |
| 文書の利用例 | 変換・compile・linkはgcc/clangともexit 0。実行は設計どおりhandlerが呼ばれて終了コード42 | `target/fs-task22/run.log` |

標準検証の対象revision `6bc6ea4`より後の変更は文書・steering・README・tasks.md・検証記録だけで、`src/`・`tests/`は変わっていない。matrixの記録上のrevisionは`156ca29`（`tests/freestanding/*`は当時未追跡）だが、記録された129入力のhashとcytluscのhashは現在のファイル・binaryと一致する。

cccc（認知/循環）: `generate` 18/17→21/19、`trap_entry` 0/1→1/3、`main` 4/5→4/5、新規の`select_profile` 2/4・`compile_with_profile` 2/4、`is_remapped` 3/4。

## 要件の対応

| AC | 実装 | test | 実行の証拠 | 文書 |
|---|---|---|---|---|
| 1.1–1.3 | `src/main.rs` `select_profile` | `tests/freestanding_cli.rs`（4件）、`tests/cli.rs`（無変更21件） | matrixの変換 | LANGUAGE_SPEC |
| 1.4 | profileをparser・semanticへ渡さない | profile間の診断一致 | — | LANGUAGE_SPEC |
| 2.1–2.3 | `PreludeHeader.freestanding`、`with_profile`、`trap_entry` | `tests/freestanding_profile.rs`（出力の形・差分・依存なし） | 形の検査120 | LANGUAGE_SPEC |
| 2.4 | — | — | 構文960 | compile command |
| 3.1–3.5 | 共通の`trap_entry`と`needs_trap` | 検査の6種（加算・除算・shift・cast・浮動小数の除算・`str`の添字）、検査なしの入力 | handlerの印1回×16、非復帰`TimedOut`×16、失敗しない入力×16 | LANGUAGE_SPEC |
| 4.1–4.3 | `TRAP_HANDLER`と`is_remapped`のFileScopeの例外 | 改名・固定名での拒否・導入名・profile間の名前の扱いの一致 | 標準検証 | LANGUAGE_SPEC |
| 5.1–5.4 | — | — | 文書の例の実行 | LANGUAGE_SPEC、README×2、steering |
| 6.1–6.5 | `tests/freestanding/run_matrix.ps1` | 上記 | 上記 | — |

実行時の証拠がなくtestだけで示すACは1.3、1.4、2.3、4.2（freestandingでの固定名の拒否は、profileがparser・semanticへ届かない構造とprofile間の診断一致のtestで間接に示す）、4.3。

## 記録上の差異（コードに従った）

- designはCLIのtestを`tests/freestanding_profile.rs`に置くとしたが、binaryを起動するtestは`tests/freestanding_cli.rs`へ分けた。
- designは`-Werror=unused-function`を構文検査だけに付けるとしたが、runnerはhandlerの実行と非復帰の生成Cにも付ける（より厳しい）。
- tasks.md 2.2は「例の実行がexit 0」としたが、例はhandlerを示すため意図的に停止し、終了コード42で終える。
- 要件の「添字」の停止は、現状では`str`の添字だけを指す（配列の添字には実行時の検査がない。境界検査はPhase 4）。
- READMEのRuntimeの行は、hostedで`abort()`を呼ぶことを限定なしに書いている。
- tasks.mdは承認後にチェックボックスだけが変わった（`[x]`を`[ ]`へ戻すと承認時のhashと一致する）。

C23のnoreturn属性の不一致による未定義動作は、N3220の6.7.13.7p3で確認した。

## 未確認

- task 2.2の1語ずつの修正（条番号とroadmapのtask範囲）の後の再レビューは行っていない。
- clangでの戻るhandlerの挙動は16構成のmatrixで確認したが、他のtargetの最適化は保証しない。
