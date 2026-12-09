# builtin-bounds の調査

`spec/builtin-bounds` の現行コンパイラでコピーと比較の可否を調べた。要件案では、具体型でコピーできる型を `Copy` の対象とし、等値比較に使える型を `Eq`、順序比較に使える型を `Ord` の対象とする。組み込み名は修飾のない境界に限り、同名の利用者定義トレイトを優先する。

## 具体型に対するコピーと比較

コピーは、型を明示した引数を同じ関数に値で2回渡して検査した。比較は、同じ具体型の2つの引数に対して各演算子を個別に検査した。

| 対象 | コピー | `==`・`!=` | `<`・`<=`・`>`・`>=` |
| --- | --- | --- | --- |
| `i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64` | 可 | 可 | 可 |
| `f32`、`f64` | 可 | 可 | 可 |
| `bool`、`str` | 可 | 可 | 不可 |
| `struct S { n: i32 }`、ペイロードのないvariantやcopy型のペイロードを持つenum | 可 | 不可 | 不可 |
| `(i32, bool)`、`[i32; 2]`、`[[i32; 1]; 2]` | 可 | 不可 | 不可 |
| `Box<i32>`、`E<i32>`、`Tag<M>`（`Tag<T>` のフィールドは `i32`） | 可 | 不可 | 不可 |
| `#[move]` を付けた `M`、`M` を格納するstruct・enum・`Box<M>` | 不可 | 不可 | 不可 |
| `[M; 1]`、`(M, i32)` | 型の形成を拒否 | 型の形成を拒否 | 型の形成を拒否 |

