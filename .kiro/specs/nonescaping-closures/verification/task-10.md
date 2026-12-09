# Task 10: 無名関数の本体をCから実行する

検証済みプログラムからhelper本体、作成地点での環境初期化、記述子の転送、型付き間接呼び出しを生成できた。Task 10は独立レビューを通過した。公開CLIの成功経路はTask 11、標準14群を含む機能全体の完了判定はTask 14に残る。正式承認は保留。

開始HEADは `3b5e2a6b3766a32f7c5a13a0542b85a96388c894`。編集前の作業ツリーはcleanだった。要件・設計・tasksのLF正規化と完了checkbox正規化後のSHA-256は仮承認記録と一致した。完全値は `target/nc10-evidence/approval-hashes.json` に保存した。承認記録とタスクのcheckboxは変更していない。

## 受入条件と実装

要件1.2、1.3、2.1、2.2、3.1、3.4、3.6、4.1を確認した。設計に節番号はないため、「意味解析から生成器へ渡すデータ」「作成と呼び出しのC表現」「エラー処理と実装の検証」を照合した。

- `src/codegen.rs` は現在の描画文脈を `BodyId` で保持する。通常関数とhelperは意味表、一時値、戻り値名、評価計画の台帳をそれぞれの本体から取得する。
- `src/codegen/closures.rs` は既存の宣言に対応するstatic helperを描画する。親の作成計画に従って専用の自動記憶域へ値をコピーし、同じ型付き関数ポインタと環境ポインタの記述子を渡す。空の捕捉ではnullを渡す。helper間の関数ポインタのキャストは使わない。
- 捕捉の読み取りは宣言位置に対応する環境フィールドを使う。内側でさらにリテラルを作る場合は、親の環境に記憶された値からコピーする。matchとfor-eachの束縛は既存の専用一時値を使う。
- `src/cnames/closures.rs` はリテラルの `BodyId` ごとに一時値と戻り値名を割り当てる。Legacy一時値の種類、集成値の保存先、評価用一時値の型は既存の列挙処理を共有する。捕捉環境は通常の式一時値の共有対象に入れない。
- `src/validated.rs` と名前割当は、子本体だけにある算術・変換・境界検査・文字列処理も保持する。ASTは記録済みの親子関係から取得し、spanの包含だけで親子を推測しない。
- 後始末は既存の `render_defer` で一度描画し、return等の脱出経路で再利用する。helperごとに独立した後始末フレームを開始する。

## REDで確認した失敗

`target/nc10-evidence/` に各コマンドのargv、cwd、PATH、終了値、完全なstdout/stderr、対象ソースのSHA-256、実行ファイルのSHA-256を保存した。

`red-snapshot.*` の `cargo test --locked --offline --lib closure_execution_snapshot -- --nocapture` はexit 101。実際に解析した入力を既存生成器へ渡すと、間接呼び出しに直接関数IDを要求してpanicした。接続後の `green-snapshot.*` はexit 0。

生成Cの最初の実行行列では、matchの式guardにあるリテラルが未初期化のpattern束縛を捕捉した。値22自体は一致したが、期待trace `0: 1 2 3 4 => 22` に対して `0: 1 2 5 6 => 22` となり、16条件すべてで別のarmを選んだ。失敗は `runtime-first/` に保存した。

根因は `ReferenceTable::binding_uses_in` が直接の名前使用だけを列挙し、既に記録されていた作成時の `capture_reads` をguardの依存に含めなかったことだった。作成位置がguard内にある捕捉読み取りも合流し、既存のguard前初期化経路へ接続した。式版のtraceと文版の期待値79の両方を回帰入力に加えた。修正後は両方とも全条件で一致した。

試験入力を整える途中で、Unit戻りに `return;` や値付きreturnを使った試行は既存の構文・意味規則で拒否された。`unit-return-{first,second}.*` に残し、採用したUnit試験は末尾まで実行して戻る既存の形式にそろえた。受理規則は変更していない。

## 最終候補の検証結果

| 対象 | コマンドと証拠 | 結果 |
|---|---|---|
| libと関連28群 | `final-contracts.*`。全argvはJSONに保存 | 29群、1,665件成功、exit 0 |
| 実生成C | `python -X utf8 -B tests/nonescaping_closures/runtime.py --output target/nc10-evidence/runtime-final`、`runtime-final.*` と `runtime-final/results.json` | 11入力×16条件の176実行が一致、529コマンド、exit 0 |
| 既存入力の互換性 | `tests/nonescaping_closures/compat.py run`、`compatibility.*` と `compat/` | 正常566件・拒否70件の終了値・生成C・診断がバイト一致、負対照3/3を検出し復元後も636件一致、exit 0 |
| 互換記録の再検査 | `compat.py check target/nc10-evidence/compat`、`compatibility-check.*` | exit 0 |
| build | `cargo build --locked --offline`、`build.*` | exit 0 |
| fmt | `cargo fmt --all --check`、`fmt.*` | exit 0 |
| Clippy | `cargo clippy --locked --offline --all-targets -- -D warnings`、`clippy-final.*` | exit 0 |
| 差分 | `git diff --check`、`diff-check.*` | exit 0 |

