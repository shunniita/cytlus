# Claudeレビュー指摘への対応と現行版の検証

2026-11-10。[レビューの8指摘](codex-work-review-20261110.md)を確認し、残っていた修正と対象版の検証を完了した。技術的GO。人間による要件・設計・タスクの正式承認、merge、releaseは保留する。

## 対象版

- 検証した作業ツリーは`ed1b614a28346496269c9cc86299f778004572c0`に本変更のCSV・runner・利用文書・再実行用scriptを加えたもの。compiler source、Cargo設定、CIは`c957367`から変更していない。検証後の追加変更は本記録と検証metadataだけである。
- 親版は`d6188b2b992fbd248ef8d1ee44857f290023e83a`。この版のcleanな独立worktreeからbaseline binaryをbuildした。
- 実行前の493入力のSHA-256、HEAD、作業ツリーのdiff、完全なcommand・stdout/stderr・終了コードは`target/claude-review-fixes-20261110/`に保存した。`input-hashes.json`自身のSHA-256は`0885923502939c96db634000542e0c25626a6507a6cc2afaf1a918e5a2b4afbe`。
- 現行binaryのSHA-256は`120cc6c9d6cc74673530a3aa8ee80a806d822c22d39db939771e7972ff67aadd`、baselineは`70683f2ad2849ddbfa8086dd82f612d522f523d44d4b7ff2a64dcb7559475874`。
- Windows、PowerShell 7.6.6、rustc/cargo 1.99.1、gcc 16.2.0、clang 23.1.3、Python 3.14.9。PowerShell runtimeはrepository外に置き、processのPATH先頭をMSYS2 UCRT64とした。重い検証は1担当が直列実行した。

## 指摘ごとの対応

| 指摘 | 確認と修正 |
|---|---|
| 1 対象版が古い | 現行版の標準14段・参照matrix・親版とのE2E比較・repr(C)を実行した。他のmatrixは入力と現行binaryによる生成結果を照合した。旧版の検証履歴は残し、最新の対象版と結果を`implementation-validation.md`と`spec.json`へ反映した。 |
| 2 未使用のCSV列 | `index_type,length,access`を削除し、task 2.1の`id,function,value,expect,trace`の5列にrunnerを合わせた。66件の順序と5列の内容は変更前と完全一致する。 |
| 3 CIの文書不一致 | `.kiro/steering/tech.md`を、実際のCIどおりgcc/clang × C99/C11/C17/C23 × O0/O2の全case検証へ修正した。CI設定自体は変更していない。 |
| 4 値仮引数の共有参照 | Claudeが追加した`value_parameter`とRust契約テストを現行版で再検証した。利用例にも`read_parameter`を追加した。 |
| 5 受理例の不足 | LANGUAGE_SPECに共有参照どうしの重複と、別fieldへの可変参照・共有参照を追加した。本文でも受理条件を説明し、掲載コードをgcc/clangで実行した。 |
| 6 module越しの順序 | Claudeが追加した正常・負の添字・長さ境界の3ケースを含む66件を両profile・16構成で再検証し、traceの順序と停止を確認した。 |
| 7 再実行用scriptが未追跡 | `tests/references/negative.py`・`docs.py`と実行手順のREADMEを追加した。新しいmatrixの生成Cと現在の文書を使って両scriptが成功した。 |
| 8 roadmapとcommit名の範囲 | roadmapの全16構成という記述は現在のCIと一致するため維持する。既存commit名は書き換えず、当時のfeature検証、更新baseの限定検証、統合候補の検証を区別する。本記録が現行PR #60の不足していた証拠を補う。 |

指摘4・6と実行caseの追加は[Claudeの追加検証記録](reference-additions-20261110.md)に対応する。既存60件の期待値は引き続き維持している。

## 今回実行した検証

次の検証はすべてexit 0。詳細は上記directoryの`results.json`、`generated-retry.json`と各stdout/stderrを参照する。