比較の受理範囲は `BinaryKind::accepts` の規則に一致した。等値比較は数値・`bool`・`str`、順序比較は数値を受け入れる。構造体などの比較は、フィールドがすべて整数でも拒否される。structのフィールドやenumのペイロードにmove型を含む場合は、型全体がmove型になる。`Tag<M>` は `M` の値を格納しないためコピーできる。 [比較の型規則](../../../src/semantic/typing.rs#L1760)・[move型の判定](../../../src/semantic/moves.rs#L132)・[型引数付きstructとenum](../../../docs/GENERIC_TYPES.md#copymove観察とdefer)

- `char` を型として書くと ``undefined type name `char` ``、`'a'` は引用符の字句エラーになった。`char` という組み込み型はない。 [組み込み型](../../../src/semantic.rs#L3437)
- `&i32`、`&mut i32`、`&[i32]`、`fn() -> i32`、`Unit` は、境界のない汎用関数でも型引数として拒否された。`&i32` の仮引数からは `i32` を読み出して何度でも使え、`&M` から `M` を値で持ち出すと `cannot move a value through a reference parameter` になる。参照仮引数同士を `x < y` と書いたプローブでは、参照先の `i32` が比較された。
- 生成Cでは、`str` は長さとバイト列を調べる既存の関数を直接呼び、`!=` はその結果を反転する。数値の比較にはCの比較演算子が出力された。文字列について、同じバイト列、長さの違い、同じ長さでのバイトの違いを実行確認した。 [比較のC出力](../../../src/codegen.rs#L1735)・[文字列の比較](../../../docs/LANGUAGE_SPEC.md#文字列)
- 浮動小数の実行プローブでは、有限値の乗算で正の無限大を作り、そこから同じ無限大を引いて NaN を作った。GCC で実行し、`f32`・`f64` のどちらも、NaN を含む `==` と4種類の順序比較が偽、`!=` が真になることを確認した。正負のゼロは等しく、正の無限大は元の有限値より大きかった。

## 汎用関数でコピーの保証が必要な箇所

| 現行の宣言を使ったプローブ | 診断 |
| --- | --- |
| `T` の値を2回渡す | `use of moved value` |
| `[T; 1]` の要素を値で返す | `cannot move an element out of an array` |
| `[T; 1]` の可変ローカルの要素を置き換える | `cannot replace a move array element` |
| `&T` の参照先を値で返す | `cannot move a value through a reference parameter` |
| `&mut T` の参照先全体を置き換える | `cannot replace a move value through a reference parameter` |
| 観察matchで `E<T>` のペイロードを値として束縛する | ``cannot bind a move payload in an observed `match`; use `_` to ignore it`` |
| `T: Score` の `&T` から `Self` を取る `score()` を呼ぶ | `cannot move a value through a reference parameter` |
| `T` 同士を `==`・`<` で比較する | 演算子が `T` を受け付けないという診断 |

`i32` で配列要素の置き換え、可変参照先全体の置き換え、`&i32` と `&mut i32` をレシーバにした値渡しの `score()` を行う版は、生成Cをビルドして終了値42を確認した。要件案では、同じ操作に必要な保証を汎用関数の宣言で与えられるようにする。 [汎用関数の本体で使える操作](../../../docs/GENERIC_FUNCTIONS.md#本体で使える操作)・[method-syntax 要件3](../method-syntax/requirements.md#requirement-3-レシーバの渡し方)

## 同名のトレイトと具体化時の診断

`trait Copy { fn score(x: Self) -> i32; }` と `impl Copy for i32` を宣言し、`T: Copy` の本体で `x.score()` を呼ぶ現行プログラムを実行した。終了値は42だった。`Copy` を予約名にするとこのプログラムを拒否することになるため、要件案では既存のトレイト解決を優先する。公開署名で同じモジュールの非公開トレイトを参照したときも、既存の公開範囲の診断を使う。修飾名 `module.Copy` も既存のトレイトとして解決する。同じ名前のstructなどは引き続き宣言できる。例えば、トレイトがなく `struct Copy` だけがあるとき、現行の `T: Copy` は `` `Copy` is not a trait`` になる。要件案では、この境界が組み込みの `Copy` に解決される。 [トレイト名の解決](../../../src/semantic/traits.rs#L390)・[trait-bounds 要件4](../trait-bounds/requirements.md#requirement-4-境界とトレイト関数の呼び出し)

型引数の具体化に依存する失敗は、`Score` を `[i32; 1]` にだけ実装し、`middle<T>` から `leaf::<[T; 1]>()` を呼ぶ例で確認した。`middle::<bool>` の具体化では、`leaf` の呼び出し箇所に1件の診断が出た。本文は `[bool; 1]` と `Score` を示し、`in middle::<bool>, requested at …` が付いた。要件案ではこの形式を組み込み境界にも使う。 [trait-bounds 要件5](../trait-bounds/requirements.md#requirement-5-具体化と静的な解決)

## Introduction の実行確認

[要件書の例](requirements.md#introduction)をそのまま入力すると、現行コンパイラは ``undefined trait `Copy` `` と ``undefined trait `Ord` ``、`T` に対する比較の診断を出し、終了コード1でCを出力しなかった。

`select` の型仮引数と呼び出しの型引数を外し、署名を `fn select(scores: [i32; 2], minimum: &i32) -> i32` とした版を実行した。本体と入力は要件書の例と同じである。Cytlus と GCC はともに終了コード0、生成した実行ファイルは42を返した。期待値は、42が40以上で0と異なるので最初の要素を返す、という入力と分岐から求めた。

```cytlus
fn select(scores: [i32; 2], minimum: &i32) -> i32 {
    let first = scores[0];
    let second = scores[1];
    if first >= minimum && first != second {
        return first;
    }
    return second;
}

fn main() -> i32 {
    let minimum: i32 = 40;
    return select([42, 0], &minimum);
}
```

```powershell
python target/probe/bb/run_examples.py
```

対象は `spec/builtin-bounds` の `61b590ae6ca40a9a3d5b04c12a0affe8f99c8c06`。既存の `target/debug/cytlusc.exe` と、指定された `/c/msys64/ucrt64/bin` の GCC 16.2.0 を使用した。実行プローブのCビルドは `-std=c11 -O2 -Wall -Wextra -Werror -pedantic-errors` で行った。この結果は現行の具体型の処理を確認したもので、組み込み境界の検査と単相化は実装後の検証項目である。型別の入力と結果は `target/probe/bb/` の `matrix.py`・`matrix.log`、実行確認は `run_examples.py`・`examples.log` にある。
