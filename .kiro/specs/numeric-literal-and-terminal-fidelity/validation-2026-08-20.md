# 受入基準20項目とミューテーション5件の検証記録

`compiler-foundation-hardening` の HEAD `04b16f8`（コード最終変更）を対象に、
受入基準の意味的な充足と、テストスイートが回帰を実際に検出するかを検証した。
判定は **GO**。

この記録の目的は、`spec.json` の `validation` が主張する内容を、後から同じ手順で
再現できるようにすることである。コードは変更していない。

## 検証した対象

- `.kiro/specs/numeric-literal-and-terminal-fidelity/` の要件、設計、タスク
- `src/numeric.rs`、`src/numeric_context.rs`、`src/codegen.rs`、`src/diagnostic.rs`、`src/token.rs`
- `tests/compile.rs`、`tests/diagnostics.rs`、`tests/cli.rs`、snapshot、gcc/clang E2E

## 機械検証

```powershell
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
pwsh tests/snapshot/run_snapshot.ps1
pwsh tests/e2e/run_e2e.ps1 -Compiler gcc
pwsh tests/e2e/run_e2e.ps1 -Compiler clang
```

| ゲート | 結果 |
|---|---|
| `cargo test` | 106 passed / 0 failed / 0 ignored（lib 54、cli 14、compile 13、diagnostics 25） |
| `cargo fmt --check` | PASS |
| clippy（`-D warnings`） | PASS |
| snapshot | 19/19、SKIP 0、exit 0 |
| gcc E2E | 19/19、SKIP 0、exit 0 |
| clang E2E | 19/19、SKIP 0、exit 0 |

runnerの終了コードはパイプを介さず直接測っている。`| tail` を挟むと `$?` が
`tail` の終了コードになり、runnerの失敗を見落とす。

## 受入基準の実測確認

要件は4つ、受入基準は合計20項目（R1が5、R2が5、R3が6、R4が4）。
テストによる固定に加え、実バイナリの出力で以下を確認した。

### R1・R2・R4（数値）

| 入力リテラル | 終了コード | 生成されたC |
|---|---|---|
| `0` | rc=0 | `u64 v = 0;` |
| `10000000000000000000` | rc=0 | `u64 v = UINT64_C(10000000000000000000);` |
| `9223372036854775808` | rc=0 | `u64 v = UINT64_C(9223372036854775808);` |
| `18446744073709551615` | rc=0 | `u64 v = UINT64_C(18446744073709551615);` |
| `0xFFFFFFFFFFFFFFFF` | rc=0 | `u64 v = UINT64_C(18446744073709551615);` |
| `0o1777777777777777777777` | rc=0 | `u64 v = UINT64_C(18446744073709551615);` |
| `0b1`×64 | rc=0 | `u64 v = UINT64_C(18446744073709551615);` |
| `18446744073709551616` | rc=1 | `error: numeric literal is out of range for its type` |
| `1e5` | rc=0 | `f64 v = 100000.0;` |
| `0x1e5` | rc=0 | `i32 v = 485;` |
| `0x1E5` | rc=0 | `i32 v = 485;` |
| `1_000_000` | rc=0 | `i32 v = 1000000;` |
| `0o777` | rc=0 | `i32 v = 511;` |
| `1.25` | rc=0 | `f64 v = 1.25;` |
| `1e400` | rc=1 | `error: numeric literal is out of range for its type` |
| `0x` | rc=1 | `error: malformed numeric literal` |

いずれも `let v: <型> = <リテラル>;` を含む単一関数として与えた。
確認したのは代表値と境界値であり、値域の全数検査ではない。`u64` については
下限 `0`、`i64::MAX` 直上、`u64::MAX`、`u64::MAX + 1` を押さえ、`u64::MAX` は
10進・16進・8進・2進の4基数で同じ値に到達することを確認している。
`i64::MAX` 以下は `UINT64_C` で包まれず従来の10進のままであることも上表から読める。

### R3（診断の端末忠実性）

BELとESCを含む行に対する実CLIのstderr:

```text
error: unknown character `@`
 --> <path>:2:12
  |
2 |     /*\u{7}\u{1b}*/ @
  |                     ^
```

- 制御文字は `\u{7}` `\u{1b}` として可視化される
- ヘッダの列は **12**（エスケープ前の元ソース上の位置）
- caretは **20**（エスケープで伸びた表示位置に追従）
- stderrの生C0/DELバイトは0件（LFを除く）
- stdoutは0バイト、終了コードは1

