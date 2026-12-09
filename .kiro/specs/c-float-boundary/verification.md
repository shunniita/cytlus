# c-float-boundary の実装検証

## 検証対象

クリーンな `6a19c6c06977e861e62a872627b2aa2eb7494786` で `pwsh -NoProfile -File tests/run_compact.ps1` を実行した。Windowsは全25段が成功し、終了コードは0だった。WSL Ubuntuは対象19段が成功し、終了コードは0だった。Windows専用のMSVC 6段はWSLで対象外として報告された。

各段の詳細ログは[Windows](../../../target/test-logs/c-float-boundary/compact-windows/)、[WSL](../../../target/test-logs/c-float-boundary/compact-final-wsl/)にある。WSLではステージログのコピーも終了コード0で完了した。集計は[監査JSON](../../../target/test-logs/c-float-boundary/compact-audit.json)。

| 段 | Windows | WSL |
|---|---:|---:|
| Rust テスト | 3,020件成功 | 3,020件成功 |
| スナップショット | 130件成功 | 130件成功 |
| gcc・clang の境界検証 | 64件成功 | 64件成功 |
| MSVC の境界検証 | 32件成功 | Windows専用のため未実行 |

### WSLでの再試行履歴

最初の実行は `/tmp` のtmpfsが満杯になり失敗した（[ログ](../../../target/test-logs/c-float-boundary/compact-wsl-tmpfs-failure/)）。次の試行はクローン移動前の絶対パスを埋め込んだCargoキャッシュ済みテスト実行ファイルで中断した（[記録](../../../target/test-logs/c-float-boundary/compact-retry-wsl/stale-cargo-cache.log)）。以前のビルド成果物を分離したうえでクリーンに実行し、上記の最終WSL結果を得た。

## GitHub Actions

PR #134の `38d36b0fbb332899c95f3a6b076d258b0d56d167` で、`test`、`msvc-e2e`、`msvc-numeric`、`float-linux`、UbuntuとWindowsの `evidence-contract` の6種類のジョブが成功した。標準検証を実行した `6a19c6c0` 以降、このコミットまでの差分は文書と診断期待値の整形2件だった。[CI実行記録](https://github.com/shunniita/newlang_to_C/actions/runs/47860305779)・[Cコンパイラ別のCI実行記録](https://github.com/shunniita/newlang_to_C/actions/runs/47860289150)

## 要件の照合

| 要件 | 確認した動作 |
|---|---|
| 1.1–1.5、2.1–2.3、3.1–3.3 | 外部C関数と公開関数の引数・戻り値、構造体のフィールド順、値・参照の受け渡し、型の不一致と未対応型の診断をテストした。 |
| 4.1–4.6 | 使用した幅の形式検査を両プロファイルで確認した。130件のE2E入力を両プロファイルで生成し、260件でCの字句と検査の出力を照合した。リテラルの幅の記録を外した比較用ビルドでは照合が失敗し、復元を確認した。 |
| 5.1–5.2 | `double_scale` を必須に切り替え、Windowsでgcc・clang・MSVCの17構成が通過した。 |
| 6.1–6.4 | Windowsの18構成・両プロファイルで実往復36件、期待する形式拒否144件、コンパイル成功108件を確認した。WSLのgcc・clang全16構成では実往復32件、期待する形式拒否128件、コンパイル成功96件を確認した。 |
| 7.1–7.3 | 文書チェック19件と個別スクリプト13本が通過した。強制した形式不適合4件の実際の診断に、言語仕様の固定アンカーが含まれることを確認した。 |

実行ログは[生成Cの照合](../../../target/test-logs/c-float-boundary/task-2.3/)、[Windowsの往復と形式検査](../../../target/test-logs/c-float-boundary/task-3.3/results.txt)、[WSLの往復と形式検査](../../../target/test-logs/c-float-boundary/boundary-all-wsl/stdout.log)、[文書検証](../../../target/test-logs/c-float-boundary/task-4.1/summary.json)に保存した。

## 生成Cの差分

130件のスナップショットのうち、120件は元のバイト列と一致した。浮動小数点を使う10件では、形式検査の行が加わった。到達性テストの基準Cは、未使用の宣言も出力する基準版 `9077957` に形式検査だけを移した `264d88e3` で再生成した。30件中4件に形式検査の行が加わり、受理・拒否、診断文言とC本体の一致を確認した。

[スナップショット監査](../../../target/test-logs/c-float-boundary/task-2.2/snapshot-audit.json)、[基準Cの監査](../../../target/test-logs/c-float-boundary/task-2.2/reference-audit.log)、[基準コンパイラの移植パッチ](../../../target/test-logs/c-float-boundary/task-2.2/reference-264d88e3.patch)

## コード複雑度

`cccc 1.8.0 --no-cache` で、実装前の `2516629d` と計測対象のコードを比較した。既存13ファイルは1,464関数から1,478関数、新規5ファイルは49関数だった。各コマンドは終了0で解析エラーは0件。計測時の `745c5419` から検証対象版まで、計測したRust・C・ヘッダーの内容は一致する（差分は文書・期待値のみ）。PowerShell・YAML・Cytlusの複雑度は未計測。

| 関数 | 認知的複雑度 | 循環的複雑度 |
|---|---:|---:|
| `validate_abi_type` | 4 → 4 | 9 → 9 |
| `validate_repr_c_field` | 6 → 6 | 8 → 8 |
| `CodeGenerator::generate` | 14 → 14 | 21 → 21 |
| `CodeGenerator::record_float_use` 新規 | 1 | 3 |
| `CodeGenerator::float_format_checks` 新規 | 4 | 5 |
| `freestanding_output_has_no_hosted_dependency` | 3 → 6 | 3 → 4 |
| `emitted_widths` 新規 | 36 | 23 |
| Cテストドライバーの `main` 新規 | 5 | 6 |

[全関数の差分](../../../target/test-logs/c-float-boundary/complexity/functions.tsv)、[計測対象と版](../../../target/test-logs/c-float-boundary/complexity/provenance.json)、[計測前](../../../target/test-logs/c-float-boundary/complexity/before.json)、[計測後](../../../target/test-logs/c-float-boundary/complexity/after.json)、[新規ファイル](../../../target/test-logs/c-float-boundary/complexity/new.json)

## 文書と実装の差異

- [言語仕様](../../../docs/LANGUAGE_SPEC.md#c-float-format)を、C境界の値渡し、構造体のフィールド、条件付きヘッダーと一致するように更新した。C整数の説明に残っていた `<limits.h>` の条件も、hostedの `i32` 起動処理とCの固定名の検査に合わせた。
- 検証時に見つかったC ABI型、freestandingのヘッダー、浮動小数点フィールド、標準検証の段数の旧記述は、PR作成前に現行の実装に合わせた。[技術指針](../../steering/tech.md)
- 実装の `CodeGenerator::float_format_checks(&self) -> String` は、使用幅があれば `#include <float.h>` と各幅の検査行をまとめて返す。承認版の設計では、幅ごとの行を返す `float_format_check(width) -> [&str; 3]` を想定していた。出力は両プロファイルで照合した。[設計](design.md)
- 実装で型の使用幅を記録する呼び出しに置き換えた箇所は `src/codegen.rs`、`src/codegen/closures.rs`、`src/codegen/tagged_unions.rs`、`src/codegen/propagation.rs` にある。`propagation.rs` はタスク2.1の実施範囲に含まれる。[タスク](tasks.md)
- Gemini Neon Task 3.4の補助レビューでは追加必須変更なしとの所見だった。
