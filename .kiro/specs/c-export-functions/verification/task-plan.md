# タスク計画のゲート

対象設計は`design.md`、SHA-256 `ae2cf460ee8545b15b7bf06190dbd5a37ac3ed8ca889fa2efac2dcf25b18c054`。
タスク草案はSHA-256 `ae966cd07e39c35171fc2e490ca3e0419cb308222d87dd76688a571f64903627`。採用時の本文は草案と同一。

主担当のcoverage検査は40/40 AC、未知ID・欠落なし、exit 0。
新しいcontextのnative reviewerで独立したtask-graph sanity reviewを行った。初回はNEEDS_FIXESで、コンパイラ統合taskに独立した成果が集中していると指摘された。
構文、公開契約、名前割当てを分割し、その後に本体/call/C生成の統合、実生成物、文書、最終検証を置いた。
修正後の7実行単位・2大項目に対する再レビューはPASS、必須指摘0件。設計への差し戻しは不要だった。

隠れた前提、順序・依存、責任の重複、観測可能な成果を確認した。sourceは同じ共有データに接続するため直列とし、編集担当と重い検証担当を各1つにする。
Rust/C/PowerShellの実行環境は既存作業と実現性probeで使用済みで、新しい依存や環境構築は不要。

タスクの生成時はapproved=falseとし、実装への進行は`workflow-delegation.md`による主担当の仮決定として記録する。正式な利用者承認は保留し、human_reviewed=falseを保つ。これは実装完了やfeature GOの判定ではない。
