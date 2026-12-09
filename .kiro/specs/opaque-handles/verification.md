# 不透明なCハンドルの統合検証

2026-12-08、Task 5でコミット `c875e54e48341bcf4c0dac2c51f9a3eabfc16e2b` を検証した。Windowsの標準23段とWSL Ubuntuの適用対象18段、両OSの整形・Clippy・互換比較・拒否診断・固定ヘッダーとの型適合が成功した。WSLのMSVC 5段は対象外として明示した。

この記録は実行結果を示す。Taskの完了チェック、独立レビュー、正式承認、公開は別に扱う。Task 5の追跡対象への変更はこの文書だけであり、RED_PHASE_OUTPUTはN/Aとする。コンパイラの振る舞いを変更するタスクではない。

## mainへの統合後の再検証

同日、`c-float-boundary` を取り込んだmain `dc4c36a8` へrebaseした。宣言を出力する経路は、floatの形式検査を記録する `CodeGenerator::c_type` を通したまま、ハンドルの `const` をポインターの後ろへ置く `format_const_declaration` にまとめた。C連携の完了一覧には両方の仕様を残した。

統合後の独立レビュー（新しい文脈のClaudeとGemini Neon）で、`let … in` の不変束縛だけが `const struct H *` を出力し、gccの既定警告（qualifierの破棄）になる不具合が見つかった。`4050bcb5` で他の束縛と同じ経路へ直し、値の `if` の中で `let … in` を使うケースを加えた。`tests/opaque_handles.rs` のCコンパイルは `-Werror` で既定の警告をすべて失敗にする。修正を外すとこのテストが失敗することを確かめ、Claudeの再レビューはAPPROVEDだった。

`d8b9ade2` でWindowsの標準25段が終了0で成功した（Rust 3,062件、C連携44観測、`c-float-boundary` 64件、MSVCの同検証32件を含む）。文書検査13本もすべて成功した。Linuxは、このブランチのPRのGitHub Actions（Ubuntuのtest・float-linux・evidence-contract）で確かめる。上の節以降の件数（C連携のpendingを含む）と複雑度の表は、rebase前の `c875e54e` の記録である。rebaseで触れた関数の複雑度は、`format_const_declaration` 2/2、`format_temp_declaration` 1/4、`c_const_decl` 0/1、`generate_nullable_opaque_helpers` 1/2（認知的/循環的、cccc `--no-cache`）。

[標準検証のログ](../../../../test-logs/opaque-handles/rebase-20261208/compact.log)、[文書検査](../../../../test-logs/opaque-handles/rebase-20261208/docs/)

## 検証した版と実行環境

Windowsでは `target/wt-opaque-handles` のcleanなcheckoutを使った。WSLでは利用者の既存cloneを使わず、固定SHAのローカルGit bundleから `~/.cache/opaque-handles-task5-git-c875e54-8p3r3nts/source` に独立したcloneを作った。`findmnt` の結果はext4であり、開始時・終了時のHEADとclean状態を確認した。

| 項目 | Windows | WSL Ubuntu 26.04.1 |
|---|---|---|
| Rust / Cargo | 1.100.1 / 1.100.1 | 1.100.1 / 1.100.1 |
| PowerShell | 7.5.4、リポジトリ外のportable版 | 7.7.0、`~/.local/bin/pwsh` |
| GCC | 16.2.0、MSYS2 UCRT | 14.3.0、`/usr/bin/gcc-14` |
| Clang | 23.1.6、MSYS2 UCRT | 18.1.8、`/usr/bin/clang-18` |
| MSVC | `cl.exe` 19.44.35230.0、toolset配置先14.44.35207 | 対象外 |

WindowsのプロセスPATHにportable PowerShell、`C:/msys64/ucrt64/bin`、`C:/msys64/clang64/bin` を置いた。WSLにはprivateなgcc/clangリンクを作り、`~/.cargo/bin` と `~/.local/bin` を使った。各検証はstdinをEOFにして直列実行し、WSLのビルド先も独立させた。

