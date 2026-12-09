# Task 3実装・検証記録

対象は `result-errdefer` のTask 3のみ。作業worktreeは `target/wt-result-errdefer`、開始HEADは `10fa91087363446b1e5ce9fe4442a19b0976a1bf`。開始時の追跡差分は空だった。Task 2.2 VERIFIEDと、spec.jsonに記録されたrequirements・design・tasksの仮承認を前提とする。本記録は実装担当からのレビュー引渡しであり、TaskのVERIFIED判定・承認・feature全体の完了は更新しない。

## Task Brief

| 対象 | 受入条件 |
|---|---|
| 要件2.1、2.3、2.4、2.5 | 到達した登録だけを保持する。Errでは通常deferとerrdeferを同じ逆順で、Okでは通常deferだけを検査する。内側の通常終了・break・continueでは関数直下の登録を保持する。 |
| 要件3.1 | 宣言位置による捕捉、登録時の利用可能性、既移動、再代入、借用、copyフィールドの読み書き、部分moveの既存規則を保つ。 |
| 要件3.2、3.3、3.4 | 解決済みEnumId・VariantIdが標準Okを示し、唯一の引数が変数そのものの場合、その位置のmoveだけerrdeferの保護を免除する。括弧は判定に影響せず、通常defer・既移動・参照経由のmoveは禁止する。Err、helper引数、式match、返却前のmoveは免除しない。 |
| 要件3.5、設計「戻り経路と所有権」 | 成否ごとの実行順で観察と消費を検査する。成功では最初の処理を検査する前に全フレームのerrdeferを外す。動的な戻り式は一度検査し、その直後の独立した状態から両経路を検査する。片側の非復帰や診断重複で他方の違反を隠さない。 |

所有検査の共通処理と4箇所の本番入力構築元を変更する。semantic内部の正常・負例と両profileの公開入口で検証し、生成Cの暫定ゲートを維持する。Task 4のC生成・実行結果の保証は対象外とする。

## 原因と実装

開始時のDeferredは実行条件を持たず、returnは戻り式を通常の保護規則で検査した後、全登録を無条件にunwindしていた。このため直接 `Ok(h)` が拒否され、動的な返却ではErrでしか動かない非復帰の後始末がOk側の所有権違反まで隠していた。

`src/semantic/moves/flow.rs` のDeferredに既存ASTのDeferConditionへの参照を保存した。捕捉と登録時の利用可能性の検査は共通処理を使う。FlowInputsへ既存AnalyzedBodiesの関数ID別StandardResultを渡し、check_functionsで当該関数の情報を選ぶ。通常・汎用宣言・具体化の構築元は `src/semantic.rs` の2箇所、`generic_types/functions.rs`、`generic_types/functions/worklist.rs` の計4箇所を接続した。

return_outcomeはConstructorTableのEnumIdとOk/ErrのVariantIdをStandardResultと照合する。文字列やIDの数値は判定に使わない。括弧は既存パーサーが式から除くため、専用の構文処理は加えていない。

直接Okの唯一の引数がIdentifierなら、その引数の使用Spanを戻り式の検査中だけ保存する。check_identifierはその位置でだけOnErrorの保護を免除する。宣言位置による束縛、通常deferの保護、所有状態、参照・部分moveの検査は継続する。

保護違反の診断は実際に移動を妨げた登録のキーワードを表示する。errdeferだけが保護する場合は `cannot move a value protected by errdefer`、通常deferが妨げる場合は既存の `cannot move a value protected by defer` となる。直接Okでerrdeferの保護を免除した後に通常deferが残る例も、通常deferを示す。

unwind_returnの成功側は、実行しない登録を全フレームから除いてから既存unwindを呼ぶ。失敗側は既存のpop順で自身の保護を外す。動的返却は戻り式を一度検査した後、失敗側だけMoveFlowを複製し、成功側は元の状態を使う。bindings・frames・loop_stackを含む可変状態を共有しない。どちらのunwindがUnreachableでも他方を実行し、診断は既存reportで同一位置・同一メッセージを除重する。登録のないreturnと非返却の内側脱出は既存の処理を使う。

## REDとGREEN

ログはこのworktree内の `target/task-3/` にある。cargoにはユーザーパスのcanonicalize警告が出たが、以下は実プロセスの終了値である。

| 検証 | 終了値・結果 | ログ |
|---|---|---|
| `cargo test --locked --lib result_errdefer_move`・実装前 | 101、2件失敗。直接Ok(h)の誤拒否と、動的返却でErr側の非復帰がOk側の違反を隠す例を確認。 | `red.log` |
| `cargo test --locked --lib result_errdefer_move`・診断文言の修正前 | 101、2件失敗。失敗時登録だけの保護をerrdeferと表示する期待に対してdeferと表示された。 | `red-keyword.log` |
| `cargo test --locked --lib`・最終コード | 0、1,102件合格。既存の標準Result情報4件と追加の所有検査4件を含む。 | `lib-final.log` |
| 関連する統合テスト16群・最終コード | 0、416件合格。result_errdeferの15件を含む。 | `affected-keyword-final.log` |
| `cargo build --locked`・最終コード | 0。 | `build-final.log` |
| `cargo fmt --all -- --check`、`git diff --check` | それぞれ0。 | `fmt.log`、`diff-check.log` |

関連する統合テストの実行コマンドは次のとおり。各群はcargoの標準順で直列実行した。

