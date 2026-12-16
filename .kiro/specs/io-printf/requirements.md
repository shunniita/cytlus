# Requirements Document

## Project Description (Input)
Cytlus でプログラムを書く利用者は、名前と数値を並べて表示するだけでも、現在の `io.print` では値ごとに呼び出しを分ける必要がある。複数の値を書式に従って一度に標準出力へ送ったり、整形した結果を手元のバッファへ書いたりする同梱関数はまだない。

[v0.2 の標準入出力計画](../../steering/roadmap.md)の第5項として、同梱モジュール `io` に `printf` と `sprintf` を追加する。C のラッパーやヒープ確保を必要とせず、可変個の引数と書式の対応をコンパイル時に検査する。`sprintf` は呼び出し側のバッファに書き、収まらない場合は `Result` で失敗を返す。freestanding では引き続き同梱の `io` を提供しない。

## Requirements
<!-- Will be generated in /kiro-spec-requirements phase -->
