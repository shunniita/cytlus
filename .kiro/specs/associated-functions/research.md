# Research: associated-functions

## Summary

`spec/associated-functions` の調査時点の HEAD は `0582f2fae2df50e94b453ce927086d46b4339ab4`。`method-syntax` と `trait-bounds` は実装完了と記録されている。[method-syntax の進捗](../method-syntax/spec.json)・[trait-bounds の進捗](../trait-bounds/spec.json)

実測には既存の `target/debug/cytlusc.exe` を使った。SHA-256 は `078212f51adec3a682d2e3b127d1353a4b78573aeb6f6bd8f57794846b74aeba`。再ビルドは行っていないため、このハッシュが実行したバイナリを識別する。入力、生成C、標準エラーを `target/probe/af/` に置いた。hosted と `--freestanding` で同じ拒否結果を得た。拒否した試験のコンパイラ終了値は1で、標準出力は空だった。

## Research Log

### 型の関数の宣言とパスの診断

表の診断は CLI の `error:` 接頭辞を省略した。複数の診断は表示順に記した。

| 試験 | 現行版の診断と範囲 |
| --- | --- |
| `Point::new()`。同名の型の関数なし | `` `Point` is a struct, not an enum ``。範囲は `Point`。 |
| `Point::new(missing)`。同名の型の関数なし | 先に `` `Point` is a struct, not an enum ``（`Point`）、次に `` undefined variable `missing` ``（`missing`）。 |
| `support.Point::new()`。直接importした公開構造体に同名関数なし | `` `Point` is a struct, not an enum ``。範囲は `support.Point` 全体。 |
| `support.Point::new()`。直接importしたモジュールの非公開構造体 | `` struct `Point` is not public in module `support` ``。範囲は `support.Point` 全体。 |
| `support.Point::new()`。`support` は間接importのみ、または未import | `` unknown module `support` ``。範囲は `support`。 |
| `Missing::new()`。未定義型 | `` undefined type name `Missing` ``。範囲は `Missing`。 |
| `Point::coordinate(&p)`。`impl Point` に `coordinate(point: &Self)` がある | 先に `` `Point` is a struct, not an enum ``（`Point`）、次に `references are only allowed as call arguments`（`&`）。 |
| `point.coordinate()`。直接importした公開構造体の非公開メソッド | `` function `coordinate` is not public in module `support` ``。範囲は `coordinate`。 |
| `Self::coordinate(p)`。型の `impl` 内で、対象型に同名関数あり | `` `Self` can only be used as a type here ``。範囲は `Self`。トレイトの `impl` から同じ型の関数を指す場合にも同じ診断が出る。 |
| `Self::new()`。`impl` の外で、`Self` という型宣言なし | `` undefined type name `Self` ``。実名が `Self` の列挙型を宣言した場合、`Self::V(42)` と対応するパターンは現行版でも受理される。 |
| `impl Point` の `fn new()`、`fn new(x: i32)`、`fn new(x: i32, p: &Self)` | いずれも `` type function requires a first parameter of type `Self`, `&Self`, or `&mut Self` ``。範囲は `new`。呼び出しのない宣言でも出る。 |
| `Box::<i32>::new()`。`Box<T>` は構造体 | `` `Box` is a struct, not an enum ``。 |
| 境界付きの型仮引数に対する `T::new()` | `` cannot construct opaque type parameter `T` ``。 |
| `const X: i32 = Point::new();` | `expression is not allowed in a constant context`。 |

`Build::<Point>::new(42)` でレシーバのないトレイト関数を呼ぶ既存プログラムは、両プロファイルの生成Cを GCC で実行して終了値42を確認した。同じトレイト実装を持っていても、`Point::new(42)` は構造体に対する列挙子の診断になり、型引数を省いた `Build::new(42)` は `trait function call requires exactly one type argument` になる。新しいパス呼び出しは型の `impl` に定義した関数を対象とし、このトレイトの呼び出し方を維持する。

