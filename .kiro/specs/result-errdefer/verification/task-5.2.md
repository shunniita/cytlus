# Task 5.2 言語境界と停止の専用試験

対象は `result-errdefer` のTask 5.2のみ。開始HEADは `3a5cff52807bd346472671df5b881bafa958dfca`、worktreeは `target/wt-result-errdefer`、開始差分は空。Task 4とTask 5.1のVERIFIED記録と、spec.jsonの仮承認を確認した。変更は `tests/result_errdefer/` と本記録に限る。コンパイラ、標準suite、tasks.md、承認状態を変更せず、stage・commit・公開も行っていない。

## Task Brief

| 対象 | 受入条件と検証方法 |
|---|---|
| 要件1.1–1.5 | 公開CLIの実ファイル読み込みで、標準Resultの通常・汎用宣言、具体化、4種類の登録本体を受理する。同名の型・ローカルstd・不正な登録・予約語・不正な本体は、終了1、stdout空、診断1件、意図したメッセージ・位置・spanで拒否する。 |
| 要件2.1–2.5 | 登録前の返却、退避した動的Result、評価回数、逆順、Okの省略、let-elseを含むループのreturn・break・continueを、独立した固定トレースと返却値で比較する。 |
| 要件2.6、4.1 | 実際の配列境界検査と外部Cの非復帰を、戻り式の評価中と後始末中で起こす。子プロセスの厳密な終了値、最後にflushしたトレース、後続処理の不実行を判定する。 |
| 要件3.1–3.5 | 成功時の所有権移譲と失敗時のcloseは既存専用実行例を再利用する。返却前move、helper・Err・式matchへのmove、通常deferとの競合、動的返却、二重消費・消費後観察を公開CLIで拒否する。 |
| 要件4.4 | GCC・Clangとhosted・freestandingの4構成で同じ意味規則を照合する。誤ったstdout期待値と非ゼロ終了値の期待値で、比較が失敗することを示す。 |
| 設計 | 「構文と意味解析」「戻り経路と所有権」「Cの生成」「ファイルと担当範囲」「要件対応と検証」に従う。生成Cから期待値を作らず、実ファイルのローダー境界と実C実行を使う。 |

本タスクは専用試験の補完であり、コンパイラの動作変更はない。REDはN/A。比較器の検出力は下記の負対照で確認した。

## 変更と再利用

`run_integration.py` に `--boundaries` を追加した。既定の15ケースとTask 4形式のログ配置を維持し、境界モードでは4つのsuiteを直列に実行する。終了値は従来の0に加えて、ケース別・profile別の値を比較できる。旧 `--negative-control` は引数なしでもstdoutの負対照として使える。終了値の負対照は境界モードを必須とし、対象なしで成功しないようにした。

| suite | 入力と期待値 | 観測数 |
|---|---|---:|
| integration | 既存の `integration.cyt`、`integration.c`、`integration-cases.json`、`cleanup.cyt` をそのまま再利用 | 15×4 = 60 |
| let-else-loop | `let-else-loop.cyt` と `let-else-loop-cases.json`、既存 `integration.c` | 4×4 = 16 |
| termination | `termination.cyt`、`termination.c`、`termination-cases.json` | 6×4 = 24 |
| forms | `forms.cyt` と `forms-cases.json`、既存 `integration.c` | 2×4 = 8 |
| rejected | `rejection-cases.json` の37件を別ディレクトリの実ファイルへ展開し、両profileのCLIで判定 | 37×2 = 74 |

合計182観測。拒否試験はC出力を禁止するためCコンパイラを起動しない。全runtimeケースは別プロセスで始める。実行期待値は各 `*-cases.json` のstdoutとexitに固定し、既存15件の省略されたexitは0とする。拒否の完全な入力・補助モジュール・診断・位置指定・span長は `rejection-cases.json` に保持する。展開ではUTF-8バイトをそのまま書くため、ローカルstdは同梱定義と同じ内容になる。

