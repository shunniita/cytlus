# range-foreach タスク6 検証記録

**ローカル統合検証の判定は FEATURE_GO。** 6タスクすべての独立レビューが通り、
要件10項目を通常CLI、生成Cの実行、標準検証の結果と照合した。未解決の必須修正は0件。

日付: 2026-11-23 JST。実装・既存テストの対象は`a0a8729b41abd90ca471d8985dc25653c193cc0c`。
タスク6では言語仕様の用例を追加した。最終の静的検査で、追跡テストの引数も1か所修正した。
要件は承認済み、設計とタスクは仮承認済みであり、人間の正式承認・merge・公開は含まない。

## タスクの契約と変更

通常の`cytlusc <source.cyt>`と`cytlusc --freestanding <source.cyt>`からCを生成し、
範囲・固定長配列・既存のC形式forを実行する。整数境界、副作用の順序と回数、
空範囲での実行時ゼロ刻みの停止を、生成Cに依存しない固定期待値で判定する。
言語仕様の独立した2用例を同じ入口で確認し、標準検証セットの完全ログと終了コードを残す。

言語仕様では、従来の「for-each、区間は未対応」という記述を更新した。
括弧とセミコロンが必須なのはC形式のヘッダであることを明示し、for-eachの
半開区間、正負の刻み、型、ゼロ刻み、配列値の保存、束縛のスコープを追記した。
一般式としての範囲、配列へのstep、固定長配列以外の反復対象は受理対象に含めていない。
既存のC形式forの用例と正式承認保留の記述は保持した。

実装動作を変えない文書・検証作業なので、REDは非該当。既存テストを弱める変更はない。
最後に変更したRustテストのcccc計測は1ファイル・10関数で、解析エラーは0件だった。

## 通常CLIと生成プログラムの実測

実行コマンドはrepository rootで次のとおり。検証script、入力、期待値、生成C、
C harness、実行ファイル、全コマンドとstdout/stderrを同じディレクトリに保存した。
scriptは今回の補足証拠であり、コンパイラ・標準runner・追跡テストの変更ではない。

```powershell
python target/test-logs/range-foreach-task6-20261123/verify_cli.py
```

結果はexit 0。集計は`target/test-logs/range-foreach-task6-20261123/summary.json`、
全357コマンドの引数・終了コード・timeout判定は同ディレクトリの`commands.json`にある。
個々の完全ログは各ケース配下の`*.stdout.log`、`*.stderr.log`、`*.command.json`にある。
最終の見出しと実行手順を調整した後、`python target/test-logs/range-foreach-task6-20261123/check_final_docs.py`
もexit 0。文書の2用例が実行済み入力と一致することを`final-doc-check.json`に記録した。

| 検証 | 構成・件数 | 結果 |
|---|---|---|
| 文書の範囲用例 | hosted/freestanding × gcc/clang × C99/C11/C17/C23 × O0/O2、32実行 | CLIとC buildはexit 0、実行exit 0、出力なし |
| 文書の配列用例 | 同32実行 | CLIとC buildはexit 0、実行exit 0、出力なし |
| 整数8型の値列・境界 | 同32実行 | 固定値列に完全一致、exit 0 |
| 評価順・配列・旧for | 同32実行 | 固定traceに完全一致、exit 0 |
| 空範囲の動的ゼロ | 同32実行 | hostedはSIGABRTを検出してexit 73、freestandingはhandlerでexit 77。本体・後続を実行しない |
| 戻るfreestanding handler | gcc/clang × C11 × O2、2実行 | 2秒timeoutが期待どおり発生。handlerは1回、後続出力なし |
| 不正な入力10件 | hosted/freestanding、20 CLI実行 | 全件exit 1、C出力なし、stderrに診断 |

すべてのC buildは`-std=<standard> -O0/-O2 -Wall -Wextra -Werror -pedantic-errors`を使い、
終了コード0だった。タイムアウトを期待する2件は、子プロセスを停止して回収している。

期待値は要件から固定した。文書用例の合計は範囲が21、配列が15。
整数ケースは、各符号付き型で0,2,4と5,3,1、同値・逆方向の0回、
省略時の1,2を照合する。各型の上限直前から2を足す場合、下限直後から2を引く場合、
最小負数を刻む場合の最後の値も固定した。例えばi8では126、-127、1,-127であり、
u64の上限直前から2を足す場合は18446744073709551614だけを渡して正常終了する。

評価順ケースの固定traceは次のとおり。ヘッダの3呼び出しが左から各1回であること、
反復ごとのdefer、外側変数、識別子step、配列関数の1回評価、保存値と元配列の更新、
同名束縛、多次元配列、C形式forを同じ入力で区別する。

```text
h0,h3,h1,0,20,1,21,2,22,7,0,90,1,2,3,4,5,6,99,4,99,6,7,8,9,10,30,31,32,
```

動的ゼロの入力は`header(2)..header(2) step header(0)`。
hostedの出力は`h2,h2,h0,`だけで、C harnessのSIGABRT handlerがexit 73へ変換するため、
単なる異常終了とは区別できる。freestandingでは出力が`h2,h2,h0,trap,`、
非復帰handlerならexit 77。戻るhandlerでも同じ完全出力のまま停止し続け、
本体の`body`や後続の`continued`は出力しない。

拒否例は定数ゼロ`-(0)`、異なる整数型、浮動小数範囲、配列へのstep、整数値だけの反復対象、
単独の範囲式、反復変数への代入、スコープ外の反復変数、符号なし型への負の刻み、終了式欠落。
CLI補足では拒否とC未出力を確認し、診断位置や詳細な型規則は既存のRustテストで確認する。