```powershell
cargo test --locked --test result_errdefer --test defer_statements --test move_types --test generic_functions_codegen --test generic_function_diagnostics --test generic_types_contract --test standard_option_result --test loop_control --test let_else --test tagged_unions_contract --test tagged_unions_codegen --test match_patterns_contract --test generic_types_codegen --test generic_function_modules --test modules --test modules_cli
```

最初の統合テスト起動では存在しないtarget名 `generic_functions` 等を指定し、終了101となった。テストは走っていない。実在するtargetを確認して上記16群を実行した。その初回ログは `affected.log` に保存した。

内部テストは直接Okの括弧、通常deferの競合、Errとhelper・式match・返却前のmove、成功時の保護解除、成否ごとの観察と消費、二重消費、両経路で重なる診断の除重を確認する。登録前のreturn、内側終了とshadow、再代入とcopyフィールド、内側return、let-else、break・continue、非復帰も含む。move payloadを持つ動的Result変数を返す正常例は、戻り式を二度検査すると既移動になるため、一度だけの検査を回帰検証する。未使用の汎用宣言とHandle/i32の異なる具体化を検査する。

shadowの正常例を作る際、errdeferが捕捉する名前は内側でも再宣言できない既存の診断を確認した。既存制約を変更せず、登録前の内側束縛と遅延本体のローカル束縛を正常例に使った。

## 実CLIと互換性

`target/task-3/cli-check.py` は完成binaryを実行し、直接Ok/Err、成功時の保護除外、動的な観察後消費と逆順、Err側の非復帰、通常deferによる保護を確認する。hosted・freestandingの14観測すべてで終了1、stdout 0byte、期待する診断と入力位置を確認した。有効な所有権移動は生成Cの暫定ゲート、不正なmoveは対象変数位置の所有権診断に進む。入力、argv、stdout/stderr、終了値、source/binary hashは `cli/summary.json` と同ディレクトリに保存した。

```powershell
python tests/result_errdefer/compat.py C:/build/Documents/GitFiles/newlang_to_C/target/wt-result-errdefer/target/errdefer-probe/cytlusc-d6dca0c.exe C:/build/Documents/GitFiles/newlang_to_C/target/wt-result-errdefer/target/debug/cytlusc.exe --keyword-rejection
```

終了0。最終コードの完全なログは `target/test-logs/result-errdefer/task-1/compat-20261127T193703221430Z/` にある。通常488比較で終了値・stdoutの生成C・stderrの診断がバイト一致した。各profileは受理232件・拒否12件。予約語の対照2件は基準0から変更版1となり、指定位置の診断を確認した。245 entry・283入力ファイル、コンパイラ起動980回である。Task 1のrunnerの負対照は既存のVERIFIED証拠を再利用した。

## 複雑度

cccc 1.8.0を変更6ファイルに同じ設定で実行した。プロジェクト直下にcccc.tomlと.cccc.tomlはない。変更前は開始HEADの内容を `target/task-3/before/` の同じ相対パスへ取り出した。JSONとtableの両方をUTF-8の `cccc-before.json`、`cccc-before.table.txt`、`cccc-after.json`、`cccc-after.table.txt` に保存した。

```powershell
cccc --no-cache src/semantic/moves/flow.rs src/semantic.rs src/semantic/generic_types/functions.rs src/semantic/generic_types/functions/worklist.rs src/semantic/result_errdefer_tests.rs tests/result_errdefer.rs
cccc --no-cache --table src/semantic/moves/flow.rs src/semantic.rs src/semantic/generic_types/functions.rs src/semantic/generic_types/functions/worklist.rs src/semantic/result_errdefer_tests.rs tests/result_errdefer.rs
```

変更前後のJSONとtableはいずれも終了0。変更前後とも6ファイル、関数数815→831、解析エラー0である。

| 関数 | 認知的複雑度 変更前→後 | 循環的複雑度 変更前→後 |
|---|---:|---:|
| check_functions | 26→26 | 16→16 |
| register_defer | 8→8 | 10→10 |
| unwind | 10→10 | 7→7 |
| check_statement | 41→39 | 34→33 |
| check_identifier | 12→12 | 12→12 |
| return_outcome | 新規4 | 新規4 |
| unwind_return | 新規3 | 新規3 |
| check_return | 新規10 | 新規9 |

## 制約と引渡し

親から引き継いだcodebase-memoryのルート索引は世代 `2026-11-27T15:55:15Z` にmetadata_changedがあり、このworktreeは未登録だった。根拠には実ソースを使い、索引を現worktreeの検証済み証拠として扱っていない。

テスト・build・互換比較は、指定されたPowerShellとGCC/ClangのディレクトリをPATHの先頭に追加して実行した。標準全suiteは指示どおり最終担当へ残す。C生成・実行順・実行回数の最終確認はTask 4以降の範囲であり、生成Cの暫定ゲートを保持した。承認記録、tasks.md、spec.json、stage・commitは変更していない。今回の範囲で新たな文書とコードの食い違いは見つからなかった。

## 完了確認

独立レビューは APPROVED。担当者はレビュー対象7ファイルとバイナリのハッシュを照合し、関連1,518件の成功を確認した。通常入力488件の互換比較と予約語対照2件も通った。追加の CLI 検査では、直接の `Ok((h))` と別の所有変数を渡す `Ok` は所有検査を通過し、内側の `Ok(h)` を外側の `Ok` または `Err` に包む例は `errdefer` の保護違反を報告した。両 profile で同じ結果を確認し、Task 3 を VERIFIED とした。
