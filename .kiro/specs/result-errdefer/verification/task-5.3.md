# Task 5.3 互換性・標準回帰・全要件の証拠照合

対象は `result-errdefer` のTask 5.3のみ。作業worktreeは `target/wt-result-errdefer`、検証対象HEADは `b6b9914e145a1c80b5a1cf1e84bd1bed6e26a62e`、開始時の差分は空だった。Task 5.1と5.2のVERIFIED記録、spec.jsonのrequirements・design・tasksの仮承認を確認した。本タスクで追跡対象として追加するのは本記録だけで、コンパイラ・試験コード・承認・完了欄は変更しない。

## Task Brief

| 対象 | 受入条件と確認方法 |
|---|---|
| 要件4.1 | hosted・freestandingの両profileで受理・拒否・後始末順が一致する証拠と、既存の停止・外部C境界の回帰結果を照合する。 |
| 要件4.2 | 基準版 `d6dca0cdb9e8b8a47fe979ba3f032016c8ee3f3f` と変更版の通常入力488比較について、終了値・生のstdout・生のstderrを比較する。予約語の識別子対照2件は意図した差として別に扱う。 |
| 要件4.3 | Task 5.1の掲載本文と抽出入力、コンパイラ、runnerが現在と同一で、成功・失敗・別の値を返す成功、拒否例の16観測を再利用できることを確認する。 |
| 要件4.4 | Task 5.2の108件の実C実行と74件のCLI拒否、独立した期待値、負対照を照合する。標準検証は親担当による1回の実行に集約する。要件20項目の証拠、対象版、件数、終了値、限界を残す。 |
| 設計 | 「Boundary Commitments」「構文と意味解析」「戻り経路と所有権」「Cの生成」「ファイルと担当範囲」「要件対応と検証」を照合する。対応言語の累積差分を同一のcccc版・設定・対象で測定する。 |

動作変更のない検証記録のためREDはN/A。既存比較器の負対照を再利用し、今回の監査ではコンパイラの動作や正しい期待値を変更していない。

## 対象版と証拠の同一性

要件と設計のSHA-256は、spec.jsonの仮承認対象と一致する。

| 対象 | SHA-256 |
|---|---|
| requirements.md | `004bdd5f2bb54f3f78930c5c7ae180d2b931f8c29270df057b17d926f3cbcc88` |
| design.md | `6e07c28e6176ab6a610384ed24924aaf274986d3ef6d37ef210ec77c2fd62713` |
| 基準CLI `target/errdefer-probe/cytlusc-d6dca0c.exe` | `20b37e9b02fbfa15c67d5c8cd5b410c5cc7696cefc1cd83dfc00880a6aebd980` |
| 変更CLI `target/debug/cytlusc.exe` | `cce3983eef1daee9add1cca1672e03779c9cfe2a94b7f8bc21bf42e773caad97` |
| `tests/result_errdefer/compat.py` | `38f17ec5a430d616a0cbc474221df62d3607f55338ac40578d648bba7fa0bb45` |
| `tests/result_errdefer/run_integration.py` | `d778720fa7c0b4e3b2e9d3cd05498289b04f2457e967d67309b529c24ba95980` |
| `verification/task-5.1-docs.py` | `e7660b983faa988a41b549e18efb7e110b374d759d7b356a7516a631bc09fe5c` |
| `tests/result_errdefer.rs` | `93f69c7865f6a4f326af150a4f04f334366951f97eccbf59669441658ec1a2f8` |
| `src/semantic/result_errdefer_tests.rs` | `4431e527a6e935c52ffc8d5c1328f6eb895ba138f766a843ff19b7d677a8791b` |
| `tests/run_compact.ps1` | `f0235fd505fdc226f155567a82122effc384ed03a5050315f11b7730bb7ccb07` |

Task 5.1の実行ログにあるHEADは `2bcbc3c31efbd2cf88cfa50a72d44d5419c36e38`、Task 5.2は `3a5cff52807bd346472671df5b881bafa958dfca`。いずれもコミット前の試験なので、このHEADだけでは入力の版を保証しない。今回 `inputs.json` の各SHA-256を現在のファイルと照合した。Task 5.1では3文書・runner・CLIと抽出4入力、Task 5.2ではrunner・全fixture・期待値・C23予約名probeの計14入力とCLIが一致した。

