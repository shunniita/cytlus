# Task 2.2実装・検証記録

対象は `result-errdefer` のTask 2.2のみ。作業worktreeは `target/wt-result-errdefer`、開始HEADは `df443267cea23b11263c7df745832e17ede78e6f`。開始時の追跡差分は空だった。Task 2.1 VERIFIEDと、spec.jsonに記録されたrequirements・design・tasksの仮承認を前提とする。本記録は実装担当のレビュー引渡しであり、TaskのVERIFIED判定・正式承認・feature全体の完了を更新しない。

## Task Brief

| 対象 | 受入条件 |
|---|---|
| 要件1.1 | 通常関数と未使用の汎用宣言で、同梱Resultを直接返す本体の登録を意味解析できる。T/EがOpaqueParameterでも外側の宣言で識別する。 |
| 要件1.2 | ローカルstd、同形の利用者enum、Option、Resultを内包する型、その他の非Result型、生の型仮引数、由来なしの公開入口を登録位置で拒否する。 |
| 要件1.1・設計「構文と意味解析」 | 解決済みのEnumIdとOk/ErrのVariantIdを関数別の既存意味情報へ保持する。同一Spanを持つ異なる具体化の事実を混同しない。 |
| 要件4.2 | 予約語を使わない既存入力の終了値・診断・生成Cを維持する。 |

所有検査とC生成は後続Taskの範囲とし、通常入口の有効なerrdeferも、本体の型検査後に既存の暫定診断で停止する。

## 原因と実装

開始時の `analyze_defer` は登録場所と入れ子を検査していたが、関数の戻り型の由来を調べていなかった。そのためi32を返す関数も、標準Resultを返す関数と同じC生成の暫定診断へ進んでいた。

`src/semantic.rs` の `ResolvedGlobals::standard_result` は、戻り型の外側がEnumであることを確認し、ConcreteOriginの宣言IDから宣言モジュールと宣言名Resultを取得する。loaderが保証した `CheckedOperations.standard_module` と一致する場合だけ、具体EnumSchemaからOk/ErrのVariantIdを読む。IDの数値や具体型の表示名は決め打ちしない。ローカルstdが同梱ソースとバイト同一でもloader由来がないため拒否する。

`analyze_body_group` はこの事実を本体ごとに一回解決し、BodyOutputs経由で登録時の検査に使う。同じ値をAnalyzedBodiesとSemanticModelの `Vec<(FunctionId, StandardResult)>` に保存する。Result以外の関数ごとに空のメタデータを作らない。既存のgeneric宣言検査と具体本体検査は、この共通の本体解析をそのまま通る。

`src/types.rs` のStandardResultはEnumIdと2個のVariantIdを持つ。既存のConstructorSiteと同様に解決済み情報を表す型として公開し、 `ValidatedProgram::standard_result_of_id` から取得できる。取得先は既存のFunctionId別SemanticModelで選ぶ。Spanだけを使う新しい表やwrapperは追加していない。

未使用の汎用宣言の情報は宣言検査のAnalyzedBodiesに保存される。既存設計どおり、未具体化宣言に生成対象の具体本体は作らない。具体化された関数の情報は既存の本体別SemanticModelを経由してValidatedProgramへ渡る。

`modules.rs` → `lib.rs` →CheckedOperationsにはすでに必要な由来の受け渡しがあったため、その入口とgeneric worklistの構造は変更していない。 `validate_for_compilation` の暫定停止も維持した。既存の非Result構文テスト1件は、新しい型由来診断を期待するように更新した。

## REDとGREEN

ログはこのworktree内の `target/task-2.2/` にある。

| 検証 | 終了値・結果 | ログ |
|---|---|---|
| `cargo test --locked --test result_errdefer return_type_requires_the_bundled_result_declaration`・実装前 | 101。i32戻り型に型由来診断を期待したが、C生成の暫定診断だけが返った。 | `red.log` |
| `cargo test --locked --test result_errdefer` | 0、13件合格。両profileの型制限、バイト同一のローカルstd、由来なし公開入口、通常defer維持、既存構文・本体診断を検証。 | `green.log` |
| `cargo test --locked --lib` | 0、1,098件合格。新規4件を含む。 | `lib.log` |
| `cargo build --locked` | 0 | `build.log` |
| 関係する統合テスト10群 | 0、191件合格 | `integration.log` |
| `cargo fmt --all -- --check` ・ `git diff --check` | それぞれ0 | `final-checks.log` |

統合テストのコマンドは次のとおり。

```powershell
cargo test --locked --test result_errdefer --test standard_option_result --test generic_function_modules --test generic_function_diagnostics --test generic_functions_codegen --test generic_types_contract --test generic_types_codegen --test defer_statements --test modules --test modules_cli
```

意味情報を直接検証するテストは `src/semantic/result_errdefer_tests.rs` と `src/validated.rs` にある。通常本体、未使用のT/E宣言、同一のconstructor Spanを共有する `f<i32,str>` と `f<bool,i64>` 、ValidatedProgramを通した取得を確認した。戻り型と各本体のConstructorSiteを対応させ、異なる具体EnumIdを保持することを検証している。