## 要件・設計・既存テストとの対応

設計文書には番号付き節がないため、実際の見出しで示す。
既存の`tests/range_foreach_codegen.rs`、`tests/range_foreach_syntax.rs`と意味解析のテストは
同じrevisionの標準Rust段の完全ログと終了コードを証拠として使う。

| 要件 | 設計の見出し | 証拠 |
|---|---|---|
| 1.1 | 構文から生成 C まで、範囲の生成、配列の生成 | 文書用例、整数・配列・旧forのCLI実行、既存構文テスト |
| 1.2 | 構文から生成 C まで | CLIの`0..step step step`、既存のcontextual identifier構文テスト |
| 1.3 | 構文から生成 C まで、型・名前・制御フロー | 不正入力のCLI拒否、単独の範囲式を拒否する既存テスト |
| 2.1 | 型・名前・制御フロー、範囲の生成 | `h0,h3,h1,`の順と回数、省略時の値列、型不一致のCLI拒否 |
| 2.2 | 範囲の生成 | 正負・同値・逆方向の固定値列 |
| 2.3 | 範囲の生成 | 符号付き4型・符号なし4型の境界、最小負数の刻み、正常終了 |
| 2.4 | 範囲の生成 | 定数ゼロ拒否、空範囲での動的ゼロ、hosted/freestanding/戻るhandler |
| 3.1 | 配列の生成 | 文書の配列用例、関数呼び出し90が1回、更新後も4,5,6、多次元配列 |
| 3.2 | 型・名前・制御フロー、配列の生成 | 整数8型、配列要素の実行、代入拒否、既存の参照・generic・要素型テスト |
| 3.3 | 型・名前・制御フロー | 外側i=7、`for items in items`、スコープ外参照拒否、入れ子配列・defer |

`tests/range_foreach_codegen.rs`の既存7テストは、CLI補足に加えて、
先行ヘッダの停止が後続の副作用を抑止すること、generic・参照・field/index経路、
returnとdeferを検証する。期待値は同ファイルにも固定され、生成Cから抽出していない。

## 標準検証セット

次の標準入口で14/14段が成功し、全体の終了コードは0だった。
failed・skip・ignoredはいずれも0。補足CLI検証と同じ実装・既存テストのrevisionに対応する。

```powershell
pwsh -NoProfile -File tests/run_compact.ps1
```

対象コード・テスト: `a0a8729b41abd90ca471d8985dc25653c193cc0c`。
完全ログ: `target/test-logs/20261123T083141078Z-4ee30e48ca844132a2e669ad47b285b1/`。

| 段 | 件数・結果 | 終了コード |
|---|---|---|
| Rust | 1667/1667 | 0 |
| snapshot | 122/122 | 0 |
| arith | 9564/9564 | 0 |
| gcc/clang E2E × O0/O2 | 各122/122 | 各0 |
| gcc/clang C23 name-safety | 各1/1 | 各0 |
| harness出力契約 | 1/1 | 0 |
| 評価順matrix集約契約 | 140/140 | 0 |
| 評価順C11 matrix | 4/4 | 0 |
| float | 18/18、356.9秒 | 0 |
| float-release | 47/47、136.9秒 | 0 |

標準セットの各段の出力と終了コードは、同じログディレクトリの`observed-summary.txt`に記録した。
その後、Clippyが検出したテスト引数の不要な借用を1か所取り除いた。
修正後に`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、
`cargo test --test range_foreach_codegen`を実行し、すべてexit 0、生成Cテストは7件成功した。
実行したCytlusの入力と期待値は標準セット実行時と同じである。
結果はCLI補足のログディレクトリにある`final-clippy.log`、`final-fmt.log`、
`final-codegen.log`に保存した。`git diff --check`もexit 0。

## 環境・同一性・未確認範囲

- Windows上で実施。PATHはUCRT64のgccを先、CLANG64のclangを次に追加した。
- Rust: `target/range-rust-toolchain/bin/rustc.exe`、`rustc 1.100.0 (0ef1bc386 2026-11-09)`。
- GCC: `gcc (Rev6, Built by MSYS2 project) 16.2.0`。
- Clang: `clang version 23.1.3`、MSYS2 revision `067886dba977a6b4c97dfedfb25286b5eda55620`。
- CLI: `target/debug/cytlusc.exe`、SHA-256 `06c706aa2b18660d5fd01f286c01678363f1e9e1e70116998bf7967c1cce2911`。
- 実行時の文書・specのSHA-256は`summary.json`、最終文書のSHA-256と用例の同一性は`final-doc-check.json`に保存した。
- タスク開始前の言語仕様は`LANGUAGE_SPEC.before.md`に保存した。開始時の追跡変更はなかった。
- CLIは既存実行ファイルを使い、対象revisionの標準検証と照合する。補足のためにRust/Cツールチェーンやrunnerを変更していない。
- freestandingはWindows上のC harnessで検証した。実機のbare-metal実行、他OS・ABI、正式承認、remote CI、merge、releaseの証拠にはしない。
- 補足scriptと完全ログは`target/`内のローカル証拠であり、Gitの公開物には含まれない。

文書と既存動作の食い違いとして、for-each・区間の一律未対応と、forヘッダ全体への括弧必須という
読み方が可能だった記述を修正した。C形式の制限と、新しい反復対象の制限を分けて記載した。
