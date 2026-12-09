# 受入基準53項目と変異6件の検証記録

`type-system-and-semantic-analysis` の受入基準の意味的な充足と、テストスイートが回帰を
実際に検出するかを検証した。判定は **GO**、対象は merge commit `344028d`。

初回の検証は `5b82c6a` を対象に行い GO としたが、その後 PR #2 のレビューで不備が1件
見つかった（末尾の「再検証」節）。`c06b25a` で修正し、マージ後の `344028d` に対して
全oracleと受入基準の確認をやり直している。以下の本文は初回検証の記録であり、数値は
`5b82c6a` 時点のものである。再検証の結果は末尾にまとめてある。

この記録の目的は、`spec.json` の `validation` が主張する内容を、後から同じ手順で
再現できるようにすることである。コードは変更していない。

## 検証した対象

- `.kiro/specs/type-system-and-semantic-analysis/` の要件、設計、タスク
- `src/types.rs`、`src/struct_graph.rs`、`src/semantic.rs`、`src/validated.rs`、
  `src/codegen.rs`、`src/parser.rs`、`src/numeric_context.rs`、`src/lib.rs`
- `tests/cli.rs`、`tests/compile.rs`、`tests/diagnostics.rs`、snapshot、gcc / clang E2E

## 機械検証

CI (`.github/workflows/ci.yml`) が定める7コマンドをそのまま実行した。

```powershell
cargo build --locked
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
pwsh tests/snapshot/run_snapshot.ps1
pwsh tests/e2e/run_e2e.ps1 -Compiler gcc
pwsh tests/e2e/run_e2e.ps1 -Compiler clang
```

| ゲート | 結果 |
|---|---|
| `cargo build --locked` | PASS |
| `cargo fmt --check` | PASS |
| clippy（`-D warnings`） | PASS |
| `cargo test` | 273 passed / 0 failed / 0 ignored（lib 208、cli 15、compile 16、diagnostics 34） |
| snapshot | 19/19、SKIP 0、exit 0 |
| gcc E2E | 19/19、SKIP 0、exit 0 |
| clang E2E | 19/19、SKIP 0、exit 0 |

runnerの終了コードはパイプを介さず直接測っている。`| tail` を挟むと `$?` が
`tail` の終了コードになり、runnerの失敗を見落とす。

`tests/snapshot/expected` は `e35777d` と差分ゼロであり、生成物が同一であることは
snapshot 19/19 が示す。

補助的な機械確認:

- `TBD` / `TODO` / `FIXME` / `HACK` / `XXX` の残存: 0件（`src/`、`tests/`）
- 秘密のハードコード: 0件
- `#[allow(dead_code)]` / `allow(unused)` の残存: 0件
- 一時経路の目印（「暫定」「一時adapter」「物理削除」等）: 0件
- 外部crate依存: 0（`Cargo.toml` の `[dependencies]` は空）

### Smoke boot

構造体を含むソースを変換し、生成Cを `gcc -std=c11 -Wall -Wextra` でコンパイルして実行した。
警告なしで通り、終了コードは期待どおり 42。

## 受入基準の実測確認

要件は6つ、受入基準は合計53項目（R1が13、R2が11、R3が12、R4が4、R5が5、R6が8）。
テストによる固定に加え、実バイナリの出力で全項目を確認した。

### R1 型注釈を受理する規則の統一

| 入力 | 終了コード | 結果 |
|---|---|---|
| 4位置すべてに `i8`/`u16`/`f64`/`bool`/構造体名 | rc=0 | 同じ集合を型として解釈 |
| `let v: [i32; 3]` / `struct S { v: [i32; 3] }` | rc=0 | 要素型と要素数を保った宣言 |
| `[bool; 2]` / `[f32; 2]` / `[P; 2]` | rc=0 | 要素型を保持 |
| `let m: [[i32; 3]; 2]` | rc=0 | `i32 m[2][3]`（外側から内側） |
| `fn done() -> Unit {}` と `fn done() {}` | rc=0 | 生成C**完全一致**、ともに `void done(void)` |
| `let a: Unit` / `fn f(a: Unit)` / `struct S { a: Unit }` | rc=1 | `` `Unit` holds no value, so it cannot be used here `` |
| `Unit` を struct / fn / param / var の名前に使う | rc=1 | `` reserved type name `Unit` cannot be used as a {kind} name `` |
| `let a: void` / `fn f() -> void` | rc=1 | `` `void` is not a Cyan type name `` |
| `let a: 42` | rc=1 | ``expected a variable type, found `42` `` |
| `let v: [i32; 0]` | rc=1 | `an array type cannot declare zero elements` |
| `[Unit; 2]` / `[[Unit; 2]; 2]` | rc=1 | `Unit` が要素型であることを拒否 |

