# 朝までの継続作業と工程の仮決定

2026-11-17 JST。利用者は「完成に向けて朝まで作業してもらおうかな」を継続goalとして指示した。本作業は、[先の委任記録](../tagged-unions/workflow-delegation.md)にある「Cytlus全体を次の機能へ進める」「承認は後回しておｋ」の継続として扱う。朝は2026-11-17の午前6時JSTを区切りの目安とし、途中で開始した検証は結果を保存して引き継ぐ。

tagged-unionsは開始版`7d01ed0`ですでに技術的GOだった。案内文の同期を`4b3695a`に保存し、新しいローカルbranch`feat/generic-named-types`で次の単位を進める。名前付き型のgenericsを先に導入する選定と構文・範囲はagentの仮決定で、利用者が個別条項を承認したことにはしない。

Requirements → Design → Tasks → Implementationの順に進める。各工程は初期状態を未生成・未承認とし、独立レビュー・必要な修正を終えた対象版だけへhash付きの進行許可を記録する。`human_reviewed=false`と正式承認保留を維持する。レビュー成功をhuman承認へ読み替えない。

実装と重い検証の担当は各1名にする。独立レビューと受入検証を省略しない。ローカルの復帰可能なcheckpointを残す。push・外部への投稿・merge・release・ユーザー共通設定の変更は行わない。
