# 配列の繰り返しリテラルの設計

## 概要

配列リテラルの構文木に長さを1つ加え、`[値; 長さ]` を「要素の式が1つだけの配列リテラル」として扱う。名前解決や所有の検査のように要素の式をたどる処理と、`?` や評価順序を扱う計画は、値の式を1回だけ訪れる既存の仕組みをそのまま使える。主に変えるのは、構文解析、型検査、生成Cである。

要件と同じく、繰り返しリテラルは `[値; 長さ]`、列挙リテラルは既存の `[1, 2, 3]` の形を指す。

### Goals

- `[値; 長さ]` を、配列リテラル `[1, 2, 3]` を書ける位置のすべてで使えるようにする。
- 生成Cの文と式の数を長さによらず一定にする。
- `let` の初期値では、配列2つ分のスタックを使わない。

### Non-Goals

- 期待型のない位置での型の決定、長さの省略、配列の定数。
- 列挙リテラルの生成Cの変更。
- 配列リテラル以外の末尾のカンマ。

## Boundary Commitments

### This Spec Owns

- `Expression::ArrayLiteral` の長さと、その構文解析。配列リテラルの末尾のカンマ。
- 繰り返しリテラルの型検査と診断。
- 繰り返しリテラルの埋め方の計画 `RepeatPlan` と、要素を埋める補助関数。

### Out of Boundary

- 配列型の長さの文法と定数評価。`parse_array_length` と `const_eval` を呼ぶだけで、規則は変えない。
- `?`、値を返す `if`、`let ... in` を文へ展開する処理。繰り返しリテラルは、要素が1つの配列リテラルとして既存の計画に載せる。
- 型引数の推論規則。`needs_array_context` は配列リテラルをすでに推論から外しており、変更は要らない。

### Allowed Dependencies

- `parser::const_syntax::parse_array_length`、`semantic::const_eval` の長さの表、`moves::MoveKinds` のコピー可能性の判定、`cnames` の一時変数と補助関数の名前。

### Revalidation Triggers

- 配列リテラルに期待型なしの型付けを加えるとき。
- 配列の定数を加えるとき。`RepeatFill::Zero` の初期化子は、静的な記憶域でもそのまま使える。
- `ArrayLengthSyntax` の表の鍵を変えるとき。

## Architecture

### Existing Architecture Analysis

- `parse_array_length` は、長さが整数リテラル1個だけならその場で値に変換し、それ以外の式はソースの位置を鍵にして `array_length_expressions` へ登録する。型の関数の解決（`associated_paths`）と定数評価（`const_eval`）は、この表の全項目を処理する。配列リテラルの長さも同じ関数で読めば、この2つは変えずに済む。
- 構文木をたどって長さを見つける処理は2つある。`const_eval::uses` は、実行時の名前による遮蔽と所有モジュールを位置ごとに記録する。`modules::references` は、モジュールが使う同梱機能を集める。どちらも型の中の長さだけを見ているので、配列リテラルの長さも見るようにする。
- 整数リテラル1個の長さが0のときの診断は、事前の定数評価ではなく、`const_eval::array_length` を呼んだときに出る。
- 列挙リテラルの生成Cには3つの形がある。`let` の直下では初期化子 `{ { 1, 2 } }`、代入・実引数・`return` では一時変数へ1要素ずつ代入するカンマ式、`?` を含む文では複合リテラルになる。
- 値として使う位置の一時変数は `array_literal_values` の表が要求する。登録は、実引数、`return`、`match` の腕、`if` の枝、パターンによる `let` の各検査に分かれている。
- 評価計画は、配列リテラルごとに `aggregates` の候補を1つ求める。順序を固定する一時変数を作るのは、評価順序に影響する要素が2つ以上あるときだけである。要素が1つなら、候補を登録しても計画は増えない。
- 1要素ずつ代入する処理と初期化子を作る処理は、`elements` を順に出力する。繰り返しリテラルが入ると先頭の要素だけを書いてしまうので、入口で分ける必要がある。

### 埋め方の比較

