> 公開記録の出典: `target/task-evidence/task-8.2/final/validation-report.md`。原本SHA-256: `20a3678f79ed454f431263e57eb9da49f2ae85e891c7188e34a14abcb51d79df`。以下の原本文は変更していない。
>
> 証拠パスの基準: `target/`・`src/`・`.kiro/`等はrepository root。`../cyan-evaluation-baselines/`はrepositoryの兄弟directory。それ以外の`../`は原report directory、`task8.2/`は`target/task-evidence/task-8.2/`の略、`R/`は本文の定義に従う。ignoredのローカル証拠とGitHub CI artifactは区別する。
>
> assessment対象は`7e2f088`時点。記録追加時の変更は文書・状態metadataのみ。task8/8.2は未完了としてUPSTREAM blockerを追記した。公開後のexact-head CIはPR22のchecksで追跡し、Ubuntu CI成功もWindows正式認定の代用にはしない。

# expression-evaluation-order 最終統合検証（task 8.2）

検証日: 2026-10-02 UTC。最終対象は clean HEAD `7e2f088a14e973d74dd3269ab5dce28eafef5d45`、tree `36d5bfb60a5b31bc8190e2442718614ca4d801e7`。初回baselineは `58859a4b14dcf30ef575df4cbb61423f88c8467e`。発見したLOCAL不具合は修復・独立レビュー済み。残るUPSTREAM必須gateを保持して判定する。

## Validation Report

- DECISION: **NO-GO**
- MECHANICAL_RESULTS:
  - Tests: **FAIL**。最終sourceの `pwsh -NoProfile -File tests/run_compact.ps1` は12/14段成功、`float`・`float-release`失敗、timeoutなし **exit 1**。環境制約でも失敗をGO/MANUALだけへ読み替えない
  - TBD/TODO grep: 2行。既存READMEのLicense TBDとtask8.1検証記録の「追加TODO/秘密値なし」という説明。新規未実装TODOは0件
  - Secrets grep: 3行。既存 `typing.rs:259,267,274` の `entry.token == literal` のみ。秘密値0件
  - Smoke boot: **PASS（生成Cの期待挙動）**。EO実1760観測と標準E2E各91を確認。所定trap・入口marker付きtimeoutを異常crashやtimeout単独成功へ読み替えない。float資格は別gate
- INTEGRATION:
  - Cross-task contracts: **PASS**。typing/planner/ValidatedProgram/CNames/renderer/固定harness間に未解決のLOCAL接続違反なし
  - Shared state consistency: **PASS**。型の正本、role付きkey、Legacy分離、完全式内別slot/完全式間型別再利用、activation-local storage、read/place優先度を維持
  - Boundary audit: **PASS**。発見したmutation stdoutのCRLF不整合は共通oracleの正規化契約へ修復。raw証拠・厳密な拒否を維持。数値helper、型規則、ABI、認定境界に迂回なし
- COVERAGE:
  - Requirements mapped: **15/15**（1.1–1.5、2.1–2.2、3.1–3.5、4.1–4.3）
  - Coverage gaps: 未対応番号なし。ただし **4.2の完全float回帰およびfeature必須gateは未達**。対応表があることと最終合格は別
- DESIGN:
  - Architecture drift: 責務の逸脱を検出せず。typed planとprefix/tailで既存生成器へ接続。新runtime/汎用IR/外部crateなし
  - Dependency direction: 違反を検出せず。semantic内部のcandidate/scopeをcodegenへ公開しない
  - File Structure Plan vs actual: 主component配置は一致。計画中のindex/assignment fixtureをread/placeへ分割し、controlを `eo_control_order` と命名。CNames回帰の一部は既存module内。task境界を具体化した配置で機能欠落ではない
- OWNERSHIP: **UPSTREAM**（残るblocking failure）。LOCALのOrderValidation改行不具合は修復済みとして履歴を保持
- UPSTREAM_SPEC: **c-target-fidelity** / TargetQualification・括弧検証基盤
- BLOCKED_TASKS:
  - 明示的 `_Blocked:_` は0件。1–7.2と8.1はchecked、8と8.2はuncheckedを維持
  - 本assessmentは完了し独立レビューへ渡せるが、**task8.2の全体完了とFEATURE_GOは未達**。技術reportのREADYをtask checkboxへ自動反映しない
  - 現sourceのWindows完全candidate/正式float検証は未実施。新Windows laneはcontrollerが費用/toolchain確認前の追加・実行を保留
