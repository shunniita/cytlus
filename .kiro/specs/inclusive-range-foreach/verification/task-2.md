# Task 2: 公開用例と通常CLIの検証

## 対象と判定範囲

2026-11-24、Task 1を含む`2e06930ea1948f48d9723f3200c87e2ef3e9cfb3`を基点に、`docs/LANGUAGE_SPEC.md`の整数範囲の説明を更新した。コンパイラ、既存テスト、承認状態は変更していない。要件1.1–1.4、2.1–2.4、3.1–3.2と、設計の「構文と表現」「意味解析とC生成」「要件と検証」を対象とする。

公開例と追加CLI検証はすべて成功した。要件、設計、タスクは仮承認済みで、人間による正式承認は保留している。

## Task Brief

- 受入条件: 半開・閉区間の正負の値列、終了値への到達・未到達、同値・逆方向、整数境界、型・評価・束縛、ゼロ刻みの規則を公開文書で説明する。文書の実行例と境界・停止入力を通常CLIで変換し、両出力プロファイルの生成Cを要件から固定した期待結果と比較する。
- 完成物: 言語仕様の用例と本記録。検証スクリプト、fixture、生成C、実行ファイル、ログはignoredな`target/test-logs/inclusive-range-20261124/`に保存する。
- 設計制約: `..=`は連続した3文字でfor-eachに限る。既存の型・評価順・束縛・停止入口を共有し、閉区間でも型外への更新前に正常終了する。期待値を生成Cから作らない。
- 検証方法: 本文のコードを直接抽出し、通常CLI、GCC、Clang、実行結果を確認する。Task 1の同一実装の証拠を再利用し、標準検証は親の1回の実行を使う。文書のみの変更なのでREDは対象外。

## 公開文書

`docs/LANGUAGE_SPEC.md`の「範囲と固定長配列のfor-each」で次を更新した。

- 半開区間だけだった構文と意味の説明を、`..`と`..=`の両方に対応させた。
- 正負の比較、同値、逆方向、終了値に届かない刻み、i8の更新限界、最小負数の刻み、u64最大値、i64最小値を表に示した。
- 既存の合計21のプログラムを維持し、半開区間と閉区間の順序付き値列をそれぞれ13・135・53・531として比較するプログラムを加えた。
- `..=`の一般式での使用と区切りの分断を禁止する規則、空や同値でも動的ゼロ検査を省略しない規則を明記した。
- 文末の文の一覧にも閉区間の構文を加えた。配列の説明と既存のビルド手順は維持した。

発見した文書と実装の食い違いは、整数範囲をすべて半開区間とする説明、同値を常に0回とする説明、構文一覧に閉区間がない点である。今回の変更で修正した。

## 今回の通常CLI実測

実行コマンドは`python target/test-logs/inclusive-range-20261124/task2_cli.py`。終了コード0、92コマンドを記録した。実行担当はこのTask 2のエージェントで、標準検証を重複実行していない。

- `task2-cli.log`: コマンドと個別終了結果、最後にPASS。
- `task2-cli.exit.log`: スクリプト終了コード0。
- `task2-cli/results.json`: コマンド配列、実装実行ファイルと本文のSHA-256。
- `task2-cli/*.cyt`、`*.c`、`*.exe`、`*.stdout`、`*.stderr`: 各入力、実生成C、実行物、完全な出力。

上記の相対パスの起点は`target/test-logs/inclusive-range-20261124/`。
Windowsで`C:/msys64/ucrt64/bin;C:/msys64/clang64/bin`をPATH先頭に置き、TEMP/TMPは`task2-cli/`に設定した。GCCは16.2.0、Clangは23.1.3。生成CはC11、`-O2 -Wall -Wextra -Werror`でビルドした。freestandingで正常終了を調べる入力には、予期しない停止を終了コード90にする外部handlerをリンクした。

検証した`target/debug/cytlusc.exe`のSHA-256:

```text
720afcb90b480944b3a6e1677cbeada2809dcd8cd06ec711b79356dc512482fc
```

実行時の言語仕様本文のSHA-256:

```text
7f078faf3c93bbc8e73383d9d1ae0c4454fcc2c9a189d6803a5cefc38993ef65
```

### 正常終了する入力

4入力×hosted/freestanding×GCC/Clangの16実行で、終了コード0かつ標準出力・標準エラーが空であることを確認した。いずれも値列や回数が違えば個別の非ゼロ終了コードとなるプログラムである。

| fixture | 入力から固定した期待値 |
|---|---|
| `doc-0.cyt` | 言語仕様の既存コードをそのまま抽出。半開区間の0,2,4と5,3,1と1,2,3の合計21 |
| `doc-1.cyt` | 言語仕様の追加コードをそのまま抽出。上り半開1,3、上り閉1,3,5、下り半開5,3、下り閉5,3,1。桁列13、135、53、531 |
| `equal-extremes.cyt` | u64最大値の同値が1回、i8の0から-128まで刻み-128で0,-128、i64最小値の同値が負刻みで1回。計4回 |
| `table-and-boundaries.cyt` | `1..=6 step 2`が1,3,5、`5..=0 step -2`が5,3,1。同値は正負とも3の1回。逆方向2件と半開同値2件は0回。i8の126から127まで刻み2は126だけ。i64最大値直前から最大値、u64最大値直前から最大値は各2回 |

表の期待値とfixture内の定数は要件1.4、2.1–2.4の算術的な値列と回数から定めた。生成Cの出力内容を期待値に転用していない。

