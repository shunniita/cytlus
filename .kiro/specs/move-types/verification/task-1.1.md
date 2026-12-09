# Task 1.1: move属性の構文

## 対象と差分

開始版はcleanな`c10dd6ac3ceb0df2ac9a70489081af39ec914f3d`。要件・設計・タスクは委任下の仮決定で、正式承認は保留。今回の対象は[タスク1.1](../tasks.md)、要件1.1・1.4と6.2・6.5の構文/module部分だけである。

`src/ast.rs`にmove属性のspanを保持し、`src/parser.rs`で属性の受理・順序・重複・引数・不正位置を扱う。`move`は通常の識別子として使える。`tests/move_types.rs`でmodule読込み時の属性保持と診断回復も検査した。所有状態・型伝播・C境界の制限は後続タスクであり、属性が解析できるだけではmove型の保証は提供しない。

対象ファイルのSHA-256（検証時の実bytes）:

| file | SHA-256 |
|---|---|
| `src/ast.rs` | `34cd33974b5ffef1a9a673b7004e23970f91f249320c732f3c103dac5a9b4013` |
| `src/parser.rs` | `6cea4b4c7972a6d5827e4b6225ba3f03df26121d69fd0e58199d259ebd5eb592` |
| `tests/move_types.rs` | `59e2bcd1df1f5770e9b5bf1900c6c1d173a499cafffdadbd190bd4bc5d38a997` |

新規テストを含む`target/move-types/task-1.1/task-only.patch`のhashは`1ccf9d431ec2d7149a91904052a48d362d30c0eefeefd3cb07bebef28781760e`。事前の文書変更は開始commitに含め、今回の実装差分から除外した。

## 実行証拠

完全ログ・command・環境・入力hash・終了コードは`target/move-types/task-1.1/`に保存した。Rust 1.99.1、Cargo 1.99.1、PowerShell 7.6.9、GCC 16.2.0、Clang 23.1.3、cccc 1.8.0を使用した。

| check | 結果 | 記録 |
|---|---|---|
| 初回RED: `cargo test --test move_types` | exit 101、1成功/8失敗。moveは未知属性 | `red-valid-fixtures/` |
| 修正1 RED: 同上 | exit 101、11成功/3失敗。入れ子と属性順序の回復 | `repair1-red/` |
| 最終構文: 同上 | exit 0、14成功/0失敗 | `repair1-targeted/` |
| `cargo test --all-targets` | exit 0、27群、1,301成功/0失敗/0無視 | `repair1-all-targets/` |
| `cargo fmt --check` | exit 0 | `repair1-fmt/` |
| `git diff --check` | exit 0 | `repair1-diff-check/` |
| cccc `--no-cache --table`とJSON | 全exit 0、3file、最終166関数、解析エラー0 | `complexity-before-*`, `repair1-complexity-after-*` |
| 親agentの証拠照合 | exit 0、入力510件のhash不一致0、task patchのreverse-check成功 | `parent-evidence-audit.json` |

ccccは同じ3file・版・設定で比較した。`parse_attributed_item`は認知的複雑度11→16、循環的複雑度10→14。修正1だけでは16→16、15→14だった。閾値の合意はなく、数値だけを下げる分割は行っていない。

初回libの3失敗はGCCの`cc1`が元PATHでexit −1073741511になる環境要因だった。`C:/msys64/ucrt64/bin`を検証プロセス内PATHの先頭に置くとcc1はexit 0になり、最終の全Rust検証も成功した。ユーザー共通のPATHは変更していない。失敗ログ、`cc1-environment-check.json`、最終commandのPATHを残した。

初期のfixtureは既存の自己初期化禁止と診断文言に合わず校正した。校正前の失敗も削除せず、合法fixtureによる実装前REDを別記録に保存した。単独一診断・位置・C不出力・後続宣言保持の期待値は弱めていない。

## レビューと修正

nativeのfresh reviewer起動と、実装未関与の既存reviewer再開は、ともにhostの`agent thread limit reached`で拒否された。`kiro-impl`/`kiro-review`の代替規定に従い、親agentがinlineでレビューした。親は実装コードを書いていないが、設計と修正指示を担当しており、freshな独立レビューではない。

初回はREJECTED。深い入れ子と`#[repr(C)] #[move]`順の属性列で、単独の不正宣言から診断が2件出る反例を親が再現した。実装担当が回帰テストを追加して修正した。既診断をmove要素のhashだけでなく属性列全体で判定し、閉じ括弧1個の回収を既存の宣言同期へ置き換えた。親が元の4反例を再実行し、全て一診断・後続宣言保持を確認した。

補助レビューは`agy:reviewer`によるGemini（job `review-mwayck3d-675003c6`、gemini-3.8-flash-medium、exit 0）。原文は`target/move-types/task-1.1/gemini-review.md`。判定は「合格（Pass with Observations）」「必須の不具合：該当なし」。修正後の14テストを確認した。

補助レビューの任意提案は次のように扱った。

- 既存属性への回復処理の一般化は採用しない。今回の範囲を超え、要件6.4で維持する非move入力の診断を変更するため。
- 複雑度を下げるためだけの述語の分離は採用しない。現在の責務と読みやすさを保つ。報告が参照した循環的複雑度15は修正前で、最終値は14。
- patch/証拠更新の提案は充足済み。レビュー中に進んだ修正の旧12件ログ・1,299件ログは履歴として保持し、最新14件・1,301件の`repair1-*`と510入力hashを親が直接照合した。再実行が不要な過去ログを上書きしていない。

## Review Verdict
- VERDICT: APPROVED
- TASK: 1.1
- MECHANICAL_RESULTS:
  - Tests: PASS（上表の完全ログを再利用、元の反例は親が再実行）
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 初回2件は解消。未解決の必須指摘なし。
- REMEDIATION: なし。
- SUMMARY: task 1.1の構文実装を承認する。nativeレビューはinline代替、Geminiは補助である。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: move-types task 1.1のみ
- EVIDENCE: 上表の実行証拠、現在の3file hash、task-only差分、修正後の反例、要件/設計との照合。
- GAPS: host上限によりfresh native独立レビューは未実施。所有意味論・ABI・16構成matrix・feature全体の標準14段と独立統合レビューは後続タスク。
- NOTES: FEATURE_GOではない。正式承認・merge・releaseは保留。次はtask 1.2の型分類・禁止された型位置・C境界を実装する。
