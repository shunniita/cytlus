# Task 7.2 全32構成の実行記録

2026-11-19に`feat/generic-named-types`の`a9523701f2b4a500665e2f65e9e310f25905d19a`で実行した。開始時の作業ツリーはクリーン。全32構成で26ケース、計832観測が固定CSVと一致し、runnerは終了コード0、`failed=0`、`complete=true`、`probe=false`を記録した。実装・fixture・期待値の変更はなかった。REDは振る舞いを変更しない実測タスクのため対象外とした。

## 実行条件と再現

- Windows、PowerShell 7.6.6。実体は`target/test-logs/task-7-tools-pwsh-7.6.6/pwsh/pwsh.exe`。プロセスのPATHはこのディレクトリ、`C:/msys64/ucrt64/bin`の順で優先した。ユーザー設定は変更していない。
- gccは`C:/msys64/ucrt64/bin/gcc.exe`、`gcc.exe (Rev6, Built by MSYS2 project) 16.2.0`。clangは同ディレクトリの`clang.exe`、`clang version 23.1.3`。
- 標準はC99/C11/C17/C23、最適化はO0/O2、出力はhosted/freestanding。全構成を直列に実行した。Cコンパイルは`-Wall -Wextra -Werror -pedantic-errors -Werror=unused-function`を付け、C23の予約名検査headerも注入した。freestandingの生成Cは`-ffreestanding -fno-builtin -c`でobject化してからテストdriverとlinkした。
- 実行入口は同PowerShellで`-NoProfile -File target/generic-named-types/task-7.2/run-validation.ps1`。内部の正式runner呼出しは次のとおり。`-Probe`は指定していない。

```powershell
pwsh -NoProfile -File tests/generic_types/run_matrix.ps1 -Compiler All -Standard All -Optimization All -Profile All -RecordDirectory C:/build/Documents/GitFiles/newlang_to_C/target/generic-named-types/task-7.2/matrix
```

実行時間は32,519ms。外側commandのstdoutは全32構成の`observations=26/26 failed=0`と、`PASS generic-types matrix lanes=32 cases=26 observations=832`。stderrは空。コンパイラbuildのstderrには既存環境のpath正規化警告、git statusのstderrにはユーザー共通ignoreの読込権限警告が記録された。いずれも終了コード0で、Cコンパイル・link・各観測のstderrは空だった。

## 期待値と完全ログの監査

原本は`target/generic-named-types/task-7.2/`に保存した。`commands/matrix-all.command.json`と対応するstdout/stderrが外側の実行記録、`matrix/summary.json`が全観測、`matrix/input-hashes.json`と`matrix/immutable-inputs.json`が入力と生成物のSHA-256を保持する。C出力は`matrix/generated/`、exe/objectは`matrix/executables/`、case別のcommand・stdout・stderrは`matrix/observations/<lane>/<case>/`にある。

`python target/generic-named-types/task-7.2/audit.py`は終了コード0。実行commandは`direct-checks/evidence-audit.command.json`、結果は`audit-result.json`に保存した。

- 期待する直積32構成とcase ID26件を列挙し、欠落・余分・重複がないことを照合した。全832観測について、CSVの固定値・traceから要求stdoutを組み立て直し、stderr、実際の引数、開始成功、timeoutなし、終了コードを確認した。trapはhostedが43、freestandingが42、外部C停止は44を要求した。
- 当該実行の888組のcommand・stdout・stderrを照合した。内訳は観測832、Cコンパイル/link48、build・版・revision・status・翻訳7、外側command1。集約結果の各観測と原commandの結果も全項目一致した。
- ソース・コンパイラ実体・Cツールチェーン・生成C・exe/objectの113ファイルを保存hashと再照合した。`cytlusc.exe`のSHA-256は`E18B5B8A161A727720C19C63C114368A283D16F01423A182D7DA366B60A0DC5F`。
- Task 7.1の最終`contracts-final/probe/input-hashes.json`と、ソース入力60件、`cytlusc.exe`、gcc実体、hosted生成Cが一致した。前回のgcc/C11/O0/hostedの26観測も、stdout・stderr・終了コード・開始・timeout・失敗情報が一致した。保存先pathと実行時間は観測の同一性に含めず、revisionの記録はそれぞれの実行版を保持した。
- Task 7.1の`final-source-hashes.json`の8ファイルも現物と一致したため、`contracts-final/contracts.json`の契約25件を再利用した。前回の最終契約commandの終了コード0とstdout、最終probeの32組のcommand・stdout・stderrを確認した。probeの`complete=false`は維持され、今回の全構成成功と区別されている。

