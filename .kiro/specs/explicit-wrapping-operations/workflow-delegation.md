# 今回のCyan作業に対する自律進行の委任

- 日付: 2026-10-08 UTC（2026-10-09 JST）
- 対象: 承認済みrequirements（`requirements.md`、SHA-256 `ba9828260d075028fe8efa6a5e804b6ea5871836e8cdab2fad22400af170a68f`）の範囲で、design、tasks、実装、試験、独立レビュー、feature検証、GitHubのdraft PR公開を進める。
- ユーザーは不在の間、工程ごとの承認を後回しにして、実施できる改善を進めるよう指示した。承認は省略ではなく後回しであり、人間のレビューと承認は後でGitHubのPRで行う。
- 本記録は今回の作業の例外であり、AGENTS.mdの一般規則を削除・変更するものではない。前例は [expression-evaluation-orderの委任](../expression-evaluation-order/workflow-delegation.md)。
- 機械検証、task-localの独立レビュー、feature検証、証拠の正確な記録は維持する。品質確認に不合格なら修正する。
- 次は委任に含めない。PRのmerge、`requirements.md`の変更、要件範囲を超える機能、`wrapping_shl` / `wrapping_shr`の送り先の決定、秘密情報の共有。
- レビューにはCodexとagy（Gemini）を使ってよい。ユーザーが明示したためである。

## ユーザーの原文

> しばらく寝るので、承認を後回しにしてとにかく実施可能な改善をしまくってください。必要なら /codex:review  や /agy:reviewer  などを使ってください

## 状態記録の扱い

前例と同じく、`spec.json`の`approved`は工程を進める権限を表し、個別の人間レビューを示す`human_reviewed`とは分ける。design/tasksの`approved`には本委任を`authorization_basis`として明示し、`human_reviewed`は`false`のままにする。成果物のハッシュはコミット済みの内容から取り、独立レビューと実測結果を別途記録する。
