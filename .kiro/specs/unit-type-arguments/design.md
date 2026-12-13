# Unit 型引数と値の設計

## 概要

利用者は `id(u())` で処理の結果をそのまま渡し、`write(x)?;` で失敗だけを伝播できる。型は既存の `ResolvedType::Unit` に統一する。式が値を渡せるか、Cの呼び出しが値を返すかは別々に決める。根拠は[承認済み要件](requirements.md)と[調査記録](research.md)に示す。

### 目標と非目標

直接指定と型置換の結果を一致させる。式の評価回数、失敗時の後始末、既存のC宣言を維持する。空タプルや暗黙の値破棄は導入しない。

## Boundary Commitments

### This Spec Owns

式の `()`、値を書かない `return;` の新設、通常の値位置での `Unit`、型引数の検査と推論、組み込み境界、伝播結果、内部の値表現とそれらの診断・回帰試験を扱う。旧推論要件3.4のうち `Unit` 呼び出しを拒否する部分のみを置き換える。

### Out of Boundary

`io-print`、型・パターン位置の `()`、`Unit` 自体の照合、型引数の部分指定、期待型からの推論、新しい参照・スライス・関数型の許可、C ABIの拡張は含めない。既存のタプル型そのものの型引数制限も変えない。

### Allowed Dependencies

既存のRust実装、標準ライブラリ、同梱 `std` の型識別、現在のC出力先とテスト基盤を使う。生成器の入力は `ValidatedProgram` とその計画に限定する。後続の出力モジュールや外部ランタイムには依存しない。

### Revalidation Triggers

非値の種類が増える場合は明示・推論双方の診断を再検証する。型の格納表現やサイズ計算の変更では多重具体化、集成体、ABIを、呼び出しや後始末の変更では分岐・伝播・最適化別の実行順を再検証する。`io-print` 着手前に同じ署名の利用者関数で成功と失敗の両経路を通す。

## アーキテクチャ

既存の構文解析、型検査、評価計画、C生成の順に処理する。専用の中間言語や新しい依存は不要である。

```mermaid
flowchart LR
  Syntax --> Typing
  Typing --> Inference
  Inference --> Planning
  Typing --> Planning
  Planning --> Emission
  Emission --> Verification
```

図の Inference は Typing 内で行う呼び出し検査を示す。型の確定と具体化が済んだ後にだけ Planning に進む。

| 層 | 使用技術 | 保持する契約 |
|---|---|---|
| フロントエンド | Rust の列挙型と既存のソース範囲 | 単一の型同一性と診断位置 |
| バックエンド | 既存の評価計画と標準C | 値の格納と関数の戻り規約を分離 |
| 検証 | Rust テスト、PowerShell、対応Cコンパイラ | 診断と実行結果を独立に比較 |

## File Structure Plan

### 配置と変更箇所

各行の先頭は責務の名前で、新しい層や公開モジュールを表さない。新規はテスト1ファイルとし、既存の検査と生成処理を拡張する。以下の行番号は `603eb15` の変更前を指す。

| 責務 | ファイル | 変更内容 |
|---|---|---|
| Syntax | `src/ast.rs`、`src/parser.rs` | リテラルと範囲、括弧の解析、裸の返却を既存の `Return` に格納 |
| Syntax | `src/semantic/const_eval/uses.rs`、`src/semantic/const_eval/check.rs` | 葉の走査を追加し、定数式の許可範囲が変わらないことを確認 |
| Typing | `src/semantic.rs`、`src/semantic/returns.rs`、`src/semantic/closure_typing.rs` | 型位置、サイズ下限、ABI、返却の検査。経路終了と無名関数の共通経路を確認 |
| Typing | `src/semantic/typing.rs`、`src/semantic/tagged_unions.rs`、`src/semantic/value_if.rs`、`src/semantic/range_foreach.rs` | 代入の非値判定、比較、伝播元、分岐の期待型と合流、直接の型検査経路 |
| Inference | `src/semantic/typing/call_inference.rs`、`src/semantic/typing.rs` | 推論候補、配列などの保留中の検査、診断の抑制、無効な署名の扱い |
| Inference | `src/semantic/generic_types.rs`、`src/semantic/generic_types/instances.rs`、`src/semantic/generic_types/uses.rs` | 記号型と置換後の位置検査、署名キャッシュと呼び出し位置の分離 |
| Inference | `src/semantic/generic_types/functions.rs`、`src/semantic/generic_types/functions/worklist.rs`、`src/semantic/generic_types/instances/validation.rs` | 署名の無効状態、具体化の停止、宣言時と具体化時の診断の照合 |
| Inference | `src/semantic/generic_types/functions/sizes.rs`、`src/semantic/moves.rs` | サイズ確定と所有権判定を確認 |
| Planning | `src/types.rs`、`src/semantic/evaluation.rs`、`src/semantic/evaluation/propagation.rs` | `Unit` と配列の格納条件、比較の両辺の評価順、分岐結果の所有先と破棄 |
| Emission | `src/cnames.rs`、`src/codegen.rs`、`src/codegen/tagged_unions.rs` | 配列名、格納型と戻り宣言、`Unit` の等値比較、単引数の呼び出し連鎖の平坦化、値化と破棄、返却と腕の出力 |
| Emission | `src/codegen/closures.rs`、`src/codegen/sequencing.rs`、`src/codegen/propagation.rs` | 無名関数の3種の宣言と間接呼び出し、退避・伝播後の呼び出しと分岐の末尾 |
| Emission | `src/codegen/extern_calls.rs`、`src/codegen/c_callbacks.rs`、`src/codegen/export_header.rs` | 外部ラッパー、コールバック入口、公開宣言への戻り型規則の適用を確認 |
| Verification | `tests/unit_type_arguments.rs`（新規）、`tests/type_diagnostics.rs`、`tests/hosted_entry/run.py` | 裸の返却と式付き返却、自己比較と副作用、128段までの呼び出し連鎖、診断・実行・ABIの回帰。既存の2入力を成功試験へ移す |
| Verification | `tests/tuple_assignment.rs`、`tests/compound_assignment.rs`、`tests/tuple_values.rs`、`tests/tagged_unions_contract.rs`、`tests/tagged_unions_codegen.rs`、`tests/postfix_propagation.rs` | `()` の左辺診断と末尾カンマの構文診断を分離。代入、分岐、タプルと伝播の旧診断を再分類し、文での実行を維持 |
| Verification | `tests/generic_types_contract.rs`、`tests/builtin_bounds.rs`、`tests/generic_functions/inference/rejections.json`、`src/semantic/typing/call_inference/tests.rs`、`src/semantic/traits/arithmetic_bounds_tests/declarations.rs` | 型引数の許可、矛盾と非値の診断、独立したエラーの維持 |
| Verification | `tests/nonescaping_closures.rs`、`tests/c_callbacks.rs`、`tests/extern_repr_c_references.rs`、`tests/repr_c_structs.rs`、`tests/readonly_array_slices.rs`、`src/semantic/closures.rs` | 禁止位置の診断と間接格納の境界 |
| Verification | `src/semantic/generic_types/functions/tests.rs`、`src/semantic/generic_types/functions/worklist/tests.rs`、`src/semantic/generic_types/functions/builtin_bounds_tests.rs` | 置換結果、再利用した署名の診断、予約・本体検査の有無 |
| Verification | `src/semantic/evaluation.rs`、`src/semantic/value_if_tests.rs`、`src/validated/value_if_evaluation_tests.rs`、`src/validated/closure_evaluation_tests.rs` | 格納可能な型と計画に合わない要求の区別、値と文の分岐、呼び出しごとの一時領域 |
| Verification | `docs/LANGUAGE_SPEC.md`、`docs/GENERIC_FUNCTIONS.md`、`docs/GENERIC_TYPES.md`、`docs/TAGGED_UNIONS.md` | 実装後の利用例、推論規則、値と非値の対応 |

