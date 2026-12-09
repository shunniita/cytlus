# iterator-for 調査記録

## 調査対象

ブランチ `spec/iterator-for`、HEAD `78ef77a4081f1693f59c4cdc0637b86b3ce2caf7` を確認した。既存の `target/debug/cytlusc.exe` を使用した。実行ファイルの SHA-256 は `53c3caa4ba0ea879c3669ad3b5c2dbb2ffbcc227ba19ed0`、GCC は MSYS2 UCRT64 の 16.2.0（Rev7）。コードの確認は実ソースを読んで行った。

## 導入例

[要件書の導入例](requirements.md#introduction)を `target/probe/it/iterator-for-introduction.cyt` として実行した。現行コンパイラは `for n in counter` の `counter` で `for-each requires a fixed-length array or an integer range` を出し、終了コードは1だった。

同じプログラムの `for n in counter {` の行を次の二行に置き換え、`iterator-for-equivalent.cyt` として実行した。初期値、`next` の本体、加算とループ後の検査は導入例と同じである。

```cytlus
    while true {
        let std.Option::Some(n) = counter.next() else { break; };
```

リポジトリのルートから、Cytlus の標準出力をCファイルに保存し、次の条件でビルドした。

```powershell
cmd.exe /d /c 'target\debug\cytlusc.exe target\probe\it\iterator-for-equivalent.cyt > target\probe\it\iterator-for-equivalent.c'
& C:/msys64/ucrt64/bin/gcc.exe -std=c11 -Wall -Wextra -Werror target/probe/it/iterator-for-equivalent.c -o target/probe/it/iterator-for-equivalent.exe
& ./target/probe/it/iterator-for-equivalent.exe
$LASTEXITCODE
```

Cytlus と GCC の終了コードはともに0、生成された実行ファイルは42だった。13 + 14 + 15 = 42 であり、最後の検査で `counter.value == 16` が成り立つ。実行を確認したのは明示的な `next()` 呼び出しを使う版である。

## 現行の構文と挙動

| 確認した入力 | 結果 |
| --- | --- |
| 同一プログラム内の `2..5`、`3..=5`、固定長配列 `[4, 8, 9]` | 9 + 12 + 21 を加算し、生成Cの実行結果は42 |
| `for _ in 40..41 { return _ + 2; }` | 既存の for-each では `_` が識別子として束縛され、生成Cの実行結果は42 |
| `for (a, b) in 0..1 {}` | 拒否。既存の範囲 for-each は識別子一つを取る |
| `items: &[i32]` に対する `for n in items` | 拒否。診断は `a slice parameter cannot be used as a value` |
| 不変の `counter` に対する `counter.next()` | 拒否。診断は ``cannot create mutable reference to immutable place `counter` `` |
| `&mut Counter` 仮引数をレシーバにした `counter.next()` | 可変参照の借り直しが通る。戻り値20、呼び出し後のフィールド21に1を加え、生成Cの実行結果は42 |
| 列挙型 `Cursor` の `next(cursor: &mut Cursor)` から `std.Option<Item>` を返す明示ループ。`Item` は `#[move]` | `let`-`else` で `Some(item)` から取り出し、値引数として渡せる。生成Cの実行結果は42 |
| 導入例の明示ループから `import std;` を削除 | 拒否。最初の診断は戻り型の `std` に対する ``unknown module `std` `` |
| `outer: while true { break outer; }` | ラベルの `:` で構文エラー。現行の文法では `break;` と `continue;` が最内側のループを対象にする |

固定長配列の for-each は開始時の配列値を保存して添字順に要素を渡す。整数範囲と配列の束縛と生成Cを保つため、識別子以外の反駁不能パターンと、`_` をワイルドカードとして扱う規則は、`next` による走査に適用する。[構文解析](../../../src/parser.rs#L1409)・[既存の for-each 型検査](../../../src/semantic/range_foreach.rs#L13)・[配列の生成C](../../../src/codegen/range_foreach.rs#L18)・[パターンによる束縛](../../../docs/LANGUAGE_SPEC.md#パターンによる束縛)

現行実装は `break` と `continue` で抜けるブロックの `defer` を逆順に実行してから、最内側のループの終了位置または継続位置へ移る。所有権の検査は本体の通常終了と `continue` の経路を次の反復に合流させる。[所有権のループ検査](../../../src/semantic/moves/flow.rs#L1518)・[制御移動と生成C](../../../src/codegen.rs#L1358)

言語仕様の整数範囲の説明には「`..`と`..=`はfor-eachの反復対象にだけ使えます」とある。現行実装ではスライス実引数にも `..` を使える。スライス実引数は専用の型検査を通り、for-each の反復元は通常の値として検査される。[整数範囲](../../../docs/LANGUAGE_SPEC.md#整数範囲)・[スライス実引数の型検査](../../../src/semantic/typing.rs#L2830)

## 要件に反映した判断

可変な場所を渡すと、その場所の値を直接進める。通常の `counter.next()` と同じ可変性が必要で、`break` の後もその時点の値から再開できる。たとえば `items[index()]` を指定したときはループ開始時に一度だけ添字を決め、各呼び出しで同じ要素を借りる。借用は一回の呼び出しで終わるので、本体内や終了後の利用は通常の所有権検査に従う。関数の戻り値など、場所を持たない値にはループ内の可変な一時変数を用意し、通常の値渡しと同じコピー・移動の規則を適用する。[メソッドのレシーバ](../../../docs/TRAITS.md#値渡しと再借用)

`next` の要件は解決後の型で判定する。第1引数の `&mut Self` と `&mut Counter` は `Counter` の `impl` 内で同じ型を指す。戻り型には同梱の `std.Option` を要求する。ローカルの `std.cyt` が優先される場合があるため、列挙型と列挙子の綴りだけでは同梱型を識別できない。明示的に `std.Option` を書くモジュールには既存の import 規則を適用し、他のモジュールの公開 `next` の解決済み戻り型はループ側でそのまま利用する。[同梱モジュール](../../../src/modules.rs#L16)・[同梱列挙型の判定](../../../src/semantic.rs#L2265)
