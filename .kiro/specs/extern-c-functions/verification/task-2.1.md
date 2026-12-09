# Task 2.1 の利用文書検証

Task Brief: 利用者が外部宣言・互換なC型・固定名・信頼境界・実際のlink手順を確認できるようにする。対象はrequirements 2.1, 2.4–2.7, 4.1, 4.3, 4.4とdesignのUsageAndEvidence。REDは文書変更のためN/A。

## Review Verdict
- VERDICT: APPROVED
- TASK: 2.1
- MECHANICAL_RESULTS:
  - Tests: PASS。言語仕様のPowerShell 7によるcargo run→gcc別TU link→実行の3コマンドを実行し、終了値0。生成C/C実装/binary hashと完全stdout/stderrは`target/extern-c-task21/evidence.json`。
  - TBD/TODO grep: CLEAN（追加行に未決定placeholderなし）。
  - Secrets grep: CLEAN（追加した内容は公開型・コマンド・検証件数のみ）。
  - Static checks: PASS。diff-check、67件のローカル参照先、README英日対応を確認。natural-japanese quickの変更文lintは指摘0、全22段落の意味確認を保存。5文書のnewfacts差分は新しい仕様と実測値を反映するための意図した追加で、根拠を確認した。
  - Boundary: WITHIN。baseline `b34c00f4dab9ba97c8251ac34b751377ce071277`に対し、LANGUAGE_SPEC、README英日、product/roadmap/techの6文書のみ。
  - Boundary audit: CLEAN。型・名前・FP前提・未使用通常関数のlink依存を既存実装とspecへ合わせた。export、layout、pointer、module等の新仕様は追加していない。
  - RED phase: N/A（利用文書の同期）。
- FINDINGS: 必須修正なし。計画段階の「未実装」という説明と旧件数を現在の実装・実測へ同期した。正式承認・公開・releaseへの読み替えはない。
- REMEDIATION: なし。
- SUMMARY: 初回はhost上限による主担当のmanual/inline fallbackだった。後続の[独立ネイティブ統合レビュー](integration-review.md)で現在の利用文書と実装を照合し、APPROVEDを確認した。このTaskのGemini補助レビューは未実施で、Task 1.2の補助レビューとは区別する。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: scalarの外部C関数の利用手順と境界が文書から分かり、実在する組をlinkして実行できる。
- EVIDENCE: `target/extern-c-task21/verify-docs.py` exit 0。6文書hash、実行例exit 0、67参照先、lint 0、22段落確認、newfactsを保存した。規約の数値は同じ標準14段の一次ログへ結び付けた。
- GAPS: このTask時点で後続へ送ったfeature全体の検証はTask 2.2で完了した。文書変更のためコンパイラ全suiteは繰り返さず、同じcode/test/環境のTask 1.2証拠を再利用した。
- NOTES: 正式承認は保留。自然文lintの文字コードエラーは当該プロセスのPython UTF-8設定で解消し、完了したJSONを検証した。プロジェクトの依存追加・利用者設定の変更はない。