固定アーカイブは `pinned-source.tar`、SHA256は `9349ba68630180515a86e90ec64d27dce0544c286aaa53c2bc9f00a047d134c3`。Gitのcheckoutとアーカイブには改行の差があるため、それぞれの生ハッシュを保存した。全2,777ファイルについてCRLFをLFにしたソースハッシュが一致し、最終WSL runの開始前後では生バイトも変わっていない。生成C・診断の互換比較には改行の正規化を行っていない。

詳細は[Windowsの環境](../../../../test-logs/opaque-handles/task-5/versions/stdout)、[MSVCの版](../../../../test-logs/opaque-handles/task-5/msvc-version.json)、[WSLの配置先](../../../../test-logs/opaque-handles/task-5/linux-git-scratch-path.txt)、[ext4の確認](../../../../test-logs/opaque-handles/task-5/wsl-filesystem.stdout)、[Windowsのソースハッシュ](../../../../test-logs/opaque-handles/task-5/source-hashes.json)、[アーカイブのソースハッシュ](../../../../test-logs/opaque-handles/task-5/archive-source-hashes.json)、[ソース改行の照合](../../../../test-logs/opaque-handles/task-5/git-clone-normalized-audit.json)、[WSL実行前後の照合](../../../../test-logs/opaque-handles/task-5/linux-git-source-final-audit.json)を参照する。

## 標準検証の全段をOS別に確認した

両OSで `pwsh -NoProfile -File tests/run_compact.ps1` を実行した。以下は各ランナーが報告した成功数である。Rustのテスト数、プログラム数、構成数など単位が異なるため、列を合算しない。実行した段はすべて終了0、失敗0、skip 0だった。

| 段 | Windows | WSL |
|---|---:|---:|
| rust | 3,046 | 3,046 |
| snapshot | 130 | 130 |
| arith | 9,564 | 9,564 |
| gcc-e2e | 130 | 130 |
| clang-e2e | 130 | 130 |
| gcc-e2e-o2 | 130 | 130 |
| clang-e2e-o2 | 130 | 130 |
| gcc-e2e-c23 | 2 | 2 |
| clang-e2e-c23 | 2 | 2 |
| contract | 1 | 1 |
| order-contract | 142 | 142 |
| order | 4 | 4 |
| float | 18 | 18 |
| float-release | 55 | 68 |
| compile-time-functions | 32 | 32 |
| hosted-entry | 56 | 56 |
| c-interop | 44 | 44 |
| c-scalar-types | 328 | 328 |
| msvc-e2e | 130 | not-run |
| msvc-arith | 4,782 | not-run |
| msvc-float | 2 | not-run |
| msvc-c-interop | 11 | not-run |
| msvc-c-scalar-types | 70 | not-run |

算術は2,391行をgcc/clangのC11・O0/O2の4構成で実行した9,564観測である。MSVC算術は同じ2,391行のO0/O2、4,782観測。通常E2Eは130入力をgcc/clang・O0/O2でそれぞれ実行し、C23の名前安全性は対象2入力を両コンパイラで実行した。floatの18は16候補構成と2較正構成の集約であり、公開や正式なリリース承認を表す数ではない。

`cargo fmt --all -- --check` と `cargo clippy --all-targets -- -D warnings` も両OSで終了0。WindowsのCargoには利用者ホームのcanonicalize警告があるが、ClippyのRust警告はない。

生の出力・終了コード・コマンドは[Windows標準検証](../../../../test-logs/opaque-handles/task-5/windows-compact/stdout)、[Windows整形](../../../../test-logs/opaque-handles/task-5/windows-fmt/command.json)、[Windows Clippy](../../../../test-logs/opaque-handles/task-5/windows-clippy/command.json)、[WSL標準検証](../../../../test-logs/opaque-handles/task-5/linux-git/logs/linux-compact/stdout)、[WSL整形](../../../../test-logs/opaque-handles/task-5/linux-git/logs/linux-fmt/command.json)、[WSL Clippy](../../../../test-logs/opaque-handles/task-5/linux-git/logs/linux-clippy/command.json)に保存した。各標準検証の `stage-logs/`、Windowsの `windows-nested-stage-logs/`、WSLの `linux-git/logs/nested-stage-logs/` に詳細を保存し、WSLには `linux-git-evidence.tar` と元のext4作業領域も残した。

