# Task 10 — 認定証拠の完全性検査の修復

対象は[敵対的再レビューのR1](implementation-adversarial-review-round2.md)である。承認済みRequirement 1.3 / 1.4、Design Q-RECORD / T2、Task 10の範囲で修復した。言語の意味・requirements・design・承認状態・production sourceは変更しない。

## 原因と修正

記録に宣言されたartifactだけを検査していたため、実ファイルと`identity.generatedC`・`evidence.artifacts`の項目を同時に除くと、必要な証拠を検査対象から消せた。

`tests/float/FloatRelease.psm1`は、固定fixtureに対応する通常生成C8件・校正生成C2件、harness4件、oracle4件を一覧の集合として照合する。現行Rust/Cargo source、20検証入力、形式観測用の`qualification.c`もinventoryへ登録されていることを要求する。全登録artifactの実体・byte長・hash検査は維持した。

record内の実行ファイル、およびcompileの入力・outputにもinventory登録と実体を要求する。`-I`のdirectoryは存在とlinkの不使用を確認する。独立レビューで見つかった`-include{record}/missing.h`の結合形式は、現行runnerが出力しない未対応形式として拒否する。汎用compiler option parserは作らない。不要だった`$Passed`の初期化と加算も削除し、返却値の`$Slots.Count`を維持した。

`tests/float/test_release.ps1`には、通常生成C全8件、harness・oracle・形式観測C・実行fileの一覧同時欠損、存在する実行fileのinventory省略、校正生成C2件の内外inventory同時欠損を追加した。header入力は分離形式と結合形式の双方を、measurement・build引数・configuration hashまで整えたうえで拒否する。`tests/float/README.md`へ検査契約を追記した。

## 元の反例のRED / 修復後の実測

今回の編集前にも正常候補を隔離コピーして反例を実行し、`stop/stop-production.c`の実体と両一覧が欠損した状態で`ready=true`を確認した。最初の修復後は正常対照が`true`、同時欠損が`false`、理由は`incomplete fixed generatedC inventory`となった。

| 実際のRelease入口で同じ欠損記録を検査 | 結果 |
|---|---|
| 修復前 | 16 PASS / 0 FAIL、終了コード0 |
| 修復後 | **15 PASS / 1 FAIL、終了コード1** |

修復後は`Started=true`、`TimedOut=false`、`StartError=null`。理由は欠損構成の`incomplete fixed generatedC inventory`と、成功したslotが15件という結果である。掲載directoryへは書き込まず、以前の反例の隔離コピーを読み取った。

修復前のCLI証拠は`target/review-round2/release-counterexample/result.json`。修復後の証拠は`target/repair-inventory-fix/rejected-release-20260913T120542564Z-34540/result.json`。初回の局所39件検査は`release-tests-20260913T120208397Z-9180`でexit 0だったが、最終4件追加前の結果なので最終標準検証の代わりにはしない。

## 修正と独立レビューの反復

`review_inventory_fix`が`kiro-review`に従って差分と契約を独立に読み、以下を実測した。

1. 初回修復: 正常対照は受理、分離形式の欠損header・sourceのinventory省略・固定生成C重複は拒否。しかし結合形式の欠損headerを受理したため**REJECTED**。実gccも同じ結合形式をheader入力として解釈し、欠損でexit 1となることを確認した。
2. 追加修復: compile引数に埋め込まれた未対応の`{record}/`参照を拒否。前回通った結合形式は`unsupported embedded record path in compile argument`で拒否され、正常対照を維持したため**APPROVED**。追加の必須指摘なし。

独立probeの証拠は`target/review-inventory-fix-independent-20260913T120428419Z/`。PowerShell parserは変更した2fileともparse error 0、`git diff --check` exit 0、新規placeholder・具体的secret patternは該当なし。レビュアー自身は標準suiteを重複起動せず、親が1回実行する結果と局所判定を分けた。

初回の結合入力REDは、独立レビュアーの当時のツール実測報告と`joined-include-compiler.log`を根拠にする。`joined-include-results.json`は同名で再実行されており、最終GREENだけを示す。レビュアーは本修復報告と修復前後の実Release記録も読み直し、内容の一致を確認した。

レビュー対象のbyte SHA-256:

- `FloatRelease.psm1`: `9f0cde8cc3a0e96524ce00ff24a39b01024042ebb94f4633875be69cff5ecd1f`
- `test_release.ps1`: `43eb9501332cd715ce52fdc0f459006c6f5ecc64044ff14726329cf170d06eac`

## 最終標準検証と完了確認

標準検証`pwsh -NoProfile -File tests/run_compact.ps1`は**全12step成功、actual exit 0**。`Started=true`、`TimedOut=false`、`StartError=null`、770,609ms。外側の実終了記録は`target/review-round2/canonical-20260913T120508642Z-25572/result.json`、各stepの完全ログは`target/test-logs/20260913T120509464Z-f0c32a9c6a204596a4e138f5dd3054dc/`に保存した。最終reader/testの編集は、この実行が認定runner・受入検査を読み込む前に完了した。

内訳はRust 598、snapshot 64、arithmetic 544、gcc/clangのO0/O2 E2E各64、C23各1、出力契約1、float 18、float-release **43**。すべてFAIL/SKIP 0。候補`candidate-20260913T120717624Z-1760`の通常16構成と校正2構成はqualified。最終受入検査のログは`target/test-logs/float/release-tests-20260913T121517424Z-9272/`。分離・結合header入力と校正生成C2件の一覧同時欠損も、意図した理由で拒否された。

`kiro-verify-completion`の対象claimは「R1の修復と、その修復で発見した結合入力迂回の解消」である。実Release反例の拒否、正常対照、独立レビュー、最終標準検証を根拠に判定する。公開recordの配置・release認定はこのclaimに含めない。

- STATUS: **VERIFIED**
- CLAIM_TYPE: FIX
- CLAIM: R1と修復レビューで発見した結合入力の迂回を解消し、既存回帰と正常記録の受入れを維持した。
- EVIDENCE: 元の実Release反例をexit 1で拒否、最終43境界test成功、独立局所レビューAPPROVED、標準12step成功。最終コードhashは上記の独立レビュー対象と一致する。
- GAPS: 本修復に必要な未実行検査・未解消の必須指摘なし。measurement結果欄の整合性に関する前回の補足は、本修復の必須指摘ではない。

独立レビュアーは最終actual result、43件のinner log、正常16記録の受入れ、候補16+2構成、code hashの一致も読み取り確認し、Task 10 / R1を最終**APPROVED**とした。

最終時点のdesign SHA-256は`676b3447f4679bd5faca0e426471674c126889c308af8bd8d24ef5e773f6521d`、production source hashは`50ca62a5d22009cde03abf8764f59275af8a82c6b2993396dd06b7f1a999e92e`で、修復前の基準と一致する。

## 作業範囲とMCP

変更はreader、受入test、README、本修復記録、前回レビューへの修復リンクに限定した。`claude-implementation-review.md`の既存未コミット変更、未承認shift草案、`a.out`は保持した。Git indexとcommitは変更していない。

MCPは既知の30秒接続エラーを返したため、実体と`--cbm-daemon-internal`引数を確認したPID 29140だけを停止した。`list_projects`と`index_status`を再実行してcheckout一致とreadyを確認した。代表的な`ReadRecord`検索は1件でpagination残りなし、source snippetとcoverageも取得した。世代は`2026-09-13T11:17:33Z`で対象pathはmetadata_changed、readerにはpartial範囲もあったため両fileを直接読んだ。索引の削除・再生成は行っていない。
