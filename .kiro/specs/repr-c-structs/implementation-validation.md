# repr-c-structs 実装検証

2026-11-05 JST。対象revisionは`c4d3a800ca7415949220560488ba4e8bcba5977d`（branch `feat/repr-c-structs`、基点はmainの`0796f251d5f5eaf497f1e576a072fbcc78f70e08`）。工程は[委任](workflow-delegation.md)に基づく仮決定で進めた。この判定はfeature検証であり、利用者の正式承認・merge・releaseを含まない。

環境はWindows 11 Home X64、PowerShell 7.6.9、Rust 1.99.1、MSYS2 UCRT64のGCC 16.2.0・Clang 23.1.3（`target/repr-c-task24/versions.txt`）。

## 判定

- DECISION: GO
- 独立native reviewer（kiro-validator、opus、読み取り専用）による統合レビューの判定はGO。必須の修正は記録の不備（tasks.mdのhash）だけで、本書とspec.jsonで修正した。

## 検証結果

| 検査 | 結果 | 証拠 |
|---|---|---|
| 標準検証 `pwsh -NoProfile -File tests/run_compact.ps1`（`c4d3a80`の直前の`fefddf7`） | 14段中13段成功、Rust段だけ失敗（全体exit 1）。失敗は`expected_c_snapshots_have_exactly_one_terminal_newline`の1件で、`tests/snapshot/expected/repr_c_order.c`の末尾の改行が2つだったため | `target/repr-c-task24/compact.log`、`target/test-logs/20261104T173127412Z-cd2e99c76d6e4da0a6587808240bb071/` |
| 上記13段の内訳 | snapshot 120、arithmetic 9,564、gcc/clang E2E × O0/O2 各120、C23名前 各1、出力契約 1、評価順序matrix契約 140、評価順序matrix 4、float 18、float-release 47。いずれも失敗/SKIP 0 | 同上 |
| 修正 `c4d3a80` | 当該期待ファイルの末尾の空行1行だけを削除 | `git show c4d3a80` |
| 修正後の再実行 | `cargo test --all-targets --no-fail-fast` exit 0（全test result行で失敗0）、snapshot 120/120 exit 0、`cargo fmt --check`・`cargo clippy --all-targets -- -D warnings`・cccc exit 0 | `target/repr-c-task24/rust-rerun.log`、`snapshot-rerun.log`、`fmt.log`、`clippy.log`、`cccc.txt`、`exitcodes.txt` |
| 16構成 `pwsh -NoProfile -File tests/repr_c/run_matrix.ps1 -NegativeControl` | exit 0。52観測すべて成功（変換4、layout 16、往復16、陰性対照16。陰性対照は写しのfield順を入れ替えたprobeが全構成で非0） | `target/test-logs/repr-c/20261104T172305701Z-47356/summary.json` |
| 文書の利用例 | cytlusc・gcc・clang（c11）のcompileと実行がexit 0 | `target/repr-c-task23/run.log` |

標準検証は1回の実行でexit 0になったのではなく、全段の実行と、失敗した段の修正後の再実行の組合せである。修正は期待Cファイルの末尾の改行1つだけで、arithmetic・E2E・評価順序・floatの各段の入力にならないため、これらは最初の実行の証拠を再利用した。Rust段とsnapshot段の再実行は、`c4d3a80`をcommitする前に、同じ内容の修正を作業ツリーへ置いた状態で行った（各logにrevisionの記録はない）。

16構成の実行記録の`revision`は`8439a6e`だが、`input-hashes.json`の全入力（`tests/repr_c/*`、`tests/e2e/run_e2e.ps1`、`c23_reserved_name_probe.h`、`repr_c_*.cyt`・`.c`の6ファイル）とcytluscのhash（`32FE857D…`）は、`c4d3a80`の各ファイルと新しくbuildしたbinaryに一致する。`47d5b76`以降に`src/`の変更はない。matrixが出力した生成Cとsnapshotの期待ファイルはbyte単位では一致しない（snapshot側の正規化による）ので、両者が同一だとは主張しない。

## 要件の対応

| AC | 実装 | 負例・契約test（`tests/repr_c_structs.rs`ほか） | 実行の証拠 | 文書 |
|---|---|---|---|---|
| 1.1–1.7 | `src/parser.rs`、`src/ast.rs` | 属性の各不正形・重複・対象・混在・回復・識別子 | E2E（受理） | LANGUAGE_SPEC |
| 2.1–2.4 | `src/semantic.rs` | 全scalar・入れ子・対象外の型・Unit・空struct・循環 | E2E・layout（入れ子） | LANGUAGE_SPEC |
| 3.1–3.8 | `src/semantic.rs`、`src/cmacros.rs`（CNames・codegenは無変更） | 31/32文字・非ASCII・改名対象・標準macro名と予約接頭辞・`main`・重複・31文字衝突（改名される相手を含む）・字面の出力順 | snapshot・layout probe | LANGUAGE_SPEC |
| 4.1–4.4 | `validate_abi_type` | 受理・通常structと他の型の新しい文言 | E2E・16構成 | LANGUAGE_SPEC |
| 4.5–4.6 | 既存のcodegenと評価計画 | — | `repr_c_order`（左から各1回、コピーの独立性を両方向とextern戻り値で検査）・16構成 | LANGUAGE_SPEC |
| 5.1–5.4 | repr(C)を型の同一性へ持ち込まない | 通常structの改名・`==`・コピーの不変、既存のextern/export test無変更で成功 | 標準検証 | — |
| 6.1–6.3 | — | — | 文書の例の実行 | LANGUAGE_SPEC、README×2、steering |
| 7.1–7.5 | — | 陰性対照、上記の負例 | 16構成、標準検証と再実行 | — |

各taskの検証記録は`verification/task-1.1.md`〜`task-2.3.md`。各taskは独立native reviewer（opus）のAPPROVEDを得てcommitした。

## 未確認と既知の制約

- 2回目の修正（task 2.3の文言、task 2.2の軽微な修正）後の再レビューは行っていない。
- 標準macro名の表のC99–C17の版差は、行ごとにはC99–C17のAnnex Bと照合していない（[task 1.2](verification/task-1.2.md)）。
- 既存の挙動として、空の通常struct `struct E {}`は`typedef struct E { } E;`（C99–C17で構文違反）として出力される。修正commit `62444c5`がリモートbranch `fix/empty-struct-c-portability-20261103`にあり、mainへ未統合。本specはrepr(C)の空structだけを拒否する。
- export/externの固定名と通常structの名前の31文字衝突は、既存の`validate_fixed_name`がstructと比較しないため検査されない（本specの範囲外）。