## 所有権の拒否と固定ABIを実際のCLIで確かめた

要件2.6・5.4について、3入力を通常・汎用の宣言経路とhosted/freestandingの組合せで検証した。各OSで12観測あり、すべて終了1、stdout空、診断1件、理由とspanが期待どおりだった。spanは入力トークンから独立に決めた。下表の列は1始まりで、generic側は先頭に `struct Marker<T> {}` を加えた入力を使う。

| 入力 | 診断の理由 | 通常 / genericの列 | span幅 |
|---|---|---:|---:|
| 同じ値を外部消費関数へ二度渡す | `use of moved value` | 98 / 118 | 5 |
| 消費後の値を共有借用する | `use of moved value` | 133 / 153 | 5 |
| 借用と同じ呼び出しの別引数で消費する | `reference argument overlaps a move in another argument of the same call` | 182 / 202 | 6 |

入力・診断・コマンドは[Windowsの12観測](../../../../test-logs/opaque-handles/task-5/supplement/negative-observations.json)と[WSLの12観測](../../../../test-logs/opaque-handles/task-5/linux-git/logs/supplement/negative-observations.json)からたどれる。

要件1.3・3.2・3.3について、`handle_lifecycle` と `handle_create_failure` の生成Cへ固定 `cia.h` を同じ翻訳単位でincludeし、変更していない `cia.c` とリンクした。各OSで2シナリオ×gcc/clangのC11・O0、4組のコンパイルと実行が終了0だった。`-Werror=incompatible-pointer-types` を付け、非公開の構造体定義を生成Cへ公開せずに宣言の適合を確かめた。生成関数の呼び出しは各シナリオに1回だけあり、成功時は7の取得、-3による更新後の4の取得、明示的解放後の生存数0を、失敗時はNULLをNoneとして扱い生存数0を確認した。

標準入口のC連携はWindowsのgcc/clang・C11・O0/O2とMSVC・C11・O0、Linuxのgcc/clang・C11・O0/O2の9構成である。各構成の5必須ケースが成功し、6件は予定どおりpendingだった。計45必須観測のうちハンドルは18観測で、pending 54観測を実行成功に数えない。

Task 4.1の既存記録も照合した。Windowsの5構成とLinuxのgcc/clang・C99/C11/C17/C23・O0/O2の16構成、計21構成の42ハンドル実行が成功している。現在のWindows checkoutではシナリオ・固定ライブラリ・ランナーなど8ファイルの生ハッシュが一致し、コンパイラソースにもTask 4.1開始時から変更がない。Linux checkoutの改行差は前節のソース照合に記録した。今回の9構成と重複するので構成数を足し合わせない。[再利用の監査](../../../../test-logs/opaque-handles/task-5/reused-task41-audit.json)、[Task 4.1の構成別記録](../../../../test-logs/opaque-handles/task-4.1/matrix-audit.json)、今回の[Windows固定ABIコマンド](../../../../test-logs/opaque-handles/task-5/supplement/commands.json)・[WSL固定ABIコマンド](../../../../test-logs/opaque-handles/task-5/linux-git/logs/supplement/commands.json)を参照する。

要件4.3の格納制約は、今回の両OSのRust検証で `opaque_storage_arrays_reuse_move_diagnostics_in_both_pipelines`、`opaque_storage_preserves_nonopaque_fields_and_phantom_arguments`、`opaque_storage_rejects_concrete_generic_fields_at_first_use`、`opaque_storage_rejects_fields_created_by_generic_function_instances`、`opaque_storage_rejects_fields_in_both_pipelines`、`opaque_storage_checks_bundled_option_fields_and_arrays` が成功した。直接・具体化後・入れ子の不透明値を拒否し、不透明値を保持しない型と通常関数のOptionを許可する検証である。