- REMEDIATION:
  1. 対応するWindows X64/LLP64/実PE CRT環境で同じsourceのfloat全16構成＋独立FMA校正2件を取得する
  2. 今回candidateを明示したrelease受入と標準compactを成功させる。部分lane・欠落/失敗・skipの免除はしない
  3. Linuxを正式認定対象にするならc-target-fidelityでOS/ABI/CRT観測・reader契約を正式に拡張し、EOにsymlinkや緩いqualification fallbackを入れない
  4. 上流修正または新platform後に関連numeric/parentheses/record受入、標準compact、EO16構成、影響するarray/name/診断を再検証してfeature gateを再判定する

## Verification Result

- STATUS: **NOT_VERIFIED**
- CLAIM_TYPE: **FEATURE_GO**
- CLAIM: expression-evaluation-orderの全15要件、設計境界、必須回帰を満たすfeature完了
- EVIDENCE: 最終EO全16構成1760実観測/96実変異、別枠320 synthetic replay、Rust879、snapshot91、array128、stack69、fmt/clippy、統合/境界/coverage監査。最終compactはexit1
- GAPS: 正式括弧runnerのLinux `.exe` 起動不能、Windows PE限定runtime同定、完全float candidate不足、float-release失敗。Windows未実施。exact-head GitHub CIはcontrollerが公開後に追跡する
- NOTES: LOCAL修復のFIX VERIFIED/独立APPROVEDとfeature gateを分離。Linux括弧補助16構成の成功はcanonical/Windows資格の代替にならない。release/merge/人間の個別レビュー済みは主張しない

## 1. 対象版・証拠再利用・実測範囲

AGENTS.md、kiro-validate-impl/verify-completion/review、spec/requirements/design/tasks/workflow-delegation、task1–8.1と最終remediationの検証記録、関連steeringとc-target-fidelity TargetQualificationを確認した。工程進行のユーザー委任は必須技術gateを免除しない。

本担当はignoredのtask8.2証拠/reportだけを書き、production/runner/docs/spec/tasks・commit/remoteを変更しない。heavy suiteの再実行ownerは修復担当1名。最終sourceの実測を読取りで照合した。codebase graph toolは未公開、CLIも未設定だったため、最小復旧確認後に直接source/rgを用いた。独立read-only補助検査でも全15要件と依存方向を確認した。

### 最終sourceへの対応

- runtime/compilerはtask6確定版から不変。fmt/clippy/array/const/slot/手動括弧補助の該当sourceと環境を維持
- 初回58859a4の正本は `../validation-report-baseline-58859a4.md`、source snapshotは `../baseline-source/`。旧harnessのCRLF反例をそのまま残す
- 58859a4→7e2f088は2scriptとcontrollerのspec/tasks/修復検証記録だけ。修復sourcefreezeの671 tracked fileからの差はspec/tasks metadataのみ、新規の `verification/final-remediation-1.md` を加えた。最終worktree clean
- helper SHA: `ae7bd348cb56672e2037bfd5d5cc77bdd2c1bc940fbee71b74d05af2db1607a6`
- test SHA: `744ef4d3c2c68376d6463e3d423b02a23c0867b05a4b03e13b7d75596a93d5f4`
- 初回の旧EO全16実測を修復後helperの成功証拠へ流用しない。新16実測・新契約・新compactを正本に置き換えた
- task6初期metadataの旧eo_control_order2ファイルは現在fixtureの証拠に流用しない。最終snapshot91/新compact・EOで対応。変更しないfmt/clippy/array部分だけ再利用
- 環境は同じDebian Linux X64、Rust/Cargo1.99.0、PowerShell7.6.6、Python3.12.14、GCC14.2.0、Clang21.1.8。`../environment.json` にpath/hash/version

### 最終の対応実測と原ログ

以下のRはrepository rootの `target/task-evidence/task-8.2-remediation-1/`。

