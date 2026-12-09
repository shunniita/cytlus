# Task 5.1 文書と掲載例の検証

対象は `result-errdefer` のTask 5.1のみ。開始HEADは `2bcbc3c31efbd2cf88cfa50a72d44d5419c36e38`、worktreeは `target/wt-result-errdefer`、開始時の追跡差分は空。Task 4 VERIFIEDとspec.jsonの仮承認を前提とした。tasks.md、spec.json、roadmap、コンパイラと既存テストは変更していない。stage・commit・公開は行っていない。

## Task Brief

| 対象 | 受入条件 |
|---|---|
| 要件3.2 | `#[move] Handle` を取得する `proc` が、標準Resultの直接の `Ok(h)` で所有権を渡す。成功時は呼び出し元が一度closeする。 |
| 要件3.4 | 内側での登録と、helperの引数へ捕捉した所有変数をmoveする完全な入力を掲載する。両profileで意図した診断・span・終了値1・C出力なしを確認する。捕捉した変数をmoveしない動的な返却は使えると説明する。 |
| 要件4.3 | Errでだけ一度closeする例、別の値をOkで返しても捕捉した資源を自動解放しない例を示す。実行時の期待値は意味規則から決め、本文自体を抽出してGCC・Clangと両profileで照合する。 |
| 設計「戻り経路と所有権」 | 直接Okの単一変数使用だけを例外とし、helper呼び出しなどは例外にしない。通常deferの保護・既移動・借用・部分moveの制約は維持されると説明する。 |
| 設計「ファイルと担当範囲」「要件対応と検証」 | 利用者向けの現行文書を更新し、再現コマンド、入力とCLIのhash、実測結果を残す。全体の標準検証はTask 5.3へ残す。 |

変更は文書とその実行検証であり、コンパイラの動作変更はない。REDはN/A。比較器が誤りを見逃さないことは、下記の負対照で別に確認した。

## 文書の変更

`docs/LANGUAGE_SPEC.md` のdefer対象外事項と `docs/TAGGED_UNIONS.md` の未提供一覧に残っていたerrdeferの記載を訂正した。言語仕様に完全な取得・直接Ok返却・呼出元closeの例と拒否例2件を追加し、TAGGED_UNIONSとtech.mdから案内した。追加した使用手順はPowerShell 7を明記している。

標準Errの返却とtrapを区別し、戻り式または後始末中の停止は後続処理を止め、既に生じた効果は取り消さないと説明した。登録後の `close(h)` の追加や、無条件 `defer close(h)` の重ね合わせを解放方法として勧めていない。

## 再現手順

worktreeのrootから実行する。Pythonは標準ライブラリだけを使う。既存CLIを指定し、暗黙のビルドは行わない。

```powershell
$env:PATH = 'C:/build/.cache/codex-runtimes/codex-primary-runtime/dependencies/native/powershell;C:/msys64/ucrt64/bin;C:/msys64/clang64/bin;' + $env:PATH
python .kiro/specs/result-errdefer/verification/task-5.1-docs.py target/debug/cytlusc.exe
```

runnerは `docs/LANGUAGE_SPEC.md` の `<!-- errdefer-example: NAME -->` 直後のコードブロックを抽出する。マーカーと本文の対応は `ownership` → `ownership.cyt`、`observer` → `observe.c`、`nested` → `nested.cyt`、`dynamic_move` → `dynamic_move.cyt`。`expected` の本文も独立した固定oracleと一致させる。欠落・重複・未検証のマーカーがあれば失敗する。抽出した入力に前置きや補正は加えない。

各profileで公開CLIを呼び、生成CをC11・O2・`-Wall -Wextra -Werror -pedantic-errors` でコンパイルする。freestandingは `-ffreestanding -fno-builtin` のobjectにして、掲載したhosted観測ハーネスへリンクする。全コマンド・終了値は各実行の `*.json`、生バイトのstdout・stderrは `*.stdout`・`*.stderr` に保存する。生成C・object・実行ファイルも同じフォルダに残る。`inputs.json` はHEADと検証入力のSHA-256、`extracted-sha256.json` は抽出後のSHA-256、`observations.json` は比較結果を持つ。検証中に入力が変われば失敗する。

## 実測結果

ログの基点は `target/test-logs/result-errdefer/task-5.1/`。GCCは16.2.0、Clangは23.1.3。最終の正規実行は `20261127T200256114446Z/` に保存した。

