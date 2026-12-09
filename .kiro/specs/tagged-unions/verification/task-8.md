# Task 8: 統合回帰・独立レビュー（未完）

2026-11-16 UTC。Task 7.3 の `2a18f8211fc4bcc1a1afdad2c75f6dc744190464` を実測した。継続branchは `test/tagged-unions-completion-20261116`、分岐元の `feat/tagged-unions` は `4fce3c153aa575581fcaecb52b3c1327dd0d46b4`。Task 8の変更はCIへの専用検証追加と本記録・再開状態のみで、Rust/Cargo・既存fixture・CSV・snapshot期待値・既存runnerを変更していない。Task 7の実測と同じ関連入力を使用する。

## 実測と証拠

重い実行はcontroller一名が各群を直列実行した。Debian 13 x86_64、Rust/Cargo 1.100.0、GCC 14.2.0、Clang 19.1.7、PowerShell 7.5.4、Python 3.12.14、cccc 1.8.0。実体・版は `target/tagged-unions/task-8/toolchains.json`、40個の外側commandの引数・cwd・UTC・timeout・開始/終了・exit・入力manifest/両stream hashは各 `<検証名>/command.json` と `progress.jsonl` にある。原本は上書きしない。

| 検証 | 結果 |
|---|---|
| `pwsh -NoProfile -File tests/run_compact.ps1` | **exit 1**。先頭12段のみ成功。Rust 1,464、snapshot 122、算術9,564、C11 E2E 4×122、C23予約名probe 2、出力契約、評価順序契約140、C11評価順序4構成。floatとfloat-releaseは失敗扱い。 |
| `cargo fmt --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0 |
| 評価順序 `-Standards c99,c17,c23` | exit 0、追加12構成。compactのC11と合わせ16構成。 |
| E2E gcc/clang × O0/O2 × c99/c17/c23 | 12回すべてexit 0・各122件。compactのC11と合わせ16構成・1,952観測。C23の部分probeは追加観測として区別する。 |
| `tests/modules/run_matrix.ps1` | exit 0、全16構成 |
| `tests/reachability/run_freestanding.ps1` | exit 0、32観測 |
| `tests/parentheses/run_parentheses.ps1` | exit 0、16構成・各311 typed operator/side casesとLRLR trace |
| 証拠archive契約 `python3 -m unittest discover -s tests -p test_evidence_archive.py -v` | exit 0、25件。下記のbytecode出力差のみ。 |

compactの完全ログは `target/test-logs/20261116T042841499Z-fcd7b723be5e427c91970e90c623f4a1/`。float候補は `target/test-logs/float/candidate-20261116T043135482Z-27756/`。16通常構成＋独立校正2件は全18記録 **unverified**。8,596個の測定は全てqualifiedだが、record全体の適格性ではない。CRT同定はWindows PEのみで観測される既知制約に該当し、float-releaseは適格な完全candidateがなく失敗した。`tests/float/README.md` の現sourceの検証状況を参照する。掲載qualificationやreaderを変更していない。

40外側command中39個は `inputs_unchanged=true`。archive契約だけはPython importが、実行前に存在しなかった `tests/__pycache__/test_evidence_archive.cpython-312.pyc` と `tools/__pycache__/test_evidence.cpython-312.pyc` を出力したためfalse。`evidence-contract/input-delta.json` と `generated-output-audit.json` に前後hashを保存した。今回生成したその2ファイルだけを照合後に除き、元の全入力が一致することを確認した。元のfalse記録をtrueへ変更していない。

## 素の既存runnerと隔離コピー

素のtagged-unions入力では `tests/{references,moves,defer,array_bounds}/run_matrix.ps1` は各 **exit 1**。生成Cのhosted/freestanding変換は成功したが、Unixでは `<構成>/hosted` という実行ファイルの下へケースログdirectoryを作ろうとして最初の観測前に停止した。4 runnerは開始版 `37ecfff` と同じ内容で、今回の変更による不具合ではない。原本は `pristine-*/` と元worktreeの `target/test-logs/{references,moves,defer,array-bounds}/` に残した。

補足実測は、同じ `2a18f82` の別のdetached worktree `/workspace/newlang_to_C-tagged-regression-overlay-20261116` だけで行った。

- PR #63の `c86a8e4c7acafd406d65166cd9403a9133704df5` の5ファイルをそのまま適用し、全blob一致を確認した。公開対象branchへ重複実装していない。
- moves/defer/array_boundsでは各runnerのケースログ引数1箇所だけを `observations/` 配下へ移した。
- Rust/Cargo、全Cytlus入力、既存CSV、driver/recordの期待値は同一。全8個の生成C（4群×2profile）は素の実行結果とバイト一致した。
- 適用patchは `regression-overlay.patch`、由来と8変更ファイルは `overlay-provenance.json`。このoverlayをcommit/pushしていない。

| 隔離コピーでの補足検証 | 結果 |
|---|---|
| references | exit 0、hosted 1,056＋freestanding 1,056＝2,112 |
| moves | exit 0、448＋448＝896 |
| defer | exit 0、704＋704＝1,408 |
| array bounds | exit 0、2,144＋2,144＋returning-handler 48＝4,336 |
| 参照検証の失敗注入 `test_validation.py` | exit 0、通常/-O/PYTHONOPTIMIZE=1の29×3＝87シナリオ。外部processは模擬。 |
| 参照 `docs.py` / `negative.py` | 通常/-O/-OOの各3モード、実コンパイラですべてexit 0 |

補足matrixの8,752観測は、固定CSV・実引数・実stdout/stderr・exitを `audit_outputs.py` で再照合した。array returning-handlerの48件のみ、既存契約どおり意図したtimeoutを要求する。他のケースと今回のtagged-unions専用runnerでは開始失敗・timeoutを成功へ置き換えない。隔離コピー成功は、素のrunnerの成功や標準セット全体の成功を意味しない。

## 開始版との非enum比較

元Task 1のWindowsで保存したignored manifest/203 artifactはこの環境にない。以前の記録だけで検証済みとはせず、immutable開始版 `37ecfff78f217d7b720e66e789221faabe2691c9` を別worktreeで同じRust 1.100.0から `cargo build --locked --offline --bin cytlusc`（exit 0）した。39 Cargo/source入力とcompiler hashは `baseline-build/build.json` で照合できる。

`legacy_compare.py` は同版のGit blobから加算・struct・diamond module・参照・move・deferの元fixture/driverを復元し、通常関数名matchと拒否5分類を今回固定した。計23入力（元blob17＋新規再構成6）の由来/hashは `legacy/inputs.json`。後者を元のWindows入力そのものとは扱わない。

正常7・異常5を旧/新コンパイラへ同じ絶対source pathで渡し、各40観測（生成/診断12、C compile 14、runtime 14）を実行した。**全40組の生stdout/stderr・exitと生成C7組が一致**し、gcc/clang C11/O0で固定runtime oracleにも一致した。欠落・exit・stdout・stderr改変を検出する4負対照も通った。command、完全stream、生成C、compiler/input hashと結果は `legacy/`。今回のLinux代表入力比較であり、全既存programの全組合せ比較ではない。

## cccc比較と静的監査

cccc **1.8.0**、両版とも `--no-cache --no-config --lang rust` と同じ変更Rust集合でJSON/`--table`を実行し、4回すべてexit 0。集合は `git diff --name-only 37ecfff HEAD -- '*.rs'` から固定し、srcだけでなくRust統合テストも含めた。`cccc-cohort.json`、`cccc-{before,after}{,-table}/`、`cccc-comparison.json` に全対象・実体hash・生結果・上位8関数を記録した。

| 指標 | 開始版 | 今回 |
|---|---:|---:|
| 対象Rustファイル | 24 | 29（新規5） |
| 関数（closure含む） | 2,135 | 2,541 |
| parse error | 0 | 0 |
| 認知的複雑度合計 / 最大 | 2,499 / 60 | 3,219 / 60 |
| 循環的複雑度合計 / 最大 | 4,402 / 51 | 5,370 / 53 |

既存の高い関数は `typing::finalize`（認知60のまま）、`lexer::next_token`（54→58、循環51→53）、`semantic::analyze_statements`（50→56）。追加5ファイルはcodegen/parser/semanticのtagged_unionsと統合テスト2本。数値だけを下げる分割は行っていない。Task 7/8自体にはRust変更がない。

feature差分のmarker監査で新規TBD/TODO/FIXME/HACK/XXXは0。既存READMEのTBD1件のみ。credential候補46件はlexer/parser等のtoken変数とprivate member `a.secret` の拒否テストで、認証情報はない。`source-audit.json` を参照。

## 独立レビューとCI追加

fresh nativeの別担当2名が、全58基準と60直接Rust test、完成計画/ValidatedProgram・CNames・ledger・参照/所有/defer・module/reachabilityの境界を独立に確認した。Task 7の1,408観測・1,463 command、docs 3モード、今回の比較・cccc・補足回帰の完全ログを再利用し、重いsuiteは重複実行していない。LOCAL実装の必須修正はない。cccc対象にRust統合テストを含める指摘は実行前に反映した。最終報告は `review-coverage.md` / `review-boundary.md`。

CIに専用runner契約、全32構成の実生成C matrix、docs通常/-O/-OOを追加した。既存のalways証拠pack/uploadを利用する。Windows jobはarchive契約だけであり、Windows機能検証の代わりではない。公開後のexact HEAD/CIは別のpublication記録で読む。本記録時点では新HEADのCI成功を主張しない。

## Validation Report

- DECISION: **NO-GO**
- MECHANICAL_RESULTS: 標準suite FAIL（exit 1）、素の既存4 runner FAIL（各exit 1）。実生成Cのlivenessと上記の独立回帰・代表互換比較はPASS。新規marker/credentialなし。
- INTEGRATION: 全58基準の実装入口とcross-task contracts/設計境界にLOCAL必須指摘なし。対応する60 Rust testは今回の完全Rustログでも全て成功。9.7/10.5の最終統合ゲートは上記失敗により未完。
- DESIGN: 完成計画/検証済み境界からの逆依存、enum ABI公開、payload借用、heap/自動解放等の境界拡張なし。
- OWNERSHIP: **UPSTREAM**
- UPSTREAM_SPEC: runnerはsecond-class-references（PR #63）、move-types、defer-statements、array-bounds-checks。float適格性はc-target-fidelity。
- BLOCKED_TASKS: Task 8は `[ ]` のまま。Windowsでの専用32構成と標準セットは未実行。標準セットが要求するWindows float適格性確認は **MANUAL_VERIFY_REQUIRED**。元Windowsの203 artifactは再検証できていない。
- REMEDIATION: runnerの正規修正を各所有元で取り込んだ版で素の4 matrixを再検証する。PR #63を重複実装/変更しない。`tests/float/README.md` の必須Windows環境で完全16+2候補とfloat-releaseを実行し、適格性を確認する。依存するtagged-unionsと各回帰を、その入力版と既存証拠の一致を調べてから再検証する。reader/期待値/allowlistの緩和で通過させない。

## Verification Result

- STATUS: **NOT_VERIFIED**
- CLAIM_TYPE: TASK / FEATURE_GO
- CLAIM: Task 8完了、およびtagged-unionsの技術的GO。
- EVIDENCE: 上記の入力版・40 command・完全ログと独立レビュー。集約監査 `target/tagged-unions/task-8/audit.json` SHA-256 `717302685f1495f043609bd83c5693f43a9327af046132e16908edd89f81a08b`、非enum結果 `dc73a40fc008115d2434321f6a63ece1248ec4a0addd7d4dc8c1280407503c6d`、cccc比較 `c74fa053656ec2adf6d9b877ce36778637a468d4368d6b0d88455ee32207b874`、隔離patch `71785286dff4502cc60119899b7f0f78f1f4007f2922e67924349b75577cd51c`。
- GAPS: 素の標準/既存runner失敗、必須Windows環境、元Task 1生証拠。成功した部分の実測と区別する。
- NOTES: 要件/設計の仮許可は維持し、正式human承認・feature_goはfalse。merge/auto-merge/release/deployは行わない。復元用archive/bundleの対象SHAと公開/CI結果は `target/test-evidence/tagged-unions-20261116/` に保存する。

## Windowsでの再検証（2026-11-16 JST）

上記のLinux記録で残った不足を、同じ入力版のWindows機で実測した。対象は `a2d503a814e87657ee020e282375ce3daff7795f`（`2a18f82` からの差分はCI・spec・本記録のみで、`src/`・`tests/`・Cargo設定は同一）。作業ツリーはclean。Windows 11、gcc 16.2.0（MSYS2 UCRT64）、clang 23.1.3、PowerShell 7.7.0、Python 3.14.9、cargo 1.99.1。各段は一名が直列に実行し、ほかの重い処理を並行させていない。

| 検証 | 結果 |
|---|---|
| `pwsh -NoProfile -File tests/run_compact.ps1` | **exit 0**。14段すべてok。Rust 1,464、snapshot 122、算術9,564、E2E 4×122、C23 probe 2、出力契約、評価順序契約140、評価順序4構成、**float 18/18**、**float-release 47/47** |
| `tests/tagged_unions/test_matrix.ps1` | exit 0、契約33件 |
| `tests/tagged_unions/run_matrix.ps1` | exit 0、32構成・1,408観測 |
| `python3 tests/tagged_unions/docs.py` | exit 0、受理4・拒否9・29 command |
| 素の `tests/references/run_matrix.ps1` | exit 0、hosted 1,056＋freestanding 1,056 |
| 素の `tests/moves/run_matrix.ps1` | exit 0、448＋448 |
| 素の `tests/defer/run_matrix.ps1` | exit 0、704＋704 |
| 素の `tests/array_bounds/run_matrix.ps1` | exit 0、2,144＋2,144＋returning 48 |
| Task 1の元Windows証拠との比較 `node target/tagged-unions/task-1/compatibility.cjs compare target/debug/cytlusc.exe` | exit 0、203 artifact・12ケース・40観測のbyte/exitがすべて一致 |

各段のstdout/stderr・exit・UTC開始/終了は `target/tagged-unions/task-8-windows/`（`steps.tsv` SHA-256 `7de1e8eeb455fb018e7e50d0f9644ba3cff948f42f577bfcd8be22b9336c75ba`、`toolchains.txt` `d65d26dc708b72036749f706de472556a2f6cdf0e04f40b0cb95265d8ba9af13`、`run-compact.stdout.log` `75c83ae24a8afcec01e75534b410b2c3ece667ff453af5a1397cda7fb30500b8`、`compatibility.stdout.log` `ac8a192e97dcda2f9c98bba4ccd8b5bc9a5ffc4b761c3978d8aca1c890dbcc9a`）。標準セットの完全ログは `target/test-logs/20261116T134151156Z-18151a0bbe1343e5a269f2af5dd92a5f/`、Task 1比較は `target/tagged-unions/task-1/compare-2026-11-16T14-05-23-702Z`。PR #64のCI（Linux `test`、`evidence-contract` Linux/Windows）も同じheadで成功した。

素の4 runnerがLinuxで観測前に止まる件は、Windowsでは実行ファイルに `.exe` が付きパスが衝突しないため発生しない。Linuxでの修正はPR #63の範囲で、tagged-unionsの変更に起因しない（上記のとおり開始版でも同じ内容）。

## Validation Report（Windows再検証後）

- DECISION: **GO**（技術的GO。正式human承認は保留）
- MECHANICAL_RESULTS: Windowsで標準セット14段、tagged-unions専用の契約・32構成・文書例、素の既存4 runner、Task 1元証拠との40観測比較がすべて成功。Linuxの独立回帰・代表互換比較・cccc・CIも成功。
- INTEGRATION: 全58基準と境界の独立レビューにLOCAL必須指摘なし（上記）。
- OWNERSHIP: Linuxの素の4 runnerのパス衝突はUPSTREAM（PR #63）。tagged-unionsの技術的GOを妨げない。

## Verification Result（更新）

- STATUS: **VERIFIED**
- CLAIM_TYPE: TASK / FEATURE_GO
- CLAIM: Task 8完了、およびtagged-unionsの技術的GO。
- EVIDENCE: 上記のLinux記録とWindows再検証の全ログ・hash、独立レビュー、CI成功。
- GAPS: Linux上で素の既存4 runnerを動かすにはPR #63が必要（tagged-unionsの範囲外）。
- NOTES: 要件/設計の仮許可を維持し、正式human承認は保留。merge/release/deployは行わない。
