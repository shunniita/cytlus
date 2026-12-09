# センサー補正と比較基準

開始版は `a1b14d2`。別checkoutでこのコミットを取り出し、`cargo build --bin cytlusc` でコンパイラを作る。Windowsでは `target/debug/cytlusc.exe`、他OSでは `target/debug/cytlusc` を第1引数に指定する。実行にはPython・GCC・Clangが必要。

```powershell
python tests/mutable_array_slices/runtime.py <開始版のcytlusc> target/test-logs/mutable-slice-task1
```

ランナーはコンパイラの実体・SHA256、入力のSHA256、Cコンパイラの版、コマンド、終了コード、標準出力・標準エラーを記録する。開始版のコミットは上記のcheckoutで確認する。実行ファイルの同一性を特定OSのハッシュで制限しない。

第2引数はログの親ディレクトリ。実行ごとにその下へ独立した `run-*` ディレクトリを作り、開始時に保存先を表示する。`summary.json` は全検査に成功した実行にだけ作る。同じ親を指定して失敗した場合も、以前の成功ログとは混ざらない。

`sensor-fixed.cyt` は長さ4・8の専用関数で補正する開始版の対照。`sensor-mutable.cyt` は同じ補正と検査を一つの可変スライス関数で行う実装版の受理例。開始版では後者に可変スライス宣言の診断一つを出し、Cを出力しない。同じ入力を次のコマンドで実行する。

```powershell
python tests/mutable_array_slices/runtime.py <開始版のcytlusc> target/test-logs/mutable-slice-comparison --candidate <実装版のcytlusc>
```

期待値は入力に記述した数値を基に固定し、生成Cから作らない。

| 検査 | 独立した期待値 | 不一致の終了コード |
| --- | --- | --- |
| 元の4要素に3を足す | `[0, 3, 7, 10]` | 1 |
| コピーした8要素に3を足す | `[11, 10, 9, 8, 7, 6, 5, 4]` | 2 |
| 保持した元の8要素 | `[8, 7, 6, 5, 4, 3, 2, 1]` | 3 |

全要素を照合し、正常時の終了コードは0。ランナーは3行の検査値を個別に一つ変え、終了コード1・2・3をそれぞれ確認する。hosted・freestandingの両方で、GCC・ClangのC11・`-O2` と警告をエラーにする既存のフラグを使う。freestandingの生成Cは `-ffreestanding -fno-builtin` でオブジェクトへ変換し、既存の文書検証ハーネスへリンクする。

| 固定入力 | 比較する契約 |
| --- | --- |
| `sensor-fixed.cyt` | 固定長可変参照による更新とコピー保持 |
| `compatibility.cyt` | 共有スライスの読取り、固定長可変参照、配列の値渡し |
| `readonly-write.cyt` | 共有スライスへの書込みを拒否 |
| `readonly-borrow.cyt` | 共有スライス要素の可変借用を拒否 |
| `fixed-length-mismatch.cyt` | 固定長4の引数に長さ8を渡すことを拒否 |
| `fixed-overlap.cyt` | 同じ配列全体と要素を競合して借りる呼出しを拒否 |

`--candidate` ではこの6入力の生成Cと診断を開始版とバイト比較する。`sensor-mutable.cyt` は受理へ変更する入力として分け、正常実行と三つの負の対照で意味を確認する。`lowering.cyt`は転送・権限変換・入れ子・ジェネリック関数・途中返却を実行する。

## 利用文書と境界の再現

```powershell
python -B tests/mutable_array_slices/docs.py <実装版のcytlusc> target/test-logs/mutable-slice-docs
python -B tests/mutable_array_slices/boundary.py <実装版のcytlusc> target/test-logs/mutable-slice-bounds
```

両ランナーは実行ごとの`run-*`へ入力ハッシュ、Cコンパイラの版、全コマンド・終了コード・出力を保存し、全検査の成功時だけ`summary.json`を作る。

`docs.py`は[言語ガイド](../../docs/LANGUAGE_SPEC.md#可変スライス引数)から7例を抽出する。ペイロードの部分更新、4・8要素の補正と元配列の保持、五つの拒否例の診断文言・行列位置・空のC出力を照合する。三つの照合を個別に誤らせる負の対照も実行し、終了コード1・2・3を検出する。両プロファイルとGCC・ClangのC11・`-O2`で20回の変換、20回のC実行を行う。

`boundary.py`は`boundary.cyt`と`boundary-harness.c`を、hosted・freestanding × GCC・Clang × C99/C11/C17/C23 × `-O0`/`-O2`の32構成でビルドし、1,056回実行する。可変部分範囲の7ケースでは、行と範囲の評価順、後続引数と本体への到達、空範囲の再借用と書き込みを観測する。

| 操作・入力 | 検査する観測 |
| --- | --- |
| 読取り・代入・複合代入・可変要素の貸し直し | 最後の有効位置は成功し、更新先とそれ以外の全要素を照合 |
| 同じ4操作で動的な負数・長さと同じ値・`u64::MAX` | 要素へのアクセス前に停止し、右辺や呼び出し先は未実行 |
| 入れ子元配列の外側・内側の選択失敗 | 外側で停止ならtraceは`1`、内側なら`16`。後続引数は未評価 |
| 同じ関数の定数添字`xs[2]` | 長さ2なら停止、長さ3なら値5を返す |

traceの`1`・`6`は元配列の外側・内側の選択、`5`は後続引数、`2`はスライス添字、`3`は右辺または貸し直しの後続引数、`4`は読取り後または呼び出し先を表す。正常時は順に`16524=7`、`16523=11`、`16523=18`、`165234=11`、スライス境界で停止すると`1652`となる。各markerの重複も失敗にする。hostedのSIGABRTは`_Exit(43)`だけを呼ぶhandlerで識別し、freestandingの`cytlus_trap_handler`は`_Exit(42)`で識別する。両方ともtraceの接頭辞と終了コードを照合する。
