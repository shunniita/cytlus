# Cytlus v0.3.0

UTF-8 の文字列を1文字ずつ読み、必要な部分をコピーせずに借りたり、新しい文字列に追加したりできるようになりました。たとえば `"AあB"` の長さは5バイトですが、`for c in s` は3回繰り返します。`s[1..4]` で借りられるのは「あ」の3バイトです。

## 言語と標準ライブラリ

- `char` は Unicode スカラー値を1つ表します。`'あ'` のような文字リテラル、比較、`match`、`std.char_from_u32`、`io.printf` の `%c` が使えます。
- `if let t = s[a..b]` は両端が文字の境界にあるかを、`strview::from_utf8(&buf)` はバイト列が正しい UTF-8 かを検査します。成功した分岐では `strview` として読み取れます。文字列の順序比較は UTF-8 のバイト辞書順です。
- `alloc.fixed` は固定領域からメモリを確保します。hosted では `alloc.heap` も選べます。freestanding でも固定領域で文字列を組み立てられます。
- `string.String` には `string.push` で文字列を、`string.push_char` で1文字を追加できます。確保に失敗しても元の内容・長さ・容量は変わりません。使い終えたら作成時と同じ確保元へ `string.free` で返します。[作成から解放までの例](https://github.com/shunniita/cytlus/blob/v0.3.0/docs/LANGUAGE_SPEC.md#所有文字列)
- hosted では `io.parse_f32` と `io.parse_f64` でバイト列を浮動小数点数に変換できます。末尾の NUL は不要で、ロケールに左右されません。

## v0.2 からの移行

### C から呼ぶ関数

公開の `main` と `#[export]` を付けた関数を除き、Cytlus で定義した関数は生成 C で内部リンケージ（`static`）になります。到達しない関数はルートモジュールでも出力されません。別の C ファイルから呼び出す関数には `#[export]` を付け、`--emit-header` で生成した宣言を使ってください。[移行手順](https://github.com/shunniita/cytlus/blob/v0.3.0/docs/LANGUAGE_SPEC.md#内部リンケージへの移行)

### 宣言名

`char` と `strview` は予約された型名です。変数や関数に使っていた場合は改名してください。`strview` は引き続きフィールド名に使えます。

### 文字列の負の添字

`str`・`strview`・`string.String` の1バイト添字で、整数リテラル、単項の `-`、括弧だけで表された負の値をコンパイル時に拒否します。hosted・freestanding の両方に適用します。v0.2 の `str` では実行時に停止していた `s[-1]` も、v0.3 ではコンパイルエラーになります。

`s[-(1)]`、`s[(-1)]`、`s[-1i64]`、`s[-(-(-1))]` も拒否します。値が -1 の場合の診断は次のとおりです。

```text
error: string index `-1` cannot be negative
```

`s[-0]` と `s[-(-1)]` は受理し、実行時に範囲を検査します。`s[0 - 1]` や変数を使う `s[i]` もコンパイル時には受理し、実行時に負値または長さ以上なら範囲外を読む前に停止します。二項演算や変数の定数評価は広げません。

既存の `s[-1]` を停止検査に使っていた場合は、実行時に負値を持つ変数を渡す検査に移行してください。部分文字列の `s[-1..0]` は失敗ブロック、`&s.bytes[-1..0]` は従来のコンパイル時診断となります。配列・スライス・ブロックの添字の規則は変わりません。

実行できる例と判定の一覧は[言語仕様](https://github.com/shunniita/cytlus/blob/v0.3.0/docs/LANGUAGE_SPEC.md#文字列の負の添字v03)を参照してください。

## コンパイラの修正

名前付き定数を使う関数でも所有権の移動を検査し、範囲の端点や比較の右辺で使用中の値を移動するコードを拒否します。不正な定数式の診断中にコンパイラが異常終了する問題も修正しました。

[標準ライブラリ](https://github.com/shunniita/cytlus/blob/v0.3.0/docs/STD.md) · [v0.2.0 からの変更](https://github.com/shunniita/cytlus/compare/v0.2.0...v0.3.0) · [MIT ライセンス](https://github.com/shunniita/cytlus/blob/v0.3.0/LICENSE)
