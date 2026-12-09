# タスク1：既存入力の比較基準

## 対象と契約

対象checkoutは `spec/nonescaping-closures` の `574e026a6a4762c24398a51cee26b8d906623103`。要件 `f07a6f73`、設計 `782b3b15`、タスク `01b5d6b6` の仮承認を確認した。要件2.6、4.2、設計「要件と検証」「エラー処理と実装の検証」、tasks.mdのタスク1だけを対象とする。承認状態とタスクのチェック欄は変更していない。

Task Brief：無名関数を含まない既存入力に、固定開始版と明示した候補版を同じ相対argv・入力・cwd・プロファイルで実行する。終了値、生成C、診断stdout、raw stderrを一致させる。比較結果のコピーを変更すると実際の再照合入口が失敗することを確認し、入力・実行ファイル・コマンド・結果を保存する。

コンパイラの動作変更はないため、実装前REDは対象外。保存した実物の観測を変更する負対照で比較器の拒否動作を検証した。

## 実装

- [compat.py](../../../../tests/nonescaping_closures/compat.py) は既存の `tests/match_patterns/compat.py` から入力検証、baseline採取、raw観測の保存・読込、バイト比較を再利用する。他機能のrunnerと `src/` は変更していない。
- 開始版は `15de0ddb55024b60f6fa8f13e2ad9bba2ae5bd20`。この版の既存inventoryを `git show` で取得し、[追加inventory](../../../../tests/nonescaping_closures/compat/inventory.json) に固定したSHA-256で照合する。既存inventoryの `expected_changes` は以前の開始版との比較例外なので適用せず、全入力の観測を今回の開始版で採り直す。
- 入力は合計363ファイル、318プログラム、2プロファイル、636ケース。既存inventoryの348ファイル・304プログラムに、読み取り専用配列の互換6入力、slice runtimeとそのimport先、今回の7入力を加えた。supportファイルは独立したプログラムとして数えない。
- 入力は固定ハッシュを検証してLF内容を同じ `inputs/` に展開する。新規fixtureもLFとCRLF双方のハッシュを固定し、`core.autocrlf=true` の再checkoutに対応する。開始版・候補版ともその通常パスをcwdとし、同一の相対ファイル名と `--freestanding` の有無だけを渡す。Windowsのextended pathはログのファイル操作だけに使う。
- 開始版の実体は必須の `--trusted-start-sha256` で照合する。今回のWindowsバイナリのハッシュを他環境に強制しない。他環境では固定開始版から信頼できる手順でビルドした実体のハッシュを明示する。
- 各実行は新しいrunディレクトリに開始版の全観測を採取する。終了時に入力・実行ファイル・runner・helper・inventoryの不変性を検査する。`check` は固定inventoryの全ケースとの完全一致を要求し、空の一覧や片方のprofile欠落を拒否する。

今回追加した7入力の開始版での実測は、両プロファイルとも次のとおり。

| 入力 | 終了値 | 確認する境界 |
|---|---:|---|
| `direct_call.cyt` | 0 | 通常関数の直接呼び出し |
| `shadowed_function.cyt` | 1 | 同名localが隠した関数名の呼び出しを拒否 |
| `function_value.cyt` | 1 | 通常関数名を値として使うことを拒否 |
| `borrow_siblings.cyt` | 0 | `run(x, &mut x)` を受理 |
| `borrow_nested.cyt` | 1 | `run(x, change(&mut x))` を借用競合として拒否 |
| `slice_read.cyt` | 0 | 読み取り専用スライスの作成・転送・要素読取 |
| `slice_write.cyt` | 1 | 読み取り専用スライスへの代入を拒否 |

## 実行ファイルと環境

| 対象 | SHA-256 |
|---|---|
| 開始版 `../wt-readonly-array-slices/target/debug/cytlusc.exe` | `517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5` |
| 候補版 `target/debug/cytlusc.exe` | `8481b001e14a57d6ecdd8cecbf6e8a1bebac87b3449bf3eb39d25cbaa7ee7f78` |
| 最終runner | `6cf2541969a5dbe7b4ef07d98f0faf12afeafb5abe9dba79c9a7fe1cdf7eeb49` |
| 再利用helper | `2eb66906795d1b55fcdc86badb61162826688fa8ca4fcdddbe5bc87bfb22a985` |
| 追加inventory | `afae4de160f5bc1dd3978a452c8c09e1289a13341c454d83510383741dda1acb` |

Windows、Python 3.14.9、rustc 1.100.0、cargo 1.100.0、Git 2.56.1.windows.1、cccc 1.8.0で実行した。開始版checkoutのHEADとclean状態、実体ハッシュを今回確認した。Gitの所有者チェックにはコマンド単位の `-c safe.directory=...` を使い、global設定は変更していない。

