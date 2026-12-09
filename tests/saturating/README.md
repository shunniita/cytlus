# 飽和加減算の検証

repository rootでCargo、Python 3、GCC、ClangをPATHに置く。AVR backendと標準ヘッダーを持つClangも必要となる。

```powershell
cargo build --bin cytlusc
python tests/saturating/run_matrix.py --cytlusc target/debug/cytlusc.exe
```

実行ファイルの拡張子がない環境では`--cytlusc target/debug/cytlusc`を指定する。Cコンパイラは`--gcc`・`--clang`、AVR用Clangは`--avr-clang`で指定できる。Clangのhost用設定ファイルをAVRへ持ち込まないよう、クロスコンパイルでは`--no-default-config`を使う。AVR用Clangは、標準ヘッダーを含む通常のインストール先の実体を指定する。

全行列は次を直列に実行する。

| 検査 | 構成・対象 | 確認すること |
| --- | --- | --- |
| 掲載例 | hosted/freestanding × GCC/Clang × C99/C11/C17/C23 × O0/O2の32構成 | [言語仕様書](../../docs/LANGUAGE_SPEC.md#上下限で止める飽和加減算)から抽出した照明・センサー例の値と終了コード0 |
| 数学的参照値 | 同じ32構成 | 実生成Cのi8/u8全入力対と他6型の境界、CLIが評価した定数式1,360ケース |
| 効果と失敗 | 3ケース×同じ32構成の96実行 | 左右各1回、入れ子、短絡、値を返すif、左右の`?`、左右の引数内の通常加算の停止 |
| 負対照 | GCC/C11/O0の2実行 | 実行時の期待値を誤らせた場合の終了1、定数の期待値を誤らせた場合の終了3 |
| 16ビットint | AVR/ATmega328P、C11/O2、freestanding | 上記と同じCLIソースから生成したCを実際にコンパイルし、intの幅をstatic assertionで確認 |

数学的期待値はPythonの任意精度整数で和・差を求め、型の上下限に収めて作る。生成Cから期待値を取り出さない。定数式も同じ期待値と照合する。通常の値の検査は終了0、停止ケースは停止時点の効果が一致したときだけ終了43となる。

freestanding出力の実行には、host上のCテスト用handlerを供給する。hostedでは`SIGABRT`、freestandingでは`cytlus_trap_handler`から同じ観測へ接続する。AVRはコンパイルのみで、実機やシミュレーターでの実行は行わない。標準検証セットと既存の評価順行列は別の検証である。

結果は`target/test-logs/saturating/<UTC時刻>/results.json`に保存する。同じ場所に全コマンド・終了コード・stdout・stderr、CLIと入力・生成CのSHA-256、生成C、Cytlus入力、実行ファイルを残す。失敗とtimeoutでも途中結果を保存する。`--output`で未使用の保存先を指定できる。

対象を絞る場合は、たとえば掲載例だけを次のように実行する。

```powershell
python tests/saturating/run_matrix.py --cytlusc target/debug/cytlusc.exe --sections guide
```