`git diff 2bcbc3c31efbd2cf88cfa50a72d44d5419c36e38 HEAD -- src Cargo.toml Cargo.lock` は空。Task 4の完成CLI以降、コンパイラソースと依存定義は変わっていない。今回の標準検証は現在のRust試験を実行し、以前のTask 2・3の試験を現在版でも確認する。過去の暫定C生成ゲートの結果は現在の受理結果の代わりに使わない。

監査結果は `target/test-logs/result-errdefer/task-5.3/reused-evidence.json`。`audit-reuse.py` は現在の入力ハッシュに加え、Task 5.1の16観測とTask 5.2の108実行・74拒否の生ログを再照合する。拒否は終了1、stdout空、診断1件、本文・行列・caret長を検査する。実行出力は元runnerと同じCRLF→LFだけを許す。生ログ自体は書き換えない。

## 検証コマンドとログ

以下はworktree直下で実行する。Pythonは3.14.9、PowerShellは7.6.9、GCCは16.2.0、Clangは23.1.3を使用する。PATHの先頭には検証で使用した実体を置く。

```powershell
$env:PATH = 'C:/build/.cache/codex-runtimes/codex-primary-runtime/dependencies/native/powershell;C:/msys64/ucrt64/bin;C:/msys64/clang64/bin;' + $env:PATH
```

`target/test-logs/result-errdefer/` を以下のログ基点とする。今回の標準検証を除く実行証拠は、同一の入力・CLIを確認して再利用した。文書・専用試験・互換比較の全件を重複実行していない。

| 検証・コマンド | 終了値・結果 | 確定ログ |
|---|---|---|
| 互換比較 `python tests/result_errdefer/compat.py target/errdefer-probe/cytlusc-d6dca0c.exe target/debug/cytlusc.exe --keyword-rejection` | 0、通常488比較が全バイト一致、予約語対照2件は基準0→変更1 | `task-1/compat-20261127T194857996125Z/{run,inputs,summary}.json` と `start/`、`current/` の全rawログ |
| 今回の互換再監査 `python ../errdefer-metrics-c2264ef/recheck-compat.py target/test-logs/result-errdefer/task-1/compat-20261127T194857996125Z` | 0、283ファイル・manifest・runner・共通処理・両CLIと490組の生ログを照合 | 再監査スクリプトを `task-5.3/recheck-compat.py` にも保存。実行時に同じworktreeをcwdにすれば再現できる |
| 掲載例 `python .kiro/specs/result-errdefer/verification/task-5.1-docs.py target/debug/cytlusc.exe` | 0、12実行＋4拒否＝16観測 | `task-5.1/20261127T200256114446Z/` |
| 掲載例のstdout負対照 `上記 --negative-control` | 1、期待値だけに `!` を付けた不一致を検出 | `task-5.1/20261127T200203925864Z/summary.json` |
| 専用試験 `python tests/result_errdefer/run_integration.py target/debug/cytlusc.exe --boundaries` | 0、108実行＋74拒否＝182観測 | `task-5.2/integration-20261127T201409186812Z/` |
| 専用試験のstdout負対照 `上記 --negative-control stdout` | 1、saved-okの期待stdoutを変え、不一致を検出 | `task-5.2/integration-20261127T201414335104Z/summary.json` |
| 専用試験のexit負対照 `上記 --negative-control exit` | 1、return-trapの実exit43に対して期待44を指定し、不一致を検出 | `task-5.2/integration-20261127T201414813995Z/summary.json` |
| 既定runner `python tests/result_errdefer/run_integration.py target/debug/cytlusc.exe` | 0、従来の60観測も一致 | `task-4/integration-20261127T201417685240Z/summary.json`。Task 5.2の182件に含むため加算しない |
| 今回の再利用証拠監査 `python target/test-logs/result-errdefer/task-5.3/audit-reuse.py` | 0、現在のhashと16＋182観測の生ログを照合 | `task-5.3/reused-evidence.json` |
| 累積複雑度 `python ../errdefer-metrics-c2264ef/complexity.py` | 0、全6呼出し成功、解析エラー0 | `complexity/20261127T202518778547Z/`。使用スクリプトを `task-5.3/complexity.py` にも保存 |