候補版は親がこのcheckoutで `cargo build --locked --offline` を実行して独立ビルドしたもの。親が保存した `../closure-parser-baseline-574e026/build-provenance.json` と同ディレクトリの `cargo-build.*`、`source-diff.*`、`head.*` を読み、exit 0、開始版からの `src`・Cargo.toml・Cargo.lock差分なし、候補実体ハッシュとの一致を確認した。保存されたビルドログは同じコマンドを再実行したfresh結果で、最初の実ビルドは親の対話ログにある。

## 検証結果

再現コマンド。`<新規run>` は存在しないディレクトリを指定する。開始版同士の確認では候補引数にも開始版の絶対パスを渡す。

```powershell
python -X utf8 -B tests/nonescaping_closures/compat.py run `
  <開始版の絶対パス> <候補版の絶対パス> <新規run> `
  --trusted-start-sha256 517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5 `
  --negative-controls
python -X utf8 -B tests/nonescaping_closures/compat.py check <run>
```

| 実行 | ログ | 結果 |
|---|---|---|
| 開始版同士、負対照を含む | `target/nc1-a/` | 636一致、負対照3/3検出、復元後636一致、exit 0 |
| 独立ビルド候補版との比較 | `target/nc1-b/` | 636一致、負対照3/3検出、復元後636一致、exit 0 |
| 最終runnerで独立候補版を再実行 | `target/nc1-c/` | 636一致、負対照3/3検出、復元後636一致、exit 0 |
| 最終runnerで開始版同士を再実行 | `target/nc1-d/` | 636一致、exit 0 |
| 最終inventoryで独立候補版を再実行 | `target/nc1-e/` | 636一致、負対照3/3検出、復元後636一致、exit 0 |
| 最終inventoryで開始版同士を再実行 | `target/nc1-f/` | 636一致、exit 0 |

全実行とも566受理ケース・70拒否ケースで、各profileでは283受理プログラム・35拒否プログラム。全summaryの観測ハッシュが一致する。`nc1-a` と `nc1-b` の後にrunner等の実行中変更を検出するガードを追加し、`nc1-d` の後に新規fixtureのCRLFハッシュを追加した。最終runnerと最終inventoryの組み合わせを `nc1-e` と `nc1-f` で検証した。

各runの `identity.json` に全入力ハッシュ・実体ハッシュ・版、`commands.json` に実際の呼び出し・cwd・全相対入力・profile別argvを保存した。`baseline/<generation>/` と `current/` の全ケースに `exit.txt`、`generated.c`、`stdout.log`、`stderr.log` がある。stdoutとstderrはバイト列のまま保存・比較し、診断を正規化しない。`plan.json` と `summary.json` から再照合できる。

負対照は `current/` 内の実物を1箇所ずつ変更し、通常の `compat.py check <run>` を別プロセスで実行した。生成Cへの追記は `generated C differs`、拒否診断への追記は `diagnostics differ`、終了値ファイルの破損は `corrupt compatibility observation` として、いずれもexit 1になった。元のバイトをfinallyで復元し、全件の再照合を通した。変更前後のハッシュ・コマンド・終了値とrawログは各runの `negative-controls/` に保存した。

追加の境界検査では、空のcase一覧、片profile欠落、誤った開始版ハッシュがすべてexit 1になった。誤ハッシュ時はrunディレクトリも作成されなかった。新規7fixtureのCRLFコピーを実際の入力検証・展開処理に渡し、すべて元のLF内容と同じバイト列になることも確認した。WindowsのドライブパスとUNCパスのstorage変換往復をローカルの文字列で確認した。UNC共有へのアクセスと別OSでの実行は行っていない。

コマンドごとのrawログ・argv・cwd・exitは `target/nc1-evidence/`。`start-self.*`、`independent.*`、`rerun.*`、`final-start-self.*`、`final-independent.*`、`final-self.*` が上記6実行に対応し、`boundary-controls.command.json` が追加境界検査に対応する。

`cccc --no-cache --table tests/nonescaping_closures/compat.py` と同対象のJSON出力はexit 0。対象1ファイル、10関数、parse_error_count 0。最大は `compare` の認知的複雑度16・循環的複雑度14。新規ファイルなので変更前値はない。`.cyt` fixtureはccccの対応言語ではなく未計測。`git diff --check` と追加全ファイルの末尾空白検査も通過した。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: タスク1の既存入力比較基準と実物による負対照を実装・検証した。
- EVIDENCE: 上記636ケースの開始版同士・独立候補版比較、再実行、負対照、全観測ログ、ハッシュ、cccc、差分確認。
- GAPS: 別OS実行と実UNC共有での実行は未確認。タスク2以降の新構文・意味論・C生成は対象外。
- NOTES: 標準14群、fmt、Clippyはコンパイラ本体を変更していないため今回重複実行していない。FEATURE_GOと正式承認は主張しない。対象文書と既存コードの食い違いは見つからなかった。
