# Task 1.3 固定名の割当ての完了検証

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 3.7、4.6、6.4の名前割当て部分。exportだけの入力にも既存31文字モードを適用する。
- EVIDENCE: clean baseline `d9fd6e8ad113ccc5398d939d437ea69be249d71f`。`target/c-export-task13/baseline.json`、`task-only.diff`、`scope-audit.stdout`に原本と798 tracked filesの監査を保存した。変更はCNamesの切替条件とtest末尾3件だけで、対象外の変更・除外はない。
- EVIDENCE: 実REDはexport-onlyの生成aliasが31文字を超過してexit 101。`red.{json,stdout,stderr}`に完全command・原本hash・両streamを保存した。GREENでは固定名と長い通常名を保持し、helper/remap/tempの衝突と有意prefixを避けた。
- EVIDENCE: 最終入力とhashが一致する`green-integration`は25+15+38件、`green-cnames`は59件成功、各exit 0。fmt-final、diff-checkもexit 0。各labelのJSONはargv・時刻・終了値・全tracked hash、同名stdout/stderrは完全出力を持つ。CLI生成物と入力・実行file hashも保存した。
- EVIDENCE: 属性もexternもない入力のCは変更前後でbyte一致。新規contextの独立native reviewerも原本・生成C・入力hashを照合してAPPROVED、必須指摘なし。
- EVIDENCE: cccc 1.8.0、同じ2ファイルは257→263関数、解析エラー0。CNames::buildは認知33→34、循環20→21。独立reviewerのtable/JSON再計測も成功した。
- GAPS: 標準suite・実C実行matrix・2.xの統合は未実施。feature GOと正式な利用者承認は含めない。
- NOTES: 整形前のfocused GREENは最終の入力証拠へ使わず、後続のhash一致する統合結果を使用した。名前の新しい割当てalgorithmや予約集合は追加していない。