互換比較は244通常entry×2profile＝488比較で、各profileが受理232・拒否12。予約語1entry×2profileを合わせて490比較、CLI起動980回。245entryが参照する283ファイルすべてが現行入力および保存コピーと一致する。新しい時刻の `compat-20261127T201847871743Z` は別機能を一時統合した実験のため、本機能の証拠には採用しない。

互換比較器の負対照は [Task 1](task-1.md) の `compat-20261127T184249018558Z`、`184249375581Z`、`184249730047Z` を再利用する。exit・stdout・stderrの指定フィールドを変えると各々終了1となり、`failure.json` が該当フィールドの差を報告した。同じ比較runnerを用いる。基準同士の比較は比較基盤の証拠であり、変更版の互換性は上表の194857996125Zで保証する。文書例の負対照はPowerShell 7の説明追記前に実行したが、runner・CLI・抽出4入力のhashは最終runと一致する。説明文の版と実行入力の版を区別する。

再利用監査の最初の作業用コマンドは、Task 5.1のraw CRLF出力をLFへ変換してからraw文字列を保存したobservations.jsonと比較し、監査側のassertで終了1となった。raw同士の一致と、意味oracleへのCRLF→LF比較を分けた保存版 `audit-reuse.py` は終了0。元の試験・期待値・rawログには変更していない。

## 標準検証

実行担当は親コントローラー1名とし、同じsuiteを並行・再実行しない。

```powershell
pwsh -NoProfile -File tests/run_compact.ps1
```

対象は `b6b9914e145a1c80b5a1cf1e84bd1bed6e26a62e`。ラッパーのstdout/stderrは `task-5.3/standard-b6b9914/run.log`、実終了値は同じディレクトリの `exit.txt`。canonicalの完全ログは、worktreeからの `target/test-logs/20261127T202355463Z-d22dd48e233a4a93afcc911aae393332/` に保持する。

親コントローラーの実行session 52287は終了0。`exit.txt` の0と `run.log` 末尾のcanonicalログ出力も確認した。全14群が終了0で、失敗・skip・Rustのignoredはすべて0だった。

| 群 | 実行内容 | 合格件数 | 実終了値 |
|---|---|---:|---:|
| rust | `cargo test --all-targets --no-fail-fast` | 2,124 | 0 |
| snapshot | `tests/snapshot/run_snapshot.ps1` | 124 | 0 |
| arith | `tests/arith/run_arith.ps1` | 9,564 | 0 |
| gcc-e2e | `tests/e2e/run_e2e.ps1 -Compiler gcc` | 124 | 0 |
| clang-e2e | `tests/e2e/run_e2e.ps1 -Compiler clang` | 124 | 0 |
| gcc-e2e-o2 | `tests/e2e/run_e2e.ps1 -Compiler gcc -Opt O2` | 124 | 0 |
| clang-e2e-o2 | `tests/e2e/run_e2e.ps1 -Compiler clang -Opt O2` | 124 | 0 |
| gcc-e2e-c23 | `tests/e2e/run_e2e.ps1 -Compiler gcc -Std c23 -Filter 25_*` | 1 | 0 |
| clang-e2e-c23 | `tests/e2e/run_e2e.ps1 -Compiler clang -Std c23 -Filter 25_*` | 1 | 0 |
| contract | `tests/test_output_contract.ps1` | 1 | 0 |
| order-contract | `tests/evaluation_order/test_matrix.ps1` | 142 | 0 |
| order | `tests/evaluation_order/run_matrix.ps1 -Standards c11` | 4 | 0 |
| float | `tests/float/run_float.ps1` | 18 | 0 |
| float-release | `tests/float/test_release.ps1 -CandidateLog <canonicalログ>/float.stdout.log` | 55 | 0 |

