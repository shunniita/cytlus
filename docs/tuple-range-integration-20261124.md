# タプルと閉区間のローカル統合検証

2026-11-24、タプル側の `eff57d2` と閉区間側の `19fa913` をローカルブランチ `integration/tuple-inclusive-range` に統合した。統合コミットは `32fccc2`。両機能を一緒に使う回帰テストを `9ec1f2b`、2桁の位置番号の回帰例を `fdfd569` に記録した。

## 再現

リポジトリのルートで実行する。RustとCargo、GCC、Clangが必要で、標準検証にはPowerShell 7も使う。

```powershell
cargo test --locked --test tuple_assignment tuple_array_snapshot_supplies_inclusive_bounds_and_assignment_values -- --exact
cargo test --locked --test tuple_values tuple_positions_read_bound_values_with_the_original_element_types -- --exact
pwsh -NoProfile -File tests/run_compact.ps1
```

最初のテストはタプル配列を反復し、各要素から開始値・終了値・刻みを読む。元の配列をループ中に書き換えても、2回目の反復には開始時に保存したタプルが渡る。各回の分割代入後に観測する値は `1/1,1/3,3/4,4/6,6/6,6/7,`、終了値は19。2番目のテストでは、11要素のタプルから `p.10` で内側の値を受け取り、`(42, true)` の両要素を使って42を返す。[分割代入の回帰テスト](../tests/tuple_assignment.rs)・[位置読み出しの回帰テスト](../tests/tuple_values.rs)

`fdfd569` の標準14群は全群終了コード0で、失敗・スキップは0件だった。Rust 1,744件、スナップショット122件、算術9,564件を含む。実行中と終了時でソース・テスト・Cargo設定の622ファイルが同一だった。全群の結果は `target/tuple-range-integration/final-compact.log`、群ごとの標準出力・標準エラーは `target/test-logs/20261124T112911038Z-27fafba8f50a43f192a65df92b0f9249/` にある。

## 互換性と境界

| 対象 | 確認した結果 |
|---|---|
| 統合前の各ブランチ | CLIの終了値・生成C・診断の照合は590件で差分0。両ブランチに共通する入力を含み、重複を除くCLI実行は346件。 |
| タプルと範囲の組み合わせ | Windowsで8例をhosted・freestandingとGCC・Clangの4通りで実行し、32件とも期待値と一致。 |
| 多要素の分割代入 | 2・12・130・257要素を一つずつずらして同時代入し、全要素を位置番号と分割宣言で読み戻した。各要素数で、最後の代入先を最初と同じ名前にすると、その末尾の名前を診断しC出力は0バイトだった。 |
| 整数の最小値・最大値 | 別モジュールに渡す符号付き・符号なし8型について、半開・閉区間152例の全反復値、反復回数、最後の値を確認。Windowsでは両出力モード、GCC・Clang、C99・C23、O0・O2の16構成で一致。 |
| Linux LP64 | WindowsのClangでfreestandingのCをx86-64 Linux向けにビルドし、WSL Ubuntuで実行した。C99・C23とO0・O2の4構成で同じ152例が一致。動的なゼロ刻みでは4構成とも本体の最初の記録より前にハンドラが1回呼ばれた。 |
| debug版とrelease版のコンパイラ | 入力28本を両出力モードで比較し、56件すべてで終了値・生成C・診断が一致。 |
| 既存機能 | 評価順序はGCC・Clang、C99・C11・C17・C23、O0・O2の16構成が成功。freestandingのモジュール到達可能性32件、汎用関数224件、汎用struct・enum 832件も固定期待値に一致。 |

今回の手元の記録は `target/tuple-range-integration/` にある。親版との照合は `compatibility.json`、整数の期待値列は `module-boundaries/expected.txt`、WSLでの結果は `linux-lp64/results.json`、コンパイラの比較は `compiler-profiles.json` に保存した。値列の期待値はCytlusの開始値・終了値・刻みから計算した。

## 標準ランナーの候補選択

分割代入の検証では、浮動小数点の候補が不合格になった後、次の `float-release` が過去の実行で作られた候補を検査していた。`3b0ea51` 以降、標準ランナーはその回の `float.stdout.log` で候補を特定する。ログが欠けているとき、候補が不合格のとき、候補の行が複数あるときは検査が失敗する。単独実行での候補ディレクトリの位置指定と名前指定はPowerShell 7で確認した。[当初の失敗記録](../.kiro/specs/tuple-assignment/verification/task-3.md)・[現在の検査手順](../tests/float/README.md)

最終実行では `float` が通常16構成と独立校正2件を通過した。続く `float-release` が検査した候補IDは、生成側の `candidate-20261124T113733784Z-454356` と一致し、47件すべてが成功した。両ログの照合結果は `target/tuple-range-integration/final-run.json` にある。

## 正式レビューの対象

4仕様とも要件・設計・タスクの各文書が仮承認時のSHA-256に一致し、人による正式承認は保留中。各版とタスクの検証記録は次のファイルからたどれる。

- [タプル値](../.kiro/specs/tuple-values/spec.json)
- [分割宣言](../.kiro/specs/tuple-let-bindings/spec.json)
- [分割代入](../.kiro/specs/tuple-assignment/spec.json)
- [整数の閉区間](../.kiro/specs/inclusive-range-foreach/spec.json)

閉区間の `spec.json` では `phase` は `tasks-generated` のまま、完了した2タスクと検証記録のパスは `implementation` に記録されている。ローカルの最終判定は[閉区間のTask 2](../.kiro/specs/inclusive-range-foreach/verification/task-2.md)にある。
