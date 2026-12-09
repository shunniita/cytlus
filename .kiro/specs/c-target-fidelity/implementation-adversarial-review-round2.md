# 実装完了判定の敵対的再レビュー

後続の修復結果は[Task 10の完全性検査の修復](implementation-inventory-repair.md)に記録した。以下のREJECTEDは修復前の履歴であり、R1は後続修復と独立再レビュー・最終標準検証で解消を確認した。

## 判定

- VERDICT: **REJECTED**
- 対象: `8040dad..67ee36f`、Task 1–10。基準HEADは`67ee36f`。
- 必須修正: **1件（Task 10）**。生成Cの欠損を認定検査が受理する。
- 前回の「全体の指摘なし」は本レビューで撤回する。数値生成方式そのものを破る新しい反例は、今回の検査範囲では得られていない。
- 本書はレビュー記録である。requirements、design、tasks、spec.jsonの承認・validation欄、src、tests、Git indexとcommitは変更しない。過去のGO記録は履歴として残るが、本書の未解消指摘を解消した証拠にはならない。

## R1 — 必須の生成Cを一覧ごと削除するとRelease検査が成功する

**Important / 必須修正。** 対象は`tests/float/FloatRelease.psm1:93–104, 140–144, 166–175`。

`ReadRecord`は`evidence.artifacts`に書かれたファイルの存在・長さ・hashを確認する。一方、`identity.generatedC`などには「空ではないこと」と「inventoryに含まれること」しか要求しない。検査対象の一覧自体からファイルを除くと、そのファイルの検査も消える。compile引数との一致検査も、引数が参照する入力ファイルの存在・inventoryへの登録までは確認しない。

正常候補`candidate-20260912T162721155Z-22552`を隔離コピーし、`matrix-gcc-c11-O0/stop/stop-production.c`について次を行った。

1. 実ファイルを除く。
2. `evidence.artifacts`の対応項目を除く。
3. `identity.generatedC`の対応項目を除く。

これは`stop.build-production`でコンパイルした翻訳単位である。compile引数は欠損したパスを参照したままで、再現用の生成Cとそのhashが失われている。結果・期待値・stdout/stderrを成功する値へ書き換える操作はしていない。

親レビュアーによる独立した対照実験:

| 同じ正常候補からの変更 | `Test-FloatRecord.ready` | 理由 |
|---|---|---|
| 変更なし | `true` | 正常対照 |
| 実ファイルだけ欠損 | `false` | `artifact absent stop/stop-production.c` |
| 実ファイルと両一覧の項目が欠損 | **`true`** | 理由なし |

証拠: `target/review-round2/inventory-controls.ps1`、`target/review-round2/inventory-controls.json`。最後の状態では`actualFileExists=false`、その入力を参照するbuild commandは1件残っている。

さらに、16構成の隔離コピーのうち1構成だけにこの欠損を作り、実際の公開用入口を呼んだ。

```powershell
pwsh -NoProfile -File tests/float/run_float.ps1 -Release -QualificationRoot target/adversarial-round2-sol/release-missing
```

```text
合計: 16 PASS: 16 FAIL: 0 SKIP: 0
Started=True TimedOut=False StartError=null ExitCode=0
```

親による実行の所要時間は78,848ms。証拠は`target/review-round2/release-counterexample/result.json`と同directoryのstdout/stderr。再現scriptは`target/review-round2/release-counterexample.ps1`。これは掲載操作ではなく、`target`内のコピーを読む検査である。

対応契約はRequirement **1.3 / 1.4**、Design **Q-RECORD / T2**、Task **10**の必須証拠・生成物hash・欠損拒否。Requirement 1.6で利用するRelease入口も、この不完全な記録を認定可能と報告してしまう。現在の数値測定が誤答だったという反例ではなく、掲載する証拠の完全性を保証できない反例である。

必要な修復は、固定fixtureと既知の生成・compile・実行経路に基づき、必要な生成Cと内部入力・実行artifactが実在し、inventoryに登録され、hashを検査されることを確認すること。recordが自己申告した項目だけを検査対象にしない。ファイル単体の改変に加えて、**実体と一覧を同時に除く陰性テスト**を追加する。検査のために新しい公開手順やDBを設ける必要はない。

