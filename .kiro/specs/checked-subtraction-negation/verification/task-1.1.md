# 1.1 減算と符号反転を通常の関数呼び出しとして実装する

開始版は `42a457e`。加算のコンパイル入口を共有し、同梱moduleへの直接import、既知・保留の実引数、普通の値呼び出し計画に接続した。対象の呼び出しがある演算だけ内部moduleへ関数を追加する。加算だけを含む入力では関数の本文・順序・SourceMapの表示名を維持する。

## Review Verdict

- VERDICT: APPROVED
- TASK: 1.1
- MECHANICAL_RESULTS:
  - Tests: PASS。WindowsとMSYS2 UCRTで `cargo test --locked --test checked_subtraction_negation --test checked_addition --test standard_option_result --test arithmetic_checks --test generic_types_contract` を実行し、64件成功、終了0。原本は `target/checked-subtraction/task-1.1/verified/`。
  - CLI/C実行: PASS。C99/O0のgcc・clangと両profileで、減算の正常値・上下限と符号なし下限、符号反転の最小値・通常値を検査した。4実行が終了42で停止ハンドラー無し。既存加算matrixの生成Cは両profileとも開始版と一致した。原本は `task-1.1/cli/receipt.json`。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。`cargo fmt --check`、`cargo build --locked`、`cargo clippy --locked --all-targets -- -D warnings` は終了0。ハッシュは `verified/source-and-compiler.json`。
  - Complexity: `cccc 1.8.0 --no-cache` は開始版5ファイル・985関数、変更後は試験も含む6ファイル・997関数で、どちらも解析エラー0、終了0。`type_checked_add` の認知10・循環10から、共通の `type_checked_operation` の認知11・循環12になった。`resolve_callee` は認知14、循環15。原本は `target/checked-subtraction/complexity/`。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED。開始版CLIは両名を未定義として終了1、公開Rust APIの新規2件は同じ理由で終了101。原本は `baseline/` と `task-1.1/red/`。
- FINDINGS: 修正必須の指摘なし。名前・個数を解決する条件と内部関数を作る条件は一致する。
- REMEDIATION: なし。
- SUMMARY: 独立Codexレビューはソース6件とcompilerのSHA-256、通常呼び出しへの接続、両profileの終了値を確認した。診断の全検査と32構成は後続で扱う。
