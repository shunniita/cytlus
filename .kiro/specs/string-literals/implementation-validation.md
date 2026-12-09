# string-literals 検証記録

日付: 2026-10-29 JST。判定: **GO**（委任範囲のローカルfeature検証）。
対象コード・テスト: `7eb3ca8bd8bcac1fa9764594d4cc269e9a563fb3`。
これ以降の変更は文書・メタデータのみとし、実行証拠との同一性を確認する。

## 結果

不変のUTF-8テキスト型`str`、文字列リテラル、`s.len`、範囲外で停止する`s[i]`、`==`/`!=`を実装した。
連結・変更・ヒープ確保・出力・文字リテラルは含めない。範囲は2026-10-29の利用者回答による仮決定。
要件・設計・タスクの工程進行は[委任](workflow-delegation.md)に基づく仮許可であり、
2026-10-29に利用者が承認した（主な判断4点の説明に基づく。逐語レビューではない）。
このbranchのmergeとrelease認定は保留している。2026-11-01の再確認では、`3b66bab`がpushされ、[PR #40](https://github.com/shunniita/newlang_to_C/pull/40)として公開済みだった。

| 検証 | 結果 | 完全ログ・記録 |
|---|---|---|
| Rust全件 | 969 pass、exit 0 | 標準runのrust stdout/stderr、`target/str-work/green-rust.log` |
| snapshot全件 | 105 pass、exit 0（既存100件は差分なし） | 標準runのsnapshot stdout/stderr |
| 算術 | 9564 pass、exit 0 | 標準runの`arith.stdout.log` |
| gcc/clang全corpus、C11×O0/O2 | 各105 pass、exit 0 | 標準runの各E2E stdout/stderr |
| 文字列E2E | 5ケース×16構成＝80実行、全成功 | `target/str-work/verify-7eb3ca8/e2e-*.log` |
| 評価順序 | 69ケース×2版×16構成＝2,208観測、全成功 | `target/test-logs/evaluation-order/matrix-20261028T164731996Z-36384/` |
| 評価harness契約 | 2,856検査成功、matrix集約契約140成功 | 同matrixの各`contracts.json`、標準run |
| 浮動小数・release検査 | 18/18、43/43、exit 0 | 標準runのfloat/float-release stdout/stderr |
| fmt / clippy | `7eb3ca8`でexit 0、warnings 0 | `target/str-work/fmt-7eb3ca8.log`、`target/str-work/clippy-7eb3ca8.log` |
| `.cyan`全件走査 | tracked 114件中108件が変更前後で同一、差分6件は文字列を使う入力 | `target/str-work/sweep-7eb3ca8/`（`f7477cb`と`7eb3ca8`のcyancのhashは`binaries.txt`） |
| 複雑度 | 対象Rustのparse errors 0 | [task記録](verification/tasks.md) |

標準runは`pwsh -NoProfile -File tests/run_compact.ps1`の単一実行で、14段すべてexit 0。
完全ログは`target/test-logs/20261028T165535577Z-4d91950980ff4239bb932afc86d73746/`。
cyanc SHA-256は`f128b2fac896f00847ce0216e4ed2f5ee991b4c25edc0b07dc2db978021b8333`。

## 要件対応

`S`は`tests/string_literals.rs`、`E`は`tests/e2e/cases/string_*.cyan`（snapshot共用）、
`O`は評価順序oracleの`string-*`、`U`は`src/codegen/strings.rs`のunit test。

| ID | 確認した契約と証拠 |
|---|---|
| 1.1 | S: escapes_and_raw_bytes_become_portable_c_literals、E: string_bytes |
| 1.2 | S: `"é"`→`\303\251`・長さ2、E: string_bytes（195、169） |
| 1.3 | S: 6種の復号値、E: string_bytes（`?`、`\n`、`"`、`\`、値0） |
| 1.4 | S: an_unknown_escape_is_reported_at_the_escape_and_the_next_function_survives（`\q` `\x` `\u`、件数1、exact Span、後続関数） |
| 1.5 | S: an_unterminated_literal_is_reported_from_its_opening_quote（LF、CRLF、EOF、逆斜線直後の改行） |
| 1.6 | S: 空・`\0`の長さ、E: string_bytes、string_values（`"\0" != ""`） |
| 2.1 | S: str_is_accepted_in_every_annotation_position_and_inferred_from_its_value |
| 2.2 | S: 同上の推論 |
| 2.3 | E: string_values（引数・戻り値・field・配列・代入）、O: string-field-index |
| 2.4 | E: string_values（再代入後もコピー元は不変）、S: 不変束縛への再代入拒否 |
| 2.5 | S: 4宣言位置の予約、field名`str`の受理 |
| 2.6 | S: str_never_converts_to_or_from_other_types（両方向の不一致と`as`） |
| 3.1 | S: `s.cyan_len`の描画、E: string_values、O: string-length |
| 3.2 | S: 符号付き・符号なしhelperの選択、E: string_bytes、string_values（`u64`添字） |
| 3.3 | E: string_index_end_trap、string_index_negative_trap、string_index_unsigned_trap（各16構成）、O: string-index-trap |
| 3.4 | S: only_len_and_integer_indices_read_a_str |
| 3.5 | S: the_bytes_and_length_of_a_str_cannot_be_assigned（`let mut`と`let`） |
| 3.6 | S: call_results_are_stored_before_the_index_or_the_other_operand_is_evaluated、a_string_index_can_stop_so_it_is_evaluated_before_a_later_operand、O: string-index、string-field-index、string-root-spin、string-index-stop |
| 4.1 | E: string_values（一致・長さ違い・内容違い） |
| 4.2 | E: string_values（`!=`）、S: `!cyan_str_eq`の描画 |
| 4.3 | S: operators_other_than_equality_do_not_accept_str（順序比較、算術、shift、bit、論理、`!` `-` `~`） |
| 4.4 | S: `get() == get()`の左capture、O: string-compare、string-compare-trap |
| 5.1 | E: 16構成、U: ASCII 128値の綴りと8進の非結合、S: `\?`・`$@`` ` ``・多byte文字（`é`）の8進 |
| 5.2 | S: programs_without_strings_have_no_string_support、既存snapshot 100件の不変、`.cyan`全件走査 |
| 5.3 | S: compiler_string_names_avoid_user_names |
| 5.4 | 標準14段の単一run、文字列E2E 80実行、評価順序2,208観測 |

## Feature全体の検査

- TODO/FIXME等: `f7477cb..7eb3ca8`で追加したsrc/tests行に該当なし。秘密情報の候補もなし。
- 実行物: E2Eが生成Cをgcc/clangで構築・実行し、値と停止を確認した。
- 結合: 型付けが`StringTable`と評価候補へ記録し、評価計画・`ValidatedProgram`・`CNames`・生成器が同じ表を引く。依存方向はtoken→lexer→parser→semantic→ValidatedProgram→CNames→CodeGeneratorのまま。
- 設計との対応: File Structure Planの全ファイルを変更し、計画外のsrc変更はない。returns.rsは変更していない。
- 境界: 型不一致・可変性・評価順序・名前安全化の規則は変更していない。配列の境界チェックは追加していない。
- blocked task: なし。

## Validation Report
- DECISION: GO
- MECHANICAL_RESULTS:
  - Tests: PASS（`pwsh -NoProfile -File tests/run_compact.ps1`、exit 0。文字列E2E 16構成、評価順序16構成もexit 0）
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Smoke boot: PASS（E2Eが生成Cを構築・実行）
- INTEGRATION:
  - Cross-task contracts: 型付けの`StringTable`・評価候補を、評価計画・CNames・生成器が同じspanで引く
  - Shared state consistency: `uses_strings`が偽なら名前もsupport sectionも出ない（snapshot 100件不変、走査108件同一）
  - Boundary audit: 型不一致・可変性・評価順序・名前安全化の規則は不変。配列の境界チェックは追加していない
- COVERAGE:
  - Requirements mapped: 5/5 sections、26/26基準
  - Coverage gaps: なし
- DESIGN:
  - Architecture drift: なし
  - Dependency direction: 違反なし
  - File Structure Plan vs actual: 一致
- OWNERSHIP: LOCAL
- UPSTREAM_SPEC: N/A
- BLOCKED_TASKS: なし
- REMEDIATION: なし

## 独立レビューと境界

計画は2回目の審査でPASS。task 1.1、1.2、2.1はindependent reviewer（opus）がAPPROVED。
task 2.2は1回目にREJECTED（`spec.json`の欠落）となり、指摘を反映して再審査した。
各審査の判定・指摘への対応・証拠は[task記録](verification/tasks.md)にある。

## 文書と実装・記録の差分

- roadmap・product・LANGUAGE_SPECはPhase 2の文字列型を`String`と呼んでいた。実装した型は`str`で、所有する`String`はPhase 4の所有権設計の後に送った。3文書とroadmapのDeferred Decisionsを同期した。
- LANGUAGE_SPECの「文字列型は未サポート」を、`str`の節と残る制限へ置き換えた。
- ルートの`README.md`・`README.ja.md`は「文字列と`for`は計画中」のままだった。for文の実装時に更新されていなかった分も含め、制御構文と文字列の行を同期した。
- `docs/LANGUAGE_SPEC.md`の「文 (Statement)」の一覧に`for`文が無かった。2026-11-01の仕上げで追記した。
- `token.rs`は`TokenType::Char`を定義するが、lexerは生成しない。文字リテラルは今回の対象外なので変更していない。
- tech.mdは「cast構文と範囲外変換の挙動は未定義」と書いていたが、`as`による整数間の明示変換は実装済み（`Expression::Cast`、`CastPlan`）。2026-11-01にtech.mdを同期し、roadmapの未決定事項から除いた。

## 残る作業と制約

PR #39（for文）は2026-10-29にmerge済み（`8416200`）。このbranchの土台`f7477cb`はmainに含まれる。
逐語レビューとこのbranchのmergeは未実施。2026-11-01にremote HEAD `3b66bab`、PR #40のOPEN状態と同HEADのCI 6件成功を確認した。詳細は[仕上げ記録](../../../docs/phase2-followup-20261101.md)を参照。
C23でtrigraphが削除されたことは一次資料（N3220）を取得できず未確認。生成Cは`?`を常にエスケープするため結果に影響しない。
ASCII互換の実行文字集合をtargetの前提とした。対象C処理系が受理を保証する文字列リテラル長（4095）を超える入力の扱いは、将来の`target-array-length-limits`に残す。
完全ログと一時検証scriptはignoredな`target/`へ保存し、Gitには含めていない。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: FEATURE_GO
- CLAIM: string-literalsの委任範囲全体
- EVIDENCE: 上記の実測・全26基準対応・task独立レビュー
- GAPS: なし（本featureの委任範囲）
- NOTES: 人間の承認・merge・releaseとは別の判定
