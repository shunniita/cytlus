# Task 1: 既存入力の互換比較

対象はrequirements.mdの4.2、design.mdの「要件対応と検証」の4.2行、tasks.mdのTask 1全項目。新しい言語機能は実装していない。REDは対象外とし、実際のCLI比較と差分を作る負対照で比較runnerを検証した。

Task Brief: 明示指定した2バイナリに同じ入力・ファイル名・profileを渡し、終了値・stdout・stderrをバイト単位で照合する。通常deferの4形式、move保護、let-else、汎用関数、標準Resultの受理・拒否を含める。予約語識別子の対照は通常比較の件数から分ける。

## 対象版と成果物

- 作業先: `C:\build\Documents\GitFiles\newlang_to_C\target\wt-result-errdefer`
- ブランチ: `spec/result-errdefer`
- 開始HEAD: `c2264efb1779c5007cb24cb8c5d272bd789e86ec`
- 開始時の`git status --porcelain`: 空。ユーザー共通gitignoreの読み取り警告は出たが、gitコマンドは終了0。
- コンパイラの基準ソース: `d6dca0cdb9e8b8a47fe979ba3f032016c8ee3f3f`。このソースからのビルドは親の準備済み証拠を利用した。
- 使用バイナリ: `target/errdefer-probe/cytlusc-d6dca0c.exe`
- SHA-256: `20b37e9b02fbfa15c67d5c8cd5b410c5cc7696cefc1cd83dfc00880a6aebd980`。今回も`Get-FileHash -Algorithm SHA256`で一致を確認した。
- 成果物: [比較runner](../../../../tests/result_errdefer/compat.py)、同ディレクトリの6個の小さい`.cyt`入力、この記録。コンパイラ本体、tasks.md、spec.jsonは変更せず、stage・commitもしない。

[既存の共通処理](../../../../tests/generic_types/compatibility.py)の`run`・`save`・`digest`・`require`を再利用する。`run`は生のstdout・stderr、終了値、argv、cwd、時刻を記録し、起動失敗とtimeoutを比較成功にしない。

[既存inventory](../../../../tests/let_else/compat/inventory.json)は239件のentryとsupportファイルの一覧としてだけ使う。旧runnerの固定コミット、旧バイナリhash、旧受理件数は今回の基準に流用しない。追加5件と予約語対照1件を加え、245 entry・283入力ファイルになった。大きなコーパスのtrackedコピーは作っていない。

入力は各runの`target/`配下に複製し、両バイナリに同じcwd・相対ファイル名を渡す。hostedは既存CLIの既定、freestandingは`--freestanding`を使う。両バイナリ・全入力・inventoryのhashを記録し、比較終了時に入力とバイナリが変わっていないことも確認する。観測ログの`000`等の連番は`inputs.json`のentryの順番に対応する。

## 入力の対応

| 確認する境界 | 再利用した入力・追加した入力 |
|---|---|
| 通常deferの式・if・block | `tests/defer/defer.cyt`。ifは121行、blockは94行など |
| 通常deferの文match、move値の観察と消費 | `tests/generic_types/matrix.cyt`の172–173行など。既存supportも複製する |
| let-elseの受理 | `let-else-accepted.cyt`。`tests/let_else.rs::e2e_pattern_annotated`の入力を再利用 |
| let-elseの拒否 | `let-else-rejected.cyt`。`plain_let_let_mut_and_tuple_let_with_else_are_rejected`の最初の入力を再利用 |
| 通常deferによるmove保護の拒否 | `move-protected.cyt`・`move-let-else-protected.cyt`。`defer_protected_move_regression`の2入力を整形して再利用 |
| 汎用関数の受理と拒否 | `tests/generic_functions/matrix.cyt`・`diagnostics/request.cyt`と既存support |
| 標準Resultの受理 | `tests/standard_option_result/matrix.cyt`とsupport、汎用関数matrix内の`result_or<T, E>` |
| 標準Resultの拒否 | `result-rejected.cyt`。`tests/standard_option_result.rs`の「observed move payload」を再利用 |
| 新予約語を識別子にする旧入力 | `keyword-identifier.cyt`の2行9列。通常入力の件数に含めない |

`FOCUS`で主要な入力の基準側の受理・拒否も検査する。互換比較は成功例のCだけでなく、拒否例の診断もstdout・stderrの全バイトを照合する。

## 実測

実行日: 2026-11-28 JST。Pythonは`C:/msys64/ucrt64/bin/python.exe`。完全なログは`target/test-logs/result-errdefer/task-1/`配下にある。

最終版の基準同士の比較:

```powershell
C:/msys64/ucrt64/bin/python.exe -X utf8 -B tests/result_errdefer/compat.py target/errdefer-probe/cytlusc-d6dca0c.exe target/errdefer-probe/cytlusc-d6dca0c.exe
```

終了0。ログ: `compat-20261127T184308544569Z/`。`run.json`に両バイナリ・runner・共通処理のhashとPython版、`inputs.json`に入力一覧とhash、`summary.json`に件数がある。各コンパイラ起動のrawログとcommand JSONも保存した。

| profile | 通常入力の受理 | 通常入力の拒否 | 通常入力合計 | 予約語識別子対照 |
|---|---:|---:|---:|---|
| hosted | 232 | 12 | 244 | 1件、基準側0・比較側0、全バイト一致 |
| freestanding | 232 | 12 | 244 | 1件、基準側0・比較側0、全バイト一致 |
| 合計 | 464 | 24 | 488 | 2件 |

予約語対照を含め490比較、980回のコンパイラ起動。通常入力の終了値・診断・生成Cに差はなかった。

負対照は上のコマンドに次の引数をそれぞれ付けて実行した。同じ実バイナリの観測後、比較側の対象フィールドだけを1つ変更し、通常の`assert_equal`に渡している。stdout・stderrは1バイト追加、終了値は0から1へ変更する。

| 追加引数 | runnerの終了値 | `failure.json`の実際のエラー末尾 | 個別ログ |
|---|---:|---|---|
| `--negative-control exit` | 1 | `exit differs` | `compat-20261127T184249018558Z/` |
| `--negative-control stdout` | 1 | `stdout differs` | `compat-20261127T184249375581Z/` |
| `--negative-control stderr` | 1 | `stderr differs` | `compat-20261127T184249730047Z/` |

各エラーの対象は`examples/array_test.cyt [hosted]`。`negative-checks/`に3コマンドのargv・終了値・stdout・stderrと検証結果がある。検証用Pythonの終了値は0。単に終了1だったことだけでなく、`failure.json`が指定フィールドの不一致を報告し、`negative-control.json`の変更フィールドも一致することを確認した。未検出時にrunner自身が出す`negative control was not detected`とは区別した。変更後のストリームと終了値も`altered.*`に保存した。

予約語の意図した差分は、後続の実装後に次の形式で検証できる。

```powershell
C:/msys64/ucrt64/bin/python.exe -X utf8 -B tests/result_errdefer/compat.py <基準バイナリ> <変更後バイナリ> --keyword-rejection
```

このモードも通常488件は全バイト一致を要求する。予約語対照だけは、基準側の受理と、比較側の終了1・stdoutなし・`keyword-identifier.cyt:2:9`の診断を要求する。診断文言は固定しない。`check_observation`をPythonから直接呼ぶ境界確認では、任意の診断文言を持つ正しい位置の拒否を受け付け、受理のまま・C出力あり・位置違い・終了値違いの4観測を拒否した。終了0、記録は`keyword-checks/summary.json`。これは比較runnerの観測値による確認であり、新予約語を実装したコンパイラの実行結果ではない。

## 複雑度と制約

`cccc 1.8.0`で同じ対象`tests/result_errdefer`に対して、追加前と最終版に次を実行した。

```powershell
cccc --no-cache --table tests/result_errdefer
cccc --no-cache tests/result_errdefer
```

どちらも終了0。追加前は空ディレクトリだったため`no matching files found`でJSON summaryはなく、既存関数の変更前値は存在しない。最終版のJSON summaryは`file_count=1`・`function_count=5`・`parse_error_count=0`。`.cyt`は対応言語ではないため複雑度の対象外。`compare`は認知的複雑度20・循環的複雑度12、`check_observation`は10・9。表とJSONは`metrics/after-table.txt`・`metrics/after.json`にある。

初回実行はログのパスが長くなり、Windows上で`translate.command.json`の保存に失敗して終了1だった。`compat-20261127T184058052321Z/failure.json`に保存した。入力の名前と配置を維持し、観測ログだけを連番にした後に上記の最終比較が通った。

今回の範囲はTask 1の比較基盤であり、errdeferの構文・意味解析・C生成・実行、GCC/ClangによるCの実行、標準全検証は実施していない。仕様との食い違いは見つからなかった。承認状態とタスク完了欄の更新は親が別途判断する。

## 完了確認

独立レビューは APPROVED。担当者も490組の実行ログで引数・作業ディレクトリ・終了値・生の標準出力と標準エラーのハッシュを照合した。実装レビュー時点の8ファイルの照合値は `95646c159f0e26a80314aaf019e7c553678beac9a224199362813ab22610fb4a`。負対照は3種類とも指定フィールドの差を検出した。2026-11-28、要件4.2に対する比較基盤を TASK VERIFIED と判定した。
