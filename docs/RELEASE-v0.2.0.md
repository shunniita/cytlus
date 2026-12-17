# Cytlus v0.2.0

標準入力から値を読み、計算結果を表示するプログラムを Cytlus だけで書けるようになりました。[Hello world](https://github.com/shunniita/cytlus/blob/v0.2.0/examples/hello.cyt)、[UTF-8 のエコー](https://github.com/shunniita/cytlus/blob/v0.2.0/examples/echo.cyt)、[整数の合計](https://github.com/shunniita/cytlus/blob/v0.2.0/examples/sum.cyt)を試せます。

## 言語と標準ライブラリ

- ジェネリック関数の型引数を実引数から推論します。`Unit` を型引数に使え、値を `()` と書けます。
- `import io;` で標準出力と標準エラーに書き込めます。改行は環境標準、LF、CRLF から選べます。`f32` と `f64` は元の型で読み戻せる最短の10進表記になります。
- `io.printf` と `io.sprintf` は書式リテラルと引数の型・個数をコンパイル時に検査します。`sprintf` は呼び出し側のバッファが足りない場合にエラーを返します。
- `io.read` と `io.read_line` は呼び出し側のバッファを使います。空行と EOF を区別でき、改行のない最終行も処理できます。

## 利用上の注意

標準入出力には hosted 環境が必要です。`io.print_bytes` は UTF-8 を検証するため、任意のバイナリの転送には使えません。既存のコードで型引数を明示した呼び出しも引き続き使えます。

[言語仕様](https://github.com/shunniita/cytlus/blob/v0.2.0/docs/LANGUAGE_SPEC.md) · [v0.1.0 からの変更](https://github.com/shunniita/cytlus/compare/v0.1.0...v0.2.0) · [MIT ライセンス](https://github.com/shunniita/cytlus/blob/v0.2.0/LICENSE)
