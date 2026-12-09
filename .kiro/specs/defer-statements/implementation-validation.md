# defer-statements 実装検証

2026-11-09 JST。branchは`feat/defer-statements`（`feat/array-bounds-checks`の上に積む）。開始commitは`b2a2c2e`、検証一式の対象revisionは`7747f5b64d516870744c2ddcc1df2224f98bc960`（作業ツリーはclean）。工程は[委任](workflow-delegation.md)に基づく仮決定で進めた。規則の元の`.kiro/steering/ownership-review.md`の`OWN-DEFER`も仮決定である。この判定はfeature検証であり、利用者の正式承認・merge・releaseを含まない。

環境はWindows 11 Home X64、PowerShell 7.6.9、Rust 1.99.1（cargo 1.99.1）、MSYS2 UCRT64のGCC 16.2.0・Clang 23.1.3、cccc 1.8.0（`target/defer-task23/host/provenance.log`）。gccを使う検証はBashツールから`pwsh`で起動した。検証一式は他のjobと重ならない状態で1担当が直列に実行した（`target/defer-task23/run.sh`、各段の終了コードと時刻は`target/defer-task23/host/summary.txt`）。

## 判定

- DECISION: GO
- 統合レビュー（Codex、読み取り専用）は3回。1回目（`b2a2c2e..7747f5b`）はNO-GOで、P1はなく、P2 2件（deferの中の評価順序を実行で観測していない、文書とrequirementsの用語の節が`return`もblockの中に書けると読める）とP3 2件（designが実装に同期していない、roadmapの完了範囲）。`b2ceba8`で`tests/defer/`に実引数の評価順序のcase 2件を足して44 caseで16構成を再実行し（hosted 704・freestanding 704）、文書・requirements・designを直した。2回目はNO-GOで、P3 3件（roadmapの本文、要件1.9の例外の未記載、tasks.md 1.2の記述）だけ。`65b7337`で直し、3回目はGO。
- `7747f5b`以後のcommit（`b2ceba8`・`65b7337`）は`tests/defer/`と文書・specの文面だけで、`src/`・`Cargo.toml`・`Cargo.lock`は変わっていない。検証一式の結果は`7747f5b`のものを使い、`tests/defer/`だけを再実行した。

## 検証結果

| 検査 | 結果 | 証拠 |
|---|---|---|
| 標準検証 `pwsh -NoProfile -File tests/run_compact.ps1` | 14段すべて成功、exit 0（Rust 1,248件、snapshot 120、arithmetic 9,564、gcc/clang E2E × O0/O2 各120、C23名前 各1、出力契約 1、matrix契約 140、matrix 4、float 18、float-release 47） | `target/defer-task23/host/standard.log` |
| `tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23` | exit 0、16/16 | `target/test-logs/evaluation-order/matrix-20261108T193801572Z-27592/` |
| `tests/defer/run_matrix.ps1` | exit 0。42 case × 16構成でhosted 672・freestanding 672。統合レビューの後、deferの中の実引数の評価順序のcase 2件を足した44 caseで再実行し、hosted 704・freestanding 704 | `target/test-logs/defer/20261108T194632118Z-12180/`、`target/test-logs/defer/20261108T200611236Z-40036/` |
| `tests/array_bounds/run_matrix.ps1` | exit 0。hosted 2,144・freestanding 2,144・戻るhandler 48 | `target/test-logs/array-bounds/20261108T194711659Z-53856/` |
| `tests/modules/run_matrix.ps1` | exit 0。11 case × 16構成 | `target/test-logs/modules/20261108T195039706Z-52788/` |
| `tests/reachability/run_freestanding.ps1` | exit 0。32件 | `target/test-logs/reach-freestanding/20261108T195201233Z-53372/` |
| `tests/freestanding/run_matrix.ps1` | exit 0。構文960、実行64 | `target/test-logs/freestanding/20261108T195213220Z-52624/` |
| `tests/repr_c/run_matrix.ps1` | exit 0。16/16 | `target/test-logs/repr-c/20261108T195434968Z-57408/` |
| `cargo fmt --all -- --check`・`cargo clippy --all-targets -- -D warnings` | どちらもexit 0 | `target/defer-task23/host/fmt.log`・`clippy.log` |
| cccc 1.8.0（`b2a2c2e..HEAD`で変わったRust 11ファイル、`--no-cache`） | exit 0、1,563関数、解析エラー0。変更前は10ファイル・1,511関数 | `target/defer-task23/host/cccc-after.log`・`cccc-before.log`・`cccc-diff.txt` |
| E2Eの変更前binaryとの比較（`tests/e2e/compare_baseline.ps1`。実行したのは同じ内容の`target/defer-task23/compare_e2e.ps1`） | exit 0。全120 caseを`b2a2c2e`（`target/wt-defer-base`でbuild）と現行のbinaryで変換・build・実行し、gcc C11 O0とclang C11 O2の240件で終了コード・timeout・標準出力が一致。標準出力は240件とも空 | `target/defer-task23/compare-e2e/compare.json`、`target/defer-task23/host/binaries.sha256` |

E2Eの期待の終了コードとの照合は、標準検証のgcc/clang × C11 × O0/O2の4構成で行った。変更前binaryとの比較は上の2構成で、16構成ではない。

