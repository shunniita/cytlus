# Task 4 実装・検証記録

対象は `result-errdefer` のTask 4のみ。worktreeは `target/wt-result-errdefer`、開始HEADは `7e79a1dcda70085ded9c3ef650dbe39d0c4cac3a`、開始時の追跡差分は空。Task 3 VERIFIEDとspec.jsonの仮承認を前提に実装した。Taskの独立検証、tasks.md・spec.jsonの更新、コミットは親担当に委ねる。

## Task Brief

| 対象 | 受入条件と確認方法 |
|---|---|
| 要件1.1、4.1 | 検証済みの通常関数・汎用関数を、hosted・freestandingの公開CLIから生成・Cコンパイル・実行できる。既存の拒否条件は維持する。 |
| 要件2.1–2.5 | 到達した登録だけを同じ逆順で保持し、戻り式を一度だけ退避する。Errでは全登録、Okでは通常deferだけを実行する。内側の通常終了・break・continueは外側登録を残す。外部記録関数のログ・返却値を、意味規則から決めた期待値と照合する。 |
| 要件2.6 | 戻り式・後始末の外部C非復帰で残りの処理が走らない。終了した子プロセスのログを照合する。 |
| 要件3.2 | move型の所有値を直接Okへ移譲でき、Errの場合だけ関数側でcloseする。成功時は呼出元が所有値を受け取ってcloseする。 |
| 要件4.2 | 通常defer・Result等の既存入力について、基準CLIと終了値・stdout・stderrをバイト比較する。予約語化は意図した別対照として扱う。 |
| 設計「C の生成」「要件対応と検証」 | RenderedDeferに条件を保持し、既存フレームと逆順を使う。CNamesの退避名・tagメンバー名と、関数ID別StandardResultのErr VariantIdを使う。名前・到達性・一時値・具体化の共通走査を実入力で確認する。 |

## 原因と変更

開始時のC生成ではRenderedDeferに登録条件がなく、全登録を無条件に貼り付けていた。正しい新構文はvalidated.rsの暫定診断で停止していた。

`src/codegen.rs` のrender_deferは条件を既存の登録位置に保存する。emit_defersは同じフレームの逆順を保ち、失敗条件がない通常終了・break・continueではOnErrorだけを飛ばす。generate_returnは既存の退避変数へ戻り式を一度だけ評価し、到達済みOnErrorがある場合だけ `standard_result_of_id(function)` からErr VariantIdを取得する。条件式は `CNames.return_name(function)` と `CNames.enum_tag_member()` で作る。元の戻り式・変数を再参照せず、Errの番号・名前をハードコードしない。直接Ok/Errでも同じ条件出力を使い、最適化は加えていない。

`src/validated.rs` の暫定診断だけを削除した。意味解析・所有検査は従来の入口を通る。`tests/result_errdefer.rs` は正しい入力の暫定診断期待を受理確認へ更新し、不正な戻り型・由来・登録場所・禁止文・所有権等の拒否期待は保持した。

名前と到達性の追加変更は不要だった。実ソースで `src/semantic/evaluation.rs::walk_body`、`src/cnames.rs::collect_statement_expressions`、`collect_statement_declarations`、`collect_statement_pattern_binding_spans` が条件を問わずDeferBodyを走査し、`src/reachability.rs::KeepSet::compute` がbody_expressionsを使うことを確認した。親の索引確認ではroot世代 `2026-11-27T15:55:15Z` はmetadata_changed、当worktreeは未登録だったため、これらはグラフ由来の確定事実として扱わず直接読んだ。

## REDとGREEN

ログの基点を `target/test-logs/result-errdefer/task-4/` とする。PowerShellのリダイレクトで作成したcargo・ccccログはUTF-16、専用Python runnerの生成Cとstdout/stderrは生バイト、JSONはUTF-8である。

| コマンド | 終了値 | 結果・ログ |
|---|---:|---|
| 実装前 `cargo test --test result_errdefer` | 101 | 11成功・4失敗。更新した受理確認が暫定診断 `` `errdefer` is not yet available for C generation `` で失敗した。`red.log`に実際の診断・入力を保存。 |
| `cargo test --lib codegen` | 0 | 156成功。`codegen.log` |
| `cargo test --lib validated` | 0 | 24成功。`validated.log` |
| `cargo test --test result_errdefer --test defer_statements` | 0 | errdefer 15成功、通常defer 23成功。`affected-integration.log` |
| `cargo fmt --check` | 0 | `fmt.log` |
| `cargo build` | 0 | `build.log` |
| `python tests/result_errdefer/run_integration.py target/debug/cytlusc.exe` | 0 | 60観測一致。`integration-20261127T194948064882Z/summary.json` |
| 同runnerに `--negative-control` を追加 | 1（期待どおり） | saved-okの期待stdoutだけに `!` を付加し、通常比較で不一致を検出。`integration-20261127T194949570880Z/summary.json` |
| `python tests/result_errdefer/compat.py target/errdefer-probe/cytlusc-d6dca0c.exe target/debug/cytlusc.exe --keyword-rejection` | 0 | 各profileで232受理・12拒否がバイト一致。予約語対照は基準0・現行1。245入口・283入力。`target/test-logs/result-errdefer/task-1/compat-20261127T194857996125Z/` |
| `git diff --check` | 0 | 空白の問題なし。 |

