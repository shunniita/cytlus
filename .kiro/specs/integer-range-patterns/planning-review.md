# 整数の範囲パターンのタスク計画レビュー

2026-11-26 JST。後続機能の実装許可と継続指示に基づき、要件と設計は独立レビューを通過した版を仮承認として記録した。対象版は [spec.json](spec.json) のハッシュで識別する。

## タスク計画の判定

- 初回は `NEEDS_FIXES`。構文タスクの後段への引き渡しを明示し、型・網羅性・所有・C出力を含んでいたタスクからC出力を分けた。
- 再レビューも `NEEDS_FIXES`。残る指摘は、Task 3に型検査・区間の正規化と、網羅性・到達性・所有領域の解析が含まれていること。設計どおりに引き渡しを明示し、別タスクとして個別に検証できる計画にする必要がある。要件や設計へ差し戻す指摘はなかった。
- 初回の工程では `kiro-spec-tasks` の再レビュー上限で停止した。
- 再開の指示を受け、型検査と正規化をTask 3、行列の特殊化と領域の交差をTask 4に分けた。独立レビューは `PASS`。7タスクの依存順と14基準の対応を確認し、[実装計画](tasks.md) を仮承認した。

## 開始版の検証

基点 `8de05047bf356c8db637646ec1d856abb51d86a5` に既存の作業ツリー差分を加えた版で `cargo build --locked --offline --bin cytlusc` を実行した。保存したコンパイラのSHA-256は `3c312f198cf2acccfc6f0289d611e212c3f6a8ba71ff64f0d73f8120d9a58aab`。

保存したコンパイラで一般パターンの互換比較608件と、ガードを含まない比較48件が通った。既存のガードを含む入力についても、hostedとfreestandingの生成C・診断、計14件を固定し、開始版との照合と生成Cを改変した際に失敗する対照確認が通った。開始版の差分、比較結果、入力と出力のハッシュは `target/test-logs/integer-range-patterns/` に保存した。

比較はリポジトリ直下で以下を実行し、いずれも終了コードは0だった。一般パターンの比較元コンパイラはインベントリのSHA-256と照合した。Windows x64で使用するツールは Rust 1.100.0、GCC 16.2.0、Clang 23.1.3、cccc 1.8.0。

```powershell
$logs = 'target/test-logs/integer-range-patterns'
$start = 'target/wt-mp-base/target/debug/cytlusc.exe'
python -X utf8 -B tests/match_patterns/compat.py . $start "$logs/baseline-cytlusc.exe" target/test-logs/match-patterns "$logs/prior-compat"
python -B tests/match_guards/compat.py "$logs/baseline-cytlusc.exe"
python -B "$logs/guard-compat.py" "$logs/baseline-cytlusc.exe"
```