4096バイトのバッファを作って外部関数へ渡す関数のスタック使用量を、`-std=c99 -fstack-usage` で測った。Cortex-M4では `--target=thumbv7em-none-eabi -mcpu=cortex-m4 -ffreestanding` を加えた。単位はバイトで、断りのない値は呼び出し元の関数だけの量である。

| 方法 | GCC x64 `-O2` | GCC x64 `-O0` | Clang Cortex-M4 `-O2` | Clang Cortex-M4 `-O0` |
|---|---|---|---|---|
| 配列を値で返す補助関数 | 8240 | 4144＋補助関数4160 | 4128 | 4112 |
| 宣言した変数へポインターで埋める | 4144 | 4144 | 4128 | 4120 |
| 初期化子 `{ { 0 } }` | 4144 | 4144 | 4112 | 4112 |

値で返す補助関数はどの式の位置にも置けて単純だが、GCCでスタックが2倍になる。組み込みで大きなバッファを使えなくなるため採らない。

### Key Decisions

1. **構文木は既存の `ArrayLiteral` を拡張する。** `repeat: Option<ArrayLengthSyntax>` を加え、繰り返しのときは `elements` に値の式を1つだけ入れる。新しい種類の式を加えると、式を場合分けする約25か所すべてに同じ処理を書き足すことになる。
2. **評価の計画は既存の表に載せ、埋め方だけを `RepeatPlan` に持つ。** `aggregates` には要素が1つの候補として、一時変数を使う場合は `array_literal_values` にも登録する。`?` を含む文への展開、一時変数の宣言、二重登録の検査が、変更なしで働く。
3. **値がゼロなら初期化子で済ませる。** Cは、初期化子を省いた残りの要素をゼロにする。補助関数もループも要らず、読んで意味がわかる。
4. **`let` の直下では、宣言した変数を直接埋める。** このとき変数は、不変の `let` でもCの `const` を付けずに宣言する。Cytlusの不変の規則は意味解析が保証するので、受理するプログラムは変わらない。
5. **それ以外の位置では、一時変数を埋めてから値として使う。** スタックの使用量は、列挙リテラルと同じになる。

## File Structure Plan

### 新しいファイル

| ファイル | 責務 |
|---|---|
| `src/semantic/array_repeat.rs` | `RepeatPlan` の表、繰り返しリテラルの型検査、埋め方の選択 |
| `src/semantic/array_repeat_tests.rs` | 受理・拒否・計画の単体試験 |
| `src/codegen/array_repeat.rs` | 計画から生成Cを作る処理と、補助関数の定義 |
| `tests/array_repeat.rs`、`tests/array_repeat/` | 実行試験、固定比較、文書検査 |

### Modified Files

| ファイル | 変更 |
|---|---|
| `src/ast.rs` | `ArrayLiteral` に `repeat` を加える。列挙リテラルのときだけ要素を返す `listed_elements` を加える |
| `src/parser.rs` | `;` の後の長さと、末尾のカンマを読む |
| `src/modules/references.rs` | 配列リテラルの長さも `array_length` で調べる |
| `src/semantic/const_eval/uses.rs` | 配列リテラルの長さの位置を、配列型の長さと同じ処理で記録する |
| `src/semantic.rs` | `Statement::Let` の検査で、初期値の位置と変数名を型検査へ伝える。`return` の登録を共通の関数に替える |
| `src/semantic/typing.rs` | `type_array_literal` から繰り返しの検査へ分岐する。実引数の登録を共通の関数に替える |
| `src/semantic/{patterns,tagged_unions,value_if}.rs` | 配列リテラルの登録を共通の関数に替える |
| `src/semantic/evaluation.rs` | `RepeatPlan` の不変条件の検査を加える |
| `src/semantic/closure_typing.rs`、`src/semantic/evaluation/closures.rs` | 無名関数の本体の `RepeatPlan` を保持し、生成段階のモデルへ渡す |
| `src/validated.rs`、`src/types.rs` | `RepeatPlan` の型と、位置から計画を得る関数 |
| `src/cnames.rs` | 補助関数、その仮引数、ループ変数の名前を割り当てる |
| `src/codegen.rs` | 型の定義の後に補助関数を出力する。`let`、初期化子、配列リテラルの式の3つの入口で繰り返しを分ける |
| `src/codegen/propagation.rs`、`src/codegen/sequencing.rs` | 複合リテラルにする分岐と1要素ずつ代入する分岐を、列挙リテラルに限る |

