# Task 2.3 生成Cの環境行列

STATUS: VERIFIED

2026-11-29、元版`61847ad80d9f91073e8384b757a721925c213854`のコンパイラを使い、[専用試験器](../../../../tests/saturating/run_matrix.py)を実行した。独立レビューは`APPROVED`。コンパイラ本体に追加変更はない。正式承認とfeature全体の完了判定は含まない。

## 再実行と証拠

[手順](../../../../tests/saturating/README.md)に従い、コンパイラとC処理系を引数またはPATHで指定する。試験器に機器固有のパスは埋め込んでいない。実測ではAVR用にMSYS2のClang実体を指定し、hostの設定ファイルを持ち込まない`--no-default-config`を使った。

```powershell
python tests/saturating/run_matrix.py --cytlusc target/debug/cytlusc.exe --sections math effects avr
```

全体の終了コードは0。完全な証拠は`target/test-logs/saturating/20261129T063123749991Z/`に保存した。CLI入力・生成C・C caller・AVR objectとSHA-256、全コマンドの引数・終了コード・stdout・stderrを保持している。`results.json`は各構成と負対照を区別する。

- CLI SHA-256: `3f446175e21c26f09132d5f14740eafba96d719cc044e248f1f01b0dbd6adadd`
- GCC: 16.2.0、Clang: 23.1.3、実行対象: Windows x64
- hostedとfreestanding、GCCとClang、C99/C11/C17/C23、O0/O2の32構成を省略せず実行した。C23未対応時に別の規格へ切り替える処理はない。

## 値・効果・停止

| 対象 | 観測 | 結果 |
| --- | --- | --- |
| 数学的参照値 | 32実行。各構成で実行時263,164比較と定数1,360比較 | 全成功 |
| 効果と制御 | 32実行。左右各1回、入れ子、短絡、値を返すif、左右の`?`の成功と早期返却、無名関数 | 全終了0 |
| 左引数内の通常加算の停止 | 32実行。左の効果だけを残し右を実行しない | 全終了43 |
| 右引数内の通常加算の停止 | 32実行。左・右の効果を1回ずつ残す | 全終了43 |
| 実行時の期待値を誤らせる負対照 | GCC/C11/O0 | `i8 add row 0`を検出し終了1 |
| 定数の期待値を誤らせる負対照 | 同上。誤った比較を含むCytlus入力を最終CLIでコンパイル | 不一致を検出し終了3 |

期待値はPythonの任意精度整数で和・差を計算し、型の上下限に収めて作った。生成Cから作っていない。実行時はi8/u8の256×256の全入力対を両演算で調べ、16/32/64ビットは上下限・その隣・0・符号や上位bitが変わる組を含む。定数式1,360ケースも同じCLIで実際に評価してからCへ変換し、同じ独立期待値と照合した。

正常な値・効果・停止の行列は128実行で、負対照2実行を合わせて130実行。別に[掲載例32実行](task-2.2.md)を行った。freestanding出力の実行には、host上のCテスト用handlerを供給した。hostedの停止は`SIGABRT`、freestandingの停止は`cytlus_trap_handler`から同じ効果検査につなぎ、通常のcrashを成功としない。

## 16ビットintの対象

`clang --target=avr -mmcu=atmega328p -ffreestanding -std=c11 -O2 -c`相当の引数で、上記の数学的検査と同じCytlus入力から生成したfreestanding Cをコンパイルし、終了0だった。`sizeof(int) * CHAR_BIT == 16`のstatic assertionを追加した。生成CのSHA-256はfreestandingの数学的検査と一致する。16個の型付き実行時ヘルパーと定数の結果を含み、Cの演算を別の手書き実装へ置き換えていない。

AVR objectのSHA-256は`b6970c225d4f1d00c4a6b7a65afc66c78cfacaa1921bda2c11423995366d44f4`。AVR実機・シミュレーターでの実行とlinkは行っていない。

新規のPython試験器は`cccc 1.8.0 --no-cache --table`で確認した。終了0、1ファイル・15関数・解析エラー0。最大の`mathematical_inputs`は認知的複雑度26、循環的複雑度13だった。標準検証セットと既存の評価順行列はtask 2.4で別に扱う。
