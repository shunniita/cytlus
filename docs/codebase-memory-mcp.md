# Codebase Memory MCPの復旧手順

コード調査でMCPツールを利用できない場合、または接続エラーが出た場合に参照する。

MCP toolsが見えなくても、シェルからCLIを直接実行して復旧できる。登録状態、CLI／バックエンド接続、現在のセッションに公開されたMCPツールは別々に確認する。

1. 利用中のクライアントのMCP一覧または設定で、`codebase-memory-mcp` の登録と実行ファイルを確認する。Codexでは `codex mcp list`、Claude Codeでは `claude mcp list` を使い、それ以外はクライアント固有の確認方法を使う。
2. その実行ファイルで `cli --json list_projects` を実行し、`root_path` が現在のcheckoutと一致する項目の `name` を `<project>` として記録する。続けて `cli --json index_status --project <project>` を実行する。
3. `CBM daemon is active or starting but could not accept this client within 30000 ms` が出た場合だけ、`Get-CimInstance Win32_Process` でコマンドラインに `--cbm-daemon-internal` を含むPIDを特定する。確認した内部デーモン1件だけを `Stop-Process -Id <PID>` で停止する。Codex、Claude、Antigravity、すべての `codebase-memory-mcp` プロセスを一括停止してはいけない。
4. `list_projects` と `index_status` を再実行する。必要な場合だけ `cli --progress --json index_repository --repo-path <checkout> --mode full` で再索引する。`Pipeline failed` でも既存索引が `ready` なら、同じコマンドを `--mode fast` で再試行する。
5. CLIが復旧しても現在のセッションにMCPツールが0件なら、バックエンド障害とは分けて扱う。CLI復旧後に新しいセッションを開始し、それでも公開されなければアプリを再起動する。

キャッシュ、設定、索引は削除しない。復旧後は代表的な構造検索、`check_index_coverage`、`get_code_snippet` と実ソースの照合まで行う。