配列長の上限（`i64::MAX`）超過は4つの型注釈位置すべてで、リテラル自身の位置に1件だけ報告される。
上限ちょうどの `9223372036854775807` は受理される。

### R2 スコープと名前解決

| 入力 | 終了コード | 結果 |
|---|---|---|
| 未宣言の変数参照 / 未定義の関数呼び出し | rc=1 | `undefined variable` / `undefined function` |
| 定義位置より前での関数呼び出し | rc=0 | 前後関係を理由に拒否しない |
| `let x = 1; if true { let x: i32 = x; }` | rc=1 | 外側へ解決せず `is used before it is initialized` |
| 宣言より前の参照 | rc=1 | `undefined variable` |
| 仮引数の参照 | rc=0 | 拒否しない |
| 同一スコープの再宣言 / 仮引数と同名のlet | rc=1 | `duplicate variable declaration` |
| `if` / `while` 本体での外側と同名の宣言 | rc=0 | 受理。最内へ解決（実行値: 外側1 / 内側2） |
| ブロックを抜けた後の参照 | rc=1 | `undefined variable` |
| 構造体名と同名の fn / param / var | rc=1 | `` {kind} name `S` conflicts with struct name `S` `` |

内側スコープは `if` / `while` の本体で作った。素の `{ }` ブロックは構文解析が文として
受理しないため、この形では検証できない（後述の引き渡し事項）。

### R3 構造体の型とフィールドの解決

| 入力 | 終了コード | 結果 |
|---|---|---|
| 未定義の構造体リテラル / 型注釈 | rc=1 | `undefined struct` / `undefined type name` |
| 定義位置より前での参照 | rc=0 | 前後関係を理由に拒否しない |
| 直接 / 他structを経由 / 配列要素としての自己包含 | rc=1 | `recursive value containment gives this structure an infinite size` |
| 同じフィールド名の重複宣言 | rc=1 | `duplicate field declaration` |
| 未知フィールド / 欠落フィールド / 重複指定 | rc=1 | それぞれ独立に報告 |
| 宣言されていないフィールドへのメンバアクセス | rc=1 | `` `P` has no field `z` `` |
| 同名構造体の重複定義 | rc=1 | `duplicate struct declaration` |
| 全フィールドをちょうど1回指定したリテラル | rc=0 | 従来と同じ複合リテラル |

出力順は宣言順 `D A C B E`（依存 D→C、C→{B,A}、B→A、E は独立）に対して `A B C D E`。
5件すべてちょうど1回現れ、`gcc -Wall -Wextra` が無警告で通り実行値7。前後関係のない
`Z Y X` はソース順 `Z Y X` を保つ。

### R4 宣言の一意性と呼び出しの引数個数

| 入力 | 終了コード | 結果 |
|---|---|---|
| 引数個数の不一致 | rc=1 | `` `f` takes 1 argument(s) but 0 were supplied `` |
| 個数が一致 | rc=0 | 拒否しない |
| 同名関数の重複定義 / 同名仮引数 | rc=1 | `duplicate function declaration` / `duplicate parameter declaration` |

### R5 未対応構文の明示的な拒否

| 入力 | 終了コード | 診断 |
|---|---|---|
| 配列の仮引数 | rc=1 | `array parameter is unsupported` |
| 配列の戻り値型 | rc=1 | `array return type is unsupported` |
| 型注釈のない配列リテラル | rc=1 | `an array literal without a type annotation is unsupported` |
| 型注釈のない非配列初期値 | rc=0 | 従来と同じ推定（`i32` / 構造体名） |