Task 4の登録順・退避した返却値・所有権移譲・2種類の汎用具体化は [既存記録](task-4.md) を再利用する。Task 5.1の文書例12実行・4拒否と、成功時に別の値を返すとcloseしない例は [掲載例の記録](task-5.1.md) に残る。これら16観測を今回の182件には加算しない。既移動・再代入・借用・copyフィールド・部分move等の詳細な所有規則は [Task 3](task-3.md) の内部試験と統合試験の証拠を再利用し、本タスクで同じRustテストを追加していない。

## 独立した実行期待値

loopとterminationの入力は、親から提供された手書きの独立参照をtracked fixtureへ取り込んだ。参照元は `../errdefer-metrics-c2264ef/let-else-loop/` と `../errdefer-metrics-c2264ef/termination-oracle/`。runnerはこれらの作業用パスを参照しない。期待値は登録と脱出の意味規則から決め、生成Cを読んで算出していない。

loopでは関数直下の通常deferが1、errdeferが2、反復の通常deferが10+i、let-elseのelse内の通常deferが20+iを記録する。最後にErrなら2→1、Okなら1だけを記録する。

| mode・ケース | 期待stdout・終了0 | 意味 |
|---|---|---|
| 0・let-else-return | `20 10 2 1 => -8\n` | else内からErrを返し、内側から順に一度ずつ実行する。 |
| 1・let-else-break | `20 10 2 1 => -9\n` | breakで20と10を実行し、残った関数登録は後のErrで実行する。 |
| 2・loop-return-ok | `20 10 11 1 => 7\n` | 最初のelseはcontinueし、次の反復からOkを返す。2は実行しない。 |
| 3・let-else-continue | `20 10 7 11 22 12 2 1 => -9\n` | continueごとに内側だけを処理し、反復後のErrで関数登録を一度実行する。 |

terminationでは `decide` の評価を10で記録する。後始末は登録の逆順で、通常30→失敗時on_failure→通常60→失敗時70となる。on_failureは入口41、正常完了42を記録する。境界検査は長さ1の配列へ実行時添字2または3でアクセスして起こし、単なる外部終了で代用していない。

| mode・ケース | 期待stdout | hosted exit | freestanding exit |
|---|---|---:|---:|
| 0・ok | `10 30 60 R=11` | 0 | 0 |
| 1・err | `10 30 41 42 60 70 R=-13` | 0 | 0 |
| 2・return-trap | `10 ` | 43 | 42 |
| 3・cleanup-trap | `10 30 41 ` | 43 | 42 |
| 4・return-external-nonreturn | `10 ` | 44 | 44 |
| 5・cleanup-external-nonreturn | `10 30 41 ` | 44 | 44 |

`termination.c` の記録関数は毎回stdoutをflushする。hostedでは生成Cの境界検査が呼ぶabortのSIGABRTをハーネスが受け、`_Exit(43)` で観測する。freestandingでは `cytlus_trap_handler` が `_Exit(42)` を呼ぶ。外部C関数は `_Exit(44)` を呼ぶ。43はOS固有の生のクラッシュコードではなく、SIGABRTを実際に経たことを示すハーネスの終了値である。いずれもstderrは空で、停止後のcleanupと返却値表示は出ない。

formsは未使用の正しい汎用宣言を含む。登録は式、if、文match、blockの順に書き、登録後に変数nを0から1へ更新する。成功は `=> 7\n`、失敗は `4 3 2 1 => -8\n`。失敗時だけ逆順に各1回動き、式のnは登録時でなくcleanup時に評価される。

## CLI拒否境界と要件対応

