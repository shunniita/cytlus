# second-class-references 実装検証

2026-11-10。利用者の工程進行委任に基づく技術検証であり、正式な要件・設計・タスク承認、GitHubのmerge、releaseは保留する。

## 現行版の検証

Claudeレビュー後の`ed1b614`と今回の検証入力・利用文書の修正を対象に、標準14段を全体exit 0で確認した。参照66ケースの2,112実行、親版`d6188b2`との244 E2E比較、repr(C)全16構成、負対照、文書例も成功した。関連6群は入力hash照合と現行binaryの337変換の一致により実行証拠を再利用した。

対象版・入力hash・8指摘の対応・完全なcommandとログの所在は[Claudeレビュー対応記録](verification/claude-review-fixes-20261110.md)を参照。技術的GO、人間の正式承認は保留。以下は初回検証の履歴として残す。

## 初回検証の判定と対象

- 判定: 技術的GO。全46 ACの対応、標準検証、実行物、互換性、独立レビューを確認した。人間承認は保留する。
- featureの基準版: `4934276d2ecc016590dbf4b4114c1db84159b797`。
- 実装検証版: `e18c83a4b8b45dc7beb121fe4b423ee95cca1797`に参照fixtureと利用文書を追加した作業ツリー。追加内容は`03beec8edd7a6357758896fea8e03bc10943b97b`にcommitした。compiler sourceとCargo設定は`e18c83a`から変更していない。
- 実行入力のhash・対象diff・完全command・stdout/stderr・終了コードは`target/references-validation-20261110/`と`target/references-validation-20261110-r2/`に保存した。r2記録の481ファイルは独立reviewerが`03beec8`と内容一致を確認した。その後にAC 5.6の定数添字`p[2]`のread/write負例を追加し、`cargo test --locked --test second_class_references`で全29件成功・失敗／ignored 0・exit 0を確認した。添字位置、診断1件、C不出力を検査し、結果はr2の`final-contract/result.json`と`rust.*.log`に保存した。追加後のfmt確認もexit 0。
- このfeature検証と、最新main・他PRを取り込んだ候補の検証は区別する。後者は`target/pr-backlog-20261110/validation/`の対象HEADごとの記録による。

## 標準検証と再実行

標準入口は`pwsh -NoProfile -File tests/run_compact.ps1`。WindowsでprocessのPATH先頭を`C:\msys64\ucrt64\bin`にして実行した。初回の終了コードは1。次の13段は成功した。

| 段 | 結果 |
|---|---|
| rust | 1,279成功、失敗・ignored 0 |
| snapshot | 120/120 |
| arith | 9,564/9,564 |
| gcc-e2e / gcc-e2e-o2 | 各120/120 |
| clang-e2e / clang-e2e-o2 | 各120/120 |
| gcc-e2e-c23 / clang-e2e-c23 | 各1/1（標準入口の選択case） |
| contract | 1/1 |
| order-contract | 140/140 |
| order | 4/4 |
| float | 18/18 |

ログ: `target/test-logs/20261109T151400122Z-d52b3de6a91e4ea8ac055b113c978f37/`。

最後の`float-release`は、repository内に置かれていたPowerShellを使ったため、証拠収集が実行環境をrepository成果物と分類し、portable executableのinventoryが揃わず失敗した。compilerのコードは変えず、同じPowerShell 7.6.6のruntimeを`$env:TEMP/cytlus-pwsh-7.6.6/`へコピーして、失敗に関係する次の2段を直列で再実行した。

- `pwsh -NoProfile -File tests/float/run_float.ps1`: exit 0、18/18。candidateは`target/test-logs/float/candidate-20261109T153036447Z-24584/`。
- `pwsh -NoProfile -File tests/float/test_release.ps1`: exit 0、47/47。ログは`target/test-logs/float/release-tests-20261109T153550392Z-49072/`。

初回の13成功段とこの再実行を合わせて標準14段の必要な検証を満たす。初回の標準command自体がexit 0だったとは扱わない。失敗と成功のログは両方保持した。

