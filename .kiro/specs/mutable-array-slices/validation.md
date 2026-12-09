# 可変スライス引数の検証

2026-11-29、`d94e692` の独立レビューでローカルの `FEATURE_GO` を確認した。全5タスクが完了し、型解決・借用・評価順・生成C・利用文書を4節16項目の要件と照合した。標準検証の再実行と全規格の評価順・参照引数の記録を含め、未解決の阻害事項は0件。この判定の追記はコンパイラと検証器の内容に影響しない。

開始版は `a1b14d2`、C生成を接続した版は `8500bbf`。この二つを Windows x64 でビルドし、終了コード・診断・生成Cと、生成Cを実行した結果を比較した。要件・設計・タスクの仮承認版は `spec.json` に記録した。正式承認は保留中。

## 16項目の確認

| 要件 | 実装で確認した契約 | 検証箇所 |
| --- | --- | --- |
| 1.1 | 通常関数は具体型の `&mut [T]` を受理する。タプル・配列・具体化した構造体を含む。型引数に依存する要素には宣言位置で診断を出す | `concrete_slice_resolution_preserves_access_for_complete_elements`、`mutable_slice_eligibility_and_readonly_restrictions_are_not_weakened`。タプル全体、文字列要素、`Box<str>` のフィールドの更新を両プロファイルで実行 |
| 1.2 | 可変ローカル、固定長可変参照の参照先、フィールド、入れ子の要素を元の配列の先頭アドレスと長さで渡す | `sensor-mutable.cyt` の長さ4・8、`lowering.cyt` の `from_fixed`・`update`。生成Cで配列の記憶域を直接参照 |
| 1.3 | 値渡し・共有借用・不変な場所・一時値・文字列・要素型違いを診断する | `mutable_slice_eligibility_and_readonly_restrictions_are_not_weakened`、`tests/readonly_array_slices.rs`、両プロファイルのCLI拒否例 |
| 1.4 | 同じ権限で転送する場合は記述子をそのまま渡す。可変から共有へ貸す場合は元のアドレスと長さで共有型を作る。呼び出し後は再度更新できる | `lowering.cyt` の `relay`・`forward`、`forwarded_slice_before_propagation_has_typed_descriptor_storage` |
| 2.1 | `xs.len` は呼び出し元から渡された実際の要素数を `i64` で返す | `mutable_slice_bodies_check_raw_source_before_evaluation_planning`、長さ4・8それぞれの全要素の補正 |
| 2.2 | 要素、構造体のフィールド、入れ子の配列への単純・複合代入が元の場所に反映される | `lowering.cyt` の `update`・`nested`、センサーのコピー保持 |
| 2.3 | `&xs[i]` と `&mut xs[i]` は境界検査後の要素を貸す | 本体の借用テスト、`lowering.cyt` の `bump`、境界実行例 |
| 2.4 | 本体と長さの再代入、長さの借用、本体の保存・捕捉・返却・値渡しを拒否する | `mutable_slice_body_errors_are_reported_at_the_invalid_use` と署名・捕捉の拒否例 |
| 3.1 | 元の配列全体とその要素を競合して貸すと、後の引数を診断する。別の配列、および呼び出し後の再利用は受理する | `mutable_slice_loans_keep_existing_exclusivity_rules` の競合・逆順・同じ配列の二重借用・独立した配列、言語仕様の拒否例 |
| 3.2 | 不適切な添字型と負の整数定数式をコンパイル時に診断する | 可変スライス本体の `bool`・負定数テスト、CLI診断 |
| 3.3 | 符号付き負数、長さと等しい添字、最大の `u64` は読み・書き・要素借用前に停止する。最後の有効要素にはアクセスできる | 境界テストの実行値・終了コード。スライスの境界には呼び出しごとの長さを使用 |
| 3.4 | 元配列の選択と添字を各1回評価する。境界検査に失敗すると右辺・後続引数・呼び出し先へ進まない | 境界テストのトレース、`lowering.cyt` の `123456789`、後続引数の `?` による途中返却 |
| 4.1 | 読み取り専用スライス・固定長可変参照・配列の値渡しで従来の意味を保つ | 開始版とのCLIバイト比較、読み取り専用スライスの68実行、固定長対照と拒否例 |
| 4.2 | 外部C・export・定数関数・無名関数では可変スライス引数を拒否する | `mutable_slice_eligibility_and_readonly_restrictions_are_not_weakened`、外部C署名のCLI拒否例 |
| 4.3 | hosted と freestanding の有効アクセスで同じ結果を返す。範囲外ではそれぞれ abort と `cytlus_trap_handler` を観測する | GCC・Clangによる実行。freestandingの生成Cは `-ffreestanding -fno-builtin` でオブジェクト化し、観測用のホストプログラムとリンク |
| 4.4 | 利用文書から4要素の更新、8要素のコピーと元データの保持、借用競合の入力を抽出する | 掲載例の生成C実行、拒否例の診断と位置の照合 |

