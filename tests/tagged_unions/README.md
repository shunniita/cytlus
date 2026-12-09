# tagged-unions の実生成C検証

repository root に PowerShell 7、Cargo、gcc、clang を用意して実行します。

```powershell
pwsh -NoProfile -File tests/tagged_unions/test_matrix.ps1
pwsh -NoProfile -File tests/tagged_unions/run_matrix.ps1
```

runner は Cytlus fixture を実コンパイラで変換し、gcc/clang × C99/C11/C17/C23 × O0/O2 × hosted/freestanding の32構成で各44ケースを実行します。生成Cの freestanding 部分は `-ffreestanding -fno-builtin` で別objectへコンパイルします。C driver は固定幅整数の export だけを呼び、enum の表現や分岐は生成Cが実行します。
runner は各Cコンパイラの定義済みマクロを調べます。`gcc` の名前でClangが起動するなど、指定と実測が異なる場合は比較を始める前に失敗します。

`cases.csv` は `id,function,value,expect,trace` の固定oracleです。value は driver に渡す0〜43の選択番号、expect は最終i32値または `trap` / `stop`、trace は順序どおりの record 呼出しをsemicolonで区切ったものです。期待値はfixtureの定数・算術・選択arm・LIFO規則から決めてあり、実行結果から生成しません。

hosted の abort は signal handler の `CYTLUS_ABORT` と exit 43、freestanding は既存handlerの `CYTLUS_TRAP_HANDLER` と exit 42を要求します。外部Cの非復帰は `C_STOP` と exit 44です。すべてのケースでstderrは空を要求し、停止後の余分な出力・defer、crash、起動不能、timeoutを成功にしません。

一構成の動作確認は次の明示的な probe で行います。probe の `complete` はfalseで、32構成の完了には数えません。`-Probe` なしの部分指定は拒否します。

```powershell
pwsh -NoProfile -File tests/tagged_unions/run_matrix.ps1 -Compiler gcc -Standard c11 -Optimization O0 -Profile hosted -Probe
```

| oracle IDの組 | 固定している振る舞い | 要件 |
|---|---|---|
| construct / nested | payloadの左から右一回評価、入れ子構築 | 2.4、2.5、6.5 |
| selected | subject一回、選択armのみ、非選択のtrap/無限loop未実行 | 3.1、9.4 |
| array_copy / projection / enum_result / scalar_payloads | 値コピー、配列・struct・strのprojection、enum結果、float/bool/str payload | 1.2、1.5、5.3、5.7 |
| shadow | 外側・内側・別matchの同名束縛のstorage分離 | 4.1、4.4 |
| observed_update / observed_index / observed_bound | 場所と添字一回、body前にtagと全copy値を取得、更新後の独立値、境界停止 | 4.5、7.1、7.2 |
| reference / move_result / move_loop | move payloadの観察ignore、全体消費と再所有、結果受渡し、loop再初期化 | 6.3、6.4、6.7、7.3 |
| short / conditions | 未実行短絡、while/for条件の式match | 5.7、9.5 |
| arm_defers / deferred_update / deferred_move | return値先行、armのLIFO、defer実行時の更新値、観察後の所有消費 | 8.1、8.2、8.4 |
| recursion | 非root enumの全payload型保持、再帰ごとのstorage、未使用extern除外 | 9.1、9.2 |
| trap / stop | constructor/arm/観察の停止順、停止後のdefer未実行 | 8.5、9.4 |

証拠は一意な `target/test-logs/tagged-unions/` 内に保存します。入力とcompiler binaryのSHA-256、version、全commandとstdout/stderr/exit、各caseの判定、集約summaryを含みます。実行物は `executables/`、ケースログは `observations/` に分けます。入力の実行中変更、欠落/重複lane・case、壊れたoracleも失敗です。標準検証・他matrixと直列に実行してください。

runner契約検査は実際の起動不能・timeout・exit 7と模擬結果を使い、失敗の成功扱いを拒否します。fixtureそのものの検証は実生成Cのmatrixが担います。仕様は委任による仮許可であり、正式承認・release認定は保留中です。