`Expression` を網羅的に処理する既存の検査・走査は、Rustの網羅性検査と各訪問処理の確認で拾い、子を持たないリテラルとして扱う。型や動作の追加判断を各走査に分散させない。

## 処理の流れ

```mermaid
flowchart TD
  Input[伝播元を一度評価] --> Tag{列挙子}
  Tag -->|Ok または Some| Value[中身を取得]
  Value --> Demand{値が必要か}
  Demand -->|はい| Pass[親の式へ渡す]
  Demand -->|いいえ| Next[次の文へ]
  Tag -->|Err または None| Fail[返却値を確定]
  Fail --> Cleanup[登録済みの後始末]
  Cleanup --> Exit[現在の関数から返却]
```

`id(write(x)?)` では成功した経路だけで `id` を呼ぶ。`Err(())` はタグを判定して失敗として返す。中身のバイト値を成功判定に使わない。

## 要件対応表

| 基準 | 責務 | 観測する結果 |
|---|---|---|
| 1.1, 1.3, 1.5 | Syntax | リテラルと引数個数、禁止位置 |
| 1.2, 2.3, 2.4 | Syntax, Typing, Emission | 裸の返却、式の評価と末尾到達、非Unit・型仮引数・無名関数の拒否条件 |
| 1.4, 3.6 | Typing, Inference | 演算・参照・分岐・配列内の代入位置、文での更新、独立した推論失敗 |
| 2.1, 2.2, 3.1 | Typing, Inference, Emission | 直接格納と置換、推論した変数、間接格納の境界、無効な署名の再利用と具体化停止 |
| 2.5, 5.3 | Typing, Planning, Emission | 分岐の合流、成功値の所有先、文とその腕での結果領域の省略 |
| 3.2, 3.3, 3.4, 3.5 | Inference | 型推論、入れ子、矛盾と情報不足 |
| 4.1, 4.3 | Typing, Inference | コピー可否と境界違反、順序・算術・条件の拒否 |
| 4.2 | Typing, Inference, Planning, Emission, Verification | 直接・具体化後とも両辺を評価して `==` は真、`!=` は偽。自己比較でも格納値の比較なし |
| 4.4 | Planning, Emission, Verification | 比較の左右・引数・要素を左から一度ずつ、連鎖は内側から各1回、早期終了時の打ち切り、退避後・伝播後の呼び出し |
| 5.1, 5.2, 5.6 | Syntax, Typing | 構築の個数、束縛、照合対象制限 |
| 5.4, 5.5 | Typing, Planning, Emission | 失敗時の後始末、不正な伝播 |
| 6.1, 6.2 | Typing, Emission, Verification | 公開ヘッダー・コールバックの `void`、直接・間接の境界拒否 |
| 6.3 | Planning, Emission, Verification | 自己比較と深い呼び出し連鎖、無名関数の宣言と間接呼び出し、文での破棄。警告をエラーとし、括弧の深さの上限も維持 |

## コンポーネントとインターフェース

| 責務 | 入力 Inbound | 出力 Outbound | 外部 External |
|---|---|---|---|
| Syntax | トークン P0 | 式と範囲 P0 | なし |
| Typing | 式と型位置 P0 | 解決済み型または診断 P0 | なし |
| Inference | 実引数と宣言 P0 | 具体化キーと検査結果 P0 | なし |
| Planning | 型確定した式 P0 | 検証済み評価計画 P0 | なし |
| Emission | 検証済みプログラム P0 | Cソース・ヘッダー P0 | 既存C ABI P0 |
| Verification | 診断と生成物 P0 | 比較記録 P1 | 対応Cコンパイラ P0 |

### Syntax（1.1, 1.3, 1.5, 2.3, 5.1）

追加する `Expression::UnitLiteral { token: Token, close: Token }` は両括弧を含む範囲を持つ。前置式で開き括弧の直後が閉じ括弧なら、反復解析で `ExpressionFrame::Group` を積まず、`parse_parenthesized_expression` で閉じ括弧まで消費する。空でない場合はグループ化とタプルの経路を維持する。後置の呼び出しは外側の括弧だけを引数リストとして扱う。`f(())` の内側が1式である。型とパターンの解析にはリテラルを追加しない。

