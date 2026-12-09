# 作業に合うスキルを選ぶ

スキルを選ぶ必要があるときに参照する。承認、読み取りのみの依頼、検証の共通ルールは [AGENTS.md](../../AGENTS.md) に置く。

## 適用条件が合うものだけ読む

- ユーザーが指定したスキル、または今回の成果物・操作に適用条件が合うスキルを使う。単語が似ているだけでは起動しない。
- Kiroの工程は対応するKiroスキルを使う。一般の小さな編集は通常の手順で完結してよい。
- 主工程は原則1つ。補助スキルは主工程では扱えない論点がある場合だけ追加する。文章品質の指示は技術判断の代わりにしない。
- 選んだ `SKILL.md` を読み、参照文書やスクリプトは必要なものだけ開く。
- サブエージェントはユーザーの明示指示、または選択したスキルの手順が要求するときだけ使う。`arena`、`swarm`、`interrogate`、`reflect` を同時に重ねない。

## Kiroの入口

| 依頼 | スキル |
|---|---|
| 新しい変更案の整理・specへの分割 | `kiro-discovery` |
| specの作成 | `kiro-spec-init` → `kiro-spec-requirements` → `kiro-spec-design` → `kiro-spec-tasks`。工程間の承認はAGENTS.mdに従う |
| 既存実装との差分調査・設計審査 | `kiro-validate-gap` / `kiro-validate-design` |
| 複数specの作成を依頼された | `kiro-spec-batch`。roadmapと各specの承認を確認する |
| 承認済みタスクの実装 | `kiro-impl` |
| 不具合調査・実装レビュー | `kiro-debug` / `kiro-review` |
| 進捗確認・完了確認・feature全体の検証 | `kiro-spec-status` / `kiro-verify-completion` / `kiro-validate-impl` |

`kiro-spec-quick` などの一括手順は、その実行を依頼された場合に選ぶ。承認の記録だけでは後続工程を開始しない。

## 補助が必要なときの候補

| 論点・目的 | 候補 |
|---|---|
| 目的・成功条件が曖昧 | `mino-problem-framing` |
| 業務概念・状態・遷移の欠落 | `mino-domain-model-completeness` |
| 事前条件・事後条件・不変条件 | `mino-design-by-contract` |
| 公開契約と内部実装の責務 | `mino-interface-implementation-separation` |
| 複数moduleの責務・所有権・移行 | `mino-architecture-quality-strategy` |
| 複数成果物の統合・要件の再現性 | `mino-reproducible-development` |
| 処理の説明・設計理由・直近の作業復元 | `how` / `why` / `recall` |
| 影響範囲・保守性・過剰設計のレビュー | `blast-radius` / `thermo-nuclear-code-quality-review` / `ponytail-review` |
| CI失敗・PRコメント・競合の処理 | `fix-ci` / `get-pr-comments` / `fix-merge-conflicts` |
| 日本語文書の執筆・推敲 | `natural-japanese`。技術文書の構成は `technical-writing`、AI由来の癖の監査は `suiko` |
| スキルの検索・作成・導入 | `find-skills` / `skill-creator` / `skill-installer` |

表は選択の候補であり、起動するスキルの一覧ではない。ここにないスキルも、現在のセッションの説明と依頼が合えば使う。

## クライアントごとの差分

Kiroスキルの場所はCodexが `.agents/skills/`、Antigravityが `.agent/skills/`、Claude Codeが `.claude/skills/`、Gemini CLIが `.gemini/skills/`。
呼び出し構文や `pstack:` などの接頭辞は、現在のセッションで公開された名前に合わせる。導入済みかどうかをクライアント名だけで断定しない。
スキルが公開されていなければ該当するローカルの `SKILL.md` を探す。利用できない場合は制約を伝え、承認ゲートを保ったまま可能な作業を進める。

整理方針の参考: OpenAIの [Rethinking skills and prompts for GPT-6 Astra](https://developers.openai.com/blog/rethinking-skills-and-prompts-for-gpt-6-astra)。
適用条件を絞り、必要な資料を段階的に読む方針を採用した。記事によってこのプロジェクトの承認条件を変更するものではない。

## cc-sddの更新元とローカル調整

2026-09-26に公式 `cc-sdd@3.1.0` のSkillsモードとの差分を統合した。[移行ガイド](https://github.com/gotalab/cc-sdd/blob/main/docs/guides/ja/migration-guide.md)の現行Skillsモードを参照し、既存の17スキルを更新している。

- Cytlusの工程別承認、必須タスクレビュー、検証ログの再利用、振る舞いを変えない作業の直接検証を維持する。上流の `--review off` によるレビュー省略は既定の運用に取り込まない。
- `kiro-spec-batch` も `-y` / `--auto` の明示指定なしに工程の承認を自動化しない。審査の成功とユーザーの承認を区別する。
- 3.1.0のAntigravity用インストーラはCodexと同じ `.agents/skills/` へ出力する。本リポジトリでは既存の `.agent/skills/` を維持し、Codex用スキルへの上書きを避ける。更新時はクライアント別の一時ディレクトリへ展開して差分を統合する。
- 既存のspec、承認記録、steering本文は再生成しない。スキル内の `rules/` と `.kiro/settings/templates/` を確認し、既存の `.kiro/settings/rules/` は参照元を確かめずに削除しない。