| 検証 | 結果 | 原command/完全ログ |
|---|---|---|
| 標準compact | 12/14段成功、exit1 | R/final-compact。`pwsh -NoProfile -File tests/run_compact.ps1` |
| Rust/snapshot/arith | 879 / 91 / 3416成功 | 最終compact各stage |
| 通常E2E/C23名前 | GCC/Clang×O0/O2各91、C23各1成功 | 最終compact各stage |
| EO全16構成 | 1760実観測/96実変異、exit0 | R/final-full-matrix。`pwsh -NoProfile -File tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23` |
| C11 matrix | 4構成440実観測/24実変異、exit0 | R/final-c11-matrixと新compact order |
| EO境界unit / matrix契約 | 32 / 140成功 | R/final-unit / final-matrix-contract |
| mutation改行契約 | 各lane20 synthetic、全16計320 | 全16各lane mutation-output-contracts/results.json。実観測へ合算しない |
| fmt/clippy | 各exit0を再利用 | `../cyan-evaluation-baselines/task6/{fmt,clippy}/` |
| 配列生成C/const / slot/stack | 128 / 69成功を再利用 | `../cyan-evaluation-baselines/task6/{array-generated,array-stack}/` |
| 手動括弧補助 | 311型付きcase、535値assertion、16構成成功を再利用 | task8.2/parentheses-auxiliary。canonical成功とは別 |

最新compact完全stage logは `target/test-logs/20261002T090913453Z-06682ab496e24129a5caded08f0155e3/`。全16EO原logは `target/test-logs/evaluation-order/matrix-20261002T090617798Z-1415/`。両方とも全stdout/stderr/exit/source/hashが保存される。

本担当の新規照合は `../check_remediation_evidence.py`、exit0。19,969確認・7,814修復artifact hash、全24laneの原captured streams、同じtest hashのRED3→GREEN20、各117command/110実観測/6実変異と20 synthetic、現compiler hashを確認した。`../remediation-evidence-mapping.json` に厳密なcommand/log hashと集計を保存。初回の134,176確認/55,206artifact、array128/69照合は `../evidence-mapping.json`、`../verified-artifact-hashes.json`、`../array-evidence-check.json` に残る。旧manifestを現helperの証拠と混同しない。

先行3修正のsnapshot末尾改行、parser診断重複抑止/回復、overflow予約名の回帰を最終Rust原logで維持している。追加行の未完了TODO/秘密値はなく、現在の全boundary grep結果を本directoryへ保存した。

## 2. Cross-task contracts と設計境界

### Typing → planner → ValidatedProgram

- `src/semantic/typing.rs` の用途別candidateは必要型だけを記録。比較のoperand型とbool結果を混同しない。PendingFloatは `src/semantic/evaluation.rs:156–180` で最終FloatPlanを読む
- `src/semantic.rs:406–442` は診断があれば返し、型確定済みmodelに対してplannerを呼ぶ。`ValidatedProgram` のprivate fieldsと唯一の構築経路で別入力のAST/modelを混ぜない（`src/validated.rs:14–33`）
- plannerが感受性/選択的captureの正本。rendererで再解決・再判定せず、全式型表やscopeの新しい公開もない
- `evaluation.rs:880–1066` の通常assertで欠落/役割重複/Unknown/Unit/不正span/孤児tempを拒否し、releaseで未順序fallbackにしない

### CNamesとstorage

- `types.rs:232–295` の `{owner, role, ordinal}` とValue/PlacePointerをplanner→names→rendererで一致させる。同一spanのcall-result/射影値/添字を上書きしない
- `cnames.rs:535–633` はLegacy割当て後の別poolを使い、完全式内は別slot、完全式間だけ型・kind・ordinal別に共有。NameRegistryと63文字/衝突回避を再利用
- 条件・branch内文・returnは別完全式（`cnames.rs:734–765`）。宣言は関数local（`codegen.rs:512–541`）なので再帰で共有しない。物理名で宣言を選別し、role横断再利用による二重宣言を避ける
- scalar captureにもstack費用がある。既存stack参照Cは等価なscalar captureを含む。aggregate slot上限69件の成功を「stack費用ゼロ」とは解釈しない

### Renderer、read/place、control flow