`src/semantic/const_eval/uses.rs:580` では `UnitLiteral` を子のない葉に加える。定数式の許可は広げず、`const_eval/check.rs:343` の既存の範囲外診断を使う。

[要件2.3の改訂](workflow-delegation.md)に従い、`src/parser.rs:1545–1557` の `parse_return_statement` に `return;` を追加する。`return` のトークンを保存し、`next_token()` 後の現在トークンが `Semicolon` ならその位置で `Statement::Return { token, return_value: None }` を返す。ほかは従来どおり式を解析して `;` を要求する。`return ();` の値は `Some(UnitLiteral)` であり、`return }` や入力末尾を裸の返却とみなさない。

### Typing（1.2, 1.4, 2.1, 2.2, 2.3, 2.4, 2.5, 4.1, 4.2, 4.3, 5.2, 5.5, 5.6, 6.2）

#### 型位置と値

`src/semantic.rs:2050–2075, 3843–3845` と `src/semantic/generic_types.rs:714–720` の許可判定を `TypePosition::allows_unit(self) -> bool` に統一する。戻り型3種に `LetAnnotation`、`Parameter`、`StructField`、`EnumPayload`、`ArrayElement`、`LocalArrayElement`、`TupleElement`、`TypeArgument` を加える。禁止位置の旧診断 `` `Unit` holds no value, so it cannot be used here `` は廃止し、直接指定は型名に `` `Unit` is not allowed in this type position `` を出す。`requires_a_value` は削除し、`generic_types/instances.rs:190` の表明は `generic_types.rs:808–817` と同じ閉じた型の起点4種（構造体のフィールド、列挙子の中身、配列要素、型引数）を検査する。

- `&Unit`、`&mut Unit`、`&[Unit]`、`fn(Unit) -> i32`、変換先、C境界の引数は引き続き拒否する。`array_element` で既存の配列の要素へ降りるため、内部の `&[Unit; 2]`、`&[[Unit; 2]]`、`fn([Unit; 2]) -> i32` は許す。`&(Unit, i32)` は `tuple_position_allowed`（`semantic.rs:3784–3815`）が要素の解決前に拒否する。型仮引数に依存するスライス要素と関数型の制限も保つ。
- `signature_type_position`（2100–2121行）、`validate_abi_type`（3340行以降）と `validate_repr_c_field`（3286–3318行）を維持する。内部で許される配列や構造体でも境界の許可型を再検査し、`Unit` を含むフィールドの公開を拒否する。コールバックの戻り型は引数の格納とは区別する。
- `typing.rs:2963–2982` の `resolve_typed_value` から `Unit` の一律拒否を外す。`()` と正常終了する `Unit` 呼び出しは `TypeResult::Known(ResolvedType::Unit)` とし、注釈なしの束縛にも記録する。`BinaryKind::Equality.accepts`（1874–1882行、組み込み境界は1925–1939行）に `Unit` を加え、組み込み `Eq` と共有する。`Copy` は既存の非move判定を使い、コンテナの `#[move]` を消さない。順序・数値・真偽値の判定は広げない。

#### 代入と分岐

`typing.rs:2053, 2242–2248` の `type_expression_inner` で `Assign` と `CompoundAssign` の結果を同じ関数に渡す。`type_assign`（6389行）と `type_compound_assign`（6495行）で左辺・右辺の独立した誤りを調べた後、`Expectation::Statement` のときだけ従来の結果を返す。`Value`（未知型を含む）と `AnyValue` では代入全体の `expr.span()` に `assignment does not produce a value` を1件出し、`TypeResult::Poisoned` を返す。`type_expression`（1947–1956行）はこれを既知型として記録しない。空でないグループ化の括弧は `parser.rs:2058` で内側の式に戻っている。`()` はリテラルなので、`() = (1, 2);` は構文解析を通し、`type_assign`（6405–6417行）で左辺の `()` に `invalid left-hand side of assignment` を1件出す。

- `type_infix_chain`（2564行）では両辺を個別に検査し、失敗した辺から `finish_infix` の型・演算診断を派生させない。単項演算、範囲の端点（`range_foreach.rs:191`）、複合代入の右辺も値を要求する。`type_missing_reference_operand`（3167–3175行）が失敗したら明示・推論とも参照不足を重ねない。型検査より先に形を限定する `type_callback_argument`（4315行）でも代入は先にこの値検査へ渡す。
- `type_propagation`（1978行）と `tagged_unions.rs:509` の `check_match_subject` は `AnyValue` を渡す。参照先や不正な左辺を回復用に調べる箇所（`typing.rs:3090, 3564, 6415, 6523`、`tagged_unions.rs:496`）でも `Statement` を値検査の代用にしない。正しい `Unit` 値自体の `?` と照合は既存の入力型制限で拒否し、列挙子の中身の束縛と `_` は認める。
- `tagged_unions.rs:691–808` の `branch_expectation` は、外側が `Statement` のときだけ `Statement`、既知の `Value` ならその型、それ以外は `AnyValue` とする。`unify_any_value_arms` は `Unit` も含めた最初の既知型と残りを照合し、失敗した腕は候補から外して式全体を失敗させる。`value_if.rs:20–30, 47–75` の `if` の両枝と `let in` の本体にも外側の要求を伝える。条件、束縛の初期値、照合対象、ガードは常に値を要求する。
- 式文とC形式 `for` の初期化式・更新式（`semantic.rs:5129–5135, 5219–5245`）では、結果を捨てる腕の入れ子まで代入と呼び出しの混在を認める。代入の内部結果 `Known(Unit)` はこの文脈だけに留める。

#### 返却と経路終了

