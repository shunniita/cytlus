# タプルの分割宣言 Task 4 検証記録

## 対象と判定範囲

2026-11-24、Task 3のコミット `7b06d7957336e2f3f44f3ca930128fd15576d717` を基準に、[言語仕様書](../../../../docs/LANGUAGE_SPEC.md#タプルの分割宣言)へ使い方を追記した。Task 4開始時は変更・未追跡ファイルともになく、除外なしの記録は `target/tuple-let-baseline/task4-base.json` と `task4-base.patch` にある。空差分のSHA-256は `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`。

[要件](../requirements.md)1.1、1.2、1.3、2.1、2.2、2.3と、[設計](../design.md)の「構文・意味解析・生成Cの契約」1〜4、「受け入れ検証」を対象とする。公開例は要件冒頭のコードをそのまま掲載し、既存のタプル値の説明からリンクした。文書のみの変更なのでTask 4のREDは不要。コンパイラの動作を変更せず、掲載した例を通常CLIから実行して確認する。

要件・設計・タスクの仮承認は各文書のハッシュに対応している。ローカル統合判定は [spec.json](../spec.json) の `implementation` に記録し、正式な人手承認は後日行う。

## 今回実行した公開例の検証

実行コマンドは次のとおり。1回実行し、終了コード0だった。

```text
python target/tuple-let-baseline/run_gate.py examples python target/tuple-let-baseline/examples.py target/debug/cytlusc.exe
```

対象バイナリのSHA-256は `b24d3f0c885036b10d55697e3befb5d728dab86a9586b031102080bd98880d92`。スクリプトは言語仕様書から公開コードを抽出し、要件冒頭のコードと一致することも検査した。期待値はCytlusソースと外部関数の観測仕様から決め、生成Cから作っていない。

| 入力 | 期待する標準出力 | 期待する終了値 | 実測 |
|---|---|---|---|
| 言語仕様書の `reading()` の完全プログラム | 空 | 42 | 全4構成で一致 |
| `tick()` が `R` を出力して5を返し、`(tick(), true, 8)` を分割して第1・第3要素を加算 | `R` | 13 | 全4構成で一致 |
| 右辺の `stop()` が `S` を出力して終了し、後続文の `after()` は `X` を出力する構成 | `S` | 73 | 全4構成で一致、`X` なし |

3入力をhosted/freestandingでCへ変換し、それぞれGCC・Clangの `-std=c99 -pedantic-errors -O2` でビルド・実行した。30コマンド中、CLI生成6回、Cビルド12回、生成C実行12回。すべて期待値に一致し、標準エラーは空だった。freestanding生成Cは、停止ハンドラを補うCハーネスとともにWindows上で実行した。

完全なコマンド・終了値・出力のハッシュは `target/tuple-let-baseline/verification/commands.json`、各入力・生成C・ハーネス・出力は同ディレクトリ配下の `published-*`、`once-*`、`stop-*` にある。ゲートの記録は `target/tuple-let-baseline/examples.command.txt`、`examples.log`、`examples.exit`。

## 要件6項目と既存証拠の対応

Task 1〜3の実行ログを再利用した。ここに挙げる既存検証はTask 4担当による再実行ではない。[通常入口の統合テスト](../../../../tests/tuple_let_bindings.rs)と公開例を併せて判断する。

| 要件 | 確認内容と証拠 |
|---|---|
| 1.1 | 公開例の終了値42。統合テストで3要素の型と順序、名前付きcopy値・配列、汎用関数の具体化、import先の戻り値、複数宣言とユーザー名の衝突を確認。`task3-green.*` は15テスト成功。 |
| 1.2 | 今回の `once` は出力 `R` と終了値13を独立に検査。`stop` は出力 `S` と終了値73、後続出力なしを検査。統合テストでは右辺の後続要素の停止と配列境界検査も確認。 |
| 1.3 | 統合テストで各名の再代入、初期化前の自己参照・後方名参照、外側名がある自己参照、ブロック外参照、独立した内側宣言、借用・moveの既存規則を確認。`context-final.*` はdefer内の分割、ループ内の分割、内側の名前隠蔽の実行を確認。 |
| 2.1 | 非タプル、要素数の過不足、右辺の型エラーを拒否。`task3-green.*` と `rejected.*`。 |
| 2.2 | 同一左辺・同一ブロックの重複、予約名、先行deferとの衝突を拒否。`task1-test.*`、`task3-green.*` と `rejected.*`。 |
| 2.3 | 空・1名、末尾カンマ、入れ子、型注釈、各種mut、読み捨てを拒否。通常の `let _` とC形式for初期化節は既存動作を維持。`task3-green.*`、`rejected.*`、`compare-final.*`。 |

`target/tuple-let-baseline/rejected.command.txt` の `python target/tuple-let-baseline/rejections.py target/debug/cytlusc.exe` はゲート終了コード0。20拒否入力を2プロファイルで検査した40件すべてがコンパイラ終了値1、診断あり、C出力なしだった。各入力と結果は `target/tuple-let-baseline/rejections/`、集計は `results.json` にある。

`target/tuple-let-baseline/context-final.command.txt` の `python target/tuple-let-baseline/context_cases.py target/debug/cytlusc.exe final` はゲート終了コード0。GCC C99/O2で、deferの終了値37・出力 `1 11 1 11 `、ループの終了値20、内側宣言の終了値13を確認した。旧来の単一名宣言で同じ処理を書いた比較対象の結果は `context-before.*` にある。この追加検証はhosted/GCCに限る。

## 先行タスク・互換性・静的検査

| 対象 | 再利用した記録と結果 |
|---|---|
| Task 1、`0eea17c` | 独立レビューAPPROVED。`task1-base.*` / `task1-review.*` が対象差分。`task1-test.*` の `cargo test --lib semantic::` は535成功。`task1-compat.*` は旧入力127件×2プロファイル一致。 |
| Task 2、`f14ba40` | 独立レビューAPPROVED。`task2-base.*` / `task2-review.*` が対象差分。`task2-red.*` は未実装の `TupleLet` を検出、`task2-green.*` はAST経由の11テスト成功。`task2-evaluation.*` は39成功、`task2-cnames.*` は75成功。タプル値・defer・move・参照・評価順の回帰は `task2-regressions.*` に保存。 |
| Task 3、`7b06d79` | 独立レビューAPPROVED。`task3-base.*` / `task3-review.*` が対象差分。`task3-red.*` は通常ソース入口で1成功・14失敗、`task3-green.*` は15成功。 |
| 最終互換性 | `compare-final.command.txt` の `python target/tuple-let-baseline/compare.py final target/debug/cytlusc.exe` は終了コード0。旧入力127件×hosted/freestandingの254件で、終了値と、生成C・診断それぞれのSHA-256が `compat-baseline.json` と一致。結果は `compat-final.json`。対象は既存E2E122件と単一名宣言など5件。 |
| Rust書式 | `task3-fmt.*` の `cargo fmt --all -- --check` は終了コード0。 |
| Rust lint | `task3-clippy.*` の `cargo clippy --all-targets -- -D warnings` は終了コード0。 |
| 複雑度 | cccc 1.8.0、`--no-cache` による変更Rust11ファイル・1632関数、解析エラー0。認知的複雑度最大53、循環的複雑度最大48。`parse_tuple_let_statement` は6/5、`finish_local_binding` は4/3、`tuple_binding_request` は0/1。左を認知的、右を循環的複雑度とする。記録は `final-cccc.json` / `final-cccc.table`。比較対象の旧版 `80d900f` は新規テストを除く既存10ファイル・1606関数・解析エラー0、認知的複雑度最大56、循環的複雑度最大48で、記録は `old-changed-cccc.*`。閾値による合否判定は行わない。 |

上表のログ名はすべて `target/tuple-let-baseline/` 配下。各タスクの `*.command.txt`、`*.log`、`*.exit` を実行コマンド・完全出力・終了コードとして保持している。Task 4ではRustを変更していないため、同じRust版の検査を再実行していない。

構文解析から、通常のローカル名登録、右辺の型と一時値、各束縛のC宣言までを、単一ファイルとimportを含む入力で確認した。新たな外部依存はない。変更したRustファイル11件に未完了マーカーはなく、資格情報候補の検索に該当した27箇所はいずれも構文トークンの代入・比較だった。実行原本を保存した `target/` はGit管理外である。

## 標準検証

WindowsのPowerShell 7.7.0で `pwsh -NoProfile -File tests/run_compact.ps1` を1回実行し、全14群が成功した。全体と各群の終了コードは0。失敗・スキップは0件だった。

| 群 | 成功件数 |
|---|---:|
| Rust | 1,714 |
| スナップショット | 122 |
| 算術 | 9,564 |
| GCC・Clangでの生成C実行（通常・`-O2`） | 4群 × 122 |
| GCC・ClangでのC23実行 | 2群 × 1 |
| 出力契約 | 1 |
| 評価順序の契約・実行 | 140・4 |
| 浮動小数点・リリース判定境界 | 18・47 |

全体のコマンド・出力・終了コードは `target/tuple-let-baseline/compact.{command.txt,log,exit}` に、各群の標準出力と標準エラーは `target/test-logs/20261124T040012654Z-19710d19dd634f44abf5ee30f74f7588/` に保存した。実行開始時のコンパイラ・テスト・Cargo設定621ファイルの内容を `standard-sources.json` に記録し、Task 3のコミット `7b06d79` と一致することを照合した。
