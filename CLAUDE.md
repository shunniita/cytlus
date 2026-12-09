# Claude Codeでの入口

共通ルールは [AGENTS.md](AGENTS.md) を読み、同じ内容をここに複製しない。
Kiroスキルは `.claude/skills/kiro-*/SKILL.md`。現在の環境で公開されたスキル名を使う。

Antigravity CLI経由でGeminiへタスクを委譲する場合は、`agy:ask`・`agy:researcher`・`agy:reviewer`・`agy:implementer` などの公開スキルを使う。用途と共通ルールは [AGENTS.mdのGeminiへのタスク委譲](AGENTS.md#geminiへのタスク委譲)、実行手順は利用するスキルの `SKILL.md` を参照する。

並列作業の実行先とGeminiの使いどころは [AGENTS.mdの並列作業の実行先とモデル](AGENTS.md#並列作業の実行先とモデル) に従う。
