# 列挙型の構築子で型引数を省略する設計

## 概要

型引数を省略した構築子は、期待型になっている列挙型をそのまま使う。期待型の列挙型はすでに具体化されているので、型引数を求める計算も、新しい具体化も要らない。必要なのは、書かれた名前と期待型が同じ宣言を指すかの照合だけである。パターン `std.Result::Ok(x)` は、すでにこの照合で型引数を省略している。構築子でも同じ関数を使う。

### Goals

- 期待型のある位置で、`std.Result::Err(e)` のように型引数なしで値を作れるようにする。
- 期待型がない場合は、1つの原因に1件の診断を出す。
- 型引数を明示した構築子と、汎用関数の推論の規則を変えない。

### Non-Goals

- 実引数やほかの枝から、構築子の型引数を推論すること。
- 型引数付き構造体のリテラル、汎用関数、トレイト関数での期待型による省略。

## Boundary Commitments

### This Spec Owns

- 型引数を省略した構築子の判定、期待型との照合、診断。
- 省略した構築子を含む実引数を、汎用関数の推論から外す判定。

### Out of Boundary

- 期待型が伝わる位置。既存の型検査が配列リテラルに渡している期待型を、そのまま使う。位置を増やさない。
- 汎用関数の型引数の決め方（`unify`、`substitute`）と、型の具体化。
- 構築子の生成C。型検査が終われば、省略の有無を後の段階は区別しない。

### Allowed Dependencies

- `tagged_unions::resolve_pattern_enum` の照合、`ResolvedGlobals::type_declarations`、`check_independent_calls`。

### Revalidation Triggers

- 期待型のない位置に、新しく期待型を渡すようにしたとき。省略できる位置も増える。
- 型引数付き列挙型に型の `impl` を認めるとき。`M::name(x)` が構築子か型の関数かの区別が変わる。
- `array-repeat-literals` が `needs_array_context` を変えるとき。

## Architecture

### Existing Architecture Analysis