| 要件 | 専用試験の根拠 |
|---|---|
| 1.1 | formsの4本体と未使用汎用宣言、integrationのi32/bool具体化、unresolved-generic-unused/calledの本体検査 |
| 1.2 | scalar・option・user-result・wrapper・tupleの各通常/汎用宣言、opaque-return-unused/called、同梱定義と同内容のlocal-std通常/汎用、user-module |
| 1.3 | nested-branch、nested-loop、nested-let-else |
| 1.4 | forbidden-return/break/continue/defer/errdefer/normal-defer。内側の禁止文自体のspanを比較 |
| 1.5 | reservedとmalformed。公開CLIの予約語と不正本体の診断・位置を比較 |
| 2.1 | before-registration、formsの遅延したnの読み取り |
| 2.2 | saved-ok/errの動的Result返却、helperの評価20が一度、元のtagを変えても退避値を保持 |
| 2.3、2.4 | mixed/inner/owned/genericのOk/Err、forms、terminationの正常例 |
| 2.5 | 既存innerに加え、let-else-loopのreturn・break・continueと反復後のErr |
| 2.6 | terminationの実境界検査と外部非復帰を戻り式・cleanupの双方で観測 |
| 3.1 | owned-ok/errの実資源、move-before-returnの保護。既存の詳細規則はTask 3の証跡を再利用 |
| 3.2 | owned-okの括弧付き直接Ok(h)と呼出元close、owned-errの失敗時close |
| 3.3 | normal-protectionの直接Okへのmove拒否 |
| 3.4 | move-before-return、move-helper、move-err、match-move、dynamic-ownershipの拒否。所有値を動かさない動的Resultはsaved-ok/errで受理・実行 |
| 3.5 | double-consume、consume-before-observe、dynamic-ownershipの拒否。成否別の観察後消費・逆順の内部検査はTask 3の証跡を再利用 |
| 4.1、4.4 | 全suiteを両profileで実行し、全runtimeをGCC/Clangで比較。stdoutと非ゼロexitの負対照 |

## 再現手順と結果

worktreeのrootから実行する。既存CLIを明示し、runnerはビルドしない。Python標準ライブラリのみを使う。

```powershell
$env:PATH = 'C:/build/.cache/codex-runtimes/codex-primary-runtime/dependencies/native/powershell;C:/msys64/ucrt64/bin;C:/msys64/clang64/bin;' + $env:PATH
python tests/result_errdefer/run_integration.py target/debug/cytlusc.exe --boundaries
python tests/result_errdefer/run_integration.py target/debug/cytlusc.exe --boundaries --negative-control stdout
python tests/result_errdefer/run_integration.py target/debug/cytlusc.exe --boundaries --negative-control exit
python tests/result_errdefer/run_integration.py target/debug/cytlusc.exe
```

ログ基点は `target/test-logs/result-errdefer/`。runnerのstdout/stderrは生バイト、JSONはUTF-8。各コマンドと実際/期待終了値は対応する `*.json`、CLIと全入力のSHA-256、Python版、HEADは `inputs.json` に保存する。生成C・object・実行ファイル、展開した拒否入力も同じrun内に保持する。終了時にCLIと全入力のhashが開始時と同じことを確認する。

| 検証 | 終了値 | 確定ログ |
|---|---:|---|
| `--boundaries` | 0 | `task-5.2/integration-20261127T201409186812Z/summary.json`。182観測。suite別件数は `counts.json` |
| `--boundaries --negative-control stdout` | 1 | `task-5.2/integration-20261127T201414335104Z/summary.json`。saved-okの期待stdoutにだけ `!` を付け、最初の比較で不一致 |
| `--boundaries --negative-control exit` | 1 | `task-5.2/integration-20261127T201414813995Z/summary.json`。termination/hosted-gcc-return-trapの実exit43に対し期待44へ変更し、通常のexit比較で不一致 |
| 既定runner | 0 | `task-4/integration-20261127T201417685240Z/summary.json`。従来の60観測が一致 |
| 保存済み証拠との照合 | 0 | `task-5.2/reused-evidence.json`。Task 4の60件のstdout/stderr/exitと両profileの生成Cがバイト一致。親の独立停止24観測・loop16観測とも一致 |
| `git diff --check` | 0 | 空白の問題なし |

GCCは16.2.0、Clangは23.1.3。C11・O2・Wall/Wextra/Werror・pedantic-errorsを使う。freestandingの生成Cは `-ffreestanding -fno-builtin` でobjectにし、hostedの観測ハーネスへリンクする。既存のC23予約名probeもincludeするが、C23の規格行列を試したという意味ではない。

