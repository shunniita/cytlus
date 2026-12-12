# Requirements Document

## Project Description (Input)
**誰が困っているか**: Cytlusでプログラムを書く利用者。

**現状**: v0.1.0 には文字を出力する手段がない。`examples/hello.cyt` は結果を終了コードで返すだけで、画面へ書くにはC側にラッパー関数を書いて `extern "C"` で呼ぶ必要がある。

**何を変えるか**: 同梱モジュール `io`（`import io;`）に、標準出力と標準エラーへ値を書き出す簡単な関数を追加する。v0.2 計画（`.kiro/steering/roadmap.md` の「v0.2 標準入出力」）の1番目の仕様。

- `str`・`&[u8]`・整数・`bool` などを、利用者が文字列へ変換せずにそのまま渡せる。変換は関数側が行う
- 1回の呼び出しで渡す値は1つ。複数を並べるときは後続の `printf` を使う
- 出力用の trait を用意する。利用者の struct・enum もそれを実装すれば渡せる
- trap で停止するときも、成功を返した出力は失わない
- 浮動小数点は後続の `io-print-float` が扱う
- 前提: `generic-type-argument-inference`（`io.print(42)` と書ける）と `unit-type-arguments`（`Result<Unit, E>` を返せる）
- 改行付きの出力とflushを含む
- 書き込みの失敗は `Result` で返す
- freestanding 出力には `io` を含めない。使うと、存在しないモジュール・関数としてエラーにする
- 書式付きの出力（`printf`・`sprintf`）は後続の `io-printf`、入力は `io-input` が扱う

## Requirements
<!-- Will be generated in /kiro-spec-requirements phase -->