`semantic.rs:5047–5068` の `analyze_statements` で `forbidden_exit` を先に検査する。無名関数も `closure_typing.rs:223–230` からその本体自身の戻り型を渡す。

- `None` は戻り型が `Unit`（省略を含む）のときに受理する。解決済みの他の型には `return` トークンで ``bare return requires a `Unit` return type`` を1件出す。宣言時の `OpaqueParameter` も拒否し、`T = Unit` の呼び出しだけでも宣言の誤りを消さない。宣言の型解決失敗（`contains_unknown()`）や後始末内の脱出禁止に同じ返却の派生診断を重ねない。
- `Some` は `check_returned_value`（4682–4729行）の `Unit` 専用拒否を外し、既知なら `Expectation::Value(return_type)` で照合する。後始末内の式検査も5060行の `Statement` 特例を外す。省略・明示とも `return 1;` は `1` に `` expected `Unit`, found `i32` `` を出す。式自体が不正ならその診断を優先する。
- `returns.rs:39` の経路終了判定は変えない。裸の返却の適否は上記で判定し、末尾到達は `semantic.rs:4456` と `closure_typing.rs:271–273` の既存条件を保つ。

### Inference（1.4, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 4.1）

#### 候補と保留した実引数

`src/semantic/typing/call_inference.rs:170–189, 295–305, 329–337, 458–483` から `Outcome::Unit` とその特例を除く。既知の `Unit` を `unify` に渡し、構造照合、反復出現の矛盾、リテラルの後検査、境界検査を再利用する。参照を要求する仮引数に `()` を渡せば参照不足とする。関数値、期待型からの補完、配列リテラル自体の推論対象は広げない。

1. `classify` で値検査済みの代入は `Poisoned` から `Outcome::Uncertain` にし、`finish` で再検査しない。`needs_array_context`（204–216行）が保留する配列とそれを返す `if`、`match`、`let in` は、`Argument::ArrayLiteral`（376–380行）と `check_missing_reference`（464–470行）で `check_independent_calls` を通る。
2. `typing.rs:4116–4195` の `check_independent_calls_in` に代入2種の枝を追加する。到達した代入を `type_expression(..., AnyValue, ...)` で検査して子への走査を打ち切る。汎用呼び出し、無名関数、束縛、照合の既存の枝刈りとスコープを維持し、無名関数内の式文を外側の値とみなさない。配列全体に注釈を要求せず、同じ部分木を通常検査と回復走査の両方で調べない。
3. `infer_call`（78–113行）では、分類時に不確かな引数がなく、他の実引数だけで型が全て決まるなら、従来どおり探索時に置換署名を準備する。保留した配列は本検査でその期待型を使い、要素の代入を明示形と同じ経路で拒否する。署名が決まらないときは、`finish` の回復走査前後の `Checkpoint`（40–54行）の変化を `Some(Outcome::Uncertain)` として `outcomes` に残す。 `report_failure` の `suppressed` でその引数の仮引数型に出現する型変数の不足だけを抑える。`id([x=1])` は明示指定と同じ代入診断だけ、`id([1])` は従来の情報不足となる。別の型変数の不足と、正しい実引数間の `Conflict` は残す。例えば `fn pair<T,U>(a:T,b:[U;1]) {}` に `pair(x=1,[1])` を渡すと、呼び出し先の `U` 不足と代入の非値をこの順で報告する。`probing_calls` 中の診断を本検査へ転記しない。

#### 置換後の位置と具体化

`generic_types.rs:110–155` の記号型への変換と明示型引数の解決は、同じ `Unit` を同じ具体化キーにする。`Unit: Copy` が成立しても、`&T` の `T` に置いた結果は別途検査する。

1. `generic_types/uses.rs:683–745` の `substituted_signature` は `parameter_type_syntax` が返した位置と渡し方を保つ。`instances.rs:698–717` の `substituted_type` で `resolve_symbolic_use` の戻り値と元の `position` を照合する。`Parameter(index)`（599行）の置換結果が直接 `Unit` で `!position.allows_unit()` なら `SignatureUse` に違反を記録する。`&[T; 2]` の位置では配列が戻るため、その要素に参照先の禁止を適用しない。入れ子の型引数・配列要素・フィールド・列挙子の中身は格納可能であり、関数型とスライスの依存制限は `generic_types.rs:528–571` で先に検査済みである。
2. `SubstitutedSignature`（`instances.rs:262`）に `invalid_position: bool` を持たせ、`prepare_signature`（`uses.rs:599–654`）は署名とフラグを返す。具体化時は `InstanceKey { declaration, arguments }` で両方を保存する。位置違反の診断や呼び出し側の範囲をキャッシュしない。既存の集成体の記録と `provenance.active` の退避・復元は保つ。
3. `prepare_call`（`uses.rs:520–597`）で取得のたびにフラグを見て、`TypeArgumentSource::span()`（391–395行、明示なら型引数列、推論なら呼び出し先）に `` `Unit` is not allowed in this type position `` を1件出す。`std.swap` の両引数が違反しても1呼び出し1件とする。既に型引数や境界が無効で署名を作らない場合は追加しない。診断は署名の所有者 `TypeOwner::Signature` に預けず、呼び出し元の診断列へ積む。宣言時に判明したものは `functions.rs:345–393` の探索用の一時列と分けて報告する。具体化で初めて判明したものは `functions/worklist.rs:567–605, 650–651, 710–723` の呼び出し元別の収集に乗せ、宣言時と同じ診断キーは除き、残りは具体化IDと診断キーで一度だけ報告する。
4. `GenericCall`（`functions.rs:12–39`）にもフラグを写す。`can_instantiate()` に `!invalid_position` を加え、`Worklist::add_edges`（178–190行）で `reserve` 前に除外する。`instances/validation.rs:115–137` の型の無効化でもフラグを消さない。`typing.rs:4612, 4834–4846` の `check_prepared_call_bounds` は両パスでこの違反を先に失敗とし、`rejected_generic_call` と `unusable_generic_call` でも無効と扱う。`type_call`（4079–4087行）は `invalid_position` でも `check_independent_calls` を実行して独立した引数の誤りを拾い、`Poisoned` を返す。無効な呼び出しを結果型や新たな推論候補に使わない。