| command | 結果 |
|---|---|
| `pwsh -NoProfile -File tests/run_compact.ps1` | 標準14段すべて成功、全体exit 0。Rust 1,287件（参照target 31件を含む）、snapshot 122件、arith 9,564件、C11 E2Eはgcc/clang・O0/O2の各122件、選択C23 E2Eは各1件、captured contract 1件、order contract 140件、order 4構成、float 18件、float-release 47件。失敗・ignored・skipは0。 |
| `pwsh -NoProfile -File tests/references/run_matrix.ps1` | 66件 × 16構成 × hosted/freestanding = 2,112実行。各profile 1,056件、全2,115観測、失敗0。 |
| `python tests/references/negative.py --matrix-log target/test-logs/references/20261110T124213563Z-48424` | 元の実行物はCSVと一致。参照更新を1箇所除いた変異を、同じCSVの`scalar_zero`で検出した。gcc C11 O2の負対照であり、変異版の全matrix実行ではない。 |
| `python tests/references/docs.py` | 受理例をgcc/clang C11でbuild・実行。拒否例2つは各1診断・C不出力。 |
| `pwsh -NoProfile -File tests/repr_c/run_matrix.ps1` | 16/16構成、36観測、失敗0。現在の`-pedantic-errors`を含むrunnerを使用した。 |
| `cargo build --locked --manifest-path target/claude-review-baseline-20261110/Cargo.toml` | 親版のbaseline binaryをbuild。 |
| `pwsh -NoProfile -File tests/e2e/compare_baseline.ps1 -BaselineExe target/claude-review-baseline-20261110/target/debug/cytlusc.exe -CurrentExe target/debug/cytlusc.exe -LogDirectory target/claude-review-fixes-20261110/baseline-comparison` | 全122 E2E × gcc C11 O0・clang C11 O2 = 244比較。両版を実行し、終了コード・timeout・stdoutが一致。不一致0。全244行のstdoutは空で、元から空出力のcase群である。 |
| `cargo fmt --all -- --check` | 成功。 |
| `cargo clippy --all-targets -- -D warnings` | 成功。 |
| `python target/claude-review-fixes-20261110/compare-generated.py` | 現行binaryによる337変換の終了コード・stdout・stderrが旧ログとbyte単位で一致。不一致0。 |

標準ログは`target/test-logs/20261110T122617856Z-c8fcae474d6741feadee4cb79e4b6d32/`。参照matrixは`references/20261110T124213563Z-48424/`、負対照は`reference-negative/20261110T124306787014Z/`、文書例は`reference-docs/20261110T124307341180Z/`、repr(C)は`repr-c/20261110T124307951Z-24476/`（いずれも`target/test-logs/`以下）。

一括実行scriptの初回は最後の生成比較でexit 1になった。今回追加したevaluation-orderの保存ログだけ作業directoryのkeyが`workingDirectory`であり、他群の`working_directory`を前提にした集計scriptが読み取れなかったためである。両形式を明示的に読み分け、生成比較だけを再実行してexit 0を確認した。最初の失敗ログは保持しており、一括script全体のexit 0とは扱わない。途中のPowerShell経由の再実行呼び出しも引用符の解釈で起動できず、呼び出しを`.ps1`ファイルに置いて訂正した。コンパイラやtrackedな検証scriptの失敗ではない。

## 再利用したmatrixの証拠

以下は実行物を今回もう一度走らせた結果ではない。保存済み入力と現在の入力のhash照合216件（重複を含む）に不一致がなく、現在のbinaryで生成結果も一致したため、元のC build・実行結果を再利用した。gcc/clangのversionはそれぞれ16.2.0・23.1.3で今回と一致する。生成比較と入力照合は`target/claude-review-fixes-20261110/generated-comparison/`の`results.json`・`input-comparison.json`に保存した。

| 群 | `target/test-logs/`以下の旧ログ | 入力照合 | 変換比較 |
|---|---|---:|---:|
| evaluation-order | `evaluation-order/matrix-20261109T154046178Z-10732/` | 現行9ファイルと保存script 5本 | 64 |
| defer | `defer/20261109T154854902Z-25708/` | 8/8 | 2 |
| array-bounds | `array-bounds/20261109T154931008Z-34024/` | 9/9 | 2 |
| modules | `modules/20261109T155245447Z-40908/` | 47/47 | 22 |
| reach-freestanding | `reach-freestanding/20261109T155402330Z-50688/` | 10/10 | 2 |
| freestanding | `freestanding/20261109T155413041Z-4000/` | 128/128 | 245 |

repr(C)は入力11件のうち`tests/e2e/run_e2e.ps1`に`-pedantic-errors`の追加があったため再利用せず、上記のとおり再実行した。以前の統合候補`346055d`による279変換の記録を、現行PR #60の直接証拠へ読み替えてはいない。

## 独立レビューと範囲

Codexの読み取り専用reviewerが、Claudeの指摘1・8とmatrixの再利用条件を監査した。同じreviewerを継続して今回のCSV・runner・Python script・利用例・CI文書の差分確認に使い、必須修正なしだった。最後に本記録・metadata・保存証拠も照合し、指摘されたログpathの表記を修正したうえでGOを確認した。これは今回の修正差分と証拠のレビューであり、全コンパイラsourceの新規レビューではない。

`cccc 1.8.0 --no-cache`でPython 2ファイルと参照Rust契約テストを確認した。3ファイル・43関数、parse error 0、exit 0。新しい両scriptの`run`はそれぞれ認知的複雑度2・循環的複雑度2。Rustで最大の`c_boundaries_reject_references_before_abi_checks`は4/3。PowerShellとCytlusは対応外のため未計測。

Linuxでの新しいPython scriptの実行は未確認。今回、仕様の正式承認やmerge・releaseは行っていない。
