# hosted起動関数の機能全体検証

2026-11-28、独立担当者が `4afe3f5..22e8a9f` を検証し、ローカルで技術的GOと判定した。全7タスクが独立レビューを通過し、[全13要件の対応表](verification/task-7.md)に未検証項目はない。人による正式承認は保留中。

Windows x64の標準検証15段は終了値0。独立担当者は全30ログと検証したソースのハッシュを再照合した。[専用実行試験](verification/task-6.md)ではGCC・Clangの16構成を含む376件が成功した。[既存コードとの互換性](verification/task-5.md)では、生成Cの変更が通常起動するプログラムの起動部に限られることを確認した。

16ビットの終了値は、独立した試験用ヘッダーを使うMSP430向けのIRと、生成Cから得たAVR命令のシミュレーションで検証した。実機・完全な組み込みSDKによる実行は未検証。

[設計のファイル配置表](design.md)には起動試験の名前を `tests/hosted_entry_point/run_matrix.ps1` と記している。実際の単独実行コマンドは `pwsh -NoProfile -File tests/hosted_entry/run.ps1`。標準入口と利用文書はこの実パスを使う。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: FEATURE_GO
- CLAIM: `22e8a9f` におけるhosted起動関数の技術的な受入れ
- EVIDENCE: 7タスク、13要件、標準15段、実生成C、既存互換比較、クロスコンパイルとシミュレーション
- GAPS: 必須検証の欠落なし