### Planning（2.5, 4.2, 4.4, 5.3, 5.4）

`src/semantic/evaluation.rs:1632–1657` の `assert_value_type` と `src/types.rs:913` の計画の不変条件で具体的な `Unit` を許す。未確定型や不正な格納型は引き続き拒否する。`OrderedValues` と `OrderedAggregate` による左からの退避を維持する。値が常に同じでも呼び出し、トラップ、書き込みを純粋扱いしない。`Unit` の比較でも `evaluation.rs:1169–1194` の条件に従って必要な辺だけを退避する。`u == u` のように退避がない場合も、両辺の評価を生成器に残す。

#### 分岐結果の所有先

`src/semantic/evaluation/propagation.rs` の `plans`（44–145行）と `value_result_owner`（151–171行）で、`Unit` の結果を必要とする親を次のように求める。

1. 本体ごとに `Statement::Expression`（`for` 初期化式を含む）と `for` 更新式を `discarded` に集める。`Statement::Match` の腕のブロックでは個々の文をたどる。無名関数の本体をまたがない。`return expr;` の式は値として扱う。
2. 伝播計画がある `Expression::Match` も `ValueIf`、`LetIn` と同様に所有先を求める。`Unit` では、現在の式が親の `match` の腕本体、`if` の結果枝、`let in` の本体そのものなら親へ進む。途中で `discarded` に着けば `None`、それ以外は最も外側の結果式が所有する。包含範囲だけで親を決めず、照合対象、ガード、条件、初期値、呼び出し引数、代入右辺では上昇を止める。これらの値は外側が文でも必要になる。
3. 123–126行の型による除外を外し、所有先がある場合だけ `PropagationResult` を作る。同じ所有先を持つ計画では `TempKey` を共有し、`requests`（25–29行）で所有先だけが宣言する。値を渡す `match` の腕に伝播計画があれば親にも計画がある。伝播計画がない `match` は従来の条件演算子で生成する。非Unitの `match` は文でも値を生成してから捨てる既存経路を保ち、非Unitの所有先と短絡演算の領域は変更しない。

`write(x)?;` では入力の単回評価とタグ検査を残し、成功値を渡すためだけの領域は作らない。標準の `Result` と `Option` の識別・伝播先の適合検査は変更しない。成功時は中身を取り出し、後始末は行わない。失敗時の返却値は後始末より先に確定する。`Err` は `defer` と `errdefer`、`None` は `defer` を、明示的に同じ値を返す順で実行する。トラップを失敗返却に変換しない。

### Emission（1.2, 2.1, 2.3, 4.2, 4.4, 5.3, 5.4, 6.1, 6.3）

| 場所 | C表現 | 制約 |
|---|---|---|
| ローカル、通常引数、フィールド、配列要素、一時値 | `unsigned char` | 唯一の値は `((unsigned char)0)`。数値型との同一視は禁止 |
| 戻り型が `Unit` の全関数 | `void` | 内部関数、具体化、外部関数、関数ポインター、コールバック、公開ヘッダーで一貫させる |
| 値の必要な `Unit` 呼び出し | `(call(), ((unsigned char)0))` | 実際の呼び出しを一度だけ行い、正常終了したときだけ値を作る |
| 引数なしの宣言 | `(void)` | 内部の `Unit` 引数1個とは異なる |

#### 格納と戻り宣言

`src/codegen.rs:343` の `c_base_type(Unit)` を `unsigned char` にする。`src/cnames.rs:1710` で `cytlus_array_unit_` に既存の次元列を続け、名前衝突回避を通す。`semantic.rs:1695` の `object_size_lower_bound` は1 Cバイト、`generic_types/functions/sizes.rs:106` の `size_is_known` は真とし、配列の積と入れ子の上限検査を省かない。

戻り型の共通関数 `c_return_type(ty, resolve)` は `Unit` のとき `void`、その他は渡された型名解決関数 `resolve(ty)` を使う。名前を伴う戻り宣言は `Unit` なら `void 名前`、それ以外は現在の `format_declaration` に委ねる。引数・フィールドには格納用の解決関数を渡す。

| 適用箇所 | 戻り宣言の組み立て |
|---|---|
| `codegen.rs:1136–1166` | `format_abi_declarator_with_type` で nullable opaque の戻り型を決めた後に適用する。通常関数、具体化、外部・公開関数、`extern_calls.rs:210–217` のラッパーもこの経路を使う |
| `codegen/export_header.rs:74–77, 100–112` | `format_signature_with_type` から `header_type` をそのまま渡し、戻り位置だけ上記で切り替える。整数などの公開用の綴りを保つ |
| `codegen.rs:277–295`、`codegen/c_callbacks.rs:43–50` | `format_declaration` の `CCallback` のポインター戻り型と `#[callback]` の入口宣言に適用する。`void` の入口は値を返さない |
| `codegen/closures.rs:235, 282, 335` | `generate_closure_bodies`、`generate_closure_types` の呼び出し用ポインター、`generate_closure_prototypes` を同じ戻り型にする。環境ポインターは残す |

#### 呼び出しと破棄

`Value`（値を使う）と `Discard`（結果を捨てる）を区別する。`generate_expression_statement` が渡す `Discard` はその式の根だけに効く。引数や受け手などの子の描画は `Value` に戻す。`BodyAnalysis.expression_types`（`types.rs:1073`、記録は `typing.rs:1733–1739, 1947–1962`、直接呼び出し連鎖の内側は3935–3939行）から現在の本体と式範囲で確定型を引く。