## 補足指摘と採否

### Consider — measurementの結果欄の欠損・矛盾

`FloatRelease.psm1:113`は`measurement.result`の存在しか確認しない。`stop.build-production.result`を`{}`または`unverified`へ変えても`ready=true`となる。別モデルも先頭measurementを`nonconforming`へ変えた反例を独立に得た。

記録の整合性を揃える改善として残す。ただし、終了状態、timeout、実測stream、固定oracleの検査は別に存在する。今回の変異は実測結果を失敗させていないため、これだけで「失敗した演算を成功認定した」とは判断しない。R1とは分け、必須修正件数には含めない。証拠: `target/adversarial-round2-sol/probe-support.ps1`、`target/test-logs/float/review-scratch-status3/record.json`。

### Noted — 加減乗算へ除算を入れた場合の到達順序

既存Claudeレビューの`boom() + spin()`は、浮動小数加減乗算に左右の評価順序を新設しないという承認済みOut of scopeと一致する。今回も全浮動小数演算へ順序保証を拡張する根拠にはしない。Requirement 4の保証を、除算の評価へ到達する前の外側の演算にまで合成して説明してはならない。

### Ponytail — 過剰設計の観点

`tests/float/FloatRelease.psm1:L248,262: delete: 使用されない $Passed の初期化と加算。返却値が既に使う $Slots.Count を維持する。`

`net: -1 lines possible.`

これは非必須の小さな整理である。volatile境界、除算の一時変数、固定oracle、process capture、完全性検査を削除する提案は採用しない。

## Minoによる契約・責任境界の照合

`mino-design-by-contract`と`mino-interface-implementation-separation`を適用した。主対象は既存のTargetQualification境界であり、新しい言語要件は作らない。

| 既存契約 | 操作とowner | 検査した事後条件・失敗保証 | 証拠と判定 |
|---|---|---|---|
| CI-1.3 / Q-RECORD | maintainerが`-Release`を呼ぶ。記録のwriterは認定runner、readerは`ReadRecord` | 成功なら必要な生成C・入力・hash・再現情報が揃う | R1の対照実験により不成立 |
| CI-1.4 / T2 | `Test-FloatRelease`が受入可否を返す | 必須証拠の欠損を成功へ昇格しない | 実CLIの`ExitCode=0`が反例 |
| CI-1.6 / Q-MATRIX | project maintainerが掲載・releaseを判断する | 16slotの充足と証拠の完全性を両方要求する | slot数が16でも完全性は保証されない |
| CI-4.1–4.12 | 検証済みplan、CExpressionEmitter、既存trap入口 | 除算へ到達したときの左一度→右一度→検査→除算/停止 | 新しい反例なし。全加減乗算への順序拡張は対象外 |

受入操作の入力は記録directoryと認定対象source、返却はreadyと理由である。読み取りだけの操作なので、mutation用の冪等性keyや再試行機構は非該当。重複構成は拒否対象であり、同じ記録を再検査することとは異なる。子processのtimeout・起動失敗・終了未取得はunknownを成功へ変えない。新run-idで失敗証拠を残す責任はrunner、掲載判断はmaintainerにある。

R1では、完全性の判断をreaderが保持せず、writerが宣言した部分集合へ委ねている。呼出側が全生成物を別途把握しないと`ready=true`を信用できず、契約の責任が漏れている。固定fixtureの1生成物を失うという変更シナリオで検出した。未要求のOS adapterや公開lockを先回りして設ける提案は棄却する。修復対象は既存の読取り境界で、公開契約の変更・移行は不要。

- Contract Package: `subject_verdict: insufficient`
- Boundary Package: `subject_verdict: leaky`（TargetQualificationの証拠完全性に限定）
- `decision.status: pass` / `artifact_readiness: ready`は本レビュー成果物の完了を指す。実装の合格を意味しない。
- `engineering_status: failed`、`release_status: not_ready`。失敗gateはR1。次工程はTask 10の修復と同じ反例・標準検証による再レビュー。
- baselineは`67ee36f`、要件・設計の承認状態は維持。今回のreview判断は提案された技術判断であり、人間のrelease承認を代行しない。
- Windows x64の実process・ローカルfilesystemで検証した。Linux/macOSの同等性は主張しない。

