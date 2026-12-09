# Task 3.1 CLIと複数ファイルの診断の表示を接続するの完了検証

- STATUS: VERIFIED
- CLAIM:
  - `src/main.rs` をファイルシステムの `FsModuleSource` を用いて `compile_program` を呼び出す形に接続し、失敗時には `render_in` で診断を表示するようにした（`--freestanding` も同一経路を通過）。
  - 単一ファイル CLI 出力、エラーメッセージ、終了コード、stderr/stdout 振り分けをバイト単位で完全同一に維持（`tests/cli.rs` 21 件および `tests/freestanding_cli.rs` 4 件が変更なしで通過）。
  - 新規 CLI 統合テスト `tests/modules_cli.rs` を追加し、以下を検証：
    1. 2 モジュールのプログラムがコンパイルされ、出力 C コードに両モジュールのコードが含まれること（hosted および `--freestanding`）。
    2. インポートされたモジュール内のエラー表示において、root パスのディレクトリ部分とモジュールファイル名が `/` で連結され、行・列番号が表示されること。
    3. ファイルをまたぐ意味解析診断が、読み込み順（深さ優先）、次いでファイル内出現位置の順に正しく整列されること。
    4. 存在しないモジュールのインポート、および存在しない root ファイルの指定時に、明確なエラーメッセージを出力し、標準出力は空で終了コード 1 となること。
- EVIDENCE:
  - 実行ログおよび終了コードを `target/mod-task31/`（`cargo-build.log`, `cargo-test.log`, `cargo-fmt.log`, `cargo-clippy.log`, `run-snapshot.log`, `cccc.log`）に保存（すべて exit code 0）。
  - `cargo build`: 成功 (exit 0)
  - `cargo test --all-targets`: 全テスト成功 (exit 0, `tests/cli.rs` 21 件, `tests/freestanding_cli.rs` 4 件, `tests/modules_cli.rs` 4 件を含む計 1000 件以上 PASS)
  - `cargo fmt --check`: 差分なし (exit 0)
  - `cargo clippy --all-targets -- -D warnings`: 警告 0 件 (exit 0)
  - `pwsh -NoProfile -File tests/snapshot/run_snapshot.ps1`: 全 120 件 PASS (exit 0)
  - `cccc --no-cache --table src/main.rs`: `main` (Cognitive 5, Cyclomatic 6), `select_profile` (Cognitive 2, Cyclomatic 4), file total (Cognitive 7, Cyclomatic 11) で低複雑度を維持 (exit 0)
- NOTES（担当agent）:
  - 単一ファイル時の CLI 契約（`tests/cli.rs` の `a_missing_file_is_reported_without_a_panic`）において、root ファイルが存在しない・読めないときのエラー形式 `Error reading file <filename>: <io_error>` を維持するため、`src/main.rs` で root ファイルの読み取り失敗時エラー出力を保持した。
  - `tests/run_compact.ps1` は指示に従い実行していない。

- EVIDENCE（担当agent）: 全test・clippyを再実行し、2ファイルのprogram（`import geo;`と`geo.add(1, 2)`）をCLIで変換してgccでbuild・実行し、終了コード3を確認した。差分が小さいため独立レビューは省いた。