## 実行結果

- **センサーと途中返却**　`tests/mutable_array_slices/runtime.py` で開始版と実装版を比較し、48回のC実行が成功。4要素・8要素のコピー・元の8要素の期待値を個別に変えると、それぞれ終了コード1・2・3を観測した。
- **境界と評価順**　GCC・Clang、C99/C11/C17/C23、`-O0`/`-O2`、hosted/freestanding の32構成で832回成功。配列を選ぶ2段の添字、スライスの添字、右辺、後続引数を区別して観測した。定数添字 `2` は長さ2で停止し、長さ3では3番目の値を返した。
- **言語仕様の例**　文書から抽出した例で18回変換、16回C実行。5つの拒否例はそれぞれの診断文・位置・空のC出力を両プロファイルで確認した。従来の読み取り専用スライスの文書例8実行と専用ランナー68実行も成功。
- **旧版との互換性**　`tests/postfix_propagation/compat.py --postfix-stage stable` の508組（受理470・拒否38）で終了コード・生成C・診断がバイト単位で一致した。読み取り専用スライス・固定長参照などの15入力も両プロファイルで開始版の保存結果と一致した。可変宣言の受理に変わる `sensor-mutable.cyt` は、開始版が拒否し、実装版で全要素が期待値どおりになることを別途確認した。
- **独立した対照**　副作用付き実引数と後続引数の `?` を含むプログラムで16回、借用のCLI受理・拒否を34件確認。未使用モジュール関数の除去は、可変スライスを使う未使用関数を加えた場合に生成Cが空モジュール版と完全一致し、同じ関数を呼ぶと出力が変わることを両プロファイルで確認した。

## 標準検証

2026-11-29の `pwsh -NoProfile -File tests/run_compact.ps1` は16群のうち15群が成功し、終了コード1。評価順の `order` は4構成のうち1構成で失敗した。GCC・C11・`-O0` の `original/string-root-spin` が500ミリ秒でタイムアウトした際、期待する開始マーカー `@` の記録が空だった。

下位の `positive/record.json` にタイムアウトと空の出力が残り、上位のログには子プロセスの標準エラーをUTF-8として解読できなかったことも記録されている。同じ実行ファイル・引数・期限で6回確認し、すべてで `@` を記録した。開始版と実装版がこの入力に出力するCは、失敗時の35,545バイトと完全一致した。`pwsh -NoProfile -File tests/evaluation_order/run_matrix.ps1 -Standards c11` を元の条件で再実行すると、4構成すべて成功し、終了コード0。標準検証の全16群に成功の記録が揃った。初回にマーカーを取得できなかった原因は特定していない。

| 群 | 成功数 |
| --- | ---: |
| Rust | 2,456 |
| スナップショット | 124 |
| 算術 | 9,564 |
| GCC・ClangのE2E（各 `-O0`・`-O2`） | 各124 |
| GCC・ClangのC23 E2E | 各1 |
| contract / order-contract / order（再実行） | 1 / 142 / 4 |
| float / float-release | 18 / 55 |
| コンパイル時関数評価 / hostedの起動 | 32 / 58 |

