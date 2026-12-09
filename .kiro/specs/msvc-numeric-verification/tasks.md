# 実装タスク

- [x] 1. x64 MSVC の環境解決を共有する
  - [x] 1.1 e2e から環境解決を抽出し、未インストールと設定失敗を区別する。通常シェルと x86 開発シェルから x64 で e2e 全ケースが通ることを確認する。
  - _Boundary:_ `tests/test_support/MsvcEnvironment.psm1`、`tests/e2e/run_e2e.ps1`
  - _Requirements:_ 2.2、2.3

- [x] 2. 算術の MSVC 実行に対応する
  - [x] 2.1 C11 の最適化なしとありで、正の行数と全行の成功を確認する。GCC・Clang の既定実行も確認する。
  - _Depends:_ 1
  - _Boundary:_ `tests/arith/run_arith.ps1`
  - _Requirements:_ 1.1、1.2、1.4

- [x] 3. 浮動小数点の下位ランナーを MSVC に対応させる
  - [x] 3.1 数値、停止、リテラルを C11 の最適化なしとありで実行し、既存オラクルの全観測を照合する。
  - [x] 3.2 括弧ケースを同じ2構成で実行し、既存の期待結果を照合する。
  - _Depends:_ 1
  - _Boundary:_ `tests/float/run_numeric.ps1`、`tests/float/run_stop.ps1`、`tests/float/run_literals.ps1`、`tests/parentheses/run_parentheses.ps1`
  - _Requirements:_ 1.1、1.3、1.4

- [x] 4. 浮動小数点の MSVC 実行を集計する
  - [x] 4.1 下位ランナーと Unit の結果を2構成で集計し、失敗と未実行が成功にならないことを確認する。既定のリリース認定候補の経路も確認する。
  - _Depends:_ 3
  - _Boundary:_ `tests/float/run_float.ps1`
  - _Requirements:_ 1.1、1.3、1.4

- [x] 5. 標準検証と Windows CI に組み込む
  - [x] 5.1 標準検証で算術と浮動小数点の MSVC 結果が報告されることと、MSVC 不在時は未実行になることを確認する。
  - [x] 5.2 Windows CI で算術と浮動小数点が実行され、失敗または未実行ならチェックが失敗することを確認する。
  - _Depends:_ 2、4
  - _Boundary:_ `tests/run_compact.ps1`、`tests/test_output_contract.ps1`、`.github/workflows/ci.yml`
  - _Requirements:_ 2.1、2.2、2.3
