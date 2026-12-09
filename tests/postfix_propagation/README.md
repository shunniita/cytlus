# 後置式のCLI互換比較

リポジトリ直下で、変更前と変更後の実行ファイルを明示して実行する。

```powershell
python -B tests/postfix_propagation/compat.py path/to/start/cytlusc.exe path/to/current/cytlusc.exe --postfix-stage enabled
```

`tests/result_errdefer/compat.py`の入力収集とバイト比較、`tests/generic_types/compatibility.py`の実行・記録処理を再利用する。既存のlet-else互換入力とResult/errdefer入力に、明示Resultの参照プログラムと8個の字句・構文対照を追加する。現時点では254入力・292ファイルを凍結し、hostedとfreestandingで508組の終了値・標準出力・標準エラーを比較する。除外はない。

文字列とコメントの疑問符、および明示Resultの参照プログラムは受理を要求する。単独・前置の疑問符、宣言・型内の疑問符、複数の疑問符には、終了値1・空の標準出力・既知の位置と順序の未知文字診断を要求する。この期待値は両実行ファイルが同じ誤動作をした場合にも検査する。

真の後置式2入力は通常互換群と分けて集計し、`--postfix-stage`で変更後に要求する段階を指定する。

| 値 | 真の後置式に要求する結果 |
| --- | --- |
| `baseline`・既定 | 基準版と全バイト一致。基準版では疑問符の既知位置に未知文字診断。 |
| `syntax` | 終了値1・空の標準出力・疑問符の位置付き診断。未知文字扱いとpanicを許さない。 |
| `enabled` | 正規Resultの例は受理。非Resultの例は終了値1・空の標準出力・疑問符位置でResultに関する診断。 |

通常互換群は全段階で厳密比較する。`syntax`はTask 2以降の暫定診断を検査し、`enabled`はCLIで機能を開放したTask 5.4以降に使う。この3段階の基準版には疑問符が未知文字だったコンパイラを渡す。Option対応を調べる場合は、Result版のコンパイラと `--postfix-stage option` を使う。非対応オペランドに選択肢としてOptionを示す診断以外は、すべての終了値・出力をバイト単位で照合する。

比較器の負対照は、採取した変更後の最初の観測を1項目だけ変更し、通常の比較器に渡す。次の3回は、それぞれ該当項目の`differs`を表示して終了値1になることを確認する。

```powershell
python -B tests/postfix_propagation/compat.py path/to/start/cytlusc.exe path/to/start/cytlusc.exe --negative-control stdout
python -B tests/postfix_propagation/compat.py path/to/start/cytlusc.exe path/to/start/cytlusc.exe --negative-control stderr
python -B tests/postfix_propagation/compat.py path/to/start/cytlusc.exe path/to/start/cytlusc.exe --negative-control exit
```

完全ログは実行ごとの`target/test-logs/postfix-propagation/task-1/<UTC日時>/`に保存する。`run.json`に実行引数・Python版・実行ファイルとヘルパーのSHA-256、`inputs.json`に入力一覧とSHA-256、各実行フォルダーに生の標準出力・標準エラーと終了値を保存する。成功時は`summary.json`、失敗時は`failure.json`、負対照時は改変観測も残す。特定OSの実行ファイルや生成Cの固定ハッシュは前提にしない。

明示Resultの5ケースは既存の[参照試験](../../.kiro/specs/postfix-propagation/verification/explicit-result.md)を再利用する。GCCとClangをPATHに置き、次を実行する。両profile・両Cコンパイラで計20観測を固定のトレースと戻り値に照合する。

```powershell
python -B .kiro/specs/postfix-propagation/verification/run_reference.py path/to/start/cytlusc.exe
```

CLI比較は生成Cの実行を行わない。参照試験の期待値は既存の`explicit-result-cases.json`を使う。

現行版の実行結果と掲載例は次のコマンドで確認できる。1つ目は明示的な `match` と後置式の結果、後始末の順序、異常終了までの副作用を調べる。2つ目は言語仕様から成功例と拒否例を読み取り、終了値と診断位置を調べる。どちらも GCC と Clang を使い、hosted と freestanding の両方を検証する。

```powershell
python -B tests/postfix_propagation/task6_1/run.py path/to/current/cytlusc.exe
python -B tests/postfix_propagation/docs.py path/to/current/cytlusc.exe
```

Optionの伝播は `task6_1/run.py` で検査する。8ケースを各Cコンパイラの両プロファイルで実行し、正常値、連続した疑問符、無名関数、反復、早期返却で飛ばす代入や後始末の順序を固定期待値と照合する。`docs.py` はOptionの掲載例も両コンパイラ・両プロファイルで実行する。
