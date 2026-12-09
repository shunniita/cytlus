# コンパイル時関数のガイド試験

repository rootでCargo、Python 3、GCC、ClangをPATHに置き、次を実行する。

```powershell
cargo test --test compile_time_functions_guide
pwsh -NoProfile -File tests/compile_time_functions/run_matrix.ps1
```

`run_matrix.ps1`はコンパイラをbuildし、`run_guide.py`へ渡す。標準の`tests/run_compact.ps1`からも直列に実行する。ガイドのコードは`docs/LANGUAGE_SPEC.md`の`ctfe-guide: shared`ブロックから直接読む。

CLIの2profile、GCC/Clang、C99/C11/C17/C23、O0/O2の32組で、生成Cをobjectにし、独立したC呼び出し側とリンクして実行する。freestanding側は`-ffreestanding -fno-builtin`を付け、trap handlerを呼び出し側が提供する。警告はエラーとし、VLAも拒否する。Cの期待値は寸法の積`5 * 9 = 45`、符号付きの`-7 * 1 = -7`、固定バッファ末尾と設定値の和`6 + 17 + 3 - 7 = 19`から定め、生成Cから作らない。

両公開API・両profileで同じガイドをコンパイルするCargo試験も実行する。Unicodeコメントを持つimport先のゼロ長配列について、元ファイル・診断文・長さ式全体のbyte範囲を照合する。CLIは同じ拒否入力の2行29列とC未出力を照合する。既存の`tests/compile_time_functions.rs`は型、演算、shadow、公開範囲、実行時callなどの詳細を担う。

## 試験器の負対照

各コマンドは非ゼロで終了する必要がある。入力と生成Cの変更は試験ログ内のコピーだけに施す。repositoryのガイド・コンパイラは変更しない。

```powershell
python tests/compile_time_functions/run_guide.py target/debug/cytlusc.exe --negative-control value
python tests/compile_time_functions/run_guide.py target/debug/cytlusc.exe --negative-control vla
python tests/compile_time_functions/run_guide.py target/debug/cytlusc.exe --negative-control startup
python tests/compile_time_functions/run_guide.py target/debug/cytlusc.exe --negative-control branch
python tests/compile_time_functions/run_guide.py target/debug/cytlusc.exe --negative-control location
```

| 引数 | 意図的な誤り | 検出する検査 |
|---|---|---|
| `value` | 45の期待値を46へ変える | 独立したC呼び出し側の終了コード |
| `vla` | 数値の配列長を`cells(2, 3)`へ置き換える | 固定次元と余計なcallの検査 |
| `startup` | 定数寸法を計算する初期化関数を追加する | 余計なcallの検査 |
| `branch` | 選択しない除算枝を選択する | コンパイル時のゼロ除算による拒否 |
| `location` | 期待する列を1つずらす | CLI診断位置の照合 |

正常系では`choose(false, 0)`を受理し、未選択枝を実行しないことを確認する。名前・型・静的ゼロ除数・循環を未選択枝でも検査する契約は既存のRust試験が担う。

完全command、終了コード、stdout/stderr、Cコンパイラ版、入力・生成CのSHA-256と集計は`target/test-logs/compile-time-functions/guide-*/`へ保存する。合格時の集計は`合計: 32 PASS: 32 FAIL: 0 SKIP: 0`。不正な入力や負対照では合格集計を出さない。