保存済みTask 4との照合元は `task-4/integration-20261127T194948064882Z/`。独立参照の照合元は `../errdefer-metrics-c2264ef/termination-oracle/registered-observations.json` と `../errdefer-metrics-c2264ef/let-else-loop/observations.json`。同じprofile・Cコンパイラ・modeの実exitとstdoutを比較した。

初回の境界run `task-5.2/integration-20261127T201221797438Z/` は、malformedの診断文の期待記述が実CLIの文言と違い終了1だった。実CLIが既に拒否していた点は正しく、コンパイラ不具合ではない。後の診断probeでは2桁の行番号に応じて矢印前の空白が増える書式を確認し、位置の値を厳密に比較しながら周辺のpaddingだけを除く形へ修正した。正しい受理・拒否・所有権・実行の期待は変更していない。暫定runも保存し、上表を最終入力hashと対応する確定ログとする。

確定CLIのSHA-256は `cce3983eef1daee9add1cca1672e03779c9cfe2a94b7f8bc21bf42e773caad97`、runnerは `d778720fa7c0b4e3b2e9d3cd05498289b04f2457e967d67309b529c24ba95980`。追加した各fixture・期待値・拒否manifestのhashは確定runの `inputs.json` にすべて記録した。

## 複雑度と自己確認

cccc 1.8.0で変更前後の同じ2対象 `tests/result_errdefer/run_integration.py tests/result_errdefer/integration.c` に `cccc --no-cache --table` と `cccc --no-cache` を実行した。新規Cは `tests/result_errdefer/termination.c` を別に測定した。全コマンドの終了値は0。PowerShellリダイレクトのtable/JSONはUTF-16で、ログは `task-5.2/cccc-before.{txt,json}`、`cccc-after.{txt,json}`、`cccc-new.{txt,json}`。

| 対象 | file_count | function_count | parse_error_count | 認知的/循環的複雑度 |
|---|---:|---:|---:|---|
| 変更前の2対象 | 2 | 10 | 0 | verify 27/14、run 4/4 |
| 変更後の同じ2対象 | 2 | 14 | 0 | verify 14/14、runtime_suite 11/6、check_runtime 11/8、check_rejection 6/8、rejection_suite 8/5、run 4/4 |
| 新規termination.c | 1 | 5 | 0 | main 1/2、他4関数0/1 |

suite別の生成・コンパイル・実行と拒否診断の責務を分けた。integration.cは変更していない。Cytlus・JSON・Markdownは対応言語として測定せず、Rustも変更していない。

対象worktreeはcodebase-memoryの一覧に存在せず、ルート索引の世代は `2026-11-27T15:55:15Z`。coverage確認で `target` 配下がexcludedだったため、対象runner・fixture・既存試験は直接読んだ。グラフ由来の現checkout検証とは扱っていない。

## 制限と引渡し

C11/O2のWindows実行であり、OSのない実機起動、別OSのシグナル実装、C99/C17/C23とO0の全行列は今回の対象外。SIGABRTの観測ハーネスと終了値43は、この環境の既存の配列境界試験と同じ方式を使う。

コンパイラが変わっていないため、重い標準suiteと基準版との互換比較はTask 5.3の担当へ残す。Task 3の詳細な所有規則の古い記録は今回の新たな実測とは区別した。今回追加したテストにTODO・stub・mockはなく、新たな文書とコードの食い違いは見つからなかった。Taskの独立レビュー、VERIFIED判定、完了欄、feature全体の判断は親担当に委ねる。

## 完了確認

独立レビューは APPROVED。確定した CLI と14入力のハッシュ、108件の C 実行と74件の拒否診断を保存ログで確認した。戻り式の評価中に停止した場合と後始末中に停止した場合は、同じ終了値でも最後の出力が異なる。期待した出力または終了値を一つ変えた負対照では、いずれも試験が失敗した。従来の60実行と生成 C も Task 4 の記録と一致し、Task 5.2 を VERIFIED とした。
