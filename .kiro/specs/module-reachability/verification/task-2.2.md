# Task 2.2 宣言・型定義・節の見出しを選んで出力するの完了検証

- STATUS: VERIFIED
- CLAIM: `CodeGenerator::with_keep_set`で`KeepSet`を受け取り、関数のprototypeと本体、externのprototype（canonicalかつ保持）、struct・配列wrapper（`type_definitions()`のfilter）を選ぶ。struct節とprototype節の見出しはfilter後に1件以上あるときだけ出す。evaluation planの最終の描画済み検査は保持する関数の範囲に限り、二重描画の検査は維持した。`compile_program`は`KeepSet::All`のままで出力は変わらない。
- EVIDENCE: 新規`src/codegen/reachability_tests.rs` 6件（基準C 20件との単位のbyte一致と順序、除いた宣言の不在、空の見出しなし、台帳の検査）がRED 101→GREEN。`cargo test` 1,181件成功、fmt・clippy exit 0、cccc exit 0（`generate` 24/20→21/19）。snapshotはCodexの環境に`pwsh`がなかったため、担当agentが`pwsh -NoProfile -File tests/snapshot/run_snapshot.ps1`を実行し120件成功（`target/reach-task22/snapshot-host.log`）。
- NOTES（担当agent）: 実装はCodex（`--fresh --write`）。Codex内のreviewerはコードの指摘なし（snapshot未実行のため形式上REJECTED、担当agentの実行で補った）。tasks.mdのhashが承認記録と違うのは完了のチェックボックスによる。