## 機械検証

- 標準検証: `pwsh -NoProfile -File tests/run_compact.ps1`は**全12step成功、actual exit 0**。`Started=true`、`TimedOut=false`、`StartError=null`、775,256ms。外側の記録は`target/review-round2/canonical-20260912T170402846Z-28404/result.json`、各stepのログは`target/test-logs/20260912T170403752Z-c6f8f8bb8a954a04ba3c10812488659f/`。
- 内訳: Rust 598、snapshot 64、arithmetic 544、gcc/clangのO0/O2 E2E各64、C23各1、出力契約1、float 18、float-release 26。すべてFAIL/SKIP 0。候補`candidate-20260912T170651499Z-28464`は通常16構成と別FMA校正2構成がqualified。受入検査ログは`target/test-logs/float/release-tests-20260912T171442011Z-464/`。通常検査の全成功とR1の偽成功が同じ現行コード上で両立している。
- `cargo fmt --all -- --check`、`cargo clippy --all-targets --locked -- -D warnings`、`git diff --check`: 成功。
- 変更されたsrc/testsの追加行: 新規placeholder marker 0、具体的な秘密情報pattern 0。これはpatternによる限定検査である。
- `!a == b` / `a == !b` / `!!a == !b`を実CLIから生成し、gcc/clang C11 O2の指定括弧warningで検査: 両者exit 0、stderr空。`target/review-round2/prefix-probe/results.json`。これを全式の網羅検査とは扱わない。
- TaskごとのRED記録は`implementation-review.md`と照合した。今回は過去のREDを再実行したという主張はしない。R1は既存検査が見逃す新しい陰性対照である。
- 掲載recordの作成、release認定、source修正は行っていない。

## 独立レビューの内訳と限界

`kiro-review`、`interrogate`の同じrubricと意図、`ponytail-review`を、新しいnative subagent 3件へ渡した。今回は前回threadの再利用や外部CLIによる代理モデル実行ではない。

| モデル | 独立に得た結果 | leadによる採否 |
|---|---|---|
| gpt-5.6-sol | 生成C欠損でもRelease成功。measurement結果欄の欠損も受理 | 前者をR1として採用、後者は補足 |
| gpt-5.6-luna | measurementの`nonconforming`状態でも受理 | 実測失敗とは区別して補足へ格下げ |
| gpt-5.6-terra | 初回は指摘なし。R1共有後に誤判定を認めREJECTEDへ変更 | R1の追認であり、独立発見数には含めない |
| 親レビュアー | 正常/ファイル単独欠損/一覧同時欠損の対照と実Releaseの終了を再確認 | R1を独立再現 |

terraが別途起動した`test_release.ps1`は本体exitを取得できなかったため、成功根拠から除外した。該当PID 22832は親が終了を確認した。

MCP backendはready、projectは`C-Users-shuny-Documents-GitFiles-newlang_to_C`、確認時generationは`2026-09-12T16:45:13Z`。代表検索は3件・pagination残りなし。対象20pathは`metadata_changed`で、一部PowerShell範囲はpartial coverageだったため、該当sourceを直接読んだ。graphだけによる網羅性や、子agent自身のMCP利用は主張しない。

親の対照結果・実CLI capture・修復提案はsolが追加で読み直し、内容一致と確認した。その際の行番号訂正も反映済み。最終時点でもdesignのSHA-256は`676b3447f4679bd5faca0e426471674c126889c308af8bd8d24ef5e773f6521d`、source hashは`50ca62a5d22009cde03abf8764f59275af8a82c6b2993396dd06b7f1a999e92e`で基準と一致する。

本レビューは具体的な反例に基づく。通常テストがすべて成功しても、R1が解消するまではTask 10を再承認しない。
