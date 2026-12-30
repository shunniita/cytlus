# Cytlus v0.4.0

個数が実行時に決まるデータを、`array.Array<T>` に追加しながら扱えるようになりました。また、`&[T]` を受け取る関数を1つ書けば、長さや要素型の違う配列に使えます。

次の例は、固定長配列と、値を1つずつ追加した所有配列から、同じ関数で最大値を探します。

<!-- owned-array-example: release-largest -->
```cytlus
import alloc;
import array;

fn largest<T: Copy + Ord>(xs: &[T], least: T) -> T {
    let mut best = least;
    for x in xs {
        if x > best { best = x; }
    }
    return best;
}

fn measure(a: &mut array.Source<i32>) -> std.Result<i32, alloc.Error> {
    let mut xs = array.create(&mut a, 0)?;
    defer array.free(&mut a, xs);
    for i in 1..6 { array.push(&mut a, &mut xs, i * (6 - i))?; }
    return std.Result::<i32, alloc.Error>::Ok(largest(&xs, 0));
}

fn main() -> i32 {
    let fixed: [i32; 3] = [4, 7, 2];
    let mut a = array.fixed::<i32>(8);
    defer array.finish(a);
    return largest(&fixed, 0) * 10 + std.unwrap_or(std.ok(measure(&mut a)), 0);
}
```

終了コードは79です。固定長配列の最大値は7、追加した `5, 8, 9, 8, 5` の最大値は9です。

## 所有配列

- `import array;` で、作成・追加・取り出し・容量の確保・消去・解放ができます。要素にできるのは、固定幅整数・浮動小数点数・`bool`・`char`・`str`・`Unit` と、それらだけでできた構造体・列挙型・固定長配列です。所有配列などの move 型、タプル、`c_int` などの C の整数型は要素にできません。
- 確保元は操作ごとに引数で渡します。固定領域の `array.fixed::<T>(個数)`（個数は1以上の定数式）は hosted と freestanding の両方で、ヒープの `array.heap::<T>()` は hosted で使えます。確保元を引数で受け取る関数には、どちらも渡せます。
- 確保に失敗すると `Err` を返します。追加や容量の確保に失敗しても、元の内容・長さ・容量は変わりません。
- 自動では解放されません。作成に使った確保元と一緒に `array.free` へ渡し、最後に確保元を `array.finish` で終えます。1つの固定領域を同時に使える所有配列は1本です。
- `pop`・`clear`・`free`・`finish` は、メモリに残った要素の内容を消しません。
- `extern "C"` 関数や `#[export]` 関数とは直接受け渡しできません。外部 C 関数には、長さ付きのスライスとして渡します。

[操作と制限](https://github.com/shunniita/cytlus/blob/v0.4.0/docs/STD.md#所有配列) · [添字・スライス・走査](https://github.com/shunniita/cytlus/blob/v0.4.0/docs/LANGUAGE_SPEC.md#所有配列)

## 汎用関数のスライスと走査

- 汎用関数の仮引数に `&[T]` と `&mut [T]` を書けます。固定長配列、所有配列、`alloc.Block`、文字列のバイト列 `&s.bytes` と、それぞれの範囲を渡せます。文字列のバイト列は読み取り専用で、`&mut [T]` には渡せません。
- スライス引数を `for x in xs` で走査できます。`&[i32]` のような具体的なスライスでも使えます。
- スライスと所有配列の走査では、要素列をコピーしません。走査している間は、要素を書き換えられません。所有配列では、追加・取り出し・容量の変更・消去・解放・移動もできません。書き換えながら進むときは、`for i in 0..xs.len` と添字を使います。

[要素型によらない関数](https://github.com/shunniita/cytlus/blob/v0.4.0/docs/LANGUAGE_SPEC.md#要素型によらない関数にスライスを渡す) · [スライスの走査](https://github.com/shunniita/cytlus/blob/v0.4.0/docs/LANGUAGE_SPEC.md#スライスを走査する)

## v0.3 からの移行

書き換えが必要な変更はありません。`array` は予約語ではないので、変数や関数の名前にそのまま使えます。自分のフォルダーに `array.cyt` があれば、`import array;` は今までどおりそのファイルを読み込みます。

## コンパイラの修正

`str` や `strview` を1つ受け取る関数の呼び出しを深く入れ子にすると、Windows のデバッグビルドのコンパイラが異常終了する問題を修正しました。

[標準ライブラリ](https://github.com/shunniita/cytlus/blob/v0.4.0/docs/STD.md) · [v0.3.0 からの変更](https://github.com/shunniita/cytlus/compare/v0.3.0...v0.4.0) · [MIT ライセンス](https://github.com/shunniita/cytlus/blob/v0.4.0/LICENSE)
