# 最終要件・タスク文書の独立監査

- 判定: 技術的PASS。人間承認は保留し、`human_reviewed=false`を維持する。
- 対象: HEAD `e18c83a4b8b45dc7beb121fe4b423ee95cca1797`。requirements.md SHA-256は`df2eb52964f3cfcfc87a29981da969a5a5190f39b83b0216c0289bb013635be9`、tasks.mdは`f9b34084e0ff7adbd01c1bd009670d3c1fef0ba6ec14e9f8c147e0576a5162b1`。
- 実施: 2026-11-10、Codexの独立した読み取り専用reviewer。過去指摘、最終design、実装と契約テストを照合した。
- 過去P1: 2.6と2.7で`&mut T`からの再受け渡しを区別し、矛盾を解消。`str`のbyte・lenを場所から除き、2.5と場所検査・拒否テストが対応する。
- 過去P2: 共有参照への代入、動的経路の重なり、定数／実行時bounds、参照先配列、defer、裸の`g(p)`・括弧・`&&`を最終要件とテストに分けて記載済み。
- AC 4.6: 4.1は同一call直下、4.4は同じcallの値コピー、4.5は入れ子参照の集合の扱い、4.6は完全式内の外側使用を規定する。適用単位が異なり矛盾しない。異なる使用位置への2診断は正しく、同Spanの重複だけを除く。
- tasks: 1.1の受理・診断、1.2の計画・命名・生成・台帳・走査の接続、2.1の両profile／16構成、2.2の利用文書、2.3の全体回帰・全AC対応・統合レビューに欠落や依存の循環は確認しなかった。
- 記録差: tasksはチェックボックス正規化後に記録hashと一致する。designはAC 4.6でreadの安定性を保つ旨へ1行修正済みで、現artifact hashと過去review hashを区別する。
- 証拠再利用: `target/reference-review-20261110/probe-results.json`と`diagnostic-sites/`のCLI証拠。今回の監査ではテストを起動していない。
- 範囲外: 未commitの追加fixtureの実行結果、feature全体のGO、最新mainとの統合候補。今回のPASSを過去の承認や利用者承認に置き換えない。
