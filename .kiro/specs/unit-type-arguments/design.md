# Unit 型引数と値の設計

## 概要

利用者は `id(u())` で処理の結果をそのまま渡し、`write(x)?;` で失敗だけを伝播できる。型は既存の `ResolvedType::Unit` に統一する。式が値を渡せるか、Cの呼び出しが値を返すかは別々に決める。根拠は[承認済み要件](requirements.md)と[調査記録](research.md)に示す。

### 目標と非目標

直接指定と型置換の結果を一致させる。式の評価回数、失敗時の後始末、既存のC宣言を維持する。空タプルや暗黙の値破棄は導入しない。

## Boundary Commitments

### This Spec Owns

式の `()`、通常の値位置での `Unit`、型引数の検査と推論、組み込み境界、伝播結果、内部の値表現とそれらの診断・回帰試験を扱う。旧推論要件3.4のうち `Unit` 呼び出しを拒否する部分のみを置き換える。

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

各行の先頭は責務の名前で、新しい層や公開モジュールを表さない。新規はテスト1ファイルを予定し、実装は既存箇所を拡張する。

| 責務 | ファイル | 変更内容 |
|---|---|---|
| Syntax | `src/ast.rs`、`src/parser.rs` | リテラルと範囲、括弧の解析、葉としての走査 |
| Typing | `src/semantic.rs`、`src/semantic/typing.rs` | 型位置、値の要求、戻り値、比較、サイズ下限、境界の診断 |
| Typing | `src/semantic/tagged_unions.rs` | 腕の結果の合流と照合対象の区別 |
| Inference | `src/semantic/typing/call_inference.rs`、`src/semantic/generic_types.rs` | 推論の候補と明示型引数の共通検査 |
| Inference | `src/semantic/generic_types/functions/sizes.rs`、`src/semantic/generic_types/instances.rs`、`src/semantic/moves.rs` | 置換後の型とサイズ、所有権の判定を点検 |
| Planning | `src/types.rs`、`src/semantic/evaluation.rs`、`src/semantic/evaluation/propagation.rs` | 計画の不変条件、順序と分岐の一時領域 |
| Emission | `src/cnames.rs`、`src/codegen.rs`、`src/codegen/tagged_unions.rs` | 配列名、型の出力、呼び出しと返却、腕の結果 |
| Emission | `src/codegen/extern_calls.rs`、`src/codegen/c_callbacks.rs`、`src/codegen/export_header.rs` | 戻り型専用の出力規則との接続を点検し、既存の公開宣言を固定 |
| Verification | `tests/unit_type_arguments.rs`（新規）、`tests/generic_types_contract.rs`、`tests/builtin_bounds.rs`、`tests/postfix_propagation.rs` | 受理・拒否・実行試験、従来の拒否例の再分類 |
| Verification | `src/semantic/generic_types/functions/tests.rs`、`src/semantic/generic_types/functions/worklist/tests.rs`、`src/semantic/generic_types/functions/builtin_bounds_tests.rs`、`src/validated/value_if_evaluation_tests.rs` | 内部テストの旧前提を更新 |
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
| 1.2, 2.3 | Typing, Emission | 明示・省略戻り、式を伴う返却と末尾到達 |
| 1.4, 3.6 | Typing, Inference | 代入の拒否、診断の重複防止 |
| 2.1, 2.2, 3.1 | Typing, Inference, Emission | 直接格納、推論した変数、置換後の型と配列 |
| 2.4, 2.5 | Typing, Planning | 不一致、分岐の合流と結果保存 |
| 3.2, 3.3, 3.4, 3.5 | Inference | 型推論、入れ子、矛盾と情報不足 |
| 4.1, 4.2, 4.3 | Typing, Inference | コピーと比較、境界違反 |
| 4.4 | Planning, Emission | 左から一度ずつ、早期終了時の打ち切り |
| 5.1, 5.2, 5.6 | Syntax, Typing | 構築の個数、束縛、照合対象制限 |
| 5.3, 5.4, 5.5 | Typing, Planning, Emission | 成功値、失敗時の後始末、不正な伝播 |
| 6.1, 6.2, 6.3 | Typing, Emission, Verification | C宣言、境界拒否、各出力先での実行 |

