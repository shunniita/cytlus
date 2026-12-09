# Task 2.2 掲載例の検証

STATUS: VERIFIED

2026-11-29、元版`61847ad80d9f91073e8384b757a721925c213854`に文書と試験器を加えた差分を確認した。コンパイラ本体は変更していない。独立レビューの判定は`APPROVED`。仕様の正式承認とfeature全体の完了判定は含まない。

## 文書と実装の対応

- [言語仕様書](../../../../docs/LANGUAGE_SPEC.md#上下限で止める飽和加減算)に、通常・折り返し・検査付き・飽和の4種類の加減算を比較する表を追加した。照明とセンサーの上下限、import、型推論、不正な引数、評価順、定数式と配列長の制約を記載した。
- 同じ文書の予約名・汎用関数・定数式の記述と、[技術方針](../../../steering/tech.md)を現行実装に合わせた。`saturating_*`全体を未実装とする記述と、定数式で許す呼び出しをconst関数だけとする記述を修正した。
- [開発順序](../../../steering/roadmap.md#飽和加減算)に実装範囲と後続の完了検証を記録した。
- 新規の相対リンクと見出し15件を実ファイルと照合し、`git diff --check`は終了0だった。

## 掲載コードの実行

[試験器](../../../../tests/saturating/run_matrix.py)は`<!-- saturating-guide: lighting-sensor -->`直後のコードブロックを直接抽出する。コピーした別のfixtureは使わない。[再実行手順](../../../../tests/saturating/README.md)

```powershell
python tests/saturating/run_matrix.py --cytlusc target/debug/cytlusc.exe --sections guide
```

hosted/freestanding、GCC/Clang、C99/C11/C17/C23、O0/O2の32構成でコンパイル・実行し、すべて終了0だった。`START_LEVEL == 255`、`START_SENSOR == -128`、実行時の明るさ210と減光0、センサーの上下限−128・127を、コード内の条件で検査した。定数関数を定数と実行時で共用し、飽和計算の結果3を配列長に使う例も含む。

証拠は`target/test-logs/saturating/20261129T063053411998Z/`に保存した。`results.json`にCLI・文書・試験器・生成CのSHA-256、全32実行の構成と終了コードがあり、各コマンドのJSONにstdout・stderrを保存した。

- CLI SHA-256: `3f446175e21c26f09132d5f14740eafba96d719cc044e248f1f01b0dbd6adadd`
- GCC: 16.2.0、Clang: 23.1.3、対象: Windows x64
- 既存のコンパイル時関数の掲載例と、その承認記録は変更していない。