- 共通関数 `finish_call(expr, demand, raw)` は `Call` または `MethodCall` で、結果が `Unit` かつ `Value` のときだけ `raw` を一度評価して0を続ける。`CExprForm::Comma` と既存の `in_context` を使い、引数・演算の位置では全体を括弧で包む。代入、既に置き換えた一時値、フィールド読み出しに適用しない。
- 通常の入口は `codegen.rs:1903–1925` の `render_expression_with`。置換済みなら直ちに返し、その他は `render_expression_before_extern_check` で生の呼び出しを組み立てた後、`wrap_extern_argument` の前に一度だけ `finish_call` を通す。これで通常・汎用・外部（2158–2228行）、`render_closure_call`（`closures.rs:162`）、`render_sequenced_scalar_calls`（下記の呼び出し連鎖）、直接のメソッドと `sequencing.rs:791–804` の退避後のメソッドを扱う。早期に返る下位関数や退避列の末尾では重ねて変換しない。
- 伝播計画がある場合は `codegen/propagation.rs:17–35, 173–184` の `evaluate_expression` に同じ使用位置を渡す。計画なしなら上の入口へ委ねる。計画ありなら `finish_propagation_ordered`（504–532行）の `render_method_call` 直帰と `render_expression_without_ordered_values` の両方を受けた後、184行の外部引数処理の前で一度だけ変換する。この経路の `evaluate_expression` の呼び出し元はすべて文を出力できる位置にあり、後続の実引数がある先行の実引数は既に退避されているので、`Unit` の呼び出しはコンマ式にせず `self.emit` で `call;` という文として出力し、値として `((unsigned char)0)`（`CExprForm::Atom`）を返す。こうすると `?`・値の `if`・`let in` を含む平坦化されない連鎖でも、段ごとに括弧が増えない。`id(s.touch(write()?))` の失敗経路では `touch` も `id` も実行しない。
- `codegen.rs:1759–1791` の文ルートでは、退避・伝播付きも含めて呼び出しを値化せず、代入もそのまま出力する。`();`、`Unit` 変数やフィールドの読み出し、成功値を使わない `?` などは `(void)(式);` とする。`ValueIf` と `LetIn` は `propagation.rs:39–94, 971–989` で結果領域がないとき、枝や本体を文として処理して `(void)0` を返す。`generate_expression_statement` はこの場合に `(void)` を重ねず、評価済みの枝や本体も出力し直さない。`for` 初期化・更新（1647–1658行）にも適用する。既存の非Unitの破棄規則は保つ。

#### 等値比較

`render_infix_tree`（`codegen.rs:2445–2518`）で `==` と `!=` の両オペランドの範囲から、現在の本体の `expression_types` を引く。両方が `Unit` かどうかを `InfixRenderStep` に持たせる。比較式自体の型は `bool` なので判定には使えない。`T: Eq` の本体も具体化ごとに判定し、ほかの型の比較は変えない。

`render_infix`（2839–2901行）は両辺が `Unit` なら通常の二項演算を出力せず、`CExprForm::Comma` で `((void)(lhs), (void)(rhs), 1)` を作る。`!=` の末尾は `0` とする。各辺には描画済みの式を1回だけ使う。`OrderedValues` や伝播の計画で先に評価した辺は置換後の一時値を使う。退避の有無にかかわらず左辺、右辺の順に評価し、途中で失敗を返すかトラップすれば残りには進まない。定数にするのは両辺が正常に完了した後の真偽値だけである。式文で真偽値も捨てるときは列全体を `(void)` で包む。

#### 単引数の呼び出し連鎖

`render_sequenced_scalar_calls`（`codegen.rs:2319–2371`）で、値渡しの仮引数が `Unit` の段も収集する。置換済みの子、独自の退避計画、間接呼び出し、nullable opaque の戻り値など、既存の境界は越えない。連続する非Unitのスカラー段には既存の退避種別の一致を要求する。`Unit` を挟む場合はその両側で種別を独立に決め、交互に現れる場合も段数を通算する。64段以下は通常の描画を使う。65段以上で `Unit` 引数を含む列は次の手順で平坦化する。

1. 最内の実引数を1回評価する。置換済みならその結果を使う。`Unit` なら `(void)(式)` で捨て、最内の関数には `((unsigned char)0)` を渡す。スカラーなら既存の退避先に保存する。
2. 内側から外側へ各関数を1回ずつ呼ぶ。中間段の戻り型は次の仮引数型に一致する。`Unit` なら `void` 呼び出しをそのまま列に加え、正常に戻った後の次の引数にだけ0を渡す。スカラーなら `render_call_sequence`（2419–2443行）と同じく対応する退避先に保存し、次の仮引数型に変換して渡す。`void` の結果を代入せず、`Unit` 用の退避領域も作らない。
3. 最外の呼び出しは生のまま末尾に置く。`join_c_expression_groups`（202–210行）で32項ずつまとめたコンマ式にし、列全体に対して入口で1回だけ `finish_call` を適用する。例えば `f: Unit -> Unit` の連鎖は `(void)(初期式), f(0), …, f(0)` に相当し、値が必要なときだけ末尾に0を続ける。初期式の失敗や途中のトラップでは後続の呼び出しを行わない。

#### 分岐と返却

- `Discard` の `Unit` 型の式 `match` は `generate_expression_statement` で伝播計画があれば `result.is_none()` を確認して消費し、`generate_expression_match_statement`（`codegen/tagged_unions.rs:302–313`）から選択した腕も文として出す。`codegen/propagation.rs:971–989` の `evaluate_value_tail` も領域なしの `Unit` の末尾を評価前にこの破棄経路へ渡す。入れ子の呼び出しや代入を再評価しない。
- 値を使う `match` は `render_match_expression` と `render_match_expression_arm`（`tagged_unions.rs:334–360, 581–603`）の型だけによる `(void)` 化をやめ、腕の値を条件演算子へ渡す。伝播計画がある `evaluate_match_expression`（444–465行）は `evaluate_value_tail` の保存処理を共有し、選択した腕だけが所有先へ書く。子が同じ領域に格納済みなら自己代入しない。失敗経路で未設定の領域を読まない。
- `generate_return`（`codegen.rs:1418–1427`）は `body_return()`（`closures.rs:29–47`）で現在の本体の戻り型を調べる。`Unit` なら式があるときだけ `Value` で評価して `(void)` で捨て、裸の返却と同じ `generate_prepared_return(None)` に進む。登録済みの後始末を一度行い `return;` を出す。末尾到達の処理と起動用のCの `main` の終了コード0は保つ。非Unitの返却や `?` による失敗返却は従来の処理を通す。

