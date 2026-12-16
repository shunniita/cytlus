# Requirements Document

## Project Description (Input)
Cytlus でプログラムを書く利用者は、名前と数値を並べて表示するだけでも、現在の `io.print` では値ごとに呼び出しを分ける必要がある。複数の値を書式に従って一度に標準出力へ送ったり、整形した結果を手元のバッファへ書いたりする同梱関数はまだない。

[v0.2 の標準入出力計画](../../steering/roadmap.md)の第5項として、同梱モジュール `io` に `printf` と `sprintf` を追加する。C のラッパーやヒープ確保を必要とせず、可変個の引数と書式の対応をコンパイル時に検査する。`sprintf` は呼び出し側のバッファに書き、収まらない場合は `Result` で失敗を返す。freestanding では引き続き同梱の `io` を提供しない。

初版の対象（2026-12-17 利用者確認）

- 可変個の引数を受け付けるのは `io.printf("%s=%d", name, n)` と `io.sprintf(buf, ...)` の2関数に限る。利用者定義の可変長引数関数は含めない。
- 書式は文字列リテラルに限り、引数の型と個数をコンパイル時に検査する。
- 整数、文字列、`%%`、フラグ、固定の幅と精度、浮動小数点の `%f`・`%e`・`%g` 系を扱う。

## Requirements
<!-- Will be generated in /kiro-spec-requirements phase -->