上表のps1はすべて `pwsh -NoProfile -File` で起動し、`Get-CompactValidationSteps` の順に直列実行した。各群のraw stdout/stderrはcanonicalログの `<群>.stdout.log` と `<群>.stderr.log` にある。command JSONは標準runnerが保存しないため、上表と同一hashのtests/run_compact.ps1をコマンドの根拠とする。ラッパーのrun.logはUTF-16LE BOM付き、exit.txtはASCIIの0。C23のe2eは既存の25_*フィルターの1件ずつであり、errdefer専用試験をC23でも全件実行したという意味ではない。標準suiteと専用試験の対象を区別する。

## 全20要件の対応

以下のD・B・Cは上表の確定した文書例・専用試験・互換比較を示す。Dは各profile×GCC/Clangの12実行と両profileの4拒否、Bは60＋16＋24＋8＝108実行と両profileの74拒否、Cは488通常比較＋2対照。D/Bの全入力を現在版とhash照合済み。Rust試験は現在HEADの標準 `cargo test --all-targets --no-fail-fast` に含まれる。テスト関数名は現ソースのものを使い、歴史的な部分GREENだけで現在版の証拠とはしない。

| 要件 | 入力・試験関数・コマンド | 観測結果と証拠 |
|---|---|---|
| 1.1 | Bのforms.cytの式・if・文match・block、未使用汎用宣言、integrationのgeneric-i32/bool。`tests/result_errdefer.rs::bundled_result_allows_ordinary_payload_types`、`generic_instances_and_imported_unused_bodies_cannot_bypass_validation`。 | Bで4本体のErrは `4 3 2 1 => -8`、Okは `=> 7`。i32/boolの具体化は成功・失敗とも所定の返却値。bool・str・配列・move structの通常/汎用payloadもRust試験で受理。生のT戻り型はBのopaque-return-unused/calledで拒否。 |
| 1.2 | Bのscalar・option・user-result・wrapper・tupleの通常/汎用、local-std通常/汎用、user-module、opaque-return-unused/called。`return_type_requires_the_bundled_result_declaration`、`byte_identical_local_std_has_no_bundled_provenance`。 | 両profileで終了1、C出力なし、登録位置の型由来診断。ローカルstdは同梱とバイト同一でも拒否。標準Resultを内包する別型や型仮引数自体を戻す宣言も拒否。 |
| 1.3 | Bのnested-branch・nested-loop・nested-let-else。`nested_registration_is_rejected_at_the_keyword` はif/else-if、while、for、range/array foreach、match腕も確認。 | Bの両profileで終了1、`only allowed directly in a function body`、内側errdeferの位置と8文字span。Rust試験で構文上の中括弧に依存しない範囲も検査。 |
| 1.4 | Bのforbidden-return/break/continue/defer/errdefer/normal-defer。`deferred_bodies_reject_each_nested_registration_and_escape`、`nested_deferred_match_let_else_and_escapes_are_rejected`。 | 両profileで禁止された内側の文を1件の診断と正確なspanで拒否し、Cを出さない。通常defer内のerrdeferも拒否。 |
| 1.5 | Bのreserved・malformed、Cのkeyword-identifier.cyt。`errdefer_is_reserved_in_declarations_and_type_parameters`、`malformed_bodies_report_the_actual_keyword_and_position`。 | Bは終了1、名前位置/不正本体の位置付き診断。Cでは旧版の受理から意図した終了1へ変化し、2:9の診断とstdout空を確認。Rust試験は関数・型・フィールド・引数・変数・型仮引数の名前と不正な各文法を確認。 |
| 2.1 | Bのbefore-registrationとforms、`result_errdefer_move_accepts_direct_ok_and_checks_only_executing_cleanups` の登録前return。 | 早期返却は `1 => -3` だけ。formsで登録後にnを0→1へ更新すると、失敗時に更新後の値を読み逆順に記録する。登録文では式を評価しない。 |
| 2.2 | Bのintegration.cyt/saved-ok・saved-err。動的Resultをローカルから返し、通常deferが元変数のtag/payloadを変更する。 | `10 20 30 53 => 11` と `10 20 30 40 51 => -13`。評価記録20が1回で、後始末後も退避した元の値を返す。`check_runtime` が4構成で固定oracleと照合。 |
| 2.3 | Bのmixed-err、inner-err、owned-err、generic-i32/bool-err、termination/err。 | mixedは `4 3 2 => -6`、innerは `62 62 63 61 60 => -7`、失敗時closeは1回。内側から、同一ブロックでは種類をまたぐ逆順で各1回。 |
| 2.4 | Bのmixed-ok・inner-ok・owned-okとDのmode2。 | mixedは `4 2 => 5`、innerは `62 62 60 => 8`。Dの別値Okは返却42、取得1・受取0・close0。Okではerrdeferを実行せず、未消費資源を自動解放しない。 |
| 2.5 | Bのinnerとlet-else-loop.cytのreturn・break・continue・次反復Ok。 | 4構成でloopの16観測。Err return/break後は `20 10 2 1 => -8/-9`、continue後は `20 10 7 11 22 12 2 1 => -9`、次反復Okは `20 10 11 1 => 7`。非返却脱出で関数登録を消費せず、後の返却で1回だけ実行。 |
| 2.6 | Bのtermination/return-trap・cleanup-trap・return-external-nonreturn・cleanup-external-nonreturn。 | 実配列境界検査と外部Cの `_Exit` を各位置で起こす。戻り式中は `10 `、後始末中は `10 30 41 ` で停止。hosted trapはSIGABRT経由43、freestandingはtrap handlerの42、外部非復帰は44。後続cleanup/返却表示はない。 |
| 3.1 | Bのowned-ok/err・move-before-return。`src/semantic/result_errdefer_tests.rs::result_errdefer_move_accepts_direct_ok_and_checks_only_executing_cleanups`、`result_errdefer_move_rejects_protected_moves_and_invalid_cleanup_order`、`result_errdefer_move_preserves_reference_parameter_restrictions`。 | Bで保護した資源の成功移譲/失敗closeを実行し、返却前moveを拒否。Rust内の表は登録時の既移動、再代入、借用、copyフィールド、部分move、宣言位置による束縛を確認。元の部分GREENはTask 3、現在版の実行は標準rustログで区別する。 |
| 3.2 | Bのowned-okの `return ((std.Result::<Handle,i32>::Ok((h))))` とDのproc。`ownership_checked_returns_generate_c`。 | Bは `80 82 81 => 1`。D成功は返却7、取得1・呼出元受取1・close1。errdeferを飛ばし、所有値を受け取った呼出元だけがclose。括弧を付けても直接単一変数のOkとして受理。 |
| 3.3 | Bのnormal-protection、`ownership_violations_report_the_move`。 | 両profileで直接Ok(h)のh位置を `cannot move a value protected by defer` により拒否。通常deferの保護を免除しない。 |
| 3.4 | Bのmove-before-return・move-helper・move-err・match-move、Dのdynamic_move.cyt。受理側はBのsaved-ok/err。 | 不正なmoveは両profileで終了1、stdout空、移動する変数の位置/spanを診断。Dは10:19のh。所有値を動かさない動的Resultは正常に実行する。 |
| 3.5 | Bのdouble-consume・consume-before-observe・dynamic-ownership。Rustの上記accepts/rejects関数の観察→消費、逆順、動的成否別unwind、Err側非復帰でOk側違反を隠さない例。 | 両profileの不正例は終了1。実行順で観察後消費は受理し、消費後観察・二重消費は拒否する。Okで実行しない登録は保護から除く。動的な片側が非復帰でも他方を独立に検査する。 |
| 4.1 | D/Bを両profileで照合。標準rustの `tests/extern_c_functions.rs::external_signature_rejects_non_abi_types_at_the_annotation`、`freestanding_profile.rs::diagnostics_are_identical_across_profiles`、`profiles_differ_only_in_includes_and_trap_entry` と既存e2e。 | D/Bの受理・拒否・順序は両profileで一致し、停止方法だけ既存profile仕様に従う。C境界の型制限は既存Rust試験、境界での実非復帰はBで確認。freestandingのCをobjectにしてhostedの観測器にリンクしており、実機起動の保証とはしない。 |
| 4.2 | Cの245entry・283入力、Task 1の比較器負対照と今回のraw再監査。 | 通常488比較の受理・終了値・生成C・診断がバイト一致。予約語対照2件は区別して意図した拒否を確認。サンプル化せず全保存比較を照合。 |
| 4.3 | `docs/LANGUAGE_SPEC.md` のownership/observer/expected/nested/dynamic_moveブロックとDの抽出検証。TAGGED_UNIONS.md、tech.mdからの案内。 | 12実行と4拒否が一致。返却7/−9/42、close1/1/0。内側登録、動的式によるmove、自動解放範囲を説明し、本文そのものを検証した。 |
| 4.4 | D/B、stdout/exit負対照、今回の標準検証。各 `*-cases.json`、拒否manifest、Dの固定EXPECTED。 | 期待値は登録・逆順・成否・所有権の意味規則から定めた。108実行・74拒否とDの16観測を照合。意図的に誤ったstdout/非ゼロexitは検出する。標準検証の結果は上節の最終記録で判断する。 |