### Verification（4.2, 4.4, 6.1, 6.2, 6.3）

既存のコンパイラ入口を通じて、ソースから成功時のCまたは失敗時の診断を取得する。検証結果は入力、対象版、構成、出力、終了コードと結び付ける。期待する実行順はソースから手で定める。

## データモデルと不変条件

`UnitLiteral` は子を持たない。解決済み型は一種類で、呼び出しの空引数リスト、値1個、文の区別は構文と使用位置に残る。`Ok(())` は中身1個、`None()` は0個であり、格納サイズから引数の個数を推測しない。格納された全ての `Unit` は初期化済みの0で、直接比較でも型置換後の比較でも等しい。値の生成にヒープや新たな大域状態を使わない。

## エラー処理

構文違反は該当トークン、非値の使用は代入式、型不一致は該当実引数または返却式、伝播違反は `?`、公開違反は宣言の型位置で報告する。誤った引数個数は呼び出し位置で診断する。推論の情報不足と既に診断した非値を区別し、独立のエラーを隠さない。入力の誤りではCを出力せず、生成時の内部エラーに持ち越さない。

## 検証戦略

| 検証 | 固定する入力と期待結果 |
|---|---|
| Syntax と Typing（1.1, 1.3, 1.5） | `()`、`(())`、`f()`、`f(())` の範囲と個数を比較する。`(x)`、`(x,)`、型位置とパターン位置の `()`、引数過不足、裸の `Unit` を照合対象にした場合も検査する |
| 代入の左辺（1.1, 1.4） | `tests/tuple_assignment.rs:525–532` の `empty_singleton_and_trailing_comma_destinations_remain_syntax_errors` を分ける。`() = (1, 2);` は左辺全体の意味診断1件、`(a,)` と `(a, b,)` は従来どおり閉じ括弧の `expected an expression` 各1件 |
| 返却（1.2, 2.3, 2.4） | 省略・明示の `Unit` と `fn() -> Unit` で `return;`、`return ();`、`return u();`、末尾到達を試す。式の副作用→`defer` の順と各1回、後続処理なしを確認。`return }` は構文違反、`i32`・宣言時の `T`（未使用と `::<Unit>` の両方）・`fn() -> i32` の裸の返却は `return` に1件。省略・明示とも `return 1;` は型不一致 |
| 代入（1.4） | `(x=1)==(y=2)` は左右に各1件。`see(x=1)` と `see::<i32>(x=1)`、`(x=1)?`、`match (x=1)`、値を受ける `match` の両腕、`if`、`let in`、束縛・返却・範囲端点で通常・複合代入を検査。代入位置に非値を報告し、参照不足や演算・伝播の派生診断なし。式文、`for` の初期化と更新、`tests/tagged_unions_codegen.rs:461–477` の入れ子の腕は成功 |
| 推論と非値（3.2–3.6） | `id(())`、`id(u())`、`id::<Unit>(u())`、`Option<Unit>` の構造照合を比較。`id(x=1)`、`id([x=1])` と各明示形（配列は `id::<[i32;1]>([x=1])`）で代入だけを診断し、配列を返す分岐でも同じとする。`id([1])`、`pair(x=1,[1])` の独立した `U` 不足、戻り型にしか現れない `U` の不足、他の引数同士の矛盾、関数値の拒否を残す |
| 型位置（2.1, 2.2, 3.1, 6.2） | `let x = u();` からの読み出し、通常引数、フィールド、タプル、`Box<Unit>` と `[T; 2]`、`&[Unit; 2]`、`&[[Unit; 2]]`、`fn([Unit; 2]) -> i32` は成功。`&Unit`、`&mut Unit`、`&[Unit]`、`fn(Unit) -> i32` は新しい禁止位置診断、`&(Unit, i32)` は既存のタプル診断 |
| 評価用の格納型（2.1, 4.4） | `src/semantic/evaluation.rs:3889–3939` の `completed_plan_invariants_reject_missing_duplicate_and_invalid_storage` では格納型と計画の整合を分けて試す。`assert_value_type` は `Unit` と `[Unit; 2]` を受理し、`Unknown` とその配列は拒否する。正しい型の退避計画は検証に通す。既存の `i32` の要求だけを `Unit` または `[Unit; 2]` に変えた場合は計画との不一致として拒否する |
| 署名の再利用（3.1, 4.1） | `see<T>(a: &T)` に `see::<Unit>(&u)` と `see(&u)`、異なる可変変数で `std.swap(&mut a, &mut b)` を2回。各位置1件、同じキーの再利用時も欠落・重複なし。`fn relay<T>(v: T) { see(&v); see(&v); }` の `relay(())` では宣言時に違反なし。具体化時に署名作成1回、再利用1回、呼び出し元を示す診断2件。無効な `see` と `swap` は `instance == None`、予約・辺・本体検査なし。有効な `i32` 版は共有 |
| 比較（4.2, 4.4, 6.3） | `fn same(u: Unit) -> bool { return u == u; }` と `!=` 版は順に真・偽。直接と `T: Eq` の `Unit` 具体化で格納値の比較がないことを確認し、異なる `i32` の具体化も対照にする。副作用を記録する `a() == b()`、`a() != b()` は各入力で記録がちょうど12、結果は順に真・偽。汎用関数経由と結果を捨てる文でも順序・回数は同じ。左辺の `?` の失敗・トラップでは右辺の記録なし |
| コピーと評価順（4.1, 4.3, 4.4） | 配列・タプル・構造体・汎用関数引数は左から1回。`Copy`、`#[move]` の維持と `Ord`・順序・算術・条件の拒否を確認 |
| 分岐の領域（2.5, 5.3, 6.3） | `(match (true) { true => x = std.Result::<i32,i32>::Ok(1)?, false => x = 2 });` と文の腕内の `match`・`if`・`let in` は結果用の要求・宣言とも0。`ValueIf` と `LetIn` が返す `(void)0` に破棄のキャストを重ねない。`id(match (b) { true => if c { write()? } else { () }, false => () })` は共有する結果領域1個。条件・初期値の領域は別に数える。選ばない腕の副作用、未初期化読み出し、自己代入なし |
| 構築と伝播（5.1–5.6） | `Some(())` と `Ok(())` の束縛・破棄、引数不足、`write()?;` の継続、`Err(())`・`None()` と明示返却での後始末の一致、異なるエラー型、`u()?`、`()?`、`Unit` 自体の照合拒否を検証 |
| 呼び出しと破棄（1.2, 4.4, 6.3） | 直接・汎用・外部、`let f = fn() -> Unit { return; };` の `f();` と `id(f())`、最外だけ `Unit` 返却のスカラー呼び出し64段と65段（最外の関数でも引数を条件に使い、65段だけ退避列を確認）、メソッドの通常・退避・`id(s.touch(write()?))` を文と値の両方で実行。値化は必要な呼び出しだけ1回。`();`、`u();`、`u(a(), b());`、`u(write()?);` は各引数に合う別の宣言で試し、未使用警告なし |
| 深い呼び出し連鎖（4.4, 6.3） | `fn f(x: Unit) -> Unit { return x; }` を `()` に64、65、128回適用した式を文と値の位置に置く。段数は既存の `tests/cli.rs` の `nested_ordinary_calls_compile`（128段）に合わせる。65段から `i32` の連鎖と同じく平坦化され、生成Cの括弧の深さが段数に比例して倍にならないこと、呼び出し数が段数と一致し、`void` の代入がないことを確認。初期式と交互に呼ぶ2関数に別々の印を記録させ、初期式から内側、外側の順に各1回と確認する。初期式の `?` の失敗時は0段、途中のトラップ後は記録なし。`Unit` と `i32` を交互に渡す連鎖でも順序と最外の結果を確認。`?` を初期式とする64段と128段の連鎖を値と文の位置に置き、Linux CI の `clang-18`（既定の `-fbracket-depth=256`）で同じ段数の `i32` の連鎖と同じく成功することも確かめる。`?`・値の `if`・`let in` を含む連鎖が平坦化されないこと、800段を超える呼び出しの入れ子で意味解析のスタックが尽きることは、`i32` でも起きる既存の制限で、この仕様では変えない |
| ABI と互換性（6.1–6.3） | 手書きC宣言と公開ヘッダーの `void f(void)`、`void (*cb)(void)`、コールバック入口、無名関数のポインター・宣言・定義の戻り型を照合。外部・公開引数と `#[repr(C)]` フィールドへの直接／間接格納を拒否。既存の文呼び出しと対象外の生成C・診断を基準版とバイト比較 |