## ミューテーション検証

意図的にバグを注入し、どのテストが検出するかを確認した。各行は
`src/` を1箇所書き換えて `cargo test --no-fail-fast` と3つのrunnerを流し、
`git checkout -- src/` で戻す手順で得ている。

### M1 `UINT64_C` ラッパを外す

`codegen.rs` の `IntegerEmission::Uint64Constant` の腕を `magnitude.value().to_string()` にする。

- `codegen::tests::direct_and_parenthesized_wide_u64_literals_emit_portable_constants`
- `explicit_u64_max_generates_portable_full_width_c`
- `parenthesized_explicit_u64_max_generates_portable_full_width_c`
- `u64_max_is_accepted_where_the_next_integer_is_rejected`
- snapshot exit=1 / gcc exit=0 / clang exit=0

### M2 wide値を `as i64` で切り詰める

同じ腕を `format!("UINT64_C({})", magnitude.value() as i64)` にする。

- M1と同じ4件
- snapshot exit=1 / gcc exit=0 / clang exit=0

### M3 caret padに投影offsetではなくヘッダcolumnを使う

`diagnostic.rs` の `caret_pad` を `" ".repeat(location.column - 1)` にする。
設計が明示的に禁じている書き方。

- `diagnostic::tests::source_line_projection_escapes_controls_before_span`
- `diagnostic::tests::source_line_projection_treats_content_cr_as_source`
- `raw_stderr_escapes_source_controls_without_changing_the_cli_contract`
- snapshot exit=0 / gcc exit=0 / clang exit=0

### M4 制御文字のエスケープを無効化

`is_display_control` を常に `false` にする。

- `diagnostic::tests::source_line_projection_escapes_controls_after_span`
- `diagnostic::tests::source_line_projection_escapes_controls_before_span`
- `diagnostic::tests::source_line_projection_escapes_controls_inside_span`
- `diagnostic::tests::source_line_projection_preserves_eof_adjacent_cr`
- `diagnostic::tests::source_line_projection_treats_content_cr_as_source`
- `raw_stderr_escapes_source_controls_without_changing_the_cli_contract`
- snapshot exit=0 / gcc exit=0 / clang exit=0

### M5 validatorが全文脈でwide値を受理

`numeric_context.rs` の分岐を `} else if true || direct_u64_initializer {` にする。

- `each_unsupported_wide_literal_is_reported_once_in_source_order`
- `numeric_context::tests::any_diagnostic_prevents_a_validated_view_even_when_other_literals_resolve`
- `numeric_context::tests::unsupported_wide_contexts_each_report_the_original_literal_span`
- `unsupported_u64_wide_integer_contexts_remain_single_diagnostic_failures`
- snapshot exit=0 / gcc exit=0 / clang exit=0

### E2Eが値の正本にならない理由

M1もM2もE2Eは検出しない。M1では素の10進定数がgcc/clangで
`unsigned long long` として扱われて値が一致し、M2では `UINT64_C(-1)` が
符号なしの折り返しで `u64::MAX` に戻るためである。
設計が「値のoracleは生成文字列とsnapshotを併用する」としているのはこのため。
E2Eが検出できるのは、値が実行時に別の数へ変わる種類の回帰に限られる。

## SKIPゲートの検証

期待出力と `// expect:` の両方を欠くfixtureを `tests/e2e/cases/` へ一時的に置き、
両runnerを流した。

| 状態 | snapshot | E2E |
|---|---|---|
| missing artifactあり | SKIP 1、exit **1** | SKIP 1、exit **1** |
| probe削除後 | SKIP 0、exit 0 | SKIP 0、exit 0 |

## 範囲外として引き渡す事項

Codegenは `if` の条件式を常に括弧で包むため、条件が単独の等価比較になる形
（`if ((a == b))`）はclangの `-Wparentheses-equality` を誘発する。
snapshot corpus 19件のうち `06_if_else` と `19_numeric_fidelity` が該当し、
E2E runnerのflagでは検出されない。コンパイルは成功するため本specの受入基準を
阻害しないが、「生成されるCコードは人間が読める」原則に関わる。
式の括弧付けはCodegenの整形責務であり、型やスコープの解析とは独立しているため、
`type-system-and-semantic-analysis` ではなく将来のCodegen整形specで扱う。
