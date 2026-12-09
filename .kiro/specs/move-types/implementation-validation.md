# move型の実装検証

2026-11-11 JST。`#[move]`とそれを含むstructの分類、移動後使用の拒否、参照との競合、分岐・loop・defer、診断回復、生成Cと利用文書を検証した。これは[工程進行の委任](workflow-delegation.md)に基づく技術的な判定であり、正式な利用者承認・merge・releaseは保留する。

## 対象版と証拠

- feature開始版: `79d745aaa28a4c5be7611d128a0b569d44f4ace5`。
- 最終回帰の対象版: `7d881ac2b042f58bde8e31f7fd2f5cf8df4f1212`、開始時clean。task 6ではコンパイラ・テスト・設定を変更しない。
- 現行binaryのSHA-256: `10b0360423ccb53f48bf7d69672ea321740e82afd4099b56a8fd3b4d860b7fb0`。
- 隔離した開始版binaryのSHA-256: `fef36e245f9b0461f409feb93f3763f5febe3a5c01efe6be666e71a6ae55a56d`。git archiveの1,109入力を隔離buildし、build前後のhash不変と`cargo build --locked --offline --bin cytlusc --target-dir .../original-build`のexit0を保存した。
- task 6の完全なcommand・stdout/stderr・終了コード・PATH・入力hashは`target/move-types/task-6/`。`baseline.json`と`evidence-audit.json`で検証終了時までの1,142追跡入力の不変を確認した。後続の完了記録だけの更新は、別の最終manifestとcommit照合で結び付ける。

環境はWindows、Rust/Cargo 1.99.1、GCC 16.2、Clang 23.1.3、cccc 1.8.0。検証プロセスのPATH先頭へ`C:/msys64/ucrt64/bin`を置き、ユーザー共通設定は変更していない。

## 標準検証

`pwsh -NoProfile -File tests/run_compact.ps1`は14段すべて成功し、全体exit0。完全ログは`target/test-logs/20261110T210921110Z-7b5821e5cfbd4f32a5508bf257815b18/`。外側のcommandと入力は`standard-14/`に保存した。

| 段 | 結果 |
|---|---|
| Rust | 27群1,375成功、失敗/ignored 0。move契約74件・flow unit 13件を含む |
| snapshot | 122/122 |
| arith | 9,564/9,564 |
| GCC/Clang E2E、各O0/O2 | 各122/122、計488実行 |
| GCC/Clang C23 | 各1/1（標準入口の選択例） |
| contract / order-contract | 1/1、140/140 |
| order | 4/4 |
| float / float-release | 18/18、47/47 |

失敗、skipped、ignoredは0。`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`もexit0（`fmt/`、`clippy/`）。新しい振る舞いの実装は前taskで完了しており、task 6のREDはN/A。各実装の元のREDはtask別記録で確認した。

## 開始版との互換性

| 確認 | 結果と証拠 |
|---|---|
| 全E2Eの生成 | 122例×hosted/freestandingの244比較。終了値・生成C・診断の実bytesが全一致。`compare-original-generation.py`、`original-generation/results.json` |
| 全E2Eの実行 | `tests/e2e/compare_baseline.ps1`でGCC C11 O0 / Clang C11 O2、244比較・両版計488実行。exit、timeout、stdoutが一致。`original-e2e/compare.json` |
| C・stderrの追加照合 | `audit-e2e-comparison.py`で変換と実行の全stdout/stderrを実bytesで比較。不一致0。Cコンパイラの診断は各生成sourceの実pathだけを正規化し、その他は完全一致。`original-e2e/parent-audit.json` |

122例は変換に成功する既存corpusで、非ゼロのprogram終了値もそのまま比較する。拒否例の互換性は標準Rust契約と、下記の関連matrixの成功・拒否を含む343変換の終了値/診断/C不出力照合で補完する。

`compare_baseline.ps1`は各段のstdout/stderrとrunのexit/timeoutを保存するが、段ごとのcommand JSONは保存しない。変換とC compileのexit0はrunまで到達した事実から確認し、具体的な起動引数は保存したrunnerのhash、外側command、環境から確定する。保存されていないmetadataを取得済みとは扱わない。

既存`eo_read_order`には両版ともClangの`-Wunused-value`警告が1件ある。生成source名以外の内容、行/列、終了値は同じ。初回の追加監査は「C compileのstderrが空」という仮定で失敗したため、旧scriptとログを残し、診断の一致を検査するよう訂正した。製品側の失敗ではなく、既存の警告を隠していない。

## move実行と関連機能

moveの[task 5.1](verification/task-5.1.md)は28ケース×16構成×両profileの896実行、48 build、902観測を完了した。ログは`target/test-logs/moves/20261110T202026219Z-9384/`。compiler・fixtureの同一性を確認し、全commandの開始状態・timeout・exit・実stdout・空stderrを独立に照合した。値だけ/traceだけを変えた負対照も検出できる。

関連8系統は同じ入力、起動条件、GCC/Clangのversion全文、現生成C/診断の一致を確認して完全ログを再利用した。現行toolの実pathとSHAも保存したが、古いログに存在しない過去toolのSHAまで照合済みとは主張しない。

| 系統 | 保存済みログ（`target/test-logs/`以下） | 現行binaryの変換比較 |
|---|---|---:|
| 評価順序 | `evaluation-order/matrix-20261109T154046178Z-10732` | 64 |
| defer | `defer/20261109T154854902Z-25708` | 2 |
| 配列境界 | `array-bounds/20261109T154931008Z-34024` | 2 |
| module | `modules/20261109T155245447Z-40908` | 22 |
| 到達可能性/freestanding | `reach-freestanding/20261109T155402330Z-50688` | 2 |
| freestanding | `freestanding/20261109T155413041Z-4000` | 245 |
| 参照 | `references/20261110T124213563Z-48424` | 2 |
| repr(C) | `repr-c/20261110T124307951Z-24476` | 4 |