- OrderedValuesはcaptureを左から完成させ、現在のplanだけを消費する（`sequencing.rs:327–369`）。独立した子のplanは通常入口へ戻す
- aggregateはsource field順でprivate storageを完成させる。nested計画は自身のslotで1回完成してcopy。ユーザーconst/storageへ部分書込みしない（同:77–138）
- 最大read chainはcall/literal backingのprefixと名前付きtailを分離する。添字captureが空でもbacking lifetimeを守り、comma結果へmember/indexを付けない（同:141–211）
- 代入主経路ではReadAccess/tempを作らず、必要pointer anchorで元storageを保持。addressable tailだけに `&` を付ける。添字内部のread/call/value計画を維持し、RHSへplace置換を流さない（planner:359–400,508–568、renderer:214–325）
- 短絡RHSのprefixはそのRHS内、branchは元位置、while条件は各判定位置のまま。非literal whileは定数外側loop＋先頭guard、bool literalは旧形（`codegen.rs:625–646`）。追加volatile/runtime/profile flagなし

### Revalidation Triggersの処理

CNames key/slotとaggregate accessを変更したので、c-target-name-safetyの既存Rust/C23レーン、array-value/array-parameterのconst/copy/ABI/slot/stack/診断を現sourceで確認した。整数/shift/bitwise/float除算helper本文、parser/lexer、Cargo依存は本featureで変更されていない。global/alias/FFI/volatile/bounds/値位置代入は追加しておらず、将来それらを追加した場合の再評価triggerも設計に残る。

### Harnessとの接続

固定CSV55一意case（38正常/13trap/4timeout）、driverのID順、57入口、source/oracle/binary hash、trace/元C pairingを確認した。挿入は関数入口だけ。到達call graph内のmarker衝突を独立静的検査で検出せず。空結果・欠落/重複lane・不完全log・起動失敗・timeout単独を集約成功にしない。

6変異は逆順、二重評価、短絡解除、live slot衝突、保護前while、再帰static共有。前2つ等はtrace、slot衝突は同traceで12→13、while/static共有は構造oracleで拒否。Clangのstatic共有変異が値31のままでも、値破壊したという虚偽は避け、automatic storage構造違反で拒否する。実測record/全commandを確認した。

## 3. 全15要件の統合coverage

略記: P=`src/semantic/evaluation.rs`、R=`src/codegen/sequencing.rs`、E=`tests/evaluation_order.rs`。固定caseは `tests/evaluation_order/order_oracles.csv`、対応正本は同README:77–91。

| 要件 | task接続・実装の根拠 | runtime/補完oracle | 判定範囲 |
|---|---|---|---|
| 1.1 | 2.1/2.2→3→4.1、P289–310/418–448→R327–369 | comparisons全6種、floats両幅×3演算、binary-trap/two-traps、E12–60 | EO実測対応あり |
| 1.2 | 2/3→4.1、P312–327→R327–369 | arguments/slots/call-trap/call-spin、0/1感受性E64–82 | 同上 |
| 1.3 | 2/3→4.2、P451–505→R77–138 | aggregate-reverse/nested/arguments/return、struct/array-trap | 同上 |
| 1.4 | 4.2→5.1、P508–568→R141–211 | read-binding/mixed/call/literal/nested/trap、3次元/異型index E414–427 | 同上 |
| 1.5 | 4.1–5.2/6、R121–138/284–369 | nested args/aggregate/read/place、初期値/return/condition E86–134 | 同上 |
| 2.1 | 2/3→5.2、P359–400→R214–281 | place-scalar/grid/mixed/struct/array-swap/nested/trap | 同上 |
| 2.2 | 4.2→5.2、R18–42/121–138/231–234 | aggregate-copy、struct/array swap・自己代入、place-rhs-trap | 同上 |
| 3.1 | 2/3→4/5/6、R327–365、CNames535–633 | 完全trace、slots/recursive/finite、duplicate/slot/static負対照 | 同上 |
| 3.2 | 4/5/6のprefix→tail、既存trap | 13trap、後続入口/正常帰還不在、原Cの期待nonzero | 同上 |
| 3.3 | 6、codegen625–646 | spin-first/call-spin/dynamic-true/loop-spin、入口付きtimeout＋原Cpair | 同上 |
| 3.4 | 4.1/6、元の論理子式文脈 | short-and/or/nested/traps、loop-short、短絡解除負対照 | 同上 |
| 3.5 | 3/6、完全式poolとguard | branch3種、finite/nested-loops/recursive、dynamic/toggle true/false | 同上 |
| 4.1 | 1/7.1/7.2、harness→dispatcher→CI | GCC/Clang×C99/C11/C17/C23×O0/O2、1,760観測 | 対応16構成のみ。任意C compilerの実測ではない |
| 4.2 | 全component→既存数値/const/copy/slot検査 | arith3416、array128、stack69、診断、float個別観測、補助括弧 | **完全float認定とfull gateは未達** |
| 4.3 | 2→ValidatedProgram→既存診断 | const/call-result代入拒否、厳密診断/位置oracle、parser/lexer不変 | 対応あり。bounds/new syntaxを追加しない |