## 設計の境界と証明の範囲

| 設計節 | 実装・試験と限界 |
|---|---|
| Boundary Commitments | 関数直下登録、標準Resultの直接戻り型、直接Okの単一変数だけの所有権例外。入れ子登録・暗黙の破棄・エラー伝播を追加しない。D/Bの受理・拒否・close数で確認する。 |
| 構文と意味解析 | ASTのDeferConditionと共通本体、ローダー由来のStandardResult、解決済みEnumId/VariantIdとFunctionId別の情報を使用する。`both_keywords_keep_their_condition_and_share_the_body_ast`、`public_validation_does_not_infer_provenance_from_loaded_ast`、`result_errdefer_instance_facts_distinguish_identical_source_spans`、`src/validated.rs::result_errdefer_facts_survive_the_validated_body_boundary` が内部境界を検査する。Bのlocal-stdは公開CLI境界も検査する。 |
| 戻り経路と所有権 | `src/semantic/moves/flow.rs` のreturn_outcome・check_return・unwind_return。戻り式の一回の変数使用だけ免除し、通常保護・既移動・借用・部分moveを維持する。成功/失敗の状態分離と非復帰の片側に隠れない診断はRust内部試験が中心で、C実行だけの証拠とはしない。 |
| Cの生成 | `src/codegen.rs` のgenerate_returnとRenderedDeferの条件。同じ登録列、退避値のtagに基づく順序・条件、一度の評価をBのsaved/mixed/inner/genericで観測する。生成Cのテキストだけから期待値を作らない。登録のない旧入力と通常deferの出力はCでバイト比較する。 |
| ファイルと担当範囲 | 累積の変更は下記manifest、fixture identityは各inputs.jsonに保存。本タスクは記録のみ。ABI・標準モジュール定義・ランタイムは変更していない。src/modules.rs/lib.rsなどの既存の由来受渡しを流用した点はTask 2.2に記録済み。 |
| 要件対応と検証 | 20要件を上表で個別対応した。D/Bの4構成とCの両profile、標準回帰を区別する。同じ試験を再加算せず、対象版とhashで再利用の根拠を示す。 |

