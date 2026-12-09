# array-parameter-semantics 統合検証

検証対象はコミット `17a60d1`。2026-10-01に実施した。実装範囲は `72b6444..17a60d1` の10コミットである。本記録は要件・設計・タスクの承認を追加・変更しない。GOはrelease承認を示さない。

## Validation Report

- DECISION: GO
- MECHANICAL_RESULTS:
  - Tests: `pwsh -NoProfile -File tests/run_compact.ps1` は終了コード0。Rust 796、snapshot 86、算術3416、GCC/Clang C11 O0/O2各86、C23名前検証各1、出力契約1、float 18、float-release 43。失敗・SKIPなし。ログは `target/test-logs/20260930T202357516Z-79beea9df41240a5a628edb08bba83bf`（ディレクトリ名はUTC）。
  - Additional checks: 既存E2E runnerのC99 `*array*` はGCC/Clang各12/12。
  - Format / Clippy: 各タスクのレビューで `cargo fmt --check` と `cargo clippy --all-targets -- -D warnings` が終了コード0。
  - TBD/TODO grep: 実装範囲の追加行に0件。
  - Secrets grep: 実装範囲の追加行に0件。
  - Smoke boot: PASS。Cyanから生成したCをGCC/Clangでコンパイル・実行し、fixtureの終了値またはtrapを照合した。
- INTEGRATION:
  - Cross-task contracts: `ArrayLiteralValueTable` と、配列起点を加えた `CallResultTable` は、semantic → SemanticModel → ValidatedProgram → CNames/Codegen の一方向の経路で受け渡される。Codegenは記録済みの計画だけを引き、判断を再導出しない。
  - Shared state consistency: `planned_temp_sites` の「1つのspanに一時変数の種類は1つ」のassertを維持した。同じ完全式の中の同じ型の値位置リテラルは別slot、完全式をまたぐと共有する。同じ型のリテラルを入れ子にしたプローブをC99の厳格な設定で実行し、slotが衝突しないことを確かめた。
  - Boundary audit: 型検査の規則と診断は変えていない（削除は配列parameterと配列returnの未対応診断2件だけ）。mutable parameterの拒否、structリテラルのC表現、`format_signature` は変えていない。c-target-name-safetyのテストはRustスイートで再実行した。
- COVERAGE:
  - Requirements mapped: 26/26。各受入基準を、実装と違反時に失敗するテストの両方へ対応付けた。
  - Coverage gaps: なし。検証で見つかった要件1.5のテスト不足（callee内でparameterを型注釈付き `let`、代入、配列リテラルの要素、structのfieldへコピーする形）は、`17a60d1` でE2E 84に追加して解消した。生成Cを壊した対照実験で、このテストが失敗することを確認済み。
- DESIGN:
  - Architecture drift: なし。File Structure Planのファイルだけが変わった。
  - Dependency direction: Codegen/CNamesはValidatedProgramの公開経路だけを参照する。新しいcrate、Cヘッダ、compound literalは導入していない。
  - File Structure Plan vs actual: 一致。
- OWNERSHIP: LOCAL
- UPSTREAM_SPEC: N/A
- BLOCKED_TASKS: なし。tasksは全件チェック済み。
- REMEDIATION: 必須修正なし。

## 実装中の差し戻し

各タスクは独立レビューを通した。差し戻しは次の4件で、いずれもテストが要件を区別しきれていない指摘だった。実装の設計は変えていない。

- 1.1: 戻り値の配列型が型定義へ入ることを区別できないfixtureだった。
- 3: 配列型fieldを実引数に渡す形（`sum(b.values)`）の単体テストがなかった。
- 4.1: 再帰で外側の一時値が壊れないことを確かめるケースが、一時変数を共有させた壊れた実装でも通った。配列parameterを別の関数へ渡す経路もなかった。
- 4.2: 実装済みの仕様が言語仕様書の「未実装の機能」の下に書かれていた。

## 検証範囲の限定

- 実引数どうしの評価順序、参照渡し、配列長の上限とスタック使用量は、要件5.4のとおり検証の対象外である。
- `main` の戻り値型が配列である形は規定していない。
