# checked_remの受入検証

要件番号は[要件本文](requirements.md)に対応する。公開Rust API、生成Cの実行、固定値とtraceを照合した。[Rust APIのテスト](../../../tests/checked_remainder.rs)・[生成Cの入力](../../../tests/checked_remainder/matrix.cyt)・[固定値とtrace](../../../tests/checked_remainder/cases.csv)

| 要件 | 確認した動作と証拠 |
|---|---|
| 1.1 | 同梱 `std` を直接importし、8つの固定幅整数型で同じ型引数の標準 `Option` を返す。[1.1](verification/task-1.1.md)・[2.2](verification/task-2.2.md) |
| 1.2 | 直接importなし、間接import、同形のローカル `std.cyt` では名前位置を診断し、Cを出力しない。[1.2](verification/task-1.2.md)・[3.1](verification/task-3.1.md) |
| 1.3 | 標準型として格納・受け渡し・matchし、同名の別宣言は区別する。[1.1](verification/task-1.1.md)・[1.2](verification/task-1.2.md) |
| 1.4 | 名前だけの使用と修飾付き呼び出しは、既存の名前解決規則で診断する。[1.2](verification/task-1.2.md) |
| 2.1 | 確定済みの相手側、要求される標準型、既定の `i32` を使い分ける。[1.2](verification/task-1.2.md) |
| 2.2 | 引数の個数、非整数型、異なる整数型は該当位置を診断し、Cを出力しない。[1.2](verification/task-1.2.md) |
| 2.3 | 決定した整数型に収まらないリテラルは既存の値域診断で拒否する。[1.2](verification/task-1.2.md) |
| 3.1 | 8型で0方向に丸めた商に対する剰余を照合する。i8/u8各65,536組、64ビットの追加1,424件を含む。[2.1](verification/task-2.1.md)・[2.2](verification/task-2.2.md) |
| 3.2 | リテラル・定数式・実行時の0、および符号付きの最小値÷−1で `None()` を返す。[2.2](verification/task-2.2.md) |
| 3.3 | 左右順、各1回の評価、結果の破棄、左右の停止とdeferを固定のtraceで照合する。[2.1](verification/task-2.1.md)・[2.2](verification/task-2.2.md) |
| 3.4 | gccとclang、4規格、2最適化、両profileの32構成で実行した。剰余のみの入力は全構成で停止入口を要求しない。[2.2](verification/task-2.2.md)・[3.2](verification/task-3.2.md) |
| 4.1 | 通常・折り返し剰余、既存の検査付き演算と他の予約名の回帰を確認した。通常関数・通常剰余・新しい内部名の併用も確認した。[1.2](verification/task-1.2.md)・[3.3](verification/task-3.3.md) |
| 4.2 | 既存の標準型、加算、減算と符号反転、乗算、除算、非generic入力の生成Cと診断を開始版と照合した。[1.2](verification/task-1.2.md)・[3.3](verification/task-3.3.md) |