Task 2.2・3の記録には当時の暫定C生成ゲートが残るが、履歴であり現行の制限ではない。Task 4で解除済みで、D/Bは完成CLIの実C実行を確認する。今回、新たな現行文書とコードの不一致は見つからなかった。Task 5.1で訂正済みの「errdefer未提供」の2箇所は [同記録](task-5.1.md) にある。

## 累積複雑度

cccc 1.8.0を `--no-cache` で使用した。基準checkoutはrepo直下の `d6dca0cdb9e8b8a47fe979ba3f032016c8ee3f3f`、変更後は本worktreeのb6b9914。rootにcccc.toml/.cccc.tomlはなく、同じ設定・版で測った。`complexity/20261127T202518778547Z/manifest.json` に全対象のhash、cwd、revision、実argv、終了値を保存し、`before/after/added.{json,table}` と個別stderrを保持する。

比較対象は次の同一12ファイル。src内の既存テストも測定から除外していない。

```text
src/ast.rs
src/codegen.rs
src/parser.rs
src/semantic.rs
src/semantic/generic_types/functions.rs
src/semantic/generic_types/functions/worklist.rs
src/semantic/moves/flow.rs
src/semantic/patterns.rs
src/semantic/range_foreach.rs
src/token.rs
src/types.rs
src/validated.rs
```

