# Requirements Document

## Project Description (Input)
**誰が困っているか**: Cytlusでプログラムを書く利用者。

**現状**: `io-print` で整数・`bool`・`str`・`&[u8]` と `Print` を実装した型は出力できるようになったが、`f32`・`f64` は `Print` を実装しておらず、`io.print(1.5)` は型の診断になる。浮動小数点の値を表示するには、C側にラッパー関数を書いて `extern "C"` で呼ぶ必要がある。

**何を変えるか**: 同梱モジュール `io` の `Print` を `f32`・`f64` に実装し、既存の出力関数（`io.print`・`io.println`・`io.eprint` など）にそのまま渡せるようにする。v0.2 計画（`.kiro/steering/roadmap.md` の「v0.2 標準入出力」）の4番目の仕様。

- 出力は、読み戻すと同じ値になる最短の10進表記とする（2026-12-12 に決定）
- 出力先・改行・flush・失敗の扱い・trap 後の出力の残り方は `io-print` の規則に従う
- freestanding 出力には `io` を含めない規則も `io-print` と同じ
- 書式付きの出力（桁数指定など）は後続の `io-printf` が扱う

## Requirements
<!-- Will be generated in /kiro-spec-requirements phase -->