拒否例は文言、範囲、順序、件数、終了コード1とC出力なしを固定する。`tests/hosted_entry/run.py:37, 269–286, 426–457, 488` の `UNIT_ERRORS` と専用の拒否検査を外し、同じ `unit_bare_return.cyt` と `unit_value_return.cyt` を `runtime` 群と `--case` に登録する。既存の `observer.c` は `call_entry` などを必要とするため、この2件は `observed` で起動関数を改名し、`run.py` が検証出力先に生成する小さなCドライバーから呼ぶ。終了コード0と、ドライバーで定義した `noop` の呼び出し回数（順に0、1）を検査する。`tests/run_compact.ps1:508` の実行経路を維持する。

`src/semantic/generic_types/functions/worklist/tests.rs:976–1004` の `leaf::<Unit>()` は型引数の拒否から `Ord` の境界違反へ移し、宣言時だけの1件を維持する。`tests/generic_functions/inference/rejections.json:72, 209` は `many(unit(), 1u8, 2u8)` の矛盾と `id(unit())` の成功に合わせて更新し、同じ入力中の関数値の拒否は残す。`src/validated/closure_evaluation_tests.rs:133` と `value_if_evaluation_tests.rs:117` の旧表明は対象の文で不要な結果領域がないことに絞り、値を使う対照例で必要な領域も確認する。

GCC と Clang では少なくとも `-std=c99 -Wall -Wextra -Werror -pedantic-errors` で自己比較、両辺に呼び出しのある比較、深い連鎖、文の破棄と伝播の例をコンパイルする。`-Wtautological-compare` や未使用の値・変数の警告を抑制せず、Clang の `-fbracket-depth` を引き上げない。実行例は既存の対応規格・コンパイラ・最適化構成で検証する。ホスト環境では実行結果と副作用を比較し、フリースタンディングでは対応するライブラリ出力をコンパイルし、呼び出し用Cとリンクできる構成では同じ結果を比較する。最後に `pwsh -NoProfile -File tests/run_compact.ps1` を直列実行する。変更した分岐の複雑度は同じ版の `cccc` で前後を比較する。

## 移行と実装順序

1. 現行の拒否例と既存のC出力を固定し、構文と非値判定を整える。
2. 値位置、推論、境界、サイズ計算を揃える。構文の確定後はABIの回帰例と型検査の例を独立に準備できる。
3. 計画の不変条件とC出力を合わせて切り替える。サイズ・命名・格納の各経路が揃う前に新しい入力を公開しない。
4. 旧拒否例を新しい成功例と維持すべき拒否例に分ける。実行検証後に利用文書を更新する。旧仕様の承認済み文書は保持する。

実装前の版は `9ca568d` とする。対応外の入力が新たに通った場合や無関係な生成Cが変わった場合は差分を切り分け、期待値の一括更新で吸収しない。