## 4. Linux手動括弧補助（source不変で再利用）

正式 `tests/parentheses/run_parentheses.ps1` はCyan入力を展開保存した後、Linuxにない `target/debug/cyanc.exe` を起動して止まる。16float cellに保存された同一byteのexpanded inputを使用し、末尾番号0–310の311型付きoperator/side関数と535埋込値assertionを確認した。

現cyancを既存EO記録のbinary SHAへ照合して、その入力を再生成した。元Cは `../parentheses-auxiliary/original.c`、計測Cは `../parentheses-auxiliary/parentheses.c`。canonicalと同じ `left`/`right` 入口だけを各1件変更し、除去すれば元Cへ完全復元することを確認した。

16構成すべて、元runnerと同じ `-std=<standard> -O0/-O2 -Wall -Wextra -Wparentheses -Werror`（Clangは `-Wparentheses-equality` も）で警告なしcompile、exit0、stdout正確に`LRLR`、stderr空。元の固定値assertionを全通過した。再生成・version/triple・compile・run全command、両stream、binary/C/source hashを同directoryへ保存した。

これは**Linuxの手動補助**であり、正式runnerを変更/成功させた記録ではない。symlinkや `.exe` 代用を作らず、float candidate/readerをpatchせず、元recordの失敗を書き換えていない。括弧の生成内容に対する不確実性を減らすが、full suite/Windows資格の代替にはならない。

## 5. LOCAL修復と残るUPSTREAM

### LOCALは修復済み

初回に `order_mutations.ps1:97–100,107` の追加gateがstdoutをLF生比較することを発見。中央oracleはCRLFを正規化して受理するため不整合だった。未変更helperへ保存済み実recordをsynthetic replayし、LF対照成功に対して13CRLF/21CRLFの誤拒否を確定した。初回記録を保存し、既知環境制約へ吸収しなかった。

fresh修復担当は比較用局所値だけCRLF→LFとし、raw Result/JSON/logを変更せず、21側の追加値破壊分岐も正規化値で判定した。trim/部分一致/bare CR正規化はない。最終同一testで旧helperがslot13/共有21/共有31のCRLF3件だけをRED(exit1)、修復後に20契約すべてGREEN(exit0)。bare CR、先頭/末尾空白、余分な行、誤値を各3値で拒否し、21側は7チェック、31側は6チェックを維持する。

独立レビューは正式 **VERDICT: APPROVED**。controllerはFIX VERIFIEDを `.kiro/specs/expression-evaluation-order/verification/final-remediation-1.md` に記録し7e2f088へcommitした。sourcefreeze/完全patchと上記原ログを本担当も独立読取り照合した。LOCAL blocking findingは残っていない。synthetic CRLF再生をWindows実行と主張しない。

### UPSTREAMの失敗と所有根拠

最新candidateは `target/test-logs/float/candidate-20261002T091037405Z-15230/`。

- 16matrix cellは各485測定。483 qualified、`parentheses.transpile`が起動不能でunverified、`runner.parentheses-suite`が実exit1でnonconforming。cell全体はnonconforming
- 独立FMA校正2件は各362測定qualifiedでも、`run_float.ps1:143` のWindows PE限定runtime同定により全体unverified
- `tests/parentheses/run_parentheses.ps1:180` はLinuxにないcyanc.exeを固定参照。補助実測でこの正式runner失敗を書き換えていない
- `FloatRelease.psm1:82–86` はWindows X64、LLP64（int/long/pointer=4/4/8）、実numeric PEのCRT importを要求する
- `test_release.ps1:21` の `complete candidate available` で失敗。新compactも両失敗とoverall exit1を正確に保持

