# Requirements Document

## Project Description (Input)
Cytlus で対話型のプログラムやコマンドラインツールを書く利用者は、同梱の `io` で標準出力と標準エラーに書き込める。標準入力を読む同梱関数はまだなく、入力をそのまま返す echo や、入力された整数の合計を表示するプログラムを Cytlus だけで完結できない。

[v0.2 の標準入出力計画](../../steering/roadmap.md)の第6項として、`import io;` で標準入力を扱えるようにする。C のラッパーやヒープ確保を必要とせず、呼び出し側が渡す `&mut [u8]` に読み込む。読み取ったバイト数と入力の終わり（EOF）を把握でき、行単位でも読めるようにする。読み取ったバイト列から整数への変換も扱う。

失敗は `Result` で返し、既存の `?` と `errdefer` で処理できるようにする。freestanding では引き続き同梱の `io` を提供しない。

## Requirements
<!-- Will be generated in /kiro-spec-requirements phase -->