型の `impl` に書いた `fn coordinate(point: &Point)` とそのドット呼び出しを、現行版は両プロファイルで受理した。利用ガイドは対象型名で書けると説明している。言語仕様の第1引数の説明には `Self`、`&Self`、`&mut Self` の形が挙がっており、対象型名の表記が抜けている。要件1.2では対象型名で書いたレシーバも明示した。[利用ガイド](../../../docs/TRAITS.md#型の関数とメソッド)・[言語仕様](../../../docs/LANGUAGE_SPEC.md#型の関数とメソッド)

### 列挙子とパターン

- 公開列挙型の `support.E::V(42)` とパターン `support.E::V(n)` は現行版で受理され、両プロファイルで終了値42だった。列挙子も型の関数もない `E::f()` と `support.E::f()` は、ともに `` enum `E` has no variant `f` `` を `f` に出す。型の `impl` に `f` があっても、`let E::f() = E::V(42);` はパターンとして同じ診断になる。
- `V(i32)` に対する `E::V()` は `` `E::V` takes 1 argument(s) but 0 were supplied `` を `V` に出す。ペイロードのない `V` は `E::V()` で構築できる。`E::V;` は `` expected `(` after the variant name, found `;` `` になる。
- 現行版では次のプログラムが受理され、両プロファイルで終了値42だった。要件3.1の導入後は宣言の `V` に衝突の診断を1件出す。型のパス呼び出しを使わない既存ソースにも及ぶ互換性の例外である。同名の関数をトレイトの `impl` に定義して `Build::<E>::V(42)` で呼ぶ別の試験は、両プロファイルで終了値42だった。そちらは要件3.1の対象外である。

```cytlus
enum E { V(i32) }
impl E { fn V(e: Self) -> i32 { let E::V(n) = e; return n; } }
fn main() -> i32 { let e = E::V(21); let E::V(n) = e; return n + e.V(); }
```

### 導入例の終了値

要件書の導入例をそのままコンパイラに渡すと、5行目の `Self::new(0)` の `Self` に `` `Self` can only be used as a type here `` を出して停止した。新構文での生成Cと実行結果は未確認である。[要件書](requirements.md)

終了値を確かめる試験では、`Point::new` と `Self::new` を `point_new` に、`Point::origin` を `point_origin` に、`Point::coordinate(&p)` を同じ共有借用を行う `p.coordinate()` に置き換えた。次の入力から生成したCを `/c/msys64/ucrt64/bin/gcc`（Windows パス `C:/msys64/ucrt64/bin/gcc.exe`、GCC 16.2.0）でコンパイルして実行した。hosted と freestanding のどちらもCコンパイルは警告なしで成功し、プログラムの終了値は42だった。

```cytlus
struct Point { x: i32 }

fn point_new(x: i32) -> Point { return Point { x: x }; }
fn point_origin() -> Point { return point_new(0); }

impl Point {
    fn coordinate(point: &Self) -> i32 { return point.x; }
}

fn main() -> i32 {
    let p = point_new(42);
    let origin = point_origin();
    return p.coordinate() - origin.coordinate();
}
```

入力の保存先は `target/probe/af/intro_control/main.cyt`。Cytlus コンパイラの標準出力をプロファイルごとに `hosted.c` と `freestanding.c` に保存した。GCC の共通フラグは `-std=c11 -Wall -Wextra -Werror -pedantic-errors`。freestanding はさらに `-ffreestanding -fno-builtin -c` でオブジェクトを作り、テスト用のハンドラとリンクした。[tests/freestanding/handler.c](../../../tests/freestanding/handler.c)

## Requirements Decisions

- レシーバのない同名関数はドット呼び出しの候補に含めない。使用できるトレイトのメソッドや、同名フィールドに対する既存の診断に進む。第2引数以降に対象型を取る関数も、レシーバを持たない。[method-syntax の宣言と探索規則](../method-syntax/requirements.md)
- `Self::f(args)` は型またはトレイトの `impl` 内で、実装対象の型自身の `impl` にある関数を指す。トレイトの関数を指定する既存の構文は `TRAIT::<TYPE>::f(args)`。一致する型の関数がない場合は、従来の `Self` の位置診断を維持する。[trait-bounds のパス呼び出し](../trait-bounds/requirements.md)
- 一致する関数がない既存のパスは、列挙子としての診断をそのまま維持する。一致する関数がある場合は、その関数の公開性と引数を検査する。型の `impl` にレシーバを必須とする診断は、今回受理する宣言では取り除く。
- 利用ガイドと言語仕様は現行のレシーバ必須規則を記載している。ガイドの「未対応の構文と機能」にも、関連関数と型のパス呼び出しが掲載されている。実装時に両方を更新する。既存の検証スクリプトは、ガイドの例について終了値または診断の文言と順序を照合し、位置の記載があれば位置も照合する。[利用ガイド](../../../docs/TRAITS.md#型の関数とメソッド)・[言語仕様](../../../docs/LANGUAGE_SPEC.md#型の関数とメソッド)・[文書例の検証](../../../tests/traits/docs.py)