- 構文解析は、`M::S(1)` と `M::<i32>::S(1)` をどちらも `Expression::Constructor` にする。違いは `type_name` の型引数の有無だけなので、構文の変更は要らない。`M::S(1)` が型の関数やトレイト関数であれば、型検査の前に `associated_paths` と `trait_paths` が別の式へ書き換える。
- 型検査の前に、`generic_types::uses` が本体をたどり、構築子に書かれた型を具体化して位置ごとに記録する。「型引数が足りない」という現行の診断は、この段階で出る。
- 型検査の `type_constructor` は期待型を受け取らない。記録された型から列挙型を求め、結果の型が期待型と合うかは呼び出し元が調べる。
- パターンの検査は `resolve_pattern_enum` に期待型の列挙型を渡す。この関数は、名前が指す宣言と、期待型の `enum_origins` の宣言が同じなら、期待型の列挙型を返す。別の宣言なら「`expected enum `M<u8>`, found `std.Option`」と診断する。import、公開、構造体、トレイト、型仮引数の検査も含む。
- 汎用関数の推論は、`needs_array_context` が真の実引数を推論に使わず、ほかの実引数から型引数が決まった後で、期待型を渡して検査する。型引数が決まらなければ、`check_independent_calls` で内側の独立した誤りだけを調べる。

### Key Decisions

1. **照合にはパターンと同じ関数を使う。** 作るときと受け取るときで、受理する名前の規則がずれない。
2. **具体化を集める段階では、省略した構築子を記録しない。** 期待型の側が、注釈、関数の署名、フィールドの宣言としてすでに記録されている。
3. **推論から外す判定を、配列リテラルと共用する。** `needs_array_context` を `needs_expected_type` に改め、省略した構築子も真にする。推論後の検査と、推論できないときの診断は、配列リテラルの経路をそのまま通る。
4. **型引数が決まらなくても、列挙子の名前と個数は調べる。** 型の宣言の表に列挙子の名前と実引数の個数を加える。型引数がなくても判定でき、利用者が直すべき誤りを先に示せる。

## File Structure Plan

### 新しいファイル

| ファイル | 責務 |
|---|---|
| `src/semantic/tagged_unions/omitted.rs` | 省略の判定、期待型との照合、決まらない場合の診断 |
| `src/semantic/enum_constructor_tests.rs` | 受理・拒否・診断件数の単体試験 |
| `tests/enum_constructor_inference.rs`、`tests/enum_constructor_inference/` | 実行試験、固定比較、文書検査 |

### Modified Files

| ファイル | 変更 |
|---|---|
| `src/semantic.rs` | `TypeDeclarationInfo` に、列挙型の列挙子の名前と実引数の個数を加える |
| `src/semantic/generic_types.rs`、`src/semantic/generic_types/globals.rs` | 宣言から列挙子の名前と個数を写す |
| `src/semantic/generic_types/uses.rs` | 省略した構築子の型を具体化しない |
| `src/semantic/tagged_unions.rs` | `type_constructor` が期待型を受け取り、省略した場合は `omitted.rs` から列挙型を得る。残りの検査は共通にする |
| `src/semantic/typing.rs` | 構築子の検査に期待型を渡す。参照の対象に省略した構築子が来た場合の検査を加える。`check_independent_calls_in` で列挙子の名前と個数を調べる |
| `src/semantic/typing/call_inference.rs` | `needs_array_context` を `needs_expected_type` に改める |
| `docs/GENERIC_TYPES.md`、`docs/LANGUAGE_SPEC.md`、`docs/STD.md` | 省略の規則と例を加え、必須とする記述を改める |

## Components and Interfaces

### 省略の判定

```rust
/// 型引数を省略した型引数付き列挙型の構築子なら、その宣言を返す。
fn omitted_enum<'g>(
    type_name: &TypeSyntax,
    module: ModuleId,
    globals: &'g ResolvedGlobals,
) -> Option<&'g TypeDeclarationInfo>
```

名前に型引数がなく、import を含めて解決した宣言が型引数付きの列挙型であるときに `Some` を返す。型仮引数と同じ名前、未定義の名前、構造体、型引数のない列挙型では `None` を返し、既存の経路に任せる。別モジュールの非公開の列挙型では `Some` を返し、照合の段階で既存の「公開されていない」という診断を出す。

`generic_types::uses` は `ResolvedGlobals` ができる前に動くので、同じ判定を `Builder` の宣言の表に対して行う。省略した構築子だけを、`scoped_type` の対象から外す。型仮引数を構築子に使った場合の診断は、従来どおり先に行う。

### 型検査

`type_constructor` は `Expectation` を受け取る。省略していなければ、従来の処理を変えない。省略していれば、期待型によって次のように分ける。

| 期待型 | 結果 |
|---|---|
| 同じ宣言から具体化した列挙型 | その列挙型を使い、列挙子と実引数の検査へ進む |
| 別の列挙型 | `resolve_pattern_enum` の診断「`expected enum `K`, found `M`」 |
| 列挙型以外 | 「`expected `i32`, found enum `M`」 |
| 診断済みの誤りを含む型 | 診断を加えずに失敗とする |
| なし（`AnyValue`、`Statement`） | 列挙子の名前と個数を調べ、正しければ下の診断を出す |

```text
error: cannot determine the type arguments of `std.Option`; add a type annotation or write `std.Option::<...>::Some`
 --> main.cyt:2:13