## 開始時の142入力とバイト比較した

Task 1.1の固定コーパスと既存 `replay.py` を使い、各OS自身の開始時出力に最終CLIを比較した。142入力×hosted/freestandingの284観測ずつ、両OSで568観測のstdout・stderr・終了コードに差はなかった。入力のSHA256もreplay前に照合した。

| CLI | SHA256 |
|---|---|
| Windows | `5dcaa49fc3d861bca1f62ebd53ffe825a1dc07bb6191f967634a6410f75938c5` |
| WSL最終clone | `c17c3447640bf1a837a0c393c00d0409ffda8856a34d7c5232844a5e1095c992` |

[Windows比較](../../../../test-logs/opaque-handles/task-5/windows-replay/corpus/comparison.json)と[WSL比較](../../../../test-logs/opaque-handles/task-5/linux-git/logs/linux-replay/corpus/comparison.json)に入力、profile、実行引数と比較結果を残した。

## 複雑度は同じ版・設定で比較した

cccc 1.8.0を使い、Task 1.1の開始版 `9f1962dd734158e79e0ecadebd16f147c7eabe7d` と検証版の変更対象Rustファイルを `cccc --no-cache <files...>` および `cccc --no-cache --table <files...>` で測定した。既存21ファイルは関数数3,250→3,354、認知的複雑度の合計4,399→4,609、循環的複雑度の合計7,203→7,447。新規 `tests/opaque_handles.rs` は別に測定し、1ファイル・18関数・28/33だった。すべて終了0、解析エラー0。閾値は追加していない。

| 既存ファイル | 認知的複雑度 開始→検証版 | 循環的複雑度 開始→検証版 |
|---|---:|---:|
| `src/ast.rs` | 62→62 | 108→108 |
| `src/cnames.rs` | 444→448 | 747→754 |
| `src/codegen.rs` | 350→367 | 553→572 |
| `src/codegen/tagged_unions.rs` | 111→111 | 153→153 |
| `src/modules.rs` | 195→198 | 317→320 |
| `src/parser.rs` | 469→472 | 657→663 |
| `src/reachability.rs` | 53→60 | 100→112 |
| `src/semantic.rs` | 557→642 | 1,127→1,223 |
| `src/semantic/evaluation.rs` | 485→485 | 734→735 |
| `src/semantic/evaluation/closures.rs` | 16→16 | 19→19 |
| `src/semantic/generic_types.rs` | 110→113 | 129→131 |
| `src/semantic/generic_types/functions.rs` | 24→24 | 57→58 |
| `src/semantic/generic_types/functions/worklist.rs` | 119→119 | 151→152 |
| `src/semantic/generic_types/globals.rs` | 74→78 | 136→143 |
| `src/semantic/generic_types/instances.rs` | 105→105 | 144→144 |
| `src/semantic/generic_types/instances/validation.rs` | 68→109 | 92→124 |
| `src/semantic/moves.rs` | 73→84 | 105→122 |
| `src/semantic/type_names.rs` | 21→50 | 30→63 |
| `src/semantic/typing.rs` | 867→867 | 1,397→1,400 |
| `src/types.rs` | 49→49 | 172→172 |
| `src/validated.rs` | 147→150 | 275→279 |

関数単位では `moves::propagate` が21/12→29/16、新設の `check_opaque_fields` が22/10、`type_requesters` が15/9である。数値だけを理由に分割や仕様変更はしていない。Markdown・txt・Cytlusソースはccccの対象外として未計測とした。[全対象と対象外](../../../../test-logs/opaque-handles/task-5/complexity-scope.json)、[開始版JSON](../../../../test-logs/opaque-handles/task-5/cccc-before.stdout)、[検証版の既存ファイルJSON](../../../../test-logs/opaque-handles/task-5/cccc-final-existing.stdout)、[新規ファイルJSON](../../../../test-logs/opaque-handles/task-5/cccc-final-new.stdout)、[関数別の差](../../../../test-logs/opaque-handles/task-5/complexity-function-changes.json)に詳細を残した。

## 環境で止まった試行と記録の限界

