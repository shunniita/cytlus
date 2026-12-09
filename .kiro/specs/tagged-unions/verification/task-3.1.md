# Task 3.1: 型定義・内部名・保持のC出力統合

2026-11-16 JST。開始版は 5f2ffd40fdbc6920197ceef231aa447e6f24e2da、branch feat/tagged-unions。clean baselineをtarget/tagged-unions/task-3.1/baseline/へ固定した。

## 実装と範囲

要件1.5、9.1、9.2、9.3、9.4、9.7のTask 3.1部分を実装した。ValidatedProgramが解決済みEnumSchemaを公開し、enum宣言単体の暫定compile拒否を解除した（constructor式の暫定拒否はTask 3.3まで維持する）。

CNamesは既存の全名前割当（empty_struct_memberを含む）の後に、enumが存在するprogramでだけcytlus_enum_<Name>（FileScope）およびcytlus_tag・cytlus_payload・cytlus_empty・cytlus_variant_<N>・cytlus_field_<M>（Member）をNameRegistryから確保する。enumを含まないprogramのC識別子割当は一切変化しない。配列wrapper候補名もenum要素に対応する。

KeepSetはroot moduleのenumと到達関数・構造体から参照されるenumを保持し、選択されたenumの全variant payload型へ閉包を広げる。未到達の非root enumとそこからしか参照されない型は除外する。

CodeGenerator::generate_enumはu64 tagを持つC99 typedef structを完全型の依存順で出力する。全variantが引数なしのときはunionを出さず、引数なしとpayloadありvariantが混在するときだけunion先頭にunsigned charの空memberを置く。

## 証拠

- 差分7ファイル: target/tagged-unions/task-3.1/review.diff、SHA-256 53a6ca7151f552ce38d3d71106752953bcda81bbc475810c77bd69e08f8c5960。
- 507入力のmanifest SHA-256: 3b7ec760779ea1ee8ec72e3db758bde0b2a128b688102bfa38cf0a18ddcc01ca。
- 候補compiler: target/tagged-unions/task-3.1/build/debug/cytlusc.exe、SHA-256 3a43969018dcad33d96a0335d94f9e9108741d4f6e9503f8bc0b2e0f5e4a1f8c。
- 原本一覧はfinal-evidence.json。親と独立reviewerが7変更ファイル、全507入力、compiler実体を照合した。

| 検証 | 結果 | ログ名 |
|---|---|---|
| cargo test --all-targets | exit0、1,425 passed、failed/ignored/filtered各0 | rust-final.* |
| cargo clippy --all-targets -- -D warnings | exit0 | clippy-verified.* |
| cargo fmt --all -- --check | exit0 | fmt-verified.* |
| 候補compiler build | exit0 | build-final.* |
| 非enum byte/exit比較 | exit0、40観測一致 | compatibility-final.* |
| cccc src全域 | exit0、40files・2,536functions・parse errors0 | cccc-after-final.* |
| cccc変更6files | exit0、parse errors0 | cccc-changed-final.*、cccc-table-final.* |

cccc同一設定・versionのsrc全域は39→40files、2,503→2,536functions、parse errors0。認知的複雑度合計3,352→3,365、循環的複雑度合計5,451→5,491。最大71/53は不変。generate_enumは認知11・循環6。

## REDと独立レビュー

enum型定義のC出力・module到達性・C名衝突回避の3契約テストが暫定拒否で失敗するRED（red.*、exit101）を保存し、実装後green.*（exit0）と最終全検証が成功した。生成Cはgccとclangの`-std=c99 -Wall -Wextra -Werror -pedantic-errors -fsyntax-only`をともに通過した。

fresh read-only subagent（4ace0f9d-1411-477b-bcef-9378e1868ad1）が独立レビューを実施し、最終判定APPROVED、未解決の必須指摘なし。審査原文はreview-verdict.md。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: tagged-unions Task 3.1のenum C99型定義出力・内部名割当・module到達性保持。
- EVIDENCE: 同一507入力hashの1,425 tests、静的検査、40観測比較、RED/GREEN、fresh独立APPROVED。
- GAPS: Task 3.1の必須証拠に不足なし。constructorとmatchの型検査・描画は後続タスク。
- NOTES: 次はTask 3.2。正式承認・FEATURE_GO・push・merge・releaseは未実施。
