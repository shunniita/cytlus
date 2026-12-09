# checked_subとchecked_negの引き継ぎ

`feat/checked-subtraction-negation` の全7タスクを完了し、要件15基準のローカル技術検証でGOとなった。減算は8つの固定幅整数型、符号反転は4つの符号付き型を扱う。いずれも同梱 `std` の直接importが必要で、結果が値域を外れた場合は `None()` になる。

- 標準14段、専用32構成の768観測、停止入口を要求しない32構成を確認した。既存の標準型と加算の生成Cは開始版 `bd24f7b` と両profileで一致した。非genericの互換性は636観測一致。[統合検証](verification/task-3.3.md)・[受入表](acceptance-tests.md)
- CI用ログ2,522ファイルを圧縮・復元した。GitHub Actionsの新しい実行と実機bare-metalは未確認。正式承認と公開は保留。[CIの設定](verification/task-3.2.md)

## 次の作業

次は `checked_mul` を仮選定した。32ビット以下は広い整数型で積を調べ、64ビットは既存Cytlusで小さい因子のビットを調べる方法を試作した。各8構成で、63件と1,325件が数学的な期待値と一致し、両profileの生成Cに停止入口は無かった。原本は `target/checked-multiplication/discovery/`。新しい公開名の実装は要件と設計のレビュー後に進める。