`direct-checks.ps1`の直接検査5件はすべて終了コード0。cccc 1.8.0は証拠監査のPythonを1ファイル・5関数、解析エラー0として計測した。`audit_command`は認知的複雑度3・循環的複雑度5、トップレベルの直列assertを含むfile全体は99・70。PowerShellは対象外で未計測。Rust/Cの変更はなく、変更前後の比較対象はない。`evidence-sha256.json`は証拠ファイルのhashを保存し、原ログの改変を検出できるようにした。

## 要件との対応

各caseは[固定CSV](../../../../tests/generic_types/cases.csv)と[fixture](../../../../tests/generic_types/matrix.cyt)を使用した。期待値の導出はTask 7.1の`task-brief.md`に保存されており、今回の実行出力から作成していない。

| 要件 | 今回照合した観測 |
|---|---|
| 3.3 | `pair_order`、`payload_order`、`mixed_payload`、`discarded_payload`、`stop_payload`、`trap_payload`の値・一回評価・順序・停止 |
| 3.6 | `nested_instances`、`module_names`、`outcome_ok`、`outcome_err`による異種具体化、field、match、関数間受渡し |
| 5.1 | `copy_and_move`、`phantom_copy`による同一templateのcopy/moveとphantomの区別 |
| 5.2 | `copy_and_move`の代入・return・値渡し、`observed_match`と`defer_owned_match`の所有match。再使用拒否の負例は前工程の検査範囲で、今回追加実行していない |
| 5.3 | `observed_match`、`mutable_reference`の観察と更新 |
| 5.4 | `defer_scope`、`defer_return`、`defer_owned_match`の観察・所有消費・逆順実行 |
| 5.6 | `array_copy`、`array_argument`の値と独立性、`bounds_read`、`bounds_write`および負添字2件の境界停止 |
| 7.1 | 両compiler・全C規格の実コンパイルと実行832件 |
| 7.2 | `nested_instances`、`module_names`、`recursive_storage`の型・名前・呼出しごとの値の独立性 |
| 8.2 | 32構成×26ケースの完全被覆、固定oracle、開始・timeout・終了コードの監査、同一入力の契約25件 |
| 8.4 | 対象revision、実在する入口、完全ログ、hash、要件別観測と未確認範囲を本記録に対応付けた |

設計のValidation、Testing Strategyの実行matrix・runner契約、Error Handling and Verification Gatesに従った。既存の`CapturedCommand.psm1`、C record・停止handlerとrunnerをそのまま使用した。

## 未確認範囲と保留

独立レビューとtask完了の判定は親controllerに引き渡す。標準compiler suite、非generic比較、feature全体の42基準の最終検証は今回の範囲外。Linuxおよび実機のbare-metal実行は未確認で、freestandingはWindowsのテストdriverから生成Cを実行した結果である。正式human承認、FEATURE_GO、commit・push・merge・releaseは行っていない。

既存文書との食い違いとして、`.kiro/steering/tech.md:48`にはgenericsが未提供という説明が残っている。今回確認した型引数付きstruct/enumの実装とは一致しない。文書の同期はTask 8の範囲として保持した。

## Review Verdict

- VERDICT: APPROVED
- 独立レビューで32構成の実行物、832観測、888組のコマンド記録、113入力のハッシュ、2,747件の証拠ファイルを照合した。必須指摘なし。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 7.2 の生成C全32構成。
- EVIDENCE: 全832観測が固定CSVと一致。Task 7.1 との入力・共通構成の結果を照合し、独立レビューを通過した。
- GAPS: 利用文書と最終統合はTask 8、9で扱う。
