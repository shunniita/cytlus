# Implementation Plan

前提: PR #122（負の定数の綴り）が main に入っていること。

- [x] 1. 生成 C から MSVC の警告をなくす
- [x] 1.1 (P) 境界検査付き添字の退避一時変数を `u64` で宣言する
  - 境界検査付きの `AccessIndex` 退避だけ型を `u64` にし、境界検査なしの退避は添字式の型のまま残す
  - `src/codegen/tests.rs` に、境界検査付き添字の退避が `u64` で宣言されることのテストを加える
  - 完了状態: `eo_read_order`・`eo_place_order` の生成 C を `cl /W3` でコンパイルして C4244 が0件。`cargo test` が通る
  - _Boundary: src/semantic/evaluation.rs, src/codegen/tests.rs_
  - _Requirements: 2.2_
- [x] 1.2 (P) MSVC の C4101 をランナーの引数で外す
  - 生成 C は変えず、e2e ランナーが MSVC に `/wd4101` を渡す（生成 C 全体を変えると、凍結した基準と標準ライブラリの観測が一致しなくなるため。2026-12-04 改訂）
  - 完了状態: `63_expression_parentheses`・`empty_structs` が MSVC の e2e で合格する
  - _Boundary: tests/e2e/run_e2e.ps1_
  - _Requirements: 2.1, 2.2_
- [x] 1.3 snapshot を更新し、gcc・clang の結果が変わらないことを確かめる
  - `run_snapshot.ps1 -Update` の差分が、退避の型と、それに伴う一時変数の番号の入れ替えだけであることを確かめる（`eo_read_order.c` で添字と値の一時変数の番号が入れ替わる。宣言の型と参照は対応し、評価順と値は変わらない。gcc・clang・MSVC の e2e で同じ終了値を確かめた）
  - 添字の退避が `u64` になったことに合わせ、`tests/evaluation_order.rs` と `src/cnames.rs` のテストの期待値と枠の共有の例を更新する
  - 完了状態: 標準検証の全段が通る
  - _Depends: 1.1, 1.2_
  - _Requirements: 2.3_

- [x] 2. e2e ランナーを MSVC に対応させる
- [x] 2.1 系統の確認と MSVC 開発者環境の取り込みを加える
  - `compiler_family.c.in` に `_MSC_VER` → `msvc` の分岐を `__clang__` の前に足す
  - `run_e2e.ps1` の `-Compiler` に `msvc` を加え、`cl` がなければ `vswhere.exe` と `vcvars64.bat` から環境を取り込む。見つからなければ終了値 2 で止める
  - `-Compiler msvc` では `-Std c11`・`-Opt O0` 以外を開始前に拒否する
  - 完了状態: `run_e2e.ps1 -Compiler msvc` が新しいシェルから系統確認を通って開始し、gcc・clang の系統確認も変わらない
  - _Requirements: 1.1_
- [x] 2.2 MSVC 形式のコンパイル・警告判定・失敗の区別を加える
  - ケースごとの中間ファイルのディレクトリで `cl /nologo /std:c11 /W3 /WX /wd4101 /utf-8 /Od` を使い、`/Fe`・`/Fo` で生成物を分ける。補助 C も渡す
  - 失敗行を「コンパイル失敗」「警告 C4xxx」「期待値と実際の値の不一致」の3種類で区別して出し、MSVC の出力を記録する
  - 完了状態: `run_e2e.ps1 -Compiler msvc` で127件すべて合格。警告を1件出す C を手元で一時的に通し、失敗行に警告番号が出ることを確かめる
  - _Depends: 1.1, 1.2, 2.1_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 3.4_

- [x] 3. 標準検証と CI に組み込む
- [x] 3.1 (P) 標準検証に `msvc-e2e` 段を加える
  - Windows かつ MSVC が見つかるときだけ実行し、それ以外は `msvc-e2e not-run (理由)` と要約に出して全体の終了値は変えない
  - 段の一覧を固定した `tests/test_output_contract.ps1` に `msvc-e2e` と not-run の扱いの検査を加える
  - 完了状態: 手元の Windows で `msvc-e2e ok total=127` が出る。契約テストで not-run の表示と終了値を確かめる
  - _Boundary: tests/run_compact.ps1, tests/test_output_contract.ps1_
  - _Depends: 2.2_
  - _Requirements: 3.1, 3.2, 3.4_
- [x] 3.2 (P) CI に `msvc-e2e` ジョブを加える
  - `windows-latest` で checkout、Rust stable、`run_e2e.ps1 -Compiler msvc` を実行する
  - 完了状態: pull request で `msvc-e2e` ジョブが走って通る
  - _Boundary: .github/workflows/ci.yml_
  - _Depends: 2.2_
  - _Requirements: 3.3, 3.4_

## 検証記録（2026-12-04）

- `run_e2e.ps1 -Compiler msvc`（VS 2022、x64）: 127件すべて合格。
- 警告の検出: prelude に一時的に `uint64_t` から `int` への代入を足したケースで、`FAIL zz_warn_probe (msvc 警告 C4244)` と表示されることを確かめ、元に戻した。
- Codex の敵対的レビュー（NEEDS_FIX）への対応:
  - 警告の見逃し: MSVC は終了値によらず出力の警告を調べる。`/WX` を外して警告を出したケースで、コンパイルが終了値 0 でも `FAIL (msvc 警告 C4244)` になることを確かめた。あわせて、引数を黙って足す環境変数 `CL`・`_CL_` をこのレーンでは消す。
  - x86 の `cl` と未初期化の環境: 標準ヘッダを読む x64 向けの最小コンパイル（`tests/test_support/msvc_x64_probe.c`）が通るまで x64 の開発者環境を取り込み直す。x86 の開発者シェル、`INCLUDE`・`LIB` を外したシェル、`_CL_=/WX-` のシェルの3つから開始し、いずれも x64 で合格することを確かめた。
- 標準検証と CI の結果は PR に記録する。
