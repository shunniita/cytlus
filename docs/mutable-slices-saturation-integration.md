# 可変スライスと飽和加減算の統合検証

2026-11-29、可変スライス `1c146c7` と飽和加減算 `4fa2a86` を統合した `c037707` を Windows x64 で検証した。両機能が共有する型推論、引数の評価順、C名の割り当て、C生成を通して、呼び出し元の配列に計算結果が書き戻されることを確かめた。

## 両機能を使うプログラム

回帰試験 [saturation_updates_mutably_borrowed_slice_elements](../tests/saturating_checks.rs) は、`saturating_sub(4, 1)` を配列長に使い、`[120, 0, -125]` を可変スライスとして渡す。各要素に10を加えた結果は `[127, 10, -115]`、続けて20を引いた結果は `[107, -10, -128]`。GCC・Clang の C11、O0・O2 の全4構成で、呼び出し元から各値を読み直して確認した。

| 検証 | 結果 |
| --- | --- |
| 親ブランチのCLIとの比較 | 各親の `.cyt` を当時のGitツリーから取り出し、同じ相対パスで両CLIに渡した。可変スライス側538入力と飽和加減算側530入力のそれぞれを hosted・freestanding で実行。計2,136回で終了コード・標準出力・標準エラーがバイト単位で一致した。 |
| [可変スライス](../tests/mutable_array_slices/README.md) | 開始版との比較で48実行、文書の受理例1件・拒否例5件と負対照3件、境界検査で32構成・832実行が成功した。 |
| [飽和加減算](../tests/saturating/README.md) | 文書例、数値、評価順、停止、負対照の162実行が期待と一致した。AVR向けでは16ビットの `int` を確認し、freestanding の生成Cをオブジェクトファイルまでコンパイルした。 |
| Rustと静的検査 | `cargo test --all-targets --no-fail-fast` は2,473件すべて成功。`cargo fmt --all -- --check` と `cargo clippy --all-targets -- -D warnings` は終了0。統合時に追記したテストの複雑度は認知0・循環1（cccc 1.8.0、1ファイル13関数、解析エラー0）。 |

生のログは統合作業ツリーの `target/test-logs/integration/` にある。比較対象を特定する両CLIのSHA-256と入力別の比較結果は `1c146c7/records.json` と `4fa2a86/records.json` に保存した。

標準検証16段のうち、Rust段は上記と同じコマンド・入力・環境の成功ログ `rust.log` を使用した。残る15段は `tests/run_compact.ps1` の `Get-CompactValidationSteps` と `Invoke-CompactValidation` で順に実行し、全段が終了0だった。内訳と完全ログは `remaining.log` と `compact/` にある。

浮動小数点の候補 `target/test-logs/float/candidate-20261129T070234287Z-33596/` はWindows x64の16構成と独立FMA校正2件を通過した。同じ候補を使った受入検査は55件すべて成功。ログは `target/test-logs/integration/compact/float-release.stdout.log` に保存した。

## 配布用パッケージからの起動

`c037707` のクリーンな作業ツリーで `cargo package --offline --locked` を実行し、Cargoによる内容の展開と再ビルドが通った。展開されたパッケージを `cargo install --offline --locked --path target/package/cytlus-0.1.0 --root target/test-logs/integration/local-install` でインストールした。

インストールした `bin/cytlusc.exe` で上記の回帰試験と同じCytlusソースを変換した。生成CをGCC・ClangのC99、O2、警告をエラーとしてビルドして実行し、どちらも終了0だった。検証したアーカイブは `target/test-logs/integration/c037707-cytlus-0.1.0.crate`、SHA-256は `A93E49E667F3D84EB38CCF4977CA6C453530AC17024DF6118D572AD2351D5B8A`。公開とライセンスの決定は保留している。