## Components and Interfaces

### 構文

```rust
ArrayLiteral {
    token: Token,
    /// `repeat` があるときは、繰り返す値の式だけを1つ持つ。
    elements: Vec<Expression>,
    repeat: Option<ArrayLengthSyntax>,
    close: Span,
}
```

`parse_array_literal` は最初の要素を読んだ後、`;` なら `parse_array_length` で長さを読み、`]` を求める。`,` なら従来どおり要素を続けて読み、カンマの直後が `]` なら終わる。`[1, 2; 3]`、`[0; 4,]`、`[1,,]`、`[,]` は、どれも既存の「`]` が必要」または「式が必要」の診断になる。

生成Cで `elements` を順に出力する処理には、列挙リテラルだけを入れる。`generate_initializer_with`、`render_aggregate_member`、`evaluate_expression_for`、`finish_propagation_ordered` の4つは、`listed_elements` が値を返すかどうかで分岐する。`render_array_literal_assignments` は、列挙リテラルであることを前提とする。

`evaluation.rs` には、添字で読む配列リテラルを保存する条件がある。`[0; 4][1]` は期待型がなく拒否されるので、繰り返しリテラルは届かない。この条件は変えない。

### 型検査

```rust
/// 繰り返しリテラルをCでどう作るか。
pub enum RepeatFill {
    /// `{ { 0 } }` の形の初期化子。
    Zero,
    /// この名前の `let` で宣言した変数を直接埋める。
    Declared(String),
    /// 一時変数を埋めて、その値を使う。
    Temporary,
}

pub struct RepeatPlan {
    pub ty: ResolvedType,
    pub fill: RepeatFill,
}
```

`type_array_literal` に `repeat` があれば、次の順に検査する。

1. 期待型が配列でなければ、列挙リテラルと同じ経路で拒否する。
2. 長さを `const_eval::array_length` で得る。式の誤りは事前の定数評価が診断済みなので、診断を重ねずに失敗とする。整数リテラルの0は、この関数が配列型と同じ診断を出す。
3. 値を要素型で検査する。型の不一致は、列挙リテラルと同じ診断にする。
4. 期待型の長さと比べ、違えば列挙リテラルと同じ文言「`expected 4 elements, found 5`」で診断する。
5. 要素型がコピー可能と保証されなければ、値の位置で「`a repeated array element must be copyable, but `{要素型}` is not`」と診断する。注釈の配列型がすでに拒否されている場合は重ねない。
6. `aggregates` の候補を1要素で登録し、`RepeatPlan` を登録する。`Temporary` なら `array_literal_values` にも登録する。

ほかの検査が配列リテラルを登録する箇所は、共通の関数 `record_array_value` に替える。この関数は、繰り返しリテラルでは何もしない。`ArrayAssignPlan::literal` も繰り返しリテラルでは `None` にし、右辺を通常の式として扱う。

コピー可能性の判定には、汎用関数の本体の検査で使う `MoveKinds` の規則を使う。`T` を格納しない `P<T>` は受理される。

埋め方は、`Zero`、`Declared`、`Temporary` の順に、最初に当てはまるものを選ぶ。

- **`Zero`**: 値が、整数リテラルの `0`、浮動小数点数リテラルの正のゼロ、`false`、または `Zero` の繰り返しリテラルである。`-0.0` は単項の `-` を含む式なので当たらない。定数の `ZERO`、`0 as c_char`、`()` も当たらず、値を評価して埋める。
- **`Declared`**: 繰り返しリテラルが、`let 名前 = 値` の値そのものである。`Statement::Let` の検査は、初期値の位置と変数名を型検査の文脈に渡し、`type_array_literal` が自分の位置と一致するかを見る。`resolve_let_type` はパターンによる `let` と `let ... in` も使うので、この関数の中では渡さない。
- **`Temporary`**: 残りのすべて。

