# Task 3.3 利用手順を文書化するの完了検証

- STATUS: VERIFIED
- CLAIM: `docs/LANGUAGE_SPEC.md`のmoduleの節に「生成Cに含まれる宣言」を加え、6.1–6.8を説明し、「未使用でも含まれる」とした旧記述を対象外の一覧（rootの宣言の除外・関数pointer・`#[export]`以外の保持の属性・警告）へ置き換えた（6.9）。README 2本の機能表とmoduleの段落、steering（roadmap・product・tech）を同期した。
- EVIDENCE: 文書の例（使わない関数だけが呼ぶ外部関数）を`target/reach-task33/`で実行し、`cytlusc` exit 0、外部関数の実装なしの`gcc -std=c11 -Wall -Wextra -Werror` exit 0、実行 exit 0（`target/reach-task33/run.log`）。
- NOTES（担当agent）: 文書の編集はGemini（agy implementer）。差分は担当agentが読んで要件6.1–6.9と照らした。
