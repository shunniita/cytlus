# Task 1.1 BoundsSiteを記録し、整数定数式の範囲外を診断するの完了検証

- STATUS: VERIFIED
- CLAIM: `type_index_access`の入口と出口の診断の件数の差で、配列型と整数型として成功したaccessだけを判定し、整数定数式で範囲内なら`Constant`、範囲外なら配列の長さを含む診断を添字の位置に1件、整数定数式でなければ`Runtime { signed, length }`を記録する。`ValidatedProgram::bounds_site_at`・`bounds_sites`を加えた。codegenはまだ使わない。
- EVIDENCE: RED exit 101（`target/abc-task11/red.log`）。`cargo test` 1,207件成功（`tests/array_bounds.rs` 6件と分類のunit test）、fmt・clippy exit 0、cccc exit 0（`type_index_access` 5/8→11/12）。担当agentが`tests/snapshot/run_snapshot.ps1`を実行し120件成功（`target/abc-task11/snapshot-host.log`）。既存のfixtureに新しい範囲外の診断はない。`256u8`は既存のliteralの値域の診断1件だけ。
- NOTES（担当agent）: 実装はCodex（`--fresh --write`）。差分は担当agentが読んで確認した。
