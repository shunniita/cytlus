# 3.2 CIへの接続と証拠保存

開始版は `fcad8da`。Ubuntuの既存ジョブで、ジェネリック型matrixの次に `pwsh` で標準型matrixを全32構成実行する。引数を指定しておらず、失敗はジョブへ伝わる。ログの保存先は既存の収集対象 `target/test-logs/` 配下。

YAMLを読み込んでこのstep以外が開始版と一致することを確認した。step削除、`-Probe`、誤shell、順序変更、証拠保存条件削除の5変異を検出した。[2.1](task-2.1.md)の実ログを既存ツールで圧縮・復元し、698ファイルのハッシュが一致した。初回はWindowsの深い一時パスで復元中に `FileNotFoundError` が出た。同じログを短い保存先 `target/std-ci/` で再実行して解消した。原本と成功時の実コマンド・終了コードは `target/standard-option-result/task-3.2/`。

独立CodexレビューはAPPROVED。設定変更なのでREDは対象外。GitHub Actionsでの新しい設定の実行は未確認。