所有者はc-target-fidelity design「This Spec Owns」「TargetQualification」（291–314行）。runnerが証拠の正本、maintainerが掲載/release判断ownerである。EO design「Regression and Completion Evidence」とtask8.2がこの回帰を必須条件へ取り込むため、UPSTREAMという原因分類はgate免除ではない。

### 正確な残実行手順・再検証範囲

新Windows laneは費用/toolchain未確認のためcontrollerが保留し、本担当は追加・実行していない。利用を許可されたWindows環境で対象SHAを固定し、PowerShell>=7.5、edition2024対応Rust/Cargo、git、gcc、clang、objdumpを用意する。Windows X64/LLP64/実PE CRT import、CPUのFMA、compiler最適化/link構成は実測が必要。

```powershell
pwsh -NoProfile -File tests/run_compact.ps1
```

標準入口はfloat16構成＋独立FMA校正2件＋release受入を直列実行する。float部分を分離して診断/再取得する場合:

```powershell
pwsh -NoProfile -File tests/float/run_float.ps1
pwsh -NoProfile -File tests/float/test_release.ps1 -CandidateDirectory '<今回生成されたcandidate>'
```

部分laneや-NoCalibrationは代用不可。新platform/toolchainでは当該環境で標準compact・EO全16構成・必要array/const/slot/括弧・fmt/clippyの対応証拠を揃える。source不変の文書headだけを理由に同じLinux suiteを再実行する必要はない。

Linux正式portを選ぶならc-target-fidelityでOS/ABI/CRT観測とreader inventoryを整合させ、成功/欠落/改変/部分記録/別source/校正不一致を再検証する。その後EO16構成・標準入口・影響するarray-value/array-parameter/c-target-name-safety/診断を再確認する。数値oracle/helperの意味をEO側で緩めない。

9/13成功記録のraw candidateは現checkoutにないので現在sourceへ流用しない。Linux.exe symlinkをWindows資格としない。認定record公開/release/mergeは別工程。

## 6. GitHub CIの適用範囲

- PR22: https://github.com/shunniita/newlang_to_C/pull/22
- 独立readで確認した履歴run: https://github.com/shunniita/newlang_to_C/actions/runs/36982406054
- remote2eab2eedff588bea8ba7a82e2ac3c44146a8aa26のCI/jobはcompleted/success。EO contract/full matrix/log artifact upload各step成功
- RESTのtree `c5fe7f5e3175d57d572a9fe22a54e15eda7b5fe4` はlocal674358dと一致。`../github-tree-read.json` / `../github-ci-read.json`に保存
- その後58859a4までの差は文書/metadataのみだったが、**今回の2script修復より前のCI**である。修復版のexact-head CI成功には流用しない
- 最終7e2f088対応の公開後exact-head CIはcontrollerが別途追跡する。本reportでは将来の成功を先取りしない
- 既存Ubuntu24.04 CIはfloat/float-releaseを実行しない。新exact-head CIが成功しても、それだけでWindows資格やFEATURE_GOにはならない

## Status Report

- STATUS: **READY_FOR_REVIEW**
- TASK_BRIEF: task8.2の最終統合assessment。初回58859a4、LOCAL修復/独立APPROVED後の最終7e2f088へ対応
- FILES_CHANGED: 本担当のtracked変更0。本directoryのvalidation-report.md、最終source/evidence mappingとhashを作成。初回NO-GO/反例を上書きしない
- REQUIREMENTS_CHECKED: 15/15。4.2完全float検証は未達
- DESIGN_CHECKED: Boundary Commitments、Architecture、File Structure Plan、Components/Interfaces、Testing Strategy、Performance/Migration
- TESTS_RUN: 本担当は証拠整合・静的監査・Linux括弧手動補助。修復担当の新RED/GREEN・全16・compactは完全記録を再利用し、重い重複実行なし
- CONCERNS: **残るUPSTREAM NO-GO / FEATURE_GO NOT_VERIFIED**。LOCALは修復済み。task8.2/8 checkboxとfeature完了は保留のまま
- HANDOFF: assessmentを独立レビューできる状態。controllerが未完了・PR制約・公開後exact-head CIを扱う。READYはtask/feature合格、release/merge許可ではない

