# 関数引数の参照の実行検証

repositoryのrootで、gcc・clang・Cargo・PowerShell 7・Python 3をPATHに置いて実行します。WindowsではMSYS2 UCRT64のgcc/clangを使い、PowerShellの実行ファイルはrepositoryの外に置きます。

```powershell
pwsh -NoProfile -File tests/references/run_matrix.ps1
python tests/references/negative.py --matrix-log <上のcommandが表示したlogsのdirectory>
python tests/references/docs.py
```

matrixはcompilerをbuildし、`cases.csv`の66ケースをgcc/clang × C99/C11/C17/C23 × O0/O2のhosted/freestandingで実行します。CSVは`id,function,value,expect,trace`の5列です。期待値、終了方法、標準出力の順序、空の標準エラーを検査します。

`negative.py`は成功したmatrixの生成Cを複製し、参照先への加算だけを除いた変異をgcc C11 O2でbuildします。同じCSVの`scalar_zero`について元の実行物が一致し、変異が一致しないことを確認します。全matrixを変異版で回す検査ではありません。

`docs.py`はLANGUAGE_SPECの参照節から3つの完全な利用例を読みます。受理例をgcc/clang C11でbuild・実行し、拒否例2つでは各1診断とC不出力を検査します。単独実行時は先に`cargo build --locked`を実行してください。

各commandは一意なdirectoryを`target/test-logs/`に作り、command・終了コード・stdout/stderr・判定を保存します。標準検証や他matrixと並列に実行しないでください。

検証スクリプト自身の回帰検査は `python tests/references/test_validation.py` で実行します。
通常、`-O`、`PYTHONOPTIMIZE=1` それぞれで、実ファイル入出力と外部コマンドの模擬応答を使い、
成功時の記録と失敗時の PASS・成功結果の抑止を検査します。コンパイラ本体の検証の代わりにはなりません。
matrix のケース別ログは `observations/<構成>/<profile>/<case>/` に保存し、実行物との名前衝突を避けます。