### 評価計画

値の式が1つなので、要素どうしの順序を固定する一時変数は作られない。`evaluation` は値の式を訪れ、評価の順序に影響するかどうかをそのまま親へ返す。

値に `?`、値を返す `if`、`let ... in` があれば、`evaluation::propagation` が要素1つの順序付きの計画を作る。生成段階は、先に値の式を文へ展開し、その結果を置き換え表に入れて繰り返しリテラルの式を組み立てる。

`Declared` では、`Statement::Let` が次の順に出力する。値に `?` がない場合も同じ手順にする。

1. `const` を付けずに変数を宣言する。
2. 値の式ではなく、繰り返しリテラル自身を `evaluate_expression` で評価する。値を文へ展開する計画は繰り返しリテラルの位置に登録されているので、値だけを評価すると計画が使われずに残り、`PlanLedger` が内部エラーにする。
3. 返ってきた補助関数の呼び出しを、文として出力する。

値の途中で関数から戻る場合、宣言した変数は埋められず、読まれることもない。

一時変数の数は、`Temporary` が1つ、`Zero` と `Declared` が0である。`semantic/evaluation.rs` の不変条件の検査に、次の2つを加える。

- 繰り返しリテラルは、`RepeatPlan` を1つだけ持つ。
- 繰り返しリテラルの `array_literal_values` への登録は、`Temporary` と一対一で対応する。

生成段階で一時変数を使い忘れても、`PlanLedger` では見つからない。`array_literal_values` は `PlanLedger` の対象ではなく、既存の列挙リテラルも同じである。使い忘れはCの未使用変数の警告に、値の二重評価は呼び出し回数に現れるので、T2とT3で確かめる。

### 生成C

補助関数は要素型ごとに1つ作る。

```c
static void cytlus_fill_u8(u8 *cytlus_fill_items, i64 cytlus_fill_count, u8 cytlus_fill_value) {
    i64 cytlus_fill_index;
    for (cytlus_fill_index = 0; cytlus_fill_index < cytlus_fill_count; cytlus_fill_index++) {
        cytlus_fill_items[cytlus_fill_index] = cytlus_fill_value;
    }
}
```

- 要素型に構造体や配列を取るので、型の定義の後、関数の宣言より前に出力する。
- 仮引数とループ変数にも、`cnames` がブロックスコープ（`NamePosition::BlockScope`）に割り当てた `cytlus_` 付きの名前を使う。利用者の `struct count` はCでも `count` という型名になり、仮引数を `count` とすると型名を隠してしまう。
- 関数名は、固定幅整数、`f32`、`f64`、`bool`、`char`、`c_char`、`Unit`、`str` なら `cytlus_fill_u8` や `cytlus_fill_unit` のように型名を付け、構造体・列挙型・タプル・配列は `cytlus_fill_0` からの連番にする。仮引数とループ変数を含めて、名前は既存の名前をすべて割り当てた後に、補助関数があるときだけ決める。本機能を使わないプログラムの名前は変わらない。
- 名前は、具体化した関数と無名関数を含む全本体（`emission_body_models`）の計画から割り当てる。出力は、到達可能な本体の `Declared` と `Temporary` が使う要素型に限る。既存の変換の補助関数と同じ構成である。

| 計画 | 位置 | 出力 |
|---|---|---|
| `Zero` | 初期化子の位置。`let`、構造体リテラルと構築子の実引数、およびその内側 | `{ { 0 } }`。入れ子なら `{ { { { 0 } } } }` |
| `Zero` | それ以外の式 | `(cytlus_array_u8_4){ { 0 } }` |
| `Declared` | 文 | `cytlus_array_u8_4 a;` の後に `cytlus_fill_u8(a.cytlus_items, 4, v);` |
| `Temporary` | 式 | `(cytlus_fill_u8(t.cytlus_items, 4, v), t)` |

`Zero` の値は、書かれたリテラルを既存の規則で出力する。`false` は `{ { false } }`、`f64` の `0.0` は `{ { 0x0p+0 } }` になる。