実行した現行CLIのSHA-256は `cce3983eef1daee9add1cca1672e03779c9cfe2a94b7f8bc21bf42e773caad97`。専用実行ログにはHEAD、入力・runner・CLIのhash、全コマンド、終了値、stdout・stderr、生成Cを保存した。GCC 16.2.0とClang 23.1.3を使い、C11・O2・Wall/Wextra/Werror・pedantic-errorsで両profileをコンパイルした。freestanding生成Cは `-ffreestanding -fno-builtin` で別objectにし、hosted観測ハーネスへリンクした。既存C23予約名probeもincludeしたが、C23規格の全マトリクスを実施したという意味ではない。

PATHの先頭は親の指定どおり、Codex native PowerShell、`C:/msys64/ucrt64/bin`、`C:/msys64/clang64/bin` とした。

## 実行観測

チェックイン対象の `tests/result_errdefer/integration-cases.json` に15ケースの期待stdoutを明記した。4構成で同じ期待値を使う。期待値は生成Cから作らず、登録順・確定した返却値と親の独立手書き対照から決めた。専用runnerは作業用oracleの一時パスに依存しない。

| ケース | 観測と意味 |
|---|---|
| saved-ok / saved-err | `10 20 30 53 => 11` / `10 20 30 40 51 => -13`。戻り値を返すhelperの20は一度だけ出る。通常deferが元変数を逆tagへ変更しても、errdeferの選択と返却値は退避値に従う。ユーザー変数cytlus_returnと生成退避名の衝突も通る。 |
| before-registration | `1 => -3`。登録前のreturnは後始末を実行しない。保存した生成Cのlexical関数でも退避や条件を加えず直接returnしている。 |
| mixed-ok / mixed-err | `4 2 => 5` / `4 3 2 => -6`。種類を分離せず同じ登録列の逆順になる。 |
| inner-ok / inner-err | `62 62 60 => 8` / `62 62 63 61 60 => -7`。continue・breakで内側deferだけを実行し、分岐内からreturnすると内側deferが最初に動く。 |
| owned-ok / owned-err | `80 82 81 => 1` / `80 81 => -9`。80は取得、82は呼出元の受取、81はHandle.idを使ったclose。成功時はOk(h)で移譲後に呼出元がcloseし、失敗時はerrdeferで一度closeする。 |
| generic i32 / bool | 成功は `=> 12` / `=> 1`、失敗は両方 `72 71 => -9`。2具体化で関数別Result情報を使う。errdefer内の配列・動的添字・予約名候補のlocal・加算と呼出しの評価一時値を通し、遅延本体からしか参照しないimport先の2関数も残る。 |
| return-stops / cleanup-stops | `99 ` / `91 99 ` でプロセスが終了。戻り式の外部C非復帰では後始末を始めず、後始末途中の非復帰では残る90を出さない。 |

## 複雑度

cccc 1.8.0で `--no-cache --table src/codegen.rs src/validated.rs tests/result_errdefer.rs` と同じ対象のJSONを変更前後に測定した。table・JSONとも終了0、3ファイル、267→268関数、解析エラー0。認知的/循環的複雑度はemit_defersが0/1→5/5、generate_returnが1/2→1/2、render_deferが1/3→1/3、validate_for_compilationが4/4→3/3。全体最大値は50/49のまま。`cccc-before.{txt,json}` と `cccc-after.{txt,json}` に保存した。

新規のCハーネスとPython runnerも別にtable・JSONを測定し、ともに終了0、2ファイル・10関数・解析エラー0。verifyは認知27・循環14。4構成の生成・コンパイル・実行・比較を読む際の重点箇所として記録し、数値を下げるためだけの分割はしなかった。`cccc-new.{txt,json}`。

Cytlus入力・JSON・Markdownは今回のcccc測定対象に含めていない。

## 引渡しと未実施範囲

標準14群、停止のtrap側を含む全体マトリクス、利用者向け文書、全20要件の照合はTask 5に残す。親の指示により標準 `run_compact.ps1` はTask 5.3の1回へ統一し、Task 4では実行していない。今回の非復帰試験は外部C終了によるものであり、trapの実証を兼ねない。両profileのCはWindows上のhostedハーネスで観測しており、OSのない実機起動は検証していない。

文書との差として、`docs/LANGUAGE_SPEC.md:1838` はerrdeferを対象外事項として列挙したままである。Task 5.1の所有範囲なので変更していない。Task 3以前の仕様・検証記録は履歴として維持した。

## 完了確認

独立レビューは APPROVED。関連する Rust テスト218件、専用試験60観測とその負対照、通常入力488観測のバイト一致と予約語の対照2件を確認した。実装・試験に使った CLI の SHA-256 は `cce3983eef1daee9add1cca1672e03779c9cfe2a94b7f8bc21bf42e773caad97`。

担当者は同じ CLI で、元変数の tag を後始末中に変更しても退避した戻り値が保たれることを、GCC・Clang、両 profile、C99・C11・C17・C23、最適化 O0・O2 の32構成で確認した。各構成で Ok と Err の両方が期待どおりだった。別の24観測では戻り式の評価中または後始末中に境界検査で停止する場合と外部 C が戻らない場合も試し、終了値と最後に実行された処理が一致した。各コマンドは終了0。照合結果はこの作業ツリーから見た `../errdefer-metrics-c2264ef/return-snapshot/final-matrix.json` と `../errdefer-metrics-c2264ef/termination-oracle/registered-observations.json` に保存した。

Task 4 を VERIFIED とした。`docs/TAGGED_UNIONS.md` にも未実装との記載が残るため、言語仕様と合わせて Task 5.1 で訂正する。
