# 第3回設計レビューは修正済み

2026-09-12。`design-review.md`と`design-review-round2.md`でREJECTEDとなった設計を修正し、`kiro-review`、`interrogate`、`ponytail-review`、`mino-design-by-contract`、`mino-interface-implementation-separation`の観点で再検証した。

総合判定は **APPROVED**。これは設計成果物が人間の承認候補になったという判定であり、`spec.json`のdesign承認、tasks生成、実装、release認定を行ったものではない。

## Intent

承認済み49基準に従い、元の10進字面を解決済み幅へ直接丸め、各演算後の丸め、特殊値、除算の評価順序と停止を標準Cへ保存する。今回の修正はA1、B1、B2、B3と、それらに直結するround2のConsiderを閉じる。requirementsと`src`は変更しない。

レビュー対象`design.md`のSHA-256は`676B3447F4679BD5FACA0E426471674C126889C308AF8BD8D24EF5E773F6521D`。

## 修正結果

| Finding | 修正 | 反証可能なoracle | 結果 |
|---|---|---|---|
| A1 | CI-1.1/1.2のsemantic authorityをFloatTyping、CI-3.2をFloatCEmitter、CI-4.11を`runtime::trap_entry`へ置き、TargetQualificationを検証者へ限定 | traceability、component表、authority本文のownerが一致する | CLOSED |
| B1 | 通常16構成とは別に、contraction有効flagsでvolatile helperと保存なし陰性対照を同じruntime値へ適用 | gcc/clangともhelper exit 0、陰性対照exit 11 | CLOSED |
| B2 | underscoreと`f32`/`f64` suffixを既存規則で除いてからRustの幅別parseへ渡す | 実際の元字面形で直接f32=`3f800001`、f64経由=`3f800000` | CLOSED |
| B3 | T6/T7/Q-ROUNDのzero、subnormal、最大有限値、無限大、NaNをprocess入力由来にする | FTZ+DAZ有効時、gcc/clangのO0/O2すべてがf32 subnormal-result oracleのexit 12で拒否 | CLOSED |

Q-FORMATへ`CHAR_BIT`と最小指数を追加し、T8へ丸めでzeroになるliteral分母を追加した。T7は単項minus後のNaN分類を観測する。C4については重複する`float_operations()`、initializerの式form、helper局所名のCNames登録、対応一覧の重複indexを削除した。

## Reviewers

同じintent、diff、requirements、過去2回のレビュー、source根拠、実行ログを3モデルへ渡し、読み取り専用で独立レビューした。

| Reviewer | モデル | 初回所見 | 修正後判定 |
|---|---|---|---|
| A | gpt-5.6-sol | CNamesの旧記述2箇所、FTZ陰性対照が任意の非zeroを受理 | APPROVED。両方の修正を再確認 |
| B | gpt-5.6-terra | CNamesの旧記述、linkage表現、test専用故障注入の境界 | APPROVED。修正を再確認 |
| C | gpt-5.6-luna | blocking findingなし | APPROVED |

合意点はA1/B1/B2/B3が方式とoracleの両方で閉じたことである。AとBが独立に見つけたCNamesの残存記述を削除し、AのFTZ判定指摘に従ってexit 12以外を成功扱いしないよう修正した。修正後にAとBが再確認し、blocking findingは残らなかった。

## Mino Review

- Contract subject_verdict: **sufficient**。requirements 49件を49件のCIへ対応させ、authoritative owner、検証者、planned oracleを分離した。requirement coverage 49/49、contract定義49/49、test計画49/49。実装済みtestは0/49である。
- Boundary subject_verdict: **separated**。FloatTypingのsemantic authority、FloatCEmitter/CExpressionEmitter/runtimeの生成責務、TargetQualificationの観測、maintainerの掲載判断を分離した。
- Platform validation: Windows x86-64の設計probeだけがexecuted。Linux、macOS、no-FPU/software target、実装後の認定16構成は未実行であり、未検証構成をqualifiedとしない。
- Decision: artifact_readiness=ready_for_human_design_review、decision_maturity=proposed、engineering_status=planned、release_status=not_ready。

## Ponytail Review

判定は **Lean**。1実装しかないhelper局所名registry、Spanを落とすだけの重複API、括弧判断に不要なinitializer form、directory一覧を写すindexを除いた。新しいIR、soft-float、target database、追加dependencyは導入していない。

## Mechanical Results

| 確認 | 結果と範囲 |
|---|---|
| Codebase Memory MCP | staleな`--cbm-daemon-internal` PID 17156だけを停止してCLI復旧。projectはready、再索引後5573 nodes / 14151 edges、parse_partial 0、skipped 0 |
| graphとsource照合 | `float_literal_exceeds` 640–710、`trap_entry` 7–10が実ソースと一致。coverageは再索引後も`metadata_changed`のため`token.rs`、`typing.rs`、`runtime.rs`を直接確認 |
| requirements coverage | 49件、traceability 49行、unique 49、missing 0、extra 0 |
| design gate | 必須境界節、File Structure Plan、具体path、placeholderなしを確認 |
| 設計probe | `run-probes.ps1` exit 0。通常16/16のconstant/runtime、contraction校正2/2、FTZ+DAZ陰性対照4/4、literal正規化が成功 |
| probe log | `target/c-target-fidelity-design/probes-14668/probe-results.txt` |
| diff | `git diff --check`成功。requirementsと`src`の変更なし。誤生成されたrootの0バイト`Unit`と``void` ``を削除 |
| 標準suite | 今回は`src`と既存testを変更していないため再実行していない。round2の基準状態exit 0をproduction実装の証拠へ昇格しない |

## Review Verdict

- VERDICT: **APPROVED**
- FINDINGS: 修正途中のwarning 2件を解消。残存blocking finding 0件。
- STATUS: 設計案は人間のdesign reviewへ進める。
- NEXT PHASE: 人間がdesignを承認するまで`approvals.design.approved=false`、tasks未生成、`ready_for_implementation=false`を維持する。
- UNEXECUTED: production CyanのT1–T11、公開用qualification record、release認定。
