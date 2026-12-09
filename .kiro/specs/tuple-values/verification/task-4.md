# タプル値 Task 4 検証記録

## 対象と完了条件

2026-11-24、Task 1〜3を含む `f4d16855c37ebb518ac7825774f30c6ddf5dbc04` を実装の対象版とし、公開文書だけを更新した。開始時の作業ツリーはクリーンで、Task 4基準 `task4-base.json` と空の差分を保存済み。以降の検証原本・再現用スクリプトのパスは、リポジトリルートから見た `target/tuple-values-baseline/` を起点とする相対パスで記す。このディレクトリはGit管理対象外のため、別のクローンには含まれない。

[要件](../requirements.md)の1.1、1.2、2.1、2.2、2.3、3.1、3.2と、[設計](../design.md)の「範囲と境界」「構文・型・Cの間の契約」1〜4、「要件と検証」を対象とする。通常関数での2要素以上の型・構築・位置読み出し、型不一致と範囲外の診断を公開仕様に記載し、掲載例そのもののCLI変換・C99ビルド・終了値42を確認することを完了条件とした。

変更は[言語仕様](../../../../docs/LANGUAGE_SPEC.md#タプル値)、[タグ付きunionガイドの提供範囲](../../../../docs/TAGGED_UNIONS.md#提供範囲と検証)、本記録に限る。ガイドの「汎用関数とtuple型は未提供」という記述は既存実装と食い違っていたため、各案内へのリンクに置き換えた。履歴文書や承認済み要件・設計は変更していない。REDはN/A。Task 4自体は文書変更で、振る舞いを追加しない。

## 公開例と通常CLI

言語仕様の `fn reading() -> (i32, bool)` を含むコードブロックは、要件冒頭の完全なプログラムと一致する。検証スクリプトは言語仕様からこのブロックを直接抽出する。期待終了値42はCytlusソースの `return (42, true)` と条件分岐から定め、生成Cからは作らない。

```text
python target/tuple-values-baseline/run_gate.py published-cli python target/tuple-values-baseline/verify_cli.py target/debug/cytlusc.exe
```

終了コード0。hosted/freestandingの各CLI出力をGCC・Clangの `-std=c99 -pedantic-errors -O2` でビルドし、合計50コマンド・20実行が成功した。freestandingの停止ハンドラーと観測用関数は外部Cハーネスで提供した。各実行のstderrは空である。

| プログラム | ソースから決めた期待値 | 結果 |
|---|---|---|
| 公開 `reading()` 例 | 終了値42、stdoutなし | 4構成すべて一致 |
| 先の要素が読む変数を後続要素が更新 | 要素は4・3・8、終了値17 | 4構成すべて一致 |
| 副作用を持つ3要素 | stdout `123`、終了値3 | 4構成すべて一致 |
| 束縛しない構築式 | stdout `42`、終了値0 | 4構成すべて一致 |
| 2番目の要素で停止 | stdout `12`、終了値73、3番目は未評価 | 4構成すべて一致 |

実行ログ `published-cli.log`、終了コード `published-cli.exit`、全コマンド・終了値・出力ハッシュ `verification/commands.json`、抽出と実行のスクリプト `verify_cli.py` を根拠とする。生成したCytlus・C・ハーネス・各コンパイラの出力も `verification/<case>-<profile>/` に保存した。別途Pythonの直接検査で公開例の一意性・要件との完全一致、記録中の5つの参照先、UTF-8とガイドの参照先を確認し、終了コード0。`git diff --check -- docs/LANGUAGE_SPEC.md docs/TAGGED_UNIONS.md` も終了コード0。

## 要件別の診断と回帰

| 要件 | 確認した境界 | 根拠 |
|---|---|---|
| 1.1、1.2 | 要素順・個数・型の一致、通常関数の受け渡し、空・1要素型の拒否 | `tests/tuple_values.rs` の `structural_tuple_annotations_share_a_c_type_and_copy_values`、`tuple_type_identity_includes_order_arity_and_each_element`、`empty_single_and_trailing_tuple_type_elements_are_rejected` |
| 2.1、2.2 | 期待型と推論、型・個数不一致、左から右へ各1回の評価、先行値の確定、途中停止、単独の構築式のC定義 | 同ファイルの `tuple_literals_construct_with_context_and_inference`、`tuple_literal_type_and_arity_mismatches_are_diagnosed`、`tuple_literal_operands_run_once_in_source_order_and_stop_before_later_operands`、`unbound_standalone_tuple_literals_have_executable_c_definitions` と上記CLI実行 |
| 2.3 | 括弧式と引数リストの維持、空・1要素式の拒否 | `tuple_literal_preserves_grouping_and_call_lists_and_rejects_missing_elements` |
| 3.1、3.2 | 各位置の型と値、末尾・上限ちょうど・巨大番号、診断位置とC出力なし、小数・名前付きメンバー・範囲・モジュールの維持 | `tuple_positions_read_bound_values_with_the_original_element_types`、`tuple_positions_diagnose_the_exact_index_without_integer_overflow`、`tuple_position_rejections_emit_no_partial_c_on_the_cli`、`tuple_positions_preserve_decimal_named_members_ranges_and_modules` |

公開した制限のうちUnit・参照・move値の格納とC ABIは、同ファイルの `tuple_element_validation_rejects_unit_references_and_move_values`、`tuple_c_abi_and_reference_storage_are_diagnosed_before_emission` で拒否を確認している。要素への書き込み・借用、分割宣言は下記CLI検証にも含む。保証範囲を広げる目的で入れ子の連続読み出し、所有権・ジェネリクスの追加の組み合わせを認定していない。分割代入も提供範囲に加えていない。

```text
python target/tuple-values-baseline/run_gate.py rejected-cli-final python target/tuple-values-baseline/verify_rejections.py target/debug/cytlusc.exe
```

終了コード0。13種類を両プロファイルで実行し、全26件でCLI終了値1・`error:` 診断・C出力0バイトを確認した。空・1要素の型と値、要素順・個数・明示型の不一致、範囲外・巨大番号、タプル以外、要素書き込み・借用、分割宣言を含む。範囲外と巨大番号はソース位置も照合した。ログ `rejected-cli-final.log`、個別結果 `verification/rejections/results.json`、各 `*.stderr` を保存済み。この検証は親エージェントの実測を再利用し、文書変更後に重複実行していない。

## 既存入力・静的検査・レビュー

以下は同じ実装に対する親エージェントの検証結果を再利用した。

| コマンド | 終了コード・結果 | 証拠 |
|---|---|---|
| `python target/tuple-values-baseline/compare_cli.py final target/debug/cytlusc.exe` | 0。既存122入力×両プロファイルの244回で、終了値・生成CのSHA-256・stderrのSHA-256が実装前と一致 | ログ `final-compat.log`、基準 `compat-baseline.json`、最終 `compat-final.json` |
| `cargo fmt -- --check` | 0 | ログ `final-fmt.log` |
| `cargo clippy --all-targets -- -D warnings` | 0 | ログ `task3-clippy.log` |
| `python target/tuple-values-baseline/task_complexity.py final-cccc 20d7a49` | 0。内部で変更Rustに `cccc --no-cache` と `cccc --no-cache --table` を実行。28ファイル、2716関数、解析エラー0 | JSON `final-cccc.json`、表 `final-cccc.table` |

ccccの最終対象内では、認知的複雑度の最大は `src/semantic/typing.rs` の `finalize` で60、循環的複雑度の最大は `src/codegen.rs` の `render_expression_without_ordered_values` で48。機能に伴う変更では `type_member_access` が認知的/循環的複雑度4/4から9/7となり、追加した `type_tuple_literal` は9/9。実装前の全96ファイルの集計と最終変更28ファイルの集計は対象が異なるため、集計値の単純な増減比較には使わない。文書のみのTask 4には対応言語の解析対象がない。

Task 1〜3の独立レビューはすべてAPPROVEDで、[承認状態](../spec.json)には対象差分のSHA-256を記録済み。対象コミットはTask 1が `00bba2f`、Task 2が `b6f5168`、Task 3が `f4d1685`。Task 2のレビューで見つかった、束縛しないタプル構築式のC型定義欠落は修正済みで、単一ファイル・モジュール・通常CLIから生成Cのビルドと実行を確認した。

| タスク | REDの保存先 | 最終GREEN |
|---|---|---|
| 1 | 型の未対応 `task1/red.log`、終了値101 | 14件成功 `task1/green.log`、終了値0 |
| 2 | 構築式の未対応 `task2/red.stdout.log`、終了値101。C型定義欠落のREDは `task2/repair-red.stdout.log` | 修正後24件成功 `task2/repair-green.stdout.log`、終了値0 |
| 3 | 位置読み出しの未対応 `task3/red.stdout.log`、終了値101。巨大番号の修飾名 `task3/boundary-red.stdout.log`もREDを保存 | 32件成功 `task3/green.stdout.log`、終了値0 |

各GREENは `cargo test --test tuple_values`。Task 2の修正REDは `cargo test --test tuple_values unbound_standalone`。既存ログを保持し、期待動作を緩めて成功扱いにはしていない。

## 統合検証

通常関数の戻り値をローカルで受け取り、位置指定で取り出す公開例が、型解決・Cの型定義・評価・読み出しを通して動作した。モジュールをまたぐ同形の型と、宣言に現れない構築式の型定義は専用テストで確認した。設計にある構文解析・型検査・評価計画・C生成の順序を保ち、外部依存の追加はない。変更したRust全28ファイルで未完了マーカーは0件。資格情報の検索に一致したのは構文トークンの束縛と比較だけだった。

WindowsのPowerShell 7.7.0で `pwsh -NoProfile -File tests/run_compact.ps1` を実行し、全14群が終了コード0で成功した。失敗・スキップは0件。集計は `compact.log`、全体終了コードは `compact.exit`、各群の標準出力・標準エラーの原本はリポジトリルートの `target/test-logs/20261123T234119921Z-7e3cf33d8c794ee3931e93aeabfdf986/` にある。

| テスト群 | 成功件数 |
|---|---:|
| Rust | 1,699 |
| スナップショット | 122 |
| 算術 | 9,564 |
| GCC・Clangの生成C実行（通常と `-O2`） | 4群 × 122 |
| GCC・ClangのC23実行 | 2群 × 1 |
| 出力契約 | 1 |
| 評価順序の契約・実行 | 140・4 |
| 浮動小数点・リリース判定境界 | 18・47 |

要件7項目の検証結果と独立レビューに基づくローカル統合判定は [spec.json](../spec.json) の `implementation` に記録する。仕様の正式承認は利用者が後日行う。