3つの診断はいずれも対象機能を指す語と `unsupported` の両方を含む。

### R6 既存の受理・拒否・診断契約の維持

- 既存E2E入力19件は診断なしで受理され、生成Cは `e35777d` と文字単位で一致する
- `numeric-literal-and-terminal-fidelity` の受入基準は変わらない。同specの
  `validation-2026-08-20.md` が使った16ケース表を型注釈移行後の実バイナリで再実行し、
  **16/16 一致**を確認した（`u64` の4基数、`i64::MAX` 直上、`u64::MAX`、`u64::MAX + 1`、
  `1e5`、`0x1e5`、`1_000_000`、`0o777`、`1.25`、`1e400`、`0x` を含む）
- 意味診断1件の入力で stdout 0バイト、stderr 5行構成、終了コード 1
- 3診断の入力（型未解決 / 範囲外リテラル / 未定義変数）が `1:15 → 3:13 → 4:12` のソース出現順
- 未知フィールドと欠落フィールドは独立した2件
- 解決できなかった名前は1件のみ報告し、上位の式へ診断を足さない
- 構文の誤りがある入力へ意味解析由来の診断を足さない
- 構文の誤りが無いとき、両validatorの独立した診断が同じ実行で両方出る

## 変異検証

意図的にバグを注入し、どのテストが検出するかを確認した。各行は `src/` を1箇所書き換えて
`cargo test --no-fail-fast` と3つのrunnerを流し、元の内容へ書き戻す手順で得ている。
6件すべてが検出された（生き残り 0）。復元後は273件が再び緑になることを確認済み。

### M1 `c_declarator` の基底型に接頭辞を付ける

`codegen.rs` の宣言子組み立てを `format!("MUT_{} {name}{subscripts}", ...)` にする。

- `codegen::tests::all_four_declaration_positions_come_from_resolved_types`
- `codegen::tests::nested_array_dimensions_run_from_the_outside_in`
- `codegen::tests::every_scalar_keeps_the_spelling_the_prelude_typedefs`
- `codegen::tests::a_value_less_return_type_is_void_whether_written_or_omitted`
- `codegen::tests::an_array_length_written_in_hex_becomes_a_decimal_subscript`
- `codegen::tests::a_struct_type_is_written_with_its_declared_name`
- snapshot exit=1 / gcc exit=1 / clang exit=1

出力不変の統合では4宣言位置が同じ宣言子経路を通ることをテストで区別できないため、
この変異が代わりの証拠になる。接頭辞は構造体フィールド、仮引数、戻り値、`let` の
4箇所すべてに現れる。

### M2 `DiagnosticMerger` のソース順ソートを外す

`validated.rs` の `merged.sort_by_key(...)` を削除する。

- `semantic_and_numeric_diagnostics_share_one_source_ordered_sequence`
- `global_and_numeric_diagnostics_are_both_reported_in_source_order`
- snapshot exit=0 / gcc exit=0 / clang exit=0

### M3 数値検証が失敗した時点で打ち切る

`validated.rs` で `validate_numeric_contexts` が `Err` を返したとき、意味解析を実行せずに
`return Err(merger.finish())` する。pass継続規則（R6.8）を壊す。

- `validated::tests::both_validators_report_into_one_sequence_in_source_order`
- `semantic_and_numeric_diagnostics_share_one_source_ordered_sequence`
- `numeric_and_semantic_diagnostics_are_both_reported_in_source_order`
- `global_and_numeric_diagnostics_are_both_reported_in_source_order`
- snapshot exit=0 / gcc exit=0 / clang exit=0

### M4 構文診断があっても意味解析まで走らせる

`lib.rs` の構文診断ゲートを `if false && ...` にする。

- 39件が失敗。`a_syntax_error_adds_no_semantic_diagnostic` のほか、
  `a_single_syntax_error_produces_a_single_diagnostic`、`each_broken_declaration_is_reported_once`、
  `diagnostics_are_ordered_by_source_position`、`unclosed_block_is_reported_and_does_not_synthesize_a_closing_brace`
  など、構文診断の件数と位置を固定するテスト群が広く反応する