cccc（認知/循環）: `semantic::analyze_statements` 32/16→50/22（deferの中の`return`の分岐、`let`の要件1.9の照合、deferの中での照合の省略）、`cnames::collect_statement_expressions` 12/12→15/15、`collect_statement_declarations` 10/10→13/13、`evaluation::statement` 1/6→4/9、`codegen::generate_statement` 14/12→11/12（`return`の生成を`generate_return`へ移した）。新規は`analyze_defer` 2/4、`record_local` 6/4、`parse_defer_statement` 1/4、`render_defer` 1/3、`emit_block_body` 2/3、`generate_return` 1/2。

## 要件の対応

| AC | 実装 | test | 実行の証拠 | 文書 |
|---|---|---|---|---|
| 1.1、1.2、1.6 | `src/token.rs`、`src/ast.rs`の`DeferBody`、`src/parser.rs`の`parse_defer_statement` | `tests/defer_statements.rs`（受理の3つの形、`defer;`・`defer let`・`defer while`・`defer for`・`defer return`・`defer defer`・EOF） | 標準検証 | LANGUAGE_SPEC「defer文」 |
| 1.3、1.4 | `src/semantic.rs`の`analyze_defer`と`Statement::Return`の分岐 | 値を返す関数と`Unit`の関数の`defer { return 1; }`、`defer { return [1, 2]; }`、入れ子の`defer`と`return` | — | 同上 |
| 1.5 | 予約語表（既存の「expected a … name」） | 5つの宣言位置 | — | 同上 |
| 1.7、1.8 | defer文の位置のscopeで解析 | 型・名前・可変性の既存の診断、deferの中の`let` | — | 同上 |
| 1.9 | `DeferShadowFrames`（`record_local`・`record_function`） | 同じblock・入れ子・forの初期化・関数名の後の宣言、修飾した呼び出し、後のdeferの中の`let` | — | 同上 |
| 2.1–2.7 | `src/codegen.rs`の`DeferFrame`・`render_defer`・`emit_defers`・`generate_return` | 生成Cの形（逆順、入れ子、`else if`、ループ、相対indent、一時領域） | `tests/defer/`のcase（[task 2.1](verification/task-2.1.md)） | 同上 |
| 2.8 | 評価計画（`EvaluationPlanner::statement`）と1回の描画 | 評価計画を持つdeferを複数の`return`へ貼る | `tests/defer/`の`args_zero`・`args_one`（副作用のある2つの実引数を左から評価し、2つの`return`へ貼った複製でも同じ順）、評価順序の16構成 | 同上 |
| 3.1–3.4 | 停止の生成は既存のまま | — | `tests/defer/`の`trap_*`・`stop_*`（hostedとfreestanding） | 同上 |
| 4.1 | deferがなければ従来の描画 | snapshot 120件 | 標準検証、E2Eの比較240件 | — |
| 4.2 | `body_expressions`・`cnames.rs`の収集 | moduleの関数をdeferだけから呼ぶ | modules lane | — |
| 4.3 | 同じ描画 | — | `tests/defer/`のfreestanding | — |
| 5.1–5.5 | — | — | 文書の例の実行（`target/defer-task22/examples.log`） | LANGUAGE_SPEC、README×2、steering（[task 2.2](verification/task-2.2.md)） |
| 6.1 | — | `tests/defer_statements.rs` | 標準検証 | — |
| 6.2–6.5 | `tests/defer/` | — | 上記のmatrix | `tech.md`「Defer Matrix」 |
| 6.6 | — | snapshot | 標準検証、E2Eの比較 | — |
| 6.7 | — | — | 本書の検証結果と`target/defer-task23/` | — |

## 記録上の差異（コードに従った）

- 要件1.9（deferした処理が参照する名前の後からの宣言を誤りにする）は、設計の段階で足した。shadowingを名前を変えずにCへ写す既存の方針では、複製先で別の束縛を指すため（`spec.json`の`post_review_changes`）。
- designは「blockの終わりへは常に貼る」としたが、実装は最後の文が`return`のblockの終わりには貼らない。その`return`が貼り終えていて、到達しないCを読みにくくしないため（[task 1.2](verification/task-1.2.md)）。
- 修飾した呼び出し（`util.cleanup()`）は要件1.9の対象にしない。局所変数に隠されないため（Geminiのレビュー、[task 1.1](verification/task-1.1.md)）。
- 既存の`docs/LANGUAGE_SPEC.md`は`if`を「if式」と呼ぶが、コードは値を要する位置の`if`を拒否する（Codexのrequirementsレビューの指摘。本featureでは変えていない）。
- 実装開始時のtasksレビューは担当agentの自己確認だけだった。2026-11-10に最終requirementsとtasksの独立監査を追加し、技術的PASSを確認した（[対象版と結果](verification/final-document-audit-20261110.md)）。人間承認は保留する。
- tasks.mdは承認後に完了のチェックボックスとtask 1.2の文言が変わった。`65b7337`で、最後が`return`のblockには終端の複製を置かないことを明記し、最終design・実装に合わせた。現在のhashと承認時hashを`spec.json`で区別している。
- 実装はCodex、文書の下書きとコードレビュー2回はGeminiへ委譲した。Codexの環境に`pwsh`がないため、各matrixと検証一式は担当agentが実行した。

## 未確認

- Linux（Ubuntu）上の実行とPRのCI。
- `break`・`continue`が入った後の生成（Revalidation Triggers）。
- 長い関数で多くのdeferと`return`を書いたときの生成Cの大きさ。
- 実装時点ではrequirementsの2回目のNEEDS_FIXES修正後のレビューを省略した。2026-11-10の最終文書監査で解消を確認済み（上記記録）。
- 利用者の逐語レビュー。`human_reviewed=false`のまま。