各checkoutをcwdに、上記12pathを同じ順に渡して `cccc --no-cache --table <12path>` と `cccc --no-cache <12path>` を実行する。別枠の新規7ファイルにも同じ2形式を実行した。新規対象は `.kiro/specs/result-errdefer/verification/task-5.1-docs.py`、`src/semantic/result_errdefer_tests.rs`、`tests/result_errdefer.rs`、`tests/result_errdefer/compat.py`、`tests/result_errdefer/integration.c`、`tests/result_errdefer/run_integration.py`、`tests/result_errdefer/termination.c`。すべて終了0で、対象ゼロやparse errorはない。

| 同じ対象・設定 | file_count | function_count | parse_error_count | 認知的sum/max | 循環的sum/max |
|---|---:|---:|---:|---:|---:|
| 変更前12ファイル | 12 | 1,425 | 0 | 1,969 / 64 | 3,137 / 49 |
| 変更後の同じ12ファイル | 12 | 1,445 | 0 | 2,011 / 64 | 3,190 / 49 |
| 新規7ファイル | 7 | 63 | 0 | 198 / 28 | 198 / 18 |

| 関数 | 認知的 変更前→後 | 循環的 変更前→後 |
|---|---:|---:|
| semantic::analyze_body_group | 33→35 | 17→18 |
| semantic::analyze_defer | 2→6 | 4→8 |
| moves::check_statement | 41→39 | 34→33 |
| codegen::generate_return | 1→1 | 2→2 |
| moves::return_outcome | 新規4 | 新規4 |
| moves::unwind_return | 新規3 | 新規3 |
| moves::check_return | 新規10 | 新規9 |
| 文書例runner::verify | 新規28 | 新規18 |

最大値が不変であることだけで変更を安全と判断していない。登録判定に必要な分岐の増加と、所有検査・C出力の役割を実ソースと試験の契約に照らして確認した。合意された数値閾値はなく、複雑度の強制閾値を新設しない。Cytlus・JSON・Markdown・PowerShellはこのcccc測定に含めず、未計測とする。作業用ログ内の監査スクリプトも製品差分の測定対象に含めない。

## 制限と引渡し

互換性は保存した245entry・283ファイルの範囲を保証する。任意の全プログラムや、C言語の全規格・全最適化設定・別OSを網羅する主張ではない。専用試験はWindowsのC11/O2とGCC/Clangで、freestandingはhostedのハーネスにリンクして観測する。OSのない実機起動は未確認。hostedの停止43は実際のSIGABRTをハーネスで捕捉した値で、OSの生のクラッシュ値ではない。

既存C境界の型制限・細かな借用規則・名前解決・内部意味情報の証拠はRust試験にあり、専用C実行182件だけで全てを証明したとはしない。codebase-memoryのルート索引は親確認の世代 `2026-11-27T15:55:15Z` で、target worktreeは未登録・excludedのため、供給された証拠と実ファイルを直接読んだ。現worktreeのグラフ検証を行ったとは扱わない。

生ログ・入力・生成C・object・実行ファイルはtarget配下のローカル証拠として保持し、Gitへの収録・公開はしていない。本記録は独立レビューへの引渡しであり、TaskのVERIFIED、正式な人間承認、FEATURE_GO、merge・release・公開を意味しない。specの承認は仮承認でhuman_reviewed=falseのまま。最終独立featureレビューと判定は親コントローラーの担当に残す。
