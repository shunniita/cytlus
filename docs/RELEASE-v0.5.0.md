# Cytlus v0.5.0

C のプログラムから、バッファと、結果を書き込む変数を Cytlus の関数へ渡せるようになりました。同じ値の配列と、`std.Result`・`std.Option` の値も短く書けます。v0.4.0 で小さな実用プログラムを2本書き、実際に困った点を直した版です。

次の例は、この3つをすべて使います。

<!-- export-buffers-example: release -->
```cytlus
#[repr(C)]
struct Stats { count: i32, highest: i32 }

enum SampleError { Empty, TooMany(i64) }

fn usable(samples: &[i32]) -> std.Result<i32, SampleError> {
    if samples.len == 0 { return std.Result::Err(SampleError::Empty()); }
    if samples.len > 16 { return std.Result::Err(SampleError::TooMany(samples.len)); }
    return std.Result::Ok(samples.len as i32);
}

#[export]
fn summarize(samples: &[i32], #[length_of(samples)] n: size_t, out: &mut Stats) -> bool {
    let std.Result::Ok(count) = usable(&samples) else { return false; };
    out = Stats { count: count, highest: samples[0] };
    for x in samples {
        if x > out.highest { out.highest = x; }
    }
    return true;
}

fn main() -> i32 {
    let mut samples: [i32; 8] = [0; 8];
    samples[3] = 41;
    let mut stats = Stats { count: 0, highest: 0 };
    if !summarize(&samples, &mut stats) { return 1; }
    return stats.count + stats.highest;
}
```

終了コードは49です。要素数の8と、最大値の41を足しています。Cytlus から呼ぶときは、長さの `n` を書きません。`--emit-header` を付けると、C から呼ぶための宣言が生成されます。

<!-- export-buffers-example: release-declaration -->
```c
bool summarize(const int32_t *samples, size_t n, Stats *out);
```

## C からバッファと参照を受け取る

- `#[export]` 関数の仮引数に、外部 C 関数と同じ書き方で、スライスと参照を宣言できます。スライスの要素は固定幅整数と `c_char`、参照先は固定幅整数・C の整数型・`#[repr(C)]` 構造体・不透明型です。
- `str`、コールバック、不透明型の所有値は受け取れません。C の文字列は `&[u8]` か `&[c_char]` で受け取ります。スライスと参照は、戻り値には使えません。
- 参照や、長さが0でないスライスに `NULL` を渡した場合と、長さが負か大きすぎる場合は、関数の処理が始まる前に停止します。長さが0なら、`NULL` でも空のスライスとして受け取ります。
- C から結果を受け取る変数を渡すときは、関数が値を読む前に書き込むなら、初期化しなくて構いません。上の `summarize` が `false` を返したときは何も書き込まれていないので、C 側で読んではいけません。
- ポインターの先に有効な要素があること、`&mut` で受け取る領域全体がほかの引数の領域と重ならないことなどは、C 側で守る必要があります。
- freestanding では、このような関数があると、`cytlus_trap_handler` の定義がいつも必要です。

[使い方と C 側で守る条件](https://github.com/shunniita/cytlus/blob/v0.5.0/docs/LANGUAGE_SPEC.md#cからバッファと参照を受け取る)

## 同じ値の配列

- `[値; 長さ]` で、同じ値を並べた配列を作れます。`[[0; 3]; 2]` のように入れ子にもできます。値は、長さによらず1回だけ計算します。
- 長さには、配列型の長さと同じ1以上の定数式を書けます。要素の型は、コピーできると分かるものに限ります。
- `[1, 2, 3]` と同じく、配列の型が決まる場所で使えます。型注釈のない `let a = [0; 4];` は拒否します。
- `[1, 2, 3,]` のように、要素を並べる配列リテラルの最後にカンマを書けます。`[値; 長さ]` の長さの後には書けません。

[同じ値の配列を作る](https://github.com/shunniita/cytlus/blob/v0.5.0/docs/LANGUAGE_SPEC.md#同じ値の配列を作る)

## 構築子の型引数の省略

- 型が決まっている場所では、`std.Result::<i32, SampleError>::Ok(x)` を `std.Result::Ok(x)` と書けます。`return` の値、型注釈のある `let`、代入、関数の実引数、構造体のフィールドなどで使えます。自分で定義した型引数付きの列挙型でも同じです。
- 型が決まらない `let x = std.Option::Some(1);` は、これまでどおり拒否します。診断が、どこに型を書けばよいかを示します。
- 省略した構築子から、汎用関数の型引数は決めません。ほかの実引数や、呼び出しで明示した型引数から決まれば使えます。

[構築での型引数の省略](https://github.com/shunniita/cytlus/blob/v0.5.0/docs/GENERIC_TYPES.md#構築での型引数の省略)

## v0.4 からの移行

書き換えが必要な変更はありません。型引数を明示した今までの書き方も、そのまま使えます。

[標準ライブラリ](https://github.com/shunniita/cytlus/blob/v0.5.0/docs/STD.md) · [v0.4.0 からの変更](https://github.com/shunniita/cytlus/compare/v0.4.0...v0.5.0) · [MIT ライセンス](https://github.com/shunniita/cytlus/blob/v0.5.0/LICENSE)