初回の各群ログは `target/test-logs/20261129T033843963Z-d7304e0697b94c8194edde4d4e19e8cf/`。再実行は `target/test-logs/mutable-slice-final-order/`。コンパイラと標準テストの入力は同一で、境界専用テストと利用文書は別途最終版で実行した。

機能全体の確認として、評価順と参照引数の専用検証も順に実行した。評価順はC99/C11/C17/C23の全16構成、計2,208観測が成功した。参照引数は同じC規格でhosted・freestandingそれぞれ1,056観測が成功し、両ランナーの終了コードは0。追加でセンサー例と貸し直しの例を16ビット `int` のMSP430向けにClangでコンパイルし、4規格で計8個のオブジェクトを生成した。実行結果の確認にはWindowsホストを使用した。

## 実装の境界

`SliceTarget` で受け取った借用権限を、具体型・ジェネリック宣言・実体化後のシグネチャへ渡す。借用検査は元の場所と宛先の権限を記録する。順序付きの呼び出しと `?` の一時変数もこの宛先型を使う。可変から共有に貸す場合、C生成は名前付き引数のデータポインターと長さから共有用の構造体を作る。既存の評価順、境界の停止処理、到達可能性の規則を使用する。

## 再現とログ

開始版のCLIは独立した `a1b14d2` のcheckoutで `cargo build --locked --bin cytlusc` して用意する。次の例ではその実行ファイルのパスを `$baseline` に指定する。Linuxでは `.exe` を外す。

```powershell
cargo build --locked --bin cytlusc
$candidate = 'target/debug/cytlusc.exe'
python -B tests/mutable_array_slices/runtime.py $baseline target/test-logs/mutable-slice-comparison --candidate $candidate
python -B tests/mutable_array_slices/docs.py $candidate target/test-logs/mutable-slice-docs
python -B tests/mutable_array_slices/boundary.py $candidate target/test-logs/mutable-slice-bounds
python -B tests/postfix_propagation/compat.py $baseline $candidate --postfix-stage stable
pwsh -NoProfile -File tests/run_compact.ps1
pwsh -NoProfile -File tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23
pwsh -NoProfile -File tests/references/run_matrix.ps1
```

今回の専用検証で使用した実行ファイルのSHA-256は、開始版が `4fffa2e04fffc4aa9885e736f329941866db4bb70e83e4fccf5ffd4e64c9cad4`、実装版が `9d74a60f876a18cea93d3dc4e4ff53a2806b0463311276073d65c2d3c20d1fe1`。作業ツリーの `target/test-logs/` に次のログを保存した。

| 検証 | ログ |
| --- | --- |
| センサー・ジェネリック関数・途中返却 | `task4-sensor/run-pp7vilw8/` |
| 掲載例・境界 | `mutable-slice-task5-docs-final/run-_d75ffzt/`、`mutable-slice-task5-boundary-final/run-gu6f2a2d/` |
| 読み取り専用の文書例・実行 | `mutable-slice-task5-readonly-docs/`、`mutable-final-readonly-runtime/` |
| 既存入力 | `postfix-propagation/task-1/20261129T033809790691Z/`、`mutable-slice-task2-compat/task4-results.json` |
| 追加の型・借用・到達可能性 | `task4/aggregates-cli/`、`mutable-feature-positions/`、`task4/reachability-cli/` |
| 複雑度 | `mutable-feature-audit/run-p9vxtdc6/` |
| 全規格の評価順・参照引数 | `mutable-slice-order-all/`、`references/20261129T041844099Z-38892/` |
| 16ビットターゲットへのコンパイル | `mutable-slice-msp430/report.json` |

`cargo fmt --all -- --check` と `cargo clippy --locked --all-targets -- -D warnings` は終了コード0。変更したRust・C・Pythonを `cccc 1.8.0 --no-cache` で計測し、開始版23ファイル・2,555関数、実装版29ファイル・2,592関数で解析エラーはともに0だった。認知的複雑度の最大値は両版とも `analyze_statements` の69、循環的複雑度の最大値は `render_expression_without_ordered_values` の61。追加した境界検証器の `check` は認知26・循環15。Cytlus入力とMarkdown・YAMLはこの計測の対象外。
