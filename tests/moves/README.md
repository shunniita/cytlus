# move型の実行検証

repositoryのrootでgcc・clang・Cargo・PowerShell 7・Python 3をPATHに置いて実行します。WindowsのMSYS2 UCRT64では、検証プロセスのPATH先頭に`C:/msys64/ucrt64/bin`を置きます。

```powershell
pwsh -NoProfile -File tests/moves/run_matrix.ps1
python tests/moves/negative.py --matrix-log <上のcommandが表示したlogsのdirectory>
```

matrixはcompilerをbuildし、28ケース・21個のscalar入口をgcc/clang × C99/C11/C17/C23 × O0/O2の16構成でhosted/freestandingそれぞれ実行します。プロファイルごとに448観測、合計896観測です。ほかのmatrixや標準検証と並列に実行しないでください。

CSVは`id,function,value,expect,trace`の5列です。期待値とtraceは次の動作から定め、生成Cの出力から採用しません。`make(n)`は`n`、消費は`100+n`、共有借用は`200+n`、変更借用は更新前の`300+n`を記録します。末尾の1行はC harnessが出力する戻り値です。

| case ID | 観測する動作 |
|---|---|
| transfer_zero, transfer_negative | 初期化、値引数、戻り値、移動後の再初期化、自己代入。identityの50を含め各構築・消費を一度ずつ記録 |
| literal_order | 宣言順と異なるfield初期値の左から右の評価。tagを先に記録し、内包move値の値を保持 |
| argument_order | 完了した内側の共有借用の後に同じ所有値を消費 |
| borrow_nested | move fieldの変更借用、scalar fieldへの再借用、共有借用、copy field更新、全体の消費 |
| recursive | 所有値を3段の再帰へ渡して返す。403、402、401、400の順 |
| module_implicit | 別moduleの公開Tokenを含むPacketの暗黙move伝播。構築、変更借用、共有借用、消費 |
| branch_taken, branch_not_taken | 片枝の消費後、全体代入で再初期化 |
| return_taken, return_fallthrough | return枝と継続枝の別の消費経路 |
| and_taken, and_skipped, or_skipped, or_taken | 短絡による右辺の構築・消費の実行と省略 |
| while_zero, while_twice | ゼロ反復と複数反復での所有値の消費・再初期化 |
| for_defer | 反復local、bodyのdefer消費、更新の800+i、更新結果move値の破棄の順 |
| return_before_defer | 戻り値の評価、後登録の900、先登録の所有値消費の順 |
| defer_late_value | defer登録後の全体上書き。実行時の値を借用・消費し、古い値を自動解放しない |
| defer_whole_reinit | deferが古い値を読まず全体代入するため、先の消費後に再初期化できる |
| defer_local_shadow | defer内localが外側と同名でも独立して構築・消費される |
| discard_no_cleanup | 一時値・local・上書き・未消費scope終了・deferの結果を捨てる。消費markerを加えず、return前後の構築順を維持 |
| empty_owner | 空move structの構築・移動・式文破棄 |
| copy_stays_copy | 通常structのコピーを更新前の値として保持 |
| trap_no_defer, trap_normal_return | ゼロ除算の停止ではdeferを実行せず、通常帰還では実行 |
| external_stop_no_defer | 外部Cの非復帰ではdeferを実行しない |

runnerはCSVの重複ID・decimal範囲・件数とexport/harness/CSVの関数集合を照合します。全laneは`-Wall -Wextra -Werror -pedantic-errors`に加えてimplicit-function/unused-functionを拒否します。freestandingの生成Cは`-ffreestanding -fno-builtin`でobject化してからC harnessと既存handlerへlinkします。C23では既存の予約名probeを先行注入します。

通常帰還は終了コード0、hostedのabortは`CYTLUS_ABORT`と43、freestandingのtrapは`CYTLUS_TRAP_HANDLER`と42、外部停止は`C_STOP`と44を要求し、stdout全体と空stderrを照合します。ログは`target/test-logs/moves/<run-id>/`にcommand・stdout/stderr・終了コード・case表・入力/生成C/toolchainのhash・実行環境・判定を保存します。

`negative.py`は成功したmatrixの入力hashを確認し、gcc C11 O2のhosted実行物を対照にします。harnessの戻り値出力だけを1増やす変異と、recordのtraceだけを1増やす変異を別々にbuild・実行し、同じCSVの`argument_order`がそれぞれを検出することを確認します。元の生成Cとtracked fixtureは変更しません。

このmatrixは実行できる受理例の検証です。拒否診断の位置・件数・C不出力は`tests/move_types.rs`が担当します。自動解放・heap確保・所有状態の実行時flagの不在や、全44 ACの対応とfeature全体の回帰・承認は、このmatrixの成功だけでは判定しません。実機のfreestanding起動環境は対象外で、生成objectをhost上のhandlerと実行します。
