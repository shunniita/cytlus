# checked_addの受入検証

要件番号は[要件本文](requirements.md)に対応する。Rustの公開APIテスト、生成Cの入力、CSVの固定値を入口とする。[Rustテスト](../../../tests/checked_addition.rs)・[専用matrix](../../../tests/checked_addition/matrix.cyt)・[固定値とtrace](../../../tests/checked_addition/cases.csv)

| 要件 | 確認した動作と証拠 |
|---|---|
| 1.1 | 同梱 `std` を各ファイルから読み込み、8整数型の加算を各 `std.Option<T>` として使う。[1.1](verification/task-1.1.md)・[2.2](verification/task-2.2.md) |
| 1.2 | 直接importの欠落、別ファイルだけのimport、同形のローカル `std.cyt` は名前位置に診断し、Cを出力しない。[1.2](verification/task-1.2.md)・[3.1](verification/task-3.1.md) |
| 1.3 | 標準型として格納、仮引数へ受け渡し、matchで値を得る。別宣言の `Option` は型エラー。[1.1](verification/task-1.1.md)・[1.2](verification/task-1.2.md) |
| 1.4 | 呼び出しなしで識別子を値として用いると、未定義変数の診断が名前位置に出る。[1.2](verification/task-1.2.md) |
| 2.1 | 確定した整数の相手側、期待される標準型、文脈なしの `i32` を区別する。別宣言と優先順位の反例も検査する。[1.2](verification/task-1.2.md) |
| 2.2 | 1個・3個の引数、`bool` と浮動小数、異なる幅の整数の診断と実引数位置を確認する。[1.2](verification/task-1.2.md) |
| 2.3 | `u8` の値域に入らないリテラルは、既存の範囲診断をリテラル位置に出す。[1.2](verification/task-1.2.md) |
| 3.1 | 各整数幅の成功値と境界値、8ビット全組合せの和を固定値または広い整数型の和と照合する。[2.1](verification/task-2.1.md)・[2.2](verification/task-2.2.md) |
| 3.2 | 符号付きの上下限超過と符号なし上限超過で `None()` を確認する。加算だけを使う入力は停止入口を要求しない。[2.2](verification/task-2.2.md) |
| 3.3 | 左右の評価順、各1回の副作用、結果未使用、左右で引数の評価が停止する場合、およびdeferのtraceを実行で照合する。[2.1](verification/task-2.1.md)・[2.2](verification/task-2.2.md) |
| 3.4 | gcc・clang、C99/C11/C17/C23、O0/O2、hosted/freestandingの全32構成を実行する。[2.2](verification/task-2.2.md)・[3.2](verification/task-3.2.md) |
| 4.1 | 通常の加算、6種の折り返しと他の予約名について、既存の標準検証と診断位置を確認する。[1.2](verification/task-1.2.md)・[3.3](verification/task-3.3.md) |
| 4.2 | 新しい呼び出しを含まない同梱題材、ローカルmodule、非generic入力の生成C・診断・終了値を比較する。[1.2](verification/task-1.2.md)・[3.3](verification/task-3.3.md) |