Windowsの標準検証は1回、WSLの標準検証は2回実行した。WSLの最初の標準検証はgit archive展開先で行い、floatとhosted-entryの履歴取得が `git rev-parse HEAD` の終了128で止まった。floatはCコンパイラ実行前の `runner.cytlus-commit` で停止し、float-releaseも候補記録がなく停止した。固定SHAのbundleから新規cloneを作って復旧し、最終runでは両方が成功した。アプリケーションコードは変更していない。[初回標準検証の生出力](../../../../test-logs/opaque-handles/task-5/linux/logs/linux-compact/stdout)と[floatの原因](../../../../test-logs/opaque-handles/task-5/archive-attempt-float-diagnosis.json)を保持した。

標準検証前に改行のハッシュ差で止まった2試行も、[アーカイブ照合](../../../../test-logs/opaque-handles/task-5/linux-initial-sourcehash/driver.stderr)と[clone照合](../../../../test-logs/opaque-handles/task-5/linux-git-initial-hash/driver.stderr)に残した。これらはテスト開始前の停止であり、改行以外の差がないことを全ファイルで確認して基準を補った。

Windowsのログコピーは深い評価順序テストのパスでMAX_PATHに達した。コピー元・コピー先に拡張長パスを使って復旧し、テストは再実行していない。[最初の失敗](../../../../test-logs/opaque-handles/task-5/collect-windows-nested/stderr)、[コピー元も長かった試行](../../../../test-logs/opaque-handles/task-5/collect-windows-nested-recovered/stderr)、[復旧の終了コード](../../../../test-logs/opaque-handles/task-5/collect-windows-nested-final/exit)を保存した。

`tests/c_scalar_types/run_boundary.ps1` は成功したcaseとlaneの詳細ディレクトリを削除する。そのため成功caseの内部ログは保存対象に残らず、標準入口が捕捉した全stdout・stderr・終了コードと構成別PASS記録を証拠にする。失敗ログを削除したという意味ではない。LinuxのMSVC 5段と、既存ランナーが提供しないMSVC C連携O2は実行済みに数えない。

## 文書と実装に残る差

今回の対象外の文書は変更せず、確認した差を以下に記録した。

- `.kiro/steering/tech.md` の25・34・143・272行の外部参照や外部ABIの要約は、現在のC整数型・不透明型への対応を列挙していない。現在の `docs/LANGUAGE_SPEC.md` と実際のCLIの対応範囲に従って検証した。
- 同145行のfreestanding出力はincludeをstdint/stdboolだけとしているが、C整数型を使う現在の出力にはstddef/limitsも加わる。[実際のfreestanding出力](../../../../test-logs/opaque-handles/task-5/freestanding-header-proof/stdout)で確認した。
- 同175–180行の標準検証の説明は16段のままだが、この版の `tests/run_compact.ps1` は23段ある。[実際の段一覧](../../../../test-logs/opaque-handles/task-5/compact-stage-list.json)に従った。
- `design.md` のファイル構成表には、型・シグネチャ情報を渡すために変更した `src/validated.rs`、`src/semantic/evaluation.rs`、`src/semantic/evaluation/closures.rs`、`src/semantic/generic_types.rs`、`src/semantic/generic_types/functions.rs`、同 `functions/worklist.rs`、同 `instances.rs` が個別には列挙されていない。変更対象全体は[対象ファイル一覧](../../../../test-logs/opaque-handles/task-5/affected-files.json)に記録した。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TEST_OR_BUILD
- CLAIM: 指定コミットのWindows標準23段、WSL適用対象18段、両OSの整形・Clippy・拒否診断・固定ABI・開始時コーパス比較が成功した。
- EVIDENCE: 本文の生ログ、コマンド、終了コード、ソース・CLIハッシュと構成別記録。
- GAPS: WSLのMSVC 5段は対象外。成功caseを削除するCスカラーランナーの内部ログは残らない。
- NOTES: この記録から正式承認や公開を推定しない。Taskの独立レビューと完了判定はcontrollerが行う。