## コンポーネントとインターフェース

| 責務 | 入力 Inbound | 出力 Outbound | 外部 External |
|---|---|---|---|
| Syntax | トークン P0 | 式と範囲 P0 | なし |
| Typing | 式と型位置 P0 | 解決済み型または診断 P0 | なし |
| Inference | 実引数と宣言 P0 | 具体化キーと検査結果 P0 | なし |
| Planning | 型確定した式 P0 | 検証済み評価計画 P0 | なし |
| Emission | 検証済みプログラム P0 | Cソース・ヘッダー P0 | 既存C ABI P0 |
| Verification | 診断と生成物 P0 | 比較記録 P1 | 対応Cコンパイラ P0 |

### Syntax（1.1, 1.3, 1.5, 5.1）

追加する `Expression::UnitLiteral { token: Token, close: Token }` は両括弧を含む範囲を持つ。前置式で開き括弧の直後が閉じ括弧なら、反復解析で `ExpressionFrame::Group` を積まず、`parse_parenthesized_expression` で閉じ括弧まで消費する。空でない場合はグループ化とタプルの経路を維持する。後置の呼び出しは外側の括弧だけを引数リストとして扱う。`f(())` の内側が1式である。型とパターンの解析にはリテラルを追加しない。

### Typing（1.2, 1.4, 2.1, 2.2, 2.3, 2.4, 2.5, 4.1, 4.2, 4.3, 5.2, 5.5, 5.6, 6.2）

- `TypePosition::allows_unit(self) -> bool` を追加する。従来の戻り型3種に `LetAnnotation`、`Parameter`、`StructField`、`EnumPayload`、`ArrayElement`、`LocalArrayElement`、`TupleElement`、`TypeArgument` を加える。直接の参照先、スライス要素、クロージャ仮引数、変換先、外部引数などを一括で許可しない。外部宣言と `#[repr(C)]` の検査では既存の許可リストを再適用し、内部の格納型がCで表現可能でも公開を許さない。
- 値を要求する入口と推論の事前検査で `is_assignment_expression(&Expression) -> bool` を共有する。グループ化を除いた `Expression::Assign` と `Expression::CompoundAssign`だけを非値として識別する。式文と `for` の許可位置では更新処理を通常どおり検査する。代入の内部処理が返す `Unit` は値の証拠にしない。入れ子の式では各子に必要な期待値を渡し、代入を外側の括弧や分岐で値に変えない。
- リテラルと正常終了する `Unit` 呼び出しは `TypeResult::Known(ResolvedType::Unit)`。型注釈なしの束縛と分岐の合流で候補から除外しない。式の `match` と `if` は到達する値の型を一致させる。文の `match` の腕を値の証明に使わない。`Unit` を照合対象型に追加せず、列挙子の中の `_` と束縛は既存の中身の型から検査する。
- `return expr;` は通常の型検査と具体化時の再検査で同じ戻り型を要求する。省略戻りでも `Expectation::Value` に `Unit` を渡す。裸の返却と末尾到達は既存判定を保つ。汎用関数の宣言時に任意の `T` を `Unit` と仮定しない。
- `BinaryKind::Equality.accepts` の対象に `Unit` を加え、組み込み `Eq` と共有する。`Copy` は既存の非move判定を使い、コンテナの `#[move]` を消さない。順序・数値・真偽値の判定は広げない。

### Inference（3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 4.1）

記号型の解決にも `allows_unit` を使う。`SymbolicType::Primitive(ResolvedType::Unit)` と型仮引数の置換後の `ResolvedType::Unit` を同じ具体化キーに収束させる。型位置の検査は置換後も必要で、`T` として有効でも `&T` の直接参照先として禁止される場合は具体化を拒否する。