- snapshot exit=0 / gcc exit=0 / clang exit=0

### M5 無効な束縛を有効として扱う

`semantic.rs` の `scopes.invalidate_binding(id)` を
`scopes.complete_binding(id, ResolvedType::Unknown)` にする。

- `semantic::tests::arguments_are_checked_when_the_callee_is_a_local_rejected_at_its_declaration`
- `calling_a_name_whose_declaration_already_failed_adds_no_diagnostic`
- snapshot exit=0 / gcc exit=0 / clang exit=0

`Initialized(Unknown)` も参照位置では診断を抑止するため、`a + a` のような使用では
両者を区別できない。差が出るのは呼び出し位置だけで、無効な束縛を
「変数であって関数ではない」と報告するかどうかが分かれる。

### M6 構造体の依存順を捨ててソース順で出す

`struct_graph.rs` の `stable_topological_order` で入次数を数えるのをやめる。
全ノードが同時にreadyになり、`StructId` 昇順すなわちソース順で出る。

- `codegen::tests::a_contained_struct_is_emitted_before_the_one_that_holds_it`
- `codegen::tests::the_syntax_tree_itself_is_not_reordered`
- `struct_graph::tests::build_orders_contained_before_container_with_source_order_ties`
- `semantic::tests::a_clean_program_yields_a_model_with_declarations_and_an_emission_order`
- `semantic::tests::the_model_carries_every_struct_exactly_once_in_its_emission_order`
- `validated::tests::the_gate_exposes_structs_in_the_order_semantic_analysis_decided`
- snapshot exit=0 / gcc exit=0 / clang exit=0

### corpusが依存順のoracleにならない理由

M6をsnapshotもE2Eも検出しない。corpusに含まれる構造体は `08_struct.cyan` と
`09_struct_assign.cyan` の `Point { x: i32, y: i32 }` だけで、構造体を値として含む
構造体が1件も無いためである。依存順の回帰はRustのテストだけが押さえている。

## 境界監査と依存方向

### 依存方向

design が定める順序に実際の `use crate::` が一致する。

```
diagnostic → numeric → token → types → ast → numeric_context → struct_graph → semantic → validated → codegen
```

明示的に禁止された5件はいずれも不在。

| 禁止import | 結果 |
|---|---|
| `numeric_context.rs` → `semantic` | 不在 |
| `codegen.rs` → `semantic` | 不在 |
| `types.rs` → `semantic` | 不在 |
| `types.rs` → `ast` | 不在 |
| `struct_graph.rs` → `semantic` | 不在 |

File Structure Plan が挙げる9ファイルはすべて実在し、component配置も設計どおり。

### 境界外へのはみ出し

`Out of Boundary` に挙がった項目を本specが吸い込んでいないことを実入力で確認した。

| 入力 | 終了コード | 判定 |
|---|---|---|
| `let p: P = 0`（型不整合） | rc=0 | 型整合判定を行っていない |
| `let b: bool = 42` | rc=0 | 同上 |
| `fn f() -> i32 { }`（return欠落） | rc=0 | 全経路解析を行っていない |
| `let v: [i32; 2] = 0` | rc=0 | 初期値の型を見ていない |

prelude の `typedef void Unit;` は残存。生成Cに `const` は出ない。`numeric_context` は
撤去せず型構文比較へ適応させただけ。値としてのif式も拒否していない。

### 発火したRevalidation Trigger

「型注釈の表現変更は `numeric-literal-and-terminal-fidelity` のRevalidation Triggerに
該当する」が発火した。同specの受入基準を同じoracleで再確認し、16/16一致を得ている
（R6の節に記載）。他の4トリガーは本specの実装対象そのものであり、design が定めた形から
外れていない。

## 範囲外として引き渡す事項

- **素の `{ }` ブロック文が未サポート**。構文解析が文として受理しないため、内側スコープは
  `if` / `while` の本体でのみ作れる。R2.9とR2.10はその形で満たされているが、ブロック文
  そのものの導入は本specの範囲外。
