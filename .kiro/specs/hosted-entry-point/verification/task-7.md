# タスク7　標準検証と掲載例

基点 `b319ef94` に標準検証の起動試験、利用文書、検証入口の契約試験を加えた。Windows x64で `pwsh -NoProfile -File tests/run_compact.ps1` を実行し、15段すべてが成功した（終了値0、失敗・スキップ0）。完全な標準出力・標準エラーは `target/test-logs/20261128T061626112Z-ffbddff04b154c529a2eea099a95ccb2/` の30ログにある。

| 標準検証 | 成功件数 |
|---|---|
| Rust、snapshot、整数演算 | 1,957、124、9,564 |
| GCC・ClangのE2E | O0・O2の4構成が各124。C23の名前検査が各1 |
| 出力契約、評価順序の集約契約、評価順序 | 1、142、4 |
| 浮動小数点の候補検証、リリース受入検査、起動試験 | 18、55、52 |

負対照では、実際に登録した `hosted-entry` 段に `-NegativeControl` を渡し、標準入口と同じ `Invoke-CompactValidation` でその段を実行した。意図的に変更した記録順の期待値をGCCとClangがともに検出し、52件中2件が失敗、集約プロセスの終了値は1だった。上記15段の検証は通常の期待値で行った。記録は `target/hosted-entry-task7/aggregate-negative/` と `standard-full.log` にある。

READMEと言語仕様書の5例（Unit、65536を返すi32、Point、hello、freestandingのtrap）を公開CLIで変換し、GCC・Clangでコンパイル・実行した。27コマンドの出力と終了値が一致した。掲載したPointのCは省略した型定義を除き起動部を含め実生成物と照合した。書式、コンパイラ全ターゲットと公開API試験補助のClippyは終了値0。cccc 1.8.0で変更Rust 21ファイル、1,065関数、解析エラー0。詳細は `target/hosted-entry-task7/` の `published-examples/evidence.json`、`checked-inputs.json`、`complexity-final.json`。

## 要件との対応

| 要件 | 確認内容 | 主な証拠 |
|---|---|---|
| 1.1 | 引数なしのUnit・明示Unitから厳密なhosted Cで起動。 | `runtime/unit_fall`、明示Unitのfixture、掲載例 |
| 1.2 | Unitの両分岐と後始末を一度ずつ実行し0を返す。 | `observer.c` の値とmarker列 |
| 1.3 | i32の早期・末尾returnで後始末前の値を返し、対象intの両端を保持。 | `runtime/i32`、16/32ビットIR、AVRシミュレータ |
| 1.4 | 範囲外を対象ヘッダーの失敗値に変換。定数1への置換も検出。 | `boundaries-msp430-*.json`、AVRでの65536 |
| 2.1 | 起動関数の引数を元の仮引数範囲で診断。 | `public_compile_apis_report_both_entry_signature_errors` |
| 2.2 | 戻り型を元の型注釈で診断。 | `other_resolved_return_types_are_diagnosed_at_the_annotation`、配列・広い整数の公開API試験 |
| 2.3 | CLIは位置付き診断・終了値1・C出力なし。公開APIは位置付きエラーを返す。 | `tests/hosted_entry_point.rs` のAPI・CLI試験 |
| 3.1 | 通常呼び出しと再帰でCytlusの戻り型を保持。 | `runtime/recursive`、16ビット環境での直接呼び出しと65536 |
| 3.2 | 起動関数を省いたライブラリを、別のC翻訳単位のmainから実行。 | `portable_library.cyt` と `abi_host.c` |
| 3.3 | freestandingでは引数・戻り型・C名を維持。 | `names/freestanding`、既存124入力の生成Cの完全一致 |
| 3.4 | 非root、外部公開、型引数付きのmainには既存の診断を適用。 | `semantic_and_loader_failures_precede_hosted_entry_validation`、既存モジュール・公開・汎用関数試験 |
| 4.1 | 保持される固定名の衝突は元の宣言で診断。規格依存名はマクロのある環境で診断。 | `diagnostic/fixed_*`、`ABI/conditional_abi`、特殊な宣言元名を使う80件 |
| 4.2 | 内部名を改名して動作を維持し、Unit・ライブラリ・freestanding・未保持の宣言を区別。 | `ABI/internal_names`、`names/*`、[保持集合の試験](task-2.md) |

[タスク5](task-5.md)で、既存124入力を両プロファイルで変換した248結果のうち、115件は起動部に限った変更、133件は完全一致と確認した。モジュールと対応する単一ファイル版の44結果は18件が起動部だけの変更、26件が完全一致だった。

16ビットの値と後始末は実ターゲットのIRおよびAVRシミュレータで確認した。実機・完全な組み込みSDKによる検証は行っていない。この記録は当該作業ブランチでのWindows検証結果である。

独立担当者は実行時と作業中の5ファイルの一致、30ログのハッシュ、全13要件と掲載例を照合し、タスク7をAPPROVEDと判定した。
