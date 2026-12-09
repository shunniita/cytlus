# 括弧検証のLinux起動先修正

確認日: 2026-11-04 UTC。基点はmainの`0796f251d5f5eaf497f1e576a072fbcc78f70e08`。
ローカルbranchは`fix/parentheses-native-executable-20261104`。開始時の作業ツリーはclean、open PRは0件だった。
昨日の空構造体修正`62444c5b3aebed22b88438fcb5df32e9dd4eb31b`は未統合の別branchにあり、今回の差分に含めない。

## 原因と範囲

`tests/parentheses/run_parentheses.ps1`は`cargo build`後も`target/debug/cytlusc.exe`を固定で起動していた。
Linuxで実際に生成される`cytlusc`は存在するが、transpile段はStarted=false・ExitCode=-1となり、runner全体がexit 1になる。
`$IsWindows`で実行先のsuffixを選ぶよう修正した。Cytlusの構文・意味論・コンパイラsource・固定oracleは変更していない。
既存Ubuntu CIに同runnerの単独実行を追加し、float認定用の実行入口とは別に全16構成を検査する。

これは承認済み`c-target-fidelity` Task 5（要件5.1〜5.4、T9）の検証入口の修復である。
[実装開始の承認](../.kiro/specs/c-target-fidelity/implementation-approval.md)の範囲を確認し、spec本文・承認hash・完了状態は変更していない。
Linux対応のfloat認定や、新しいWindows CI laneは追加していない。

## 今回の実測

環境はDebian GNU/Linux 13 X64、PowerShell 7.6.9、Rust 1.99.1、GCC 14.2.0、Clang 19.1.7。

| 検査 | 今回の結果 | 証拠（`target/parentheses-portability-20261104/`内） |
|---|---|---|
| 修正前の`pwsh -NoProfile -File tests/parentheses/run_parentheses.ps1` | exit 1、`cytlusc.exe`の起動不能を再現 | `red.json`、`red.stdout.log`、`red.stderr.log` |
| 修正後の同command | exit 0、gcc/clang × C99/C11/C17/C23 × O0/O2の16構成、各311ケース、値と`LRLR` traceが成功 | `green.json`、`green.stdout.log`、`green.stderr.log` |
| `pwsh -NoProfile -File tests/float/run_float.ps1 -Compiler gcc -Standard c11 -Opt O2` | exit 1、通常cell 1件・独立FMA校正1件とも`unverified` | `candidate.json`、`candidate.stdout.log`、`candidate.stderr.log` |
| `pwsh -NoProfile -File tests/run_compact.ps1` | exit 1、標準14段中12成功・2失敗・未実行0 | `standard.json`、`standard-summary.json`、`standard.stdout.log`、`standard.stderr.log` |
| `actionlint .github/workflows/ci.yml` | exit 0 | `actionlint.json`、同名stdout/stderr log |
| 差分・証拠・変更範囲の照合 | exit 0 | `audit.json`、`audit.stdout.log`、`audit.stderr.log` |

部分candidateの通常cellは492観測、校正は362観測がすべて`qualified`だった。
通常cellのnumeric 345ケース、stop 38ケース×3モードの114実行、literal、括弧311ケース、Unit、ABI観測まで成功した。
通常cell・校正とも、その後の`C runtime identification currently observed only on Windows PE; other hosts unverified`で停止し、候補全体の成功条件には届かない。
記録の欠落や未完了の校正関連付けも理由に残る。部分実行なので16構成を揃えたfloat認定の代用にはならない。

同日の標準14段は202.5秒で完走した。今回の実測は次のとおり。

| 段 | 結果 |
|---|---|
| Rust | 1,013成功・失敗/ignored 0 |
| snapshot | 117成功・失敗/SKIP 0 |
| arithmetic | 9,564成功・失敗/SKIP 0 |
| gcc/clang E2E × O0/O2（4段） | 各117成功・失敗/SKIP 0 |
| gcc/clang C23名前検証（2段） | 各1成功・失敗/SKIP 0 |
| 出力契約 | 1成功・失敗/SKIP 0 |
| 評価順序matrix契約 | 140成功・失敗/SKIP 0 |
| 評価順序matrix | 4構成成功・失敗/SKIP 0 |
| float | exit 1、通常16構成＋独立校正2件の全recordが`unverified` |
| float-release | exit 1、`complete candidate available`で停止（適格な完全候補なし） |