- **値としてのif式**。`codegen.rs` に `/* if (...) ... */` を出す腕が残っている。
  `let x = if ...` も `f(if ...)` も構文解析が拒否するため現時点で到達経路は無い。
  この腕を削除してよいかは、式に型を与える `core-type-checking-and-inference` が判断する。
- **型の不整合と return 欠落**。上表のとおり受理される。`core-type-checking-and-inference`
  が扱う。
- **`examples/array_test.cyan`** は配列でない仮引数を添字アクセスしており、生成Cが
  コンパイルできない。名前解決ではなく型の誤りであるため本specでは検出しない
  （requirements の Adjacent expectations に記載済み）。
- **依存順のoracle**。上述のとおりcorpusに構造体を含む構造体が無く、snapshotとE2Eでは
  この回帰を検出できない。corpusへ該当fixtureを足すかは、生成Cの網羅性を扱う将来のspecで
  判断する。

## 再検証: `344028d`

### 見つかった不備

初回検証の後、PR #2 のレビューで、本体走査が定義を辿りながらシグネチャを**名前で**引いて
いることが指摘された。名前とシグネチャは、拒否した名前や重複定義があると1対1にならない。

- 拒否した名前は索引に無く引けないため、明示した仮引数型が `Unknown` へ落ちていた。
  `struct S { x: i32 } fn S(p: S) -> i32 { return p.bad; }` は名前衝突しか報告せず、
  R3.9 が要求する未知フィールドの診断が消える
- 重複定義では同名の別定義のシグネチャを流用し、`fn f(p: A) { p.x }` と
  `fn f(p: B) { p.y }` の2つ目に対して `A has no field y` という**誤報**を出していた

初回の受入基準の実測確認がこれを捉えられなかったのは、R3.9 の確認に受理される構造体と
関数だけを使い、拒否・重複した宣言の**本体**を見ていなかったためである。宣言の一意性
（R4）と構造体のフィールド解決（R3）を掛け合わせた入力が probe に無かった。

`c06b25a` で、シグネチャを定義ごとに採り、本体走査が関数名の位置を鍵に自分の定義の
シグネチャを引くよう修正した。

### 再検証の結果

merge commit `344028d` に対し、初回と同じ7コマンドを実行した。

| ゲート | 結果 |
|---|---|
| `cargo build --locked` | PASS |
| `cargo fmt --check` | PASS |
| clippy（`-D warnings`） | PASS |
| `cargo test` | **277 passed** / 0 failed / 0 ignored（初回 273 から回帰テスト4件を追加） |
| snapshot | 19/19、SKIP 0、exit 0 |
| gcc E2E | 19/19、SKIP 0、exit 0 |
| clang E2E | 19/19、SKIP 0、exit 0 |

`tests/snapshot/expected` は引き続き `e35777d` と差分ゼロ。受入基準53項目の probe も
初回と同じ結果である。

### 初回に欠けていた観点の追加確認

宣言の一意性（R4）と、構造体のフィールド解決（R3）・名前解決（R2）を掛け合わせた入力を
probe へ足した。独立した誤りを2つ含む入力ではその2件が報告され、誤りが1つの入力では
その1件だけが報告される。後者は不備の中心で、修正前は別定義のシグネチャを流用して
存在しない誤りを報告していた。

| 入力 | 診断 |
|---|---|
| `struct S {…}` + `fn S(p: S) { p.bad }` | `function name S conflicts with struct name S` / `S has no field bad` |
| `fn Unit(p: S) { p.bad }` | `reserved type name Unit …` / `S has no field bad` |
| `fn f(p: A){p.x}` + `fn f(p: B){p.y}` | `duplicate function declaration f` の1件のみ。`p.y` は B に対して正しく、修正前はここに `A has no field y` という誤報が出ていた |
| `fn f(p: A){p.x}` + `fn f(p: B){p.bad}` | `duplicate function declaration f` / `B has no field bad` |
| `struct S { x: i32, x: Missing }` | `duplicate field declaration x` / `undefined type name Missing` |
| `let g: i32 = 0; g(absent)` | `g is a variable, not a function` / `undefined variable absent` |

拒否・重複した宣言の本体も、その宣言自身が書いた型で解析されることを確認した。