通常Resultで使えるpayloadとしてbool・str・配列・move structも確認した。Resultの型引数にタプル型を使う試験は既存の `tuple types are only supported in ordinary value declarations` 制約で停止したため、受理対象に拡張していない。要件1.1の「通常の標準Resultで使える型」に従う。

## CLIと互換性

`target/task-2.2/cli-check.py` は完成binaryを実行し、同じ登録ソースを同梱std／ローカルstdで読み込む。hosted・freestandingの4回すべてで終了1、stdout 0byte、登録位置3:5を確認した。同梱ResultはC生成の暫定診断、ローカルResultは型由来診断になった。入力、argv、終了値、stdout/stderr、binary hashは `cli/summary.json` と同ディレクトリに保存した。

Task 1の比較runnerを異なる2個の実コンパイラで実行した。両CLI引数はこのworktree内の絶対パスを指定した。

```powershell
python tests/result_errdefer/compat.py C:/build/Documents/GitFiles/newlang_to_C/target/wt-result-errdefer/target/errdefer-probe/cytlusc-d6dca0c.exe C:/build/Documents/GitFiles/newlang_to_C/target/wt-result-errdefer/target/debug/cytlusc.exe --keyword-rejection
```

終了0。完全なログは `target/test-logs/result-errdefer/task-1/compat-20261127T191639435839Z/` にある。通常488比較は終了値・stdoutの生成C・stderrの診断がバイト一致した。各profileは受理232件・拒否12件。予約語の対照2件は基準0→変更版1、指定位置の診断となった。245 entry・283入力ファイル、980回のコンパイラ起動である。runnerの負対照はTask 1 VERIFIEDの証拠を再利用した。

基準binaryのSHA-256は `20b37e9b02fbfa15c67d5c8cd5b410c5cc7696cefc1cd83dfc00880a6aebd980`、完成binaryは `b8b18fc1fea1452c3b23a776657043aa3f3048416079551ea2b7bdc737c55ed8`。

## 複雑度

cccc 1.8.0を同じ設定で使用し、JSONとtableの両方を保存した。変更前の3ファイルは `cccc-before.json` と `cccc-before.table.txt` 、types.rsは開始HEADの内容を `types-before.rs` へ取り出して `cccc-types-before.json` と `cccc-types-before.table.txt` に保存した。新規テストファイルに変更前の関数はない。

```powershell
cccc --no-cache src/semantic.rs src/types.rs src/validated.rs tests/result_errdefer.rs src/semantic/result_errdefer_tests.rs
cccc --no-cache --table src/semantic.rs src/types.rs src/validated.rs tests/result_errdefer.rs src/semantic/result_errdefer_tests.rs
```

すべて終了0。変更前は3ファイル・671関数とtypes.rsの42関数、変更後は5ファイル・733関数で、いずれも解析エラー0。変更後は `cccc-after.json` と `cccc-after.table.txt` にある。PowerShellのリダイレクトで保存した生ログはUTF-16。集約結果はUTF-8の `metrics-summary.json` にも保存した。

| 関数 | 認知的複雑度 変更前→後 | 循環的複雑度 変更前→後 |
|---|---:|---:|
| analyze_body_group | 33→35 | 17→18 |
| analyze_defer | 4→6 | 6→8 |
| validate_for_compilation | 4→4 | 4→4 |
| standard_result | 新規2 | 新規3 |
| SemanticModel::standard_result_of_id | 新規0 | 新規1 |

## 完了確認

独立レビューは APPROVED。担当者は対象6ファイルとコンパイラのハッシュ、library 1,098件・integration 191件の合格、通常入力488件の互換性、予約語対照2件を照合した。同梱 std と同じ宣言を持つローカル std の比較に加え、同じプログラムに標準 Result と同形の利用者定義の汎用 Result を置く例でも、登録位置で利用者定義側を拒否することを両 profile で確認した。

上表の SemanticModel アクセサの認知的複雑度を独立測定どおり0に訂正した。レビュー時の manifest はこの記録追記・訂正前の内容を指す。コードとバイナリに変更はない。Task 2.2 は VERIFIED。

## 制約と引渡し

codebase-memoryは親が確認したルート索引の世代 `2026-11-27T15:55:15Z` にmetadata_changedがあり、このworktreeは未登録だった。そのため親の調査結果を引き継ぎ、根拠に使う実ソースを直接確認した。索引を現worktreeの検証済み証拠としては使っていない。

cargoのテスト・buildと互換比較は、指定されたPowerShellとGCC/ClangのディレクトリをPATHの先頭に追加して実行した。cargoにはユーザーパスのcanonicalize警告が出たが、上記の合格した検証はすべて実終了値0だった。

標準全suiteの再実行は最終担当へ残す。MoveFlowの成否別検査とC生成は今回未実装で、有効な登録も通常入口では意図どおり停止する。承認記録、tasks.md、spec.json、stage・commitは変更していない。今回の対象で、新たな文書とコードの食い違いは見つからなかった。
