# Task 8 汎用関数の利用文書

開始版は `fa13429f72d5b5a7dcd2adfd07b9759fffde062d`。検証対象はこの記録と同じコミットの文書、固定期待値、チェッカー。Windows x86_64、rustc 1.100.0、GCC 16.2.0、Clang 23.1.3で確認した。

- [言語仕様](../../../../docs/LANGUAGE_SPEC.md#汎用関数)に宣言・呼び出し、所有・参照・defer、再入、C境界を記載した。名前付き型の要件7.5の更新範囲を示した。
- [利用ガイド](../../../../docs/GENERIC_FUNCTIONS.md)の `first` は `i32` と `bool` を使い、終了コード42を返す。`unwrap_or` は `i32` の `None` から2、move型の `Some` から40を取り出して42を返す。
- 拒否例では型引数の省略と、`repeat::<i32>` から `repeat::<bool>` への再入を検査した。終了コード1、空の標準出力、診断の主位置と理由を照合し、再入では起点と辺の位置も照合した。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 8
- EVIDENCE: `cargo build --locked`、`python -B tests/generic_types/docs.py --generic-functions` とチェッカーの自己テストが終了0。受理例2件をgccとclangのC11 `-O2` で実行し、拒否例2件を照合した。完全ログ、実行コマンド、入力のSHA-256は `target/test-logs/generic-functions/docs-20261122T210951603855Z-ea3bf334716342b19d70de540b8cbdf0/`。 `python -B tests/generic_types/test_docs.py` と `python -B -O tests/generic_types/test_docs.py` は各10件成功。
- GAPS: 全32構成と両出力モードの拒否確認の結果は[Task 9](task-9.md)に記載する。