## 追記: 現sourceのWindows検証（2026-10-03）

上の原本は変更していない。本節は、原本のREMEDIATION 1・2に対応するWindows実測を追記する。FEATURE_GOの再判定は含まない。

- 対象: `e2d97d90d4115cac40ef63b1e8bf0da575965331`（tree `7ef5891cde8cb59e7e13465c65a63c54baa13c61`）。PR22の内容を#21・#23を含む`main`へrebaseし、レビュー指摘の修正を加えた最終版。記録を追加するcommitは文書と状態metadataだけを変更する
- 経緯: 同じ検証を、修正前のrebase直後の版（`src/`・`Cargo.toml`・`Cargo.lock`は`cf34cb1`と一致）でも実施し、同じ結果を得た。以下の数値は最終版のものである
- 環境: Windows 11 Home 10.0.26200（X64）、AMD Ryzen 7 9700X、PowerShell 7.6.6、rustc/cargo 1.98.1、gcc 16.2.0・clang 22.1.8（MSYS2 UCRT64）
- `pwsh -NoProfile -File tests/run_compact.ps1`: **14/14段成功、exit 0**。rust 882、snapshot 91、arith 3416、gcc/clang E2E各91（O0・O2）、C23各1、contract 1、order-contract 140、order 4、float 18（16構成＋独立FMA校正2件）、float-release 43。logsは`target/test-logs/20261003T201314610Z-00146c7b570442c5a2472bc6258bf378`
- `cargo fmt --check`と`cargo clippy --all-targets -- -D warnings`: exit 0
- `pwsh -NoProfile -File tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23`: 16/16構成成功。logsは`target/test-logs/evaluation-order/matrix-20261003T202957090Z-55448`
- `float`・`float-release`の2段は`run_compact.ps1`の中で実行した（18/18、43/43）
- 証拠はignoredのローカルlogsであり、repositoryへは含めない。認定recordの公開、release判断、mergeは別工程のまま
- 残り: 本節の実測を入力に、task 8.2のfeature gateを再判定する

## 再判定: task 8.2のfeature gate（2026-10-03）

対象は`e2d97d90d4115cac40ef63b1e8bf0da575965331`（記録commitは文書だけ）。上の原本と追記の実測を入力にした。本記録は要件・設計・タスクの承認を追加・変更しない。GOはrelease承認や人間のレビュー済みを示さない。

### Validation Report

- DECISION: **GO**
- MECHANICAL_RESULTS:
  - Tests: **PASS**。Windows X64で`pwsh -NoProfile -File tests/run_compact.ps1`は14/14段成功、exit 0（内訳は上の追記）。`run_matrix.ps1 -Standards c99,c11,c17,c23`は16/16構成、`test_matrix.ps1`は140/140。Ubuntu CIは#25〜#29の各層で成功
  - Format / Clippy: `cargo fmt --check`は5層の各先頭で、`cargo clippy --all-targets -- -D warnings`は最終版で、いずれもexit 0
  - TBD/TODO grep: 新規0件。該当は既存READMEの`License TBD`と、検証記録の文面だけ
  - Secrets grep: 0件
  - Smoke boot: **PASS**。標準E2E（GCC/Clang、O0/O2の各91）とEO行列で、生成Cをcompile・実行し、終了値・trap・timeoutをoracleと照合した
- INTEGRATION:
  - Cross-task contracts: **PASS（再利用に限界あり）**。原本の判定対象tree `36d5bfb`と、rebase直後の版では`src/`・`Cargo.toml`・`Cargo.lock`が同一だった。最終版では、その後のレビュー指摘の修正（下の「最終版の変更」）が`src/`に入っている。これらは標準検証14段と変異試験で確かめたが、独立レビューは受けていない
  - Shared state consistency: **PASS（再利用）**。同上
  - Boundary audit: **PASS（独立レビューの対象に限界あり）**。原本の判定対象tree `36d5bfb`から再判定対象`e2d97d9`への差分には、`src/cnames.rs`・`src/codegen.rs`・`src/codegen/sequencing.rs`・`src/codegen/tests.rs`・`src/semantic.rs`・`src/semantic/evaluation.rs`・`src/types.rs`・`src/validated.rs`の変更も含まれる。内容は下の「最終版の変更」にある内部の整理と描画計画の台帳追加で、標準検証14段と変異試験を実施した記録があるが、再判定時点では独立レビューを受けていない。harness側の変更は`tests/evaluation_order/`の`run_order.ps1`・`test_order.ps1`・`test_matrix.ps1`で、こちらは独立レビューでoracleを緩めていないことを確認した。分類器`Assert-OrderObservation`は不変。正常終了・trapの期限を10秒へ分けたが、hangは`timeout`と分類されて失敗し、hangするtrapの変異でそれを試験している。Join-Pathの変更は契約試験側の誤失敗の修正で、dispatcherの受理範囲は変えていない