合計343変換でexit・stdout・stderrの不一致0。入力hashの比較は`related-generated-comparison/input-comparison.json`、結果は同directoryの`results.json`。全16,906保存commandの実streamをmetadataと照合し、各summaryの成功を確認した（`related-log-audit/results.json`）。新しい実行896件や参照の既存実行2,112件と、生成比較343件・保存command件数は区別する。

監査helperの初回にはPATH上のtool解決、`gcc`と`gcc.exe`のargv0によるversion表記、負対照に含むbare CRの読込に誤った仮定があった。起動tokenを維持し、保存streamをbytesから読み、最終`related-log-audit-exact-streams`はexit0。過去の失敗ログも保持した。

## 文書・要件・設計

[全44 ACの対応表](acceptance-coverage.md)を、67の契約source参照、74件の成功ログ、実行matrixと利用例へ照合した。要件7群すべてに証拠があり、AC 6.4の開始版比較とAC 7.5の最終回帰も完了した。

[task 5.2](verification/task-5.2.md)の利用例は4受理例×両profile×GCC/Clangの16実行、8拒否例×両profileの16検査。例のsourceはログと一致し、診断1件・message・行/列・空C出力を確認した。文書runnerの負対照2件、既存参照例2実行/2拒否も成功。文書と実装で修正した7分類の不一致は同記録に列挙している。

MoveDeclarations → MoveFlow/MoveReferences/MoveDefer → SemanticModel → ValidatedProgram → codegenの方向を確認した。所有の状態は意味解析内だけにあり、型付けやcodegenで再推論しない。独立した正常関数を検査し、不完全な関数の結果だけを破棄する。新しい外部依存、runtime所有flag、heap、自動解放、C ABIの拡張はない。

固定designとの差分は[自己代入の設計補足](verification/self-assignment-fix.md)のprivateな位置記録と`sequencing.rs`への受け渡し。厳密なC警告下で有効なmove自己代入を実現するため、別途レビューした。`references.rs`は既存accessorで足りるため変更せず、`ownership-review.md`は過去の仮決定として保存した。利用規則は現行LANGUAGE_SPECとsteeringへ反映済み。要件・元設計・レビュー済みtask計画のhashを維持し、task本文は進捗checkbox/記録以外変えていない。

## 複雑度と独立レビュー

`cccc --no-cache --table <files...>`とJSONを同じcccc 1.8.0・cwd・設定で実行した。既存7ファイルは開始版と現行版を、追加3ファイルは現行版だけを測定した（新規の前値はN/A）。各commandはexit0、全対象のparse errorは0。

| 対象 | 関数数 | 認知合計/最大 | 循環合計/最大 |
|---|---:|---:|---:|
| 既存7、開始版 | 1,143 | 1,241 / 60 | 2,347 / 43 |
| 既存7、現行版 | 1,159 | 1,261 / 60 | 2,381 / 43 |
| 新規3、現行版 | 185 | 358 / 30 | 473 / 22 |

既存最大の`typing::finalize`は60/32、`render_expression_without_ordered_values`は47/43。追加部分で最大の`check_expression_inputs`は30/22、`expression_uses`は20/16、`check_loop`は14/8。関数の責務・構文走査・診断回復・反復の収束をレビューし、数値だけを理由とした分割は行わない。詳細は`complexity/results.json`と各table/JSON。

新規native reviewerの起動はhostのthread上限で失敗した。その後、既存native childを再利用し、子が自己代入補修以外のtask 1〜5.2とtask間契約を、親が子の自己代入補修hunkと直接callerをレビューした。各担当が自作の範囲を独立承認から除外し、双方APPROVED。子が最終回帰証拠も読み取りで確認し、APPROVEDとした。両者ともfresh contextではなく、一人のfresh reviewerが全体を確認したとは主張しない。Geminiの文章補助レビューは独立統合レビューの代わりにしない。

## Validation Report
- DECISION: GO
- MECHANICAL_RESULTS:
  - Tests: PASS。標準14段、実行物、開始版比較、関連回帰照合、fmt/clippyはいずれもexit0。
  - TBD/TODO grep: CLEAN。変更Rustとtests/movesに未解決候補なし。
  - Secrets grep: CLEAN。対象の秘密鍵・既知token形式候補なし。
  - Smoke boot: PASS。生成Cを896回のmove matrix、488回の通常E2E、488回の開始版比較で実行。
- INTEGRATION:
  - Cross-task contracts: PASS。属性/分類、解決表、所有flow、参照、defer、診断と生成Cが接続する。
  - Shared state consistency: PASS。宣言spanで束縛を識別し、関数単位で不完全な結果を破棄する。
  - Boundary audit: PASS。隣接specの契約を維持し、再検証の条件を満たした。
- COVERAGE:
  - Requirements mapped: 7/7群、44/44 AC。
  - Coverage gaps: なし。
- DESIGN:
  - Architecture drift: 自己代入の位置記録を設計補足でレビュー済み。
  - Dependency direction: 違反なし。
  - File Structure Plan vs actual: 既存accessorの再利用と過去メモの保存を除き対応。上記補足を参照。
- OWNERSHIP: LOCAL
- UPSTREAM_SPEC: N/A
- BLOCKED_TASKS: なし。task 6を含む全10 leaf taskが完了。
- REMEDIATION: 必須修正なし。