## 組み合わせ・互換性

次のcommandはすべて1担当が直列実行し、exit 0だった。PowerShell scriptの共通前置は`pwsh -NoProfile -File`。gcc 16.2.0・clang 23.1.3・PowerShell 7.6.6を使用し、compilerのversion出力は各matrixのログに保存した。

| command | 結果 | `target/test-logs/`以下のログ |
|---|---|---|
| `tests/references/run_matrix.ps1` | 60 case、hosted 960・freestanding 960、1,923観測・失敗0 | `references/20261109T153956817Z-50916/` |
| `tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23` | 16/16構成 | `evaluation-order/matrix-20261109T154046178Z-10732/` |
| `tests/defer/run_matrix.ps1` | hosted 704・freestanding 704、1,411観測・失敗0 | `defer/20261109T154854902Z-25708/` |
| `tests/array_bounds/run_matrix.ps1` | hosted 2,144・freestanding 2,144・returning handler 48、4,339観測・失敗0 | `array-bounds/20261109T154931008Z-34024/` |
| `tests/modules/run_matrix.ps1` | 198観測・失敗0 | `modules/20261109T155245447Z-40908/` |
| `tests/reachability/run_freestanding.ps1` | 32構成、34観測・失敗0 | `reach-freestanding/20261109T155402330Z-50688/` |
| `tests/freestanding/run_matrix.ps1` | syntax 960・run 64、1,149観測・失敗0 | `freestanding/20261109T155413041Z-4000/` |
| `tests/repr_c/run_matrix.ps1` | 16/16構成、36観測・失敗0 | `repr-c/20261109T155624956Z-49692/` |
| `cargo fmt --all -- --check` | exit 0 | r2の`fmt.*.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0 | r2の`clippy.*.log` |

変更前の`4934276`を`cargo build --quiet --manifest-path target/wt-ref-base/Cargo.toml --target-dir target/ref-base-build`でbuildした。そのbinaryと実装版を次のcommandで比べ、全120 E2E×gcc C11 O0／clang C11 O2の240行で終了コード・stdoutが一致した。全行を実行し、不一致は0。

```text
pwsh -NoProfile -File tests/e2e/compare_baseline.ps1 -BaselineExe target/ref-base-build/debug/cytlusc.exe -CurrentExe target/debug/cytlusc.exe -LogDirectory target/references-validation-20261110-r2/compare
```

負対照と利用例は[task 2.1](verification/task-2.1.md)・[task 2.2](verification/task-2.2.md)に記録した。参照更新を消した生成Cを同じCSVの期待出力で検出し、本文の受理例1つをgcc/clangで実行、拒否例2つを各1診断・C不出力と確認した。

## 全46 ACの対応

契約テストは`tests/second_class_references.rs`、実行caseは`tests/references/cases.csv`を指す。

| AC | 実装・契約テスト | 実行／文書 |
|---|---|---|
| 1.1–1.5 | parser・型解決・ParameterPassing、型の位置・入れ子・外部境界の診断 | 全runtime fixtureの内部参照関数、LANGUAGE_SPEC参照節 |
| 2.1–2.9 | `type_reference_argument`、場所・権限・型照合 | field／element／reborrow、文書の明示構文・禁止位置 |
| 3.1–3.4 | bindingの参照metadata、型Tとしての読み書き、str診断優先 | `current_*`、`field_*`、`referent_*`、`string_*` |
| 4.1–4.5 | 場所経路比較と呼び出し単位の照合 | 拒否位置・件数・C不出力、分離field／要素／共有・値引数の受理 |
| 4.6 | `ReferenceTable::check_full_expression` | 条件・for・defer・添字等の契約テストとCLI probe、使用位置ごとの診断 |
| 5.1–5.3 | signature、`(*p)`、値コピー | scalar／struct／array更新、`current_*`、`*_copies`、`string_*` |
| 5.4–5.6 | ReferencePlace・ReferenceAddress・BoundsSite、参照先配列の定数OOB拒否 | `ordered_*`、`nested_*`、`referent_*`、`unsigned_*`、`wide_*`、`short_*` |
| 5.7–5.8 | 再受け渡しの`&(*p)`と呼び出しごとの場所 | `reborrow`、`recursive_*` |
| 5.9–5.10 | deferの遅延場所評価・戻り値保存・両profile | `defer_call`、`defer_assign`、`defer_index_*`、全60 caseの両profile |
| 6.1–6.2 | 従来入力の生成経路・bit積・論理積の維持 | snapshot 120件、baseline比較240行 |
| 7.1–7.4 | LANGUAGE_SPEC、README両言語、steering | 受理例と拒否例の実行、[task 2.2](verification/task-2.2.md) |
| 8.1–8.2 | 拒否／受理helperと上記契約テスト | 診断span・件数・C不出力、受理の確認 |
| 8.3–8.4 | CSV期待値・harness登録・厳密なrunner照合 | 1,920実行、更新を除去した生成Cの負対照 |
| 8.5–8.6 | snapshot・標準回帰・隣接matrix・command/result/hash | 本書の各実行記録 |

## 独立確認と境界

Codexの独立reviewerはsource・関連契約・全ACを確認した。readonly/mutable pointerの区別、anchor・path key・capture・PlanLedger、boundsの符号と配列長、deferからだけ呼ぶmodule関数の保持、外部ABI検査前の参照拒否に追加の実装欠陥は確認していない。初回に指摘したunsigned・長い配列・短絡の不足は追加16ケースで解消し、`str`2ケースも追加した。

Gemini（`agy:reviewer`、job `review-mw9eds8d-36dad7f2`）は許可された仕様・検証記録・参照テストの範囲で追加レビューした。`str`実行と負対照の不足は解消した。「異なる使用位置に2診断出る」という指摘はAC 4.6の各位置への診断と一致するため不採用とし、独立CLI probeで確認した。

初回のccccは変更Rust 13ファイル・1,748 functions・parse errors 0（`target/reference-review-20261110/`）。主な値は`collect_uses` 22/17、`check_full_expression` 9/7、`type_call` 24/18（cognitive/cyclomatic）。AC 5.6のテスト追加前後を同じccccで別計測した結果はr2の`final-contract/cccc.json`。対象テストファイルの合計は19/54から20/56、追加した関数は1/2、解析エラー0。harnessは1 file・2 functions・parse errors 0、`main` 13/15。PowerShellとCytlusは対応外のため未計測。

## 記録とコードの差異

- 要件AC 4.6はdesign段階の仮決定で追加した。人間の承認済み条項とは扱わない。
- designのread安定性に関する1行はAC 4.6で前提を保つ説明へ修正済み。旧review hashと現在のartifact hashを区別する。
- tasksの完了チェックは更新するが、過去の要件NEEDS_FIXESとtasks self-reviewは[最終文書監査](verification/final-document-audit-20261110.md)で対象版を明示して補う。
- tasksの「Bashツールからpwsh」という実行手順に対し、今回はWindows PowerShellから同じpwshを起動し、ucrt64をprocess PATHの先頭に置いた。実際のcommandと環境を上記ログに残した。
- 既存の「仮引数は不変」「参照は今後追加」という利用文書は、値仮引数と参照先の更新を区別して同期した。hashで固定された過去の仕様文書の旧名は変更しない。

## 保留事項

人間による正式承認とGitHubのmerge・release。外部C境界の参照、CからのNULL、C prototypeの形はこの版では拒否したまま。第一級参照・pointer・unsafe・lifetime注釈・move型は対象外。

## 2026-11-10の追加テスト検証

既存60ケースと期待値を維持した6ケース追加、Rust契約2件追加、および対象版と残件は[追加検証記録](verification/reference-additions-20261110.md)を参照。この追記は上記の歴史的な全体検証を新しい版の全体成功へ読み替えるものではない。
