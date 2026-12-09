# Implementation Plan

- [x] 1. 同梱 `std` に `abs` を追加し、統合テストを書く
  - 設計の本体を `src/stdlib/std.cyt` に加え、`tests/std_abs.rs` で値・停止・境界診断・未使用時を確かめる。
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 1.6_
  - _Boundary: src/stdlib/std.cyt, tests/std_abs.rs_
- [x] 2. 文書と steering を更新し、標準検証を通す
  - `docs/STD.md` に値の規則と相対誤差の例を載せ、文書検査と std-core の実行行列を通す。roadmap に項目を加える。`cargo test`・`clippy`・`run_compact.ps1` を通す。
  - _Requirements: 2.1, 1.6_
  - _Depends: 1_