```

位置は列挙型の名前とする。名前は、利用者が書いたとおりにモジュール名を付けて示す。

列挙型が決まった後は、実引数の期待型、個数、型の検査、`constructors` と `aggregates` への登録を、型引数を明示した場合と同じ処理で行う。実引数に省略した構築子があれば、列挙子の宣言の型が期待型として渡るので、入れ子も同じ規則で決まる。

列挙型が決まらなかったときは、実引数を次のように検査する。

- `needs_expected_type` が真の実引数は、`check_independent_calls` で調べる。外側が決まらないために内側も決まらない、という診断を重ねない。
- それ以外は、期待型なしで検査する。未定義の変数などの、独立した誤りを示す。

### 推論との関係

```rust
/// 期待型がなければ型が決まらない式か。結果になる位置だけを調べる。
fn needs_expected_type(arg: &Expression, cx: &TypingContext<'_>) -> bool
```

配列リテラルに加え、`omitted_enum` が `Some` の構築子で真になる。`if` と `match` の枝、`let ... in` の本体をたどる規則は変えない。`if` の条件にある構築子では真にならない。`[0; 4]` のような繰り返しリテラルは、配列リテラルとして扱われる。

`check_independent_calls_in` は、省略した構築子に出会うと列挙子の名前と個数を調べ、実引数へ進む。`id(std.Option::Unknown())` は、この診断が出たことで推論失敗の診断が抑えられる。

### 参照の対象

`&std.Option::None()` は、場所でない式を借りる誤りである。`reference_place` は、対象の式を期待型なしで検査してから「場所が必要」と診断する。省略した構築子では、式の検査を `check_independent_calls` に替え、場所の診断だけを残す。配列リテラルの現行の診断は変えない。

`&` を付けずに参照の仮引数へ渡した場合は、仮引数の型が期待型として渡るので、既存の「`&` が必要」という診断だけになる。

## 要件との対応

| 要件 | 実現する箇所 | 試験 |
|---|---|---|
| 1.1、1.5 | 型検査の表の1行目と、共通の後続処理 | T1、T2 |
| 1.2、1.3 | 実引数へ渡す列挙子の宣言の型 | T1、T2 |
| 1.4 | 汎用関数の本体の検査での `resolve_pattern_enum` | T1、T2 |
| 1.6 | `needs_expected_type` と既存の推論後の検査 | T1 |
| 1.7、2.5 | 省略の判定に当たらない構築子の既存の経路 | T1、T3 |
| 2.1、2.6 | 決まらない場合の診断と、実引数の検査の分け方 | T1 |
| 2.2 | 推論の既存の診断 | T1 |
| 2.3 | 型検査の表の2行目と3行目 | T1 |
| 2.4 | 列挙子の名前と個数を先に調べること | T1 |
| 2.7 | 参照の対象の検査 | T1 |
| 3.1 | 省略した構築子だけを分ける判定 | T3 |
| 3.2 | 型検査の後は省略を区別しないこと | T2、T3 |
| 3.3、3.4 | 文書の更新 | T4 |

## Error Handling

- 省略した構築子が決まらない場合、結果は失敗（`Poisoned`）とする。`let x = std.Option::Some(1);` の後で `x` を使っても、型に由来する診断は出ない。
- 型引数が決まった後の誤りは、明示した場合と同じ文言と位置にする。
- 型検査が終わったプログラムでは、すべての構築子が `ConstructorTable` に列挙型を持つ。既存の不変条件の検査をそのまま使う。

## Testing Strategy

### T1 型検査と診断

- `array-repeat-literals` の試験で使う「期待型のある位置」の一覧に、省略した構築子を当てはめ、受理と拒否が配列リテラルと一致することを確かめる。
- 要件2の表の5つの入力で、診断の文言、位置、件数を固定する。
- 期待型が決まらない位置は、注釈のない `let`、`match` の対象、`?` の対象、式文、メソッドのレシーバーを試す。
- 入れ子は、`std.Option::Some(std.Result::Ok(1))` の受理と、注釈がない場合に診断が外側の1件だけになることを試す。`std.Option::Some(zz)` では、未定義の `zz` の診断も出ることを確かめる。
- 推論は、ほかの実引数で決まる場合、明示した型引数で決まる場合、`if` の片方の枝だけが省略している場合、`if` の条件にだけ現れる場合、推論の途中でまだ具体化されていない型が期待型になる場合を試す。実引数の中に別の汎用関数の呼び出しを置き、その具体化が漏れないことも確かめる。
- 宣言の種類は、同梱の `std`、利用者の列挙型、別モジュールの公開・非公開の列挙型、型引数のない列挙型、構造体、型仮引数、未定義の名前を試す。
- `strview::from_utf8` の既存の診断が変わらないことを確かめる。

### T2 実行結果

- 要件の例、`return match` の枝、`let`-`else`、代入、フィールド、配列とタプルの要素、無名関数の `return`、`?` で伝わる `Err` を実行する。
- move型を実引数に持つ列挙型で、所有の移動と `errdefer` の動作が、明示した場合と同じになることを確かめる。
- 汎用関数を2通り以上に具体化して実行する。

### T3 互換性と対応環境

- 省略した入力と、同じ型引数を明示した入力の組を作り、生成Cがバイト単位で一致することを確かめる。
- 開始版のコンパイラと、開始版の時点でリポジトリにある全 `.cyt` の生成C・診断・終了コードを、hostedとfreestandingで比べる。差は、省略した構築子を含むために拒否していた入力だけであることを確かめる。
- 実行試験の構成は、`array-repeat-literals` のT4と同じにする。

### T4 文書

- `GENERIC_TYPES.md` に規則と例、`LANGUAGE_SPEC.md` の標準OptionとResultの節に短い書き方を加え、例の結果と診断を実際の出力と照合する。
- 型引数を明示した既存の例は、書き換えずに残す。明示した書き方も引き続き使えることを示すためである。ただし、新しい書き方を先に説明する。

## Integration & Migration Notes

- 既存のプログラムの書き換えは要らない。省略した構築子の診断の文言を固定している試験だけを更新する。
- `array-repeat-literals` の後に実装する。`needs_array_context` と文書の例を両方の仕様が触るためである。