実行試験はGCCとClang、C99とC23、O0とO2、hostedとfreestandingを組み合わせた。全条件で `-pedantic-errors -Werror=incompatible-pointer-types -Werror=implicit-function-declaration` を指定した。freestandingは `-ffreestanding -fno-builtin` 付きでobject化し、外部trap handlerを持つ観測用ホストへリンクした。入力、観測用C、期待値は `tests/nonescaping_closures/runtime/` に置いた。期待値はCytlusソースの規則から決め、生成Cから作っていない。

しきい値変更後は29、遅延作成は9→3の順で履歴93、捕捉なしのUnit呼び出しは44、struct戻りは108、入れ子の2具体化は9、再帰は110となった。Unitのhelper自身と呼び出し側にあるdeferは履歴123となった。別moduleへ同署名の異なる環境を転送する集成値例では17・39・89・165を確認した。評価順と未選択の枝は戻り値だけでなく副作用traceでも比較した。生成時にはdefaultと明示KeepSetのCも一致させた。

親も最終候補のRust71ファイルと一致する別コピーで計算200実行、順序96実行、文guard8実行、拒否対照4件、捕捉値を後から上書きする負対照24件を確認した。記録は `../closure-declaration-controls-2sgo_75m/exec-candidate-rqwn_zz5/` の `snapshot.json`、`after-runtime-summary.json`、`scope-runtime/results.json`、`mutants/results.json` にある。

## 複雑度と再現情報

編集前に6ファイルのCCCC測定を保存し、guard修正の前に `references.rs` も追加測定した。開始HEADから保存した `baseline/` と最終候補の同じRust7ファイルを同じ設定・版で比較した。`baseline-cccc-{json,table}.*` と `final-cccc-{json,table}.*` はどちらもexit 0、解析エラー0件。file_countは7、function_countは746→786。追加したPythonと観測用Cも12ファイル・38関数、解析エラー0件だった。`.cyt` はCCCCの対象外として実行試験で検証した。

`render_expression_without_ordered_values` は認知的複雑度51→55、循環的複雑度50→52。新設した `capture_source` は11・8、`generate_closure_bodies` は5・4。数値を下げるためだけの分割はしていない。

`provenance.json` にHEAD、変更ファイルとRustソース全体のSHA-256、使用ツール版を保存した。候補CLIのSHA-256は `439b81a3dcc6253e8b1d7e88a220a33947cab4bd0f57f17151ad9bb5d61d4c22`、信頼済み開始実体は `517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5`。実行行列ではCコンパイラと各実行ファイルのSHA-256も記録した。

MCPは専用checkoutと世代 `2026-11-28T00:29:04Z` を確認した。変更先にはmetadata_changedまたはnot_trackedがあったため、実ソースを補完した。索引の完全性は主張しない。対象の設計・コード間に未解決の食い違いは見つからなかった。

日本語の補助lintと翻訳調検査はSudachiPy不足でexit 1となった。ログは `document-{lint,calques}.*` に保存した。依存追加は行わず、本文の見出し、数値、根拠と制約を目視で点検した。補助lintの成功とはしていない。

公開CLIの暫定診断は解除していない。標準14群と機能全体の完了判定は親の後続工程で扱う。正式承認は保留している。

## 独立レビューと完了確認

独立査読者はタスク10を APPROVED と判定した。親はレビュー後に最終提出物のSHA-256と仕様3文書の仮承認ハッシュを照合した。式と文の両形式で、ガードが使うパターン変数は捕捉前に初期化される。

親の最終候補では、上記の計算・順序試験に加えて、名前の衝突や同名型を含む8プログラムを計64条件で実行した。helperの仮引数とローカルに生成名と同じ綴りを使う例も、通常関数で書いた比較例と同じ39を返した。証拠は同じ候補の `collision-runtime/` と `helper-locals/` にある。

未統合の引数パターン、スライス、ループ制御、errdeferを組み合わせた試験用コピーでは、仮引数名と本体ごとの標準Resultの扱いを調整した。ライブラリ1,181件と生成Cの64実行が成功し、スライス要素を値にコピーしてから捕捉する例は79を返した。スライスを直接捕捉する例は両プロファイルで拒否された。調整は `../completed-features-integration-check-8bnd8oe8/task10-work-ljwdkwua/`、実行結果は `../closure-declaration-controls-2sgo_75m/exec-candidate-t3rpgx0x/integration-runtime/` に保存した。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: タスク10の本体生成、値捕捉、同期転送と間接呼び出しを実生成Cで検証し、独立レビューを通過した。
- EVIDENCE: Rust 1,665件、生成C 176実行、互換636件と負対照3件。親の独立測定と対象版の照合は上記の通り。
- GAPS: 公開CLIの成功経路はタスク11、機能全体の検証は後続タスクで扱う。
- NOTES: 正式承認は保留。