不変の `let` は、`Zero` ならCでも `const` を付け、`Declared` なら付けない。

値は関数の実引数として渡すので、1回だけ評価される。`b = [b[1]; 3];` でも、値を読み終えてから一時変数を埋め、最後に `b` へ代入する。代入先の添字の検査と右辺の順序は、`ArrayAssignPlan` の既存の規則のままになる。

列挙リテラル、タプル、構造体、構築子の要素に繰り返しリテラルがあるときは、通常の式として組み立て、`対象 = (cytlus_fill_i32(t.cytlus_items, 3, 7), t)` のように代入する。

要素が配列や構造体なら、補助関数の値の仮引数を構造体として値渡しする。多次元配列 `[[7; 3]; 2]` では、内側の3要素を一時変数に作り、それを2回コピーする。

値が列挙リテラルのときは、`[[1, 2]; 3]` の `[1, 2]` を型名付きの複合リテラル `(cytlus_array_i32_2){ { 1, 2 } }` にして渡す。型名は `RepeatPlan` の要素型から得る。値がすでに置き換え表にある場合と、`[[f(), g()]; 3]` のように順序を固定する計画がある場合は、その結果を渡す。関数の実引数のように `array_literal_values` へ登録する方法は採らない。値に `?` があると、使われない一時変数が残る。

## 要件との対応

| 要件 | 実現する箇所 | 試験 |
|---|---|---|
| 1.1、1.2、1.6 | `type_array_literal` の期待型の検査。位置ごとの違いは作らない | T1 |
| 1.3、1.4 | `parse_array_length`、`const_eval`、`uses` の遮蔽の記録、`references` | T1 |
| 1.5、1.7 | 型検査の手順4と5 | T1 |
| 1.8、3.1、3.2 | `parse_array_literal` | T1 |
| 1.9 | `needs_array_context`（変更なし） | T1 |
| 2.1 | 補助関数への値渡し | T2 |
| 2.2 | 既存の `evaluation::propagation` と停止の処理 | T2 |
| 2.3 | `evaluation` と `ArrayAssignPlan` の既存の規則 | T2 |
| 2.4 | `Zero` の条件。`-0.0` は値を渡して埋める | T2 |
| 2.5 | 補助関数と初期化子 | T3 |
| 4.1 | 名前の割り当て順、列挙リテラルの経路を変えないこと | T4 |
| 4.2 | 生成Cの形 | T2、T4 |
| 4.3 | 言語仕様の節 | T5 |

## Error Handling

- 長さの誤り（0、負、範囲外、実行時の名前、型仮引数）は、事前の定数評価か `const_eval::array_length` が1件だけ診断する。型検査は長さの不一致を重ねない。
- 値の誤りと長さの不一致が両方あれば、列挙リテラルと同じく両方を診断する。
- 計画の登録漏れと二重登録は、既存の表と同じく検証済みプログラムの不変条件として検出し、コンパイラの内部エラーにする。

## Testing Strategy

### T1 構文と型

- 受理する位置と拒否する位置を、`[1, 2]` と `[1; 2]` の組で並べ、受理・拒否が一致することを確かめる。対象は、要件の「期待型」に挙げた位置、`match` の対象、`for` の反復元、注釈のない `let`、配列でない期待型、`&` の対象。
- 長さは、定数、`const fn`、別モジュールの公開定数、`300u8` と `(300u8)`、0、負、実行時の名前による遮蔽、型仮引数を試す。配列型の長さに書いた場合と、診断の文言と件数を比べる。freestandingで長さに `alloc.heap()` を書いた場合も、配列型と同じ診断になることを確かめる。
- コピー可能性は、`T`、`T: Copy`、`std.Option<T>`、`T` を格納しない `P<T>`、move型、長さ1を試す。
- 推論は、`id([0; 4])` の拒否、`pair(1u8, [0; 4])` と `id::<[u8; 4]>([0; 4])` の受理、`if` の片方の枝だけが繰り返しリテラルである場合の拒否、`id(if check([0; 4]) { 1 } else { 2 })` のように `if` の条件にだけ現れる場合の受理を試す。
- 構文エラーは、`[; 4]`、`[0; ]`、`[1, 2; 3]`、`[0; 4,]`、`[,]`、`[1,,]`、`[1,,2]` の位置と文言を固定する。
- 個数の不一致の文言と、値の誤りと個数の不一致が重なる場合の2件の診断を固定する。
- 末尾のカンマは、付けた場合と付けない場合の生成Cがバイト単位で一致することを確かめる。

