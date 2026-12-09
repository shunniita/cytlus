# checked_subとchecked_negの受入検証

要件の番号は[要件本文](requirements.md)に対応する。公開Rust APIの入力、生成Cの入力、固定値とtraceを検証の入口とする。[Rustテスト](../../../tests/checked_subtraction_negation.rs)・[専用matrix](../../../tests/checked_subtraction_negation/matrix.cyt)・[固定値とtrace](../../../tests/checked_subtraction_negation/cases.csv)

| 要件 | 確認した動作と証拠 |
|---|---|
| 1.1 | 同梱 `std` を直接読み込み、減算の8型それぞれで同じ整数型の標準 `Option` を使う。[1.1](verification/task-1.1.md)・[2.2](verification/task-2.2.md) |
| 1.2 | 同梱版から符号付き4型の反転を使う。符号なしは型の位置を診断する。[1.2](verification/task-1.2.md)・[2.2](verification/task-2.2.md) |
| 1.3 | 直接importなし、間接import、同形のローカル `std.cyt` では両名の位置を診断し、C出力は空。[1.2](verification/task-1.2.md)・[3.1](verification/task-3.1.md) |
| 1.4 | 既存の標準型として格納・受け渡し・matchする。同名の別宣言とは区別する。[1.1](verification/task-1.1.md)・[1.2](verification/task-1.2.md) |
| 1.5 | 名前だけを値として使う場合と修飾付き呼び出しを既存の解決規則で診断する。[1.2](verification/task-1.2.md) |
| 2.1 | 減算は確定済みの相手、要求される標準型、既定の `i32` を使い分ける。確定済み引数を期待型で変えない。[1.2](verification/task-1.2.md) |
| 2.2 | 符号反転で期待型の `i8`、無指定の `i32`、期待型から決まる符号なし型の拒否を区別する。[1.2](verification/task-1.2.md) |
| 2.3 | 引数の個数、非整数型、異なる整数型、符号なしの反転をエラー位置で検証する。[1.2](verification/task-1.2.md) |
| 2.4 | 減算の `u8` と反転の `i8` に収まらないリテラルを既存の診断で拒否する。[1.2](verification/task-1.2.md) |
| 3.1 | 全8型の減算、符号付き4型の反転、i8/u8全組合せとi8全値で結果を数学的な期待値に照合する。[2.1](verification/task-2.1.md)・[2.2](verification/task-2.2.md) |
| 3.2 | 符号付き上下限・符号なし下限・符号付き最小値の反転が `None()` になる。[2.2](verification/task-2.2.md) |
| 3.3 | 減算の左右順、各1回と単項の1回評価、結果未使用、左右・単項の停止とdeferをtraceで照合する。[2.1](verification/task-2.1.md)・[2.2](verification/task-2.2.md) |
| 3.4 | gcc/clang、4規格、2最適化、両profileの全32構成。対象演算だけの入力も同じ全構成で停止入口無しに実行する。[2.2](verification/task-2.2.md)・[3.2](verification/task-3.2.md) |
| 4.1 | 既存演算、別予約名、既存加算の診断と公開SourceMapを保持する。既存加算、標準検証、折り返しの回帰を実行する。[1.2](verification/task-1.2.md)・[3.3](verification/task-3.3.md) |
| 4.2 | 既存の標準型、加算、通常の減算、コメントと文字列、非generic入力の生成C・診断・終了値を比較する。[1.2](verification/task-1.2.md)・[3.3](verification/task-3.3.md) |