`infer_call` では `Outcome::Unit` による一律の除外を廃止する。通常の既知型として `unify` に渡し、構造照合、反復出現の矛盾、リテラルの後検査、境界検査を再利用する。参照を要求する仮引数に値を渡した経路でも、誤って非値の診断を出さない。非値は代入位置で一度診断して既存の `Outcome::Uncertain` による失敗抑制経路へ送る。キャッシュした実引数の検査結果を再利用し、明示呼び出しと同じエラーに揃える。戻り型からの補完はしない。

### Planning（2.5, 4.4, 5.3, 5.4）

`assert_value_type` と一時値要求の不変条件で具体的な `Unit` を許す。未確定型や不正な格納型は引き続き拒否する。型だけから文・式を推定せず、構文上の文と値を持つ式を区別する。式を文として捨てるときは最終結果だけを捨てる。

- `OrderedValues` と `OrderedAggregate` による既存の左からの退避を維持する。値が常に同じでも呼び出し、トラップ、書き込みを純粋扱いしない。比較は両辺を順に確定した後に行う。
- `match`、`if`、`let in` の伝播計画は、結果を使う親に対して `PropagationResult` の領域を確保する。`Unit` による除外をやめ、結果の所有先と文・式の区別で決める。`write(x)?;` は伝播元の評価とタグ検査を残し、成功値を渡すためだけの退避は不要である。選択した腕だけが結果を初期化し、失敗した経路で未設定の一時値を読み出さない。
- 標準の `Result` と `Option` の識別・伝播先の適合検査は変更しない。成功時は中身の型をそのまま返す。失敗時の返却値は後始末より先に確定する。`Err` は `defer` と `errdefer`、`None` は `defer` を、明示的に同じ値を返す順で実行する。トラップを失敗返却に変換しない。

### Emission（1.2, 2.1, 2.3, 4.2, 4.4, 5.3, 5.4, 6.1, 6.3）

| 場所 | C表現 | 制約 |
|---|---|---|
| ローカル、通常引数、フィールド、配列要素、一時値 | `unsigned char` | 唯一の値は `((unsigned char)0)`。数値型との同一視は禁止 |
| 戻り型が `Unit` の全関数 | `void` | 内部関数、具体化、外部関数、関数ポインター、コールバック、公開ヘッダーで一貫させる |
| 値の必要な `Unit` 呼び出し | `(call(), ((unsigned char)0))` | 実際の呼び出しを一度だけ行い、正常終了したときだけ値を作る |
| 引数なしの宣言 | `(void)` | 内部の `Unit` 引数1個とは異なる |

`c_type` の値位置を格納可能な型にし、戻り宣言には `c_return_type(&ResolvedType) -> String` 相当の共通規則を使う。宣言整形に渡される既存の型名解決を非Unit型で維持する。`cytlus_array_unit_` に既存の次元列を続け、既存の名前衝突回避を通す。`object_size_lower_bound` は1 Cバイト、`size_is_known` は真とし、配列の積と入れ子の上限検査を省かない。

呼び出しの生成では確定済みの戻り型を参照する。戻り型が `Unit` の直接・間接・具体化済みの呼び出しを、既存の引数退避と外部呼び出しの処理を終えた位置で一度だけ値に変える。置換済み一時値やフィールド読み出しに再度呼び出しを埋め込まない。結果を使わない呼び出しは従来の文のままでよい。ほかの未使用の値は必要に応じて `(void)` で明示的に捨てる。

`generate_return` は `Unit` の返却式を評価して破棄した後、裸の返却の後始末を通り `return;` を出力する。Cの `void` 関数から値を返さない。起動用のCの `main` は従来どおり `Unit` の正常終了を終了コード0に変換する。`Result` や `Option` を返す関数内で `?` が失敗した経路は伝播処理で完結し、通常の返却処理を二重に通らない。式形式の `match` は各腕から値を渡し、文として生成する分岐と分ける。

### Verification（6.1, 6.2, 6.3）