### T2 実行結果

- 値の評価回数を、呼び出しを数える関数で確かめる。長さ1、16、4096と、入れ子の `[[f(); 3]; 2]` を試す。
- 要素型は、固定幅整数の8型、`f32`、`f64`、`bool`、`char`、`str`、`c_char`、`Unit`、構造体、列挙型、タプル、配列とする。
- `-0.0` と `0.0` の符号は、Cの `signbit` で確かめる。
- 3つの埋め方のそれぞれで、値に `?`、値を返す `if`、`let ... in` を含む場合を試す。`Zero` は値にこれらを含まないので、同じ文の別の式に含める。`?` は成功と失敗の両方を試す。
- `return [[7; 3], [8; 3]];`、`([7; 3], 1)`、`S { a: [f(); 3], b: g() }`、`E::A([f(); 3], g())` のように、ほかのリテラルの内側に置き、全要素の値と評価の順序を確かめる。
- 逆に、`[[1, 2]; 3]`、`[[f(), g()]; 3]`、`[[f()?, 2]; 3]` のように列挙リテラルを繰り返す場合を、`let` の直下と `return` で試す。
- 無名関数の本体と、`i32` と `u8` の2通りに具体化した汎用関数の本体でも、3つの埋め方を試す。
- `b = [b[1]; 3];`、値の評価中の停止、代入先の添字の範囲外を試し、列挙リテラルと結果・順序を比べる。
- `struct count`、`struct items`、`struct value`、`struct cytlus_fill_u8` に近い利用者の名前を要素型に使い、Cのコンパイルが通ることを確かめる。

### T3 生成C

- 長さ1、16、4096で、数字を除いた生成Cが一致することを確かめる。
- `Declared` で、宣言した変数と同じ型の一時変数が出ないことを確かめる。値の内側の繰り返しリテラルが使う一時変数は対象にしない。
- 補助関数は、同じ要素型で1つだけ出ること、到達しない関数だけが使う要素型では出ないこと、`Zero` だけなら出ないことを確かめる。
- 未使用の補助関数と一時変数がないことを、GCCとClangの `-Wall -Wextra -Werror` で確かめる。

### T4 互換性と対応環境

- 開始版のコンパイラと、開始版の時点でリポジトリにある全 `.cyt` の生成C・診断・終了コードを、hostedとfreestandingで比べる。差は、本機能の構文を含むために拒否していた入力だけであることを確かめる。
- 実行試験の構成は次のとおりとする。hostedとfreestandingの両方で行う。

| 環境 | Cコンパイラ | C規格 | 最適化 |
|---|---|---|---|
| Windows x64 | GCC、Clang | C99、C11、C17、C23 | `-O0`、`-O2` |
| Windows x64 | MSVC | C11、C17 | `/Od`、`/O2` |
| WSL（Linux x64） | GCC 14、Clang 18 | C99、C11、C17、C23 | `-O0`、`-O2` |

### T5 文書

- 言語仕様の「配列」に節を加え、例の結果と診断を実際の出力と照合する。
- 言語仕様の「不変のローカル変数はCで `const` になる」という説明に、繰り返しリテラルの値が `0`、正の `0.0`、`false`、またはその入れ子でないときは、宣言した変数を後から埋めるため `const` が付かないことを加える。

## Integration & Migration Notes

- 既存のプログラムの書き換えは要らない。
- `enum-constructor-inference` は、`[std.Option::None(); 4]` の値に期待型が伝わることを前提にする。本設計は値を通常の `operand_type` で検査するので、追加の変更は要らない。