### コンパイル時の拒否

5入力×2プロファイルの10CLI実行が非ゼロ終了、生成Cの出力なし、診断ありとなった。

| fixture | 入力と結果 |
|---|---|
| `constant-zero.cyt` | `3..=3 step 0`を`range step cannot be zero`で拒否 |
| `constant-negative-zero.cyt` | `5..=1 step -(0)`を同じゼロ刻み診断で拒否 |
| `general-expression.cyt` | `let range = 0..=3;`の`..=`で拒否 |
| `split-token.cyt` | `for i in 0.. =3 {}`を拒否 |
| `mixed-types.cyt` | `0i8..=3u8`を`range operands must have the same integer type`で拒否 |

### 実行時ゼロでの停止

外部関数`zero()`が0を返す3入力を使った。範囲は`3..=3`、`5..=1`、`1..=5`。いずれもゼロの検査を本体より前に必要とする。
`zero()`は`HEADER`、本体は`SENTINEL_71`、ループ後は`SENTINEL_73`をそれぞれflushして観測できるようにした。freestandingのhandlerは`TRAP`をflushする。

3入力×GCC/Clang×次の3停止形式の18実行で確認した。

| 停止形式 | 実測と期待結果 |
|---|---|
| hosted | 全6実行が終了コード3221226505で非ゼロ終了。標準出力は`HEADER`1行だけ |
| freestanding、handlerが`exit(88)` | 全6実行が終了コード88。標準出力は`HEADER`と`TRAP`が各1行だけ |
| freestanding、handlerがreturn | 全6実行が1秒の監視期限まで継続して停止し、監視側で終了。標準出力は`HEADER`と`TRAP`が各1行だけ |

両sentinelは全件で現れず、handlerがreturnしても後続処理へ進まず再度handlerを呼ばないことを確認した。非ゼロ終了とstdout全体の完全一致を確認しているため、本体を実行してから停止したケースは成功扱いにならない。returnするhandlerについては無限時間の証明ではなく、実行観測の上限は1秒である。

## 再利用したTask 1の証拠

今回の実行ファイルのハッシュは既存の`final-cytlusc.sha256`と一致する。実装・テストには今回の変更がないため、次の記録を再実行せず利用した。

| 証拠 | 確認内容 |
|---|---|
| `implementation-evidence.txt`、`semantic-final.log`、`semantic-final.exit.log` | `cargo test --lib range_foreach -- --test-threads=1`、19件成功。型、ヘッダの順序と回数、スコープ、参照、所有・deferなどの共通規則 |
| `focused-final.log`、`focused-final.exit.log` | `cargo test --test range_foreach_syntax --test range_foreach_codegen -- --test-threads=1`、11+8件成功。構文、正負・64bit境界・ゼロ停止・具体化の検証 |
| `eight-bit-reviewed.log` | 通常CLIから両プロファイルのCを生成。GCC/Clangの4構成それぞれでi8/u8の開始・終了・非ゼロ刻みの全33,423,360組、57,171,190反復値を確認して終了コード0 |
| `compat-reviewed.log`、`check_compat.py`、`compat-baseline.json`、`compat-candidate.json` | 旧入力124件×両プロファイルの248CLI実行を比較。全件受理、終了状態・stdout・stderrの差は0件。既存の文書例、半開区間、配列、C形式などを含む |

## 標準検証

Windowsで `pwsh -NoProfile -File tests/run_compact.ps1` を実行し、14群すべて成功した（終了コード0）。失敗・スキップは0件。各群の件数は次のとおり。

| 検証群 | 成功件数 |
|---|---:|
| rust | 1673 |
| snapshot | 122 |
| arith | 9564 |
| gcc-e2e | 122 |
| clang-e2e | 122 |
| gcc-e2e-o2 | 122 |
| clang-e2e-o2 | 122 |
| gcc-e2e-c23 | 1 |
| clang-e2e-c23 | 1 |
| contract | 1 |
| order-contract | 140 |
| order | 4 |
| float | 18 |
| float-release | 47 |

標準検証の集計は `target/test-logs/inclusive-range-20261124/compact.log`、各コマンドの完全なログは `target/test-logs/20261123T160622445Z-973aefc515ac4d8181da38fb8d4dc3d7/` に保存した。

標準検証の最初のRustテスト群が終了した直後に、Task 1の型推論とコード生成のテスト入力を追加した。テスト追加後の実装コミット `2e06930` で同じ `cargo test --all-targets --no-fail-fast` を再実行し、1,673件すべて成功した（終了コード0、無視0）。完全な出力は `rust-reviewed.log`、終了コードは `rust-reviewed.exit.log` に記録した。Task 2の差分は文書だけである。

## 統合検証の判定

実装コミットは `2e06930`。タスク1の独立レビューは合格し、`cargo fmt -- --check` と `cargo clippy --all-targets -- -D warnings` は終了0。cccc 1.8.0 は変更前後の8ファイルを解析し、解析エラーは0件だった。タスク2の独立レビューでも、掲載したコードとCLI入力、保存した92コマンドの結果、本文・実行ファイルのハッシュが一致した。両タスクのレビュー結果は APPROVED。

**ローカル統合検証は FEATURE_GO。** 要件1.1–1.4、2.1–2.4、3.1–3.2の全10項目について、構文解析から通常CLIと生成Cの実行までを照合した。型検査・ヘッダーの評価・加算前の境界検査は従来の処理を共有する。完了タスクは2件、未解決の必須指摘は0件。正式承認は保留。