| コマンド | 終了値 | 結果・ログ |
|---|---:|---|
| 上記runner | 0 | 16観測一致。実行12件と拒否4件。`20261127T200256114446Z/summary.json` |
| 同runnerに `--negative-control` を追加 | 1 | 期待stdoutだけに `!` を加え、最初の成功ケースで不一致を検出。`20261127T200203925864Z/summary.json` |
| 負対照を外した通常runner | 0 | 16観測一致。`20261127T200211861561Z/summary.json`。その後PowerShell 7の説明を追加し、最終の正規実行でも16観測が一致した。 |
| `cccc --no-cache --table .kiro/specs/result-errdefer/verification/task-5.1-docs.py target/test-logs/result-errdefer/task-5.1/20261127T200211861561Z/observe.c` | 0 | `20261127T200211861561Z/cccc-table.txt` |
| 同じ対象に `cccc --no-cache` | 0 | `20261127T200211861561Z/cccc.json`。2ファイル・10関数・解析エラー0。 |
| `git diff --check` | 0 | 空白の問題なし。 |

実行結果は次の独立した意味規則の表から決めた。生成Cから期待値を作っていない。各ケースを別プロセスで起動し、各々のカウンターは0から始まる。全プロセスは終了値0、stderrなしで、記録順と次の値が4構成すべてで一致した。

| mode | 意味と記録順 | Cytlusからの返却値 | 取得数 | 呼出元の受取数 | close数 |
|---|---|---:|---:|---:|---:|
| 0 | 取得10、呼出元受取30、呼出元close27 | 7 | 1 | 1 | 1 |
| 1 | 取得10、Err経路のerrdefer close27 | -9 | 1 | 0 | 1 |
| 2 | 別の値をOkで返す説明例。取得10だけ | 42 | 1 | 0 | 0 |

拒否例は両profileで次の同一診断となった。行・列は抽出した完全な入力に対する位置で、caretの長さも照合する。各CLIは終了値1、診断1件、stdout空だった。

| 入力 | 実際の診断本文 | 行:列 | span |
|---|---|---|---|
| nested.cyt | `` `errdefer` is only allowed directly in a function body `` | 7:9 | `errdefer` の8文字 |
| dynamic_move.cyt | `cannot move a value protected by errdefer` | 10:19 | `helper(h)` の `h` 1文字 |

cccc 1.8.0での認知的/循環的複雑度は、runnerの `verify` が28/18、Cの `record` が3/4、`main` が1/2だった。新規ファイルのため変更前との比較はない。測定後の変更は説明文のみで、runnerと抽出Cのhashは最終実行でも同じ。CytlusとMarkdownはccccの測定対象に含めていない。

## SHA-256

| 入力 | SHA-256 |
|---|---|
| target/debug/cytlusc.exe | `cce3983eef1daee9add1cca1672e03779c9cfe2a94b7f8bc21bf42e773caad97` |
| docs/LANGUAGE_SPEC.md | `2ab199700f8c6284d96f1c01a7086338183677379f8ec946679be33aee2a38a9` |
| docs/TAGGED_UNIONS.md | `be7affc4e03e2d89e9e2d26dd73223b400213683aa9afce0a553e8cd640bb099` |
| .kiro/steering/tech.md | `a0f279428bb88ef6e0482dbef4dfec9ea34e742e09a50861bddff302d61c0236` |
| task-5.1-docs.py | `e7660b983faa988a41b549e18efb7e110b374d759d7b356a7516a631bc09fe5c` |
| 抽出ownership.cyt | `cdb48c88bf5e1a87c74f3c06137b4a4da3d84d5979a8c08cc6c5c6992e945576` |
| 抽出nested.cyt | `01f35ea1f6c86f71add109820df25b80e7cfc495f6e9955939884c61489f8cf9` |
| 抽出dynamic_move.cyt | `b3c9111dc2f6f6c9d0effcb8a8315e335cb476acf430e31511c825d346d70259` |
| 抽出observe.c | `7136b09e771795e4136d6997f58d309db914943184c19f5b60c71e4cab2ed4dc` |

## 引渡しと制限

今回見つかったerrdefer関連の現行文書と実装の不一致2件は訂正した。過去の検証記録・承認済み仕様は履歴として維持した。

掲載例の検証は、feature全体の検証・正式承認・merge・releaseを意味しない。trapなどの専用境界試験はTask 5.2、全体照合と標準 `run_compact.ps1` はTask 5.3の担当へ残す。OSのない実機の起動は試していない。独立レビュー・TaskのVERIFIED判定・完了チェック欄の更新は親担当に委ねる。

## 完了確認

独立レビューは APPROVED。両 profile の実行12件と拒否4件、期待値の負対照、現行ファイルと抽出例のハッシュを確認した。担当者が掲載手順を PowerShell 7.6.9 と GCC で実行した結果、成功・失敗・別の値での成功の順に返却値は 7、−9、42、close 回数は 1、1、0 だった。Windows PowerShell 5.1 で同じリダイレクトを使うと生成 C が UTF-16 になり、GCC が拒否することも確認した。Task 5.1 を VERIFIED とした。