標準runのfloatは8,596観測がすべて成功し、各通常構成の括弧検証も成功した。
全18recordはLinuxでWindows PEのCRTを観測できないため`unverified`で、Release受入の前提を満たさない。
標準入口の完全ログは`target/test-logs/20261104T035752091Z-5480d884082b4fec9bc70ebe4e591e06/`、
通常16構成＋校正2件の原本は`target/test-logs/float/candidate-20261104T040012598Z-20159/`にある。

括弧の入力・生成C・16個の実行file・完全stdout/stderrは
`target/test-logs/parentheses-20261104T035203137Z-1258/`にある。
float原本は`target/test-logs/float/candidate-20261104T035230498Z-1399/`。
`baseline.json`には基点のtracked 825ファイルのhashと20 specの状態を記録した。
最終照合ではコンパイラsource、Cargo、spec、固定oracleの不変を確認した。20 specが`validated`なのは記録上の状態であり、今回の全feature再検証ではない。

独立レビューは`APPROVED`、必須指摘なし。OS別suffix以外のrunner本体、警告flags・oracle・失敗伝播が不変であることを照合した。
CIは既存Ubuntu jobへ逐次stepを加える。追加stepが失敗すれば後続の通常検証は省略されるが、`always()`の証拠保存は継続する。
既存trigger・権限・compiler選択・float認定条件は変更していない。

## 検証の限界

- Windows実機、GitHub CIは未実行。
- 標準14段の「12成功・2失敗」は今回再測定した結果。前回のLinux結果とは別の完全ログである。
- floatの正式認定、認定recordの掲載、spec承認、`FEATURE_GO`、push、PR作成、merge、deployは行っていない。
- Windowsの標準検証とfloat認定には、Windows X64/LLP64での完全候補16構成＋校正2件と実PEのCRT観測が引き続き必要。

## 再現と復元

この環境での再実行は、repository rootから次を使う。

```bash
pwsh -NoProfile -File tests/parentheses/run_parentheses.ps1
# 次は調査用の部分候補。Linuxでの期待する全体終了値は1。
pwsh -NoProfile -File tests/float/run_float.ps1 -Compiler gcc -Standard c11 -Opt O2
```

変更4ファイルのpatchは`target/parentheses-portability-20261104/change.patch`に保存する。
同じ基点の別checkoutへは`git apply --check <patch>`の後、`git apply <patch>`で復元できる。
今回の変更だけを戻す場合は、現在の対象ファイルが保存patchと一致することを確認してから
`git apply --reverse --check <patch>`、`git apply --reverse <patch>`を使う。無関係な変更を破棄しない。
patch適用に失敗する場合は止め、`baseline.json`と差分を確認する。証拠はignoredな`target/`内なので、checkoutの削除前に別途保存する。

## Windows実機の標準検証（2026-11-05追記）

公開HEAD `b50e7a54014490eebd368198861e09b8087e38e7`の未改変checkoutで、Windows 11 Home X64、PowerShell 7.6.9、Rust 1.99.1、MSYS2 UCRT64のGCC 16.2.0・Clang 23.1.3を使い、`pwsh -NoProfile -File tests/run_compact.ps1`を実行した。標準14段がすべて成功し、全体の終了コードは0だった（snapshot 117、arithmetic 9,564、gcc/clang E2E×O0/O2 各117、C23名前 各1、出力契約 1、matrix契約 140、matrix 4、float 18、float-release 47、いずれも失敗/SKIP 0）。

完全ログ: `newlang_pr42/target/test-logs/20261104T161535350Z-de01ebd626804a4cb7064d8d4f0a0a06/`

同じHEADでの1回目の実行は、sandbox環境でgccが出力なしにexit 1となり失敗した（`target/test-logs/20261104T160523175Z-18dd8bc1821a4f679747326faf07785a/`）。同時刻に通常のshellから同じgccで小さなCをcompile・実行すると成功し、通常のshellから再実行すると全段が成功したため、環境要因と判断した。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: FIX
- CLAIM: Linuxで括弧suiteが実在するコンパイラを起動し、既存311ケースを全16構成で実行できる。
- EVIDENCE: 上記RED/GREENの完全command・終了値・log・hash、部分candidateの原本、最終audit。
- GAPS: Linuxの標準14段は12成功・2失敗（floatの2段）。Windowsの標準14段は2026-11-05に全段成功した。Linuxの適格な完全float候補と正式認定は未完了。
- NOTES: この修復による言語仕様やrelease状態の変更はない。