既存のコンパイラ入口を通じて、ソースから成功時のCまたは失敗時の診断を取得する。検証結果は入力、対象版、構成、出力、終了コードと結び付ける。期待する実行順はソースから手で定める。

## データモデルと不変条件

`UnitLiteral` は子を持たない。解決済み型は一種類で、呼び出しの空引数リスト、値1個、文の区別は構文と使用位置に残る。`Ok(())` は中身1個、`None()` は0個であり、格納サイズから引数の個数を推測しない。格納された全ての `Unit` は初期化済みの0で、直接比較でも型置換後の比較でも等しい。値の生成にヒープや新たな大域状態を使わない。

## エラー処理

構文違反は該当トークン、非値の使用は代入式、型不一致は該当実引数または返却式、伝播違反は `?`、公開違反は宣言の型位置で報告する。誤った引数個数は呼び出し位置で診断する。推論の情報不足と既に診断した非値を区別し、独立のエラーを隠さない。入力の誤りではCを出力せず、生成時の内部エラーに持ち越さない。

## 検証戦略

| 検証 | 固定する入力と期待結果 |
|---|---|
| Syntax と Typing | `()`、`(())`、`f()`、`f(())` の範囲と個数を比較する。`(x)`、`(x,)`、型位置とパターン位置の `()`、引数過不足、裸の `Unit` を照合対象にした場合も検査する |
| Typing と Inference | `id(())`、`id(u())`、`id::<Unit>(u())`、入れ子の `Option` が同じ型に到達する。明示と省略の戻り型で裸の返却、末尾到達、`return u();`、非Unit返却を比較する |
| 非値と制約 | 通常・複合代入を括弧で包み、明示・省略呼び出しや束縛で診断の文言、範囲、順序、件数とC出力なしを確認する。`for` の更新は成功させる。矛盾、戻り型だけの型変数、関数値、`Ord`、演算、条件、`u()?` は各原因で拒否する |
| Planning と Emission | 連番を記録する2関数で `a() == b()` は順番12かつ真、`a() != b()` は順番12かつ偽とする。左側の失敗やトラップで右側の記録はない。配列・タプル・構造体・汎用関数引数の左からの実行と、選ばない腕の未実行を確認する |
| 構築と伝播 | `Box<Unit>`、`[Unit; 2]`、型置換した配列、`#[move]` を含む構造体、`Some(())` と `Ok(())` の束縛と破棄、引数不足を試す。`if` と `match` 内の成功値を `id` に渡し、`Err(())`、異なるエラー型、`None()`、明示返却と同順の後始末を検証する |
| ABI と互換性 | 手書きC宣言と公開ヘッダーで `void f(void)` を照合し、外部引数・公開フィールドへの直接／間接格納を拒否する。既存の `main` の終了値、コールバック、既存の非UnitプログラムのCと診断を基準版と比較する |

実行例は既存の対応規格・コンパイラ・最適化構成で検証する。ホスト環境では実行結果と副作用を比較し、フリースタンディングでは対応するライブラリ出力をコンパイルし、呼び出し用Cとリンクできる構成では同じ結果を比較する。最後に `pwsh -NoProfile -File tests/run_compact.ps1` を直列実行する。変更した分岐の複雑度は同じ版の `cccc` で前後を比較する。

## 移行と実装順序

1. 現行の拒否例と既存のC出力を固定し、構文と非値判定を整える。
2. 値位置、推論、境界、サイズ計算を揃える。構文の確定後はABIの回帰例と型検査の例を独立に準備できる。
3. 計画の不変条件とC出力を合わせて切り替える。サイズ・命名・格納の各経路が揃う前に新しい入力を公開しない。
4. 旧拒否例を新しい成功例と維持すべき拒否例に分ける。実行検証後に利用文書を更新する。旧仕様の承認済み文書は保持する。

実装前の版は `9ca568d` とする。対応外の入力が新たに通った場合や無関係な生成Cが変わった場合は差分を切り分け、期待値の一括更新で吸収しない。