- COVERAGE:
  - Requirements mapped: **15/15**（1.1–1.5、2.1–2.2、3.1–3.5、4.1–4.3）
  - Coverage gaps: なし。原本で未達とした4.2の完全float回帰は、Windowsの`float` 18/18と`float-release` 43/43で満たした
- DESIGN:
  - Architecture drift: なし。原本の判定を再利用した。判定後に入った`src/`の変更（下の「最終版の変更」）は、生成Cを変えない内部の整理と検査の追加で、設計の構成要素を増減していない
  - Dependency direction: 違反なし。原本の判定に加え、追加した台帳はcodegenから`ValidatedProgram`を読む既存の向きだけを使う
  - File Structure Plan vs actual: 原本のとおり一致。task境界を具体化した配置の差だけ
- OWNERSHIP: N/A（blocking failureなし）
- UPSTREAM_SPEC: N/A。原本のUPSTREAM blocker（`c-target-fidelity`のWindows正式float検証）は、上の実測で解消した
- BLOCKED_TASKS: なし。8.2と8を完了にした
- REMEDIATION: 必須修正なし

### 検証範囲の限定

- Linuxの標準検証では、`float`・`float-release`の2段が既存の環境制約で引き続き失敗する。Linuxを正式認定の対象にするかは`c-target-fidelity`の判断で、本GOの範囲外である
- Windowsの結果はignoredのローカルlogsで、認定recordとしては公開していない
- hangの変異試験は`trap-first`だけを対象にする。ほかのok・trapケースは共通の分類器と、その単体試験に依存する

### 最終版の変更（独立レビュー後）

再判定の対象`e2d97d9`には、独立レビュー（Standards、Spec、過剰設計、設計契約）の指摘への対応として加えた次の変更が含まれる。いずれも生成Cを変えず（snapshot 91件は不変）、独立レビューは受けていない。

- 重複した`TempRole`の順序表を、宣言順の`derive(Ord)`へ統合
- 経緯を書いたコメントの修正と、使われている関数の`allow(dead_code)`の削除
- 何も絞らなくなった`sequencing_temp_names`の削除と、Legacy keyの組立ての重複の解消
- codegenが描画した評価計画の台帳を追加。計画ごとに描画を記録し、生成の最後に未描画と二重描画を検出する。描画経路を壊した2種類の変異で検出を確認し、台帳自体の単体試験を3件加えた（Rust 879→882）
- READMEの検証状態の更新

見送った指摘: `validate_completeness`（約150行）は残した。planner側の欠落を4種類作って外した状態で試したところ、別の計画テストで落ちたが、これはテストにある形に限る。release buildの全プログラムで動く保険でもある。

### 証拠の限界: RED時点の原ログ

各taskの検証記録（`verification/`）が参照する`../cyan-evaluation-baselines/`と`target/task-evidence/`の原ログは、2026-10-05時点でどの作業環境にも残っていない。RED時点の原出力・終了コード・ソース断面は照合できず、公開記録の説明だけが残る。現在のコードで失敗を作り直しても、当時REDだった証明にはならないため、作り直しはしていない。

試験が壊れた実装を検出できることは、現在の版で次のとおり確かめた。当時のREDの代わりではなく、現在の検出力の証拠として扱う。

- 評価順序の変異96件（順序の逆転、二重評価、短絡の除去など）が、全16構成で失敗として検出される
- plannerの欠落4種（値、aggregate、read index、代入anchor）を1つずつ入れると、`validate_completeness`を外した状態でも別の計画試験が失敗する
- codegenの描画経路を壊した2種で、描画した評価計画の台帳が失敗する
