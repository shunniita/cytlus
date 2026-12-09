# Task 12: 両プロファイルの実行結果と診断

Task 12の専用実行検証を実装した。提出した14ファイルは独立レビューを通過した。正式承認は保留。Task 13の公開文書とTask 14の標準14群・機能全体の検証は含めない。

開始HEADは `f11cbc632fdd86f0d67fd84d24a071c06f078977`、開始時はclean。要件・設計・tasksの正規化SHA-256は仮承認版と一致した。`target/nc12-evidence/spec-hashes.json` に保存した。コンパイラ本体・Cargo設定・承認記録に変更はない。

## 受入条件と範囲

要件1.1–1.6、2.1–2.6、3.1–3.6、4.1を対象とする。有効な入力は公開CLIから生成したCの値・副作用順で確かめる。GCC/Clang、C99/C23、O0/O2、hosted/freestandingの16条件を使う。無効な入力はCLI exit 1、位置付き診断、stdout空で確かめる。同じ署名の環境の取り違えを検出し、無名関数によるheap・OSへの新依存がないことをobjectで確かめる。

設計には節番号がない。「型と名前解決」「捕捉と本体の解析」「意味解析から生成器へ渡すデータ」「作成と呼び出しのC表現」「要件と検証」「エラー処理と実装の検証」を照合した。専用の自動記憶域、同期転送、既存のcopy・借用・名前解決規則を検証し、生成Cから期待値を作らない。

`runtime.py` と従来の11fixture・oracleはそのまま再利用した。Task 10・11で確かめた意味論に対する同じ観測を再利用し、重複するfixtureを増やしていない。

## 変更とoracle

`tests/nonescaping_closures/runtime/` に次の4fixtureを加え、`expected.json` に期待値を記録した。既存ランナーが自動的に全16条件へ展開する。

| fixture | Cytlusの規則から定めた結果 | 守る境界 |
|---|---|---|
| `parameter_shadow` | 値仮引数3を捕捉した束縛は3を返す。別ブロックのvalueは7、内側の仮引数とlocalから得る値は8。10×3+8=38 | 値渡し仮引数のコピーと字句スコープ |
| `recursive_frames` | depth 2とdepth 1で同じリテラルを作る。最深部で前の環境2と今の環境1を順に読むため21 | 同じhelper・同じ署名でも再帰フレームを区別する |
| `retained_children` | helperのさらに内側だけで使うimport先をi32とboolに具体化する。kept_probeは3×n+1を返すため13+22=35、traceは `4 7 ` | 同一位置の2具体化と子だけからの依存。未使用のdiscarded_probeを定義せずリンクする |
| `helper_names` | 捕捉3、引数7、local 4・5・6から戻り値36。外側defer内で作る別のliteralが自身のreturnとdeferを実行して3を記録し36+3=39 | 生成名の衝突回避と、外側defer内で作る関数本体の制御境界 |

後者3fixtureは親の独立コーパスから、言語上の期待値とともに最小の恒久試験へ移した。helper_namesでは後始末を外側deferで作るliteralへ移し、要件3.4のreturnとdeferの組合せも実行した。生成Cやその内部名から期待値は求めていない。

`controls.py` は `--compiler` でビルド済みのCLIを明示して実行する。通常の実行行列と同じC規格・最適化・プロファイルを使う。freestandingのCは `-ffreestanding -fno-builtin` でobject化し、観測用ホストへリンクする。どちらのスクリプトも `-pedantic-errors -Werror=incompatible-pointer-types -Werror=implicit-function-declaration` を付ける。

- 環境の負対照は `recursive_frames` の最深部だけで2つの束縛の順を交換する。呼ぶhelperも署名も同じだが、読む環境が1と2になるため12となる。16条件すべてで通常のoracle 21との不一致を検出する。
- 依存検査は同じbool判定の通常関数版と捕捉版を生成し、各16条件のobjectをnmまたはllvm-nmの `-u` で調べる。両者の未解決symbolは空。明示的なextern listenerを呼ぶ版ではlistenerだけを検出する。観測用host.cの依存はこの比較に混ぜない。
- object inspectorはコンパイラと同じディレクトリの実在するツールを優先し、PATHのllvm-nmまたはnmへ解決する。実行物とツール名の `.exe` はWindowsの場合だけ付ける。
- 判定は明示的な `require` で行い、Pythonの最適化で消えるassertは使わない。途中で失敗した `results.json` は `passed: false` を残す。

## 要件との対応

既存試験名は今回の実ソースで確認した。下表の意味解析試験は `cargo test --lib`、公開API試験はintegration test、CLI試験は実行ファイルを起動する。APIの拒否だけをCLIの観測として数えていない。

| 要件 | 継続的に実行できる試験・fixture | 今回の観測 |
|---|---|---|
| 1.1、1.2 | `empty_unit`、`aggregate`、`order`、`forward`。`parser_accepts_function_types_and_literals_without_consuming_following_items` | 引数0個・複数、集成引数と戻り値、Unit、直接リテラルと束縛 |
| 1.3 | `order`、`match`、`forward`、`unit_defer` | 各実引数を左から右に1回評価し、子のreturnで戻る |
| 1.4 | CLI `cli_reports_source_diagnostics_without_writing_c_in_both_profiles`、API `invalid_literal_programs_report_type_and_capture_errors` | 個数・引数型・戻り型・戻り値不足を拒否 |
| 1.5 | 意味解析 `callback_components_reject_non_values_and_nested_callback_types`、`move_values_and_phantom_move_arguments_are_rejected`、`dependent_callback_declarations_are_rejected_before_substitution`。CLIのUnit入力 | 参照・slice・move・関数型・未確定型・Unit入力の禁止 |
| 1.6 | `forward`、`retained_children`。意味解析 `imported_callbacks_use_resolved_named_types_and_ordinary_direct_targets` | import先の同じ関数へ異なる本体・環境を渡す |
| 2.1 | `snapshot`、`aggregate`、`forward`、`parameter_shadow` | 作成後の元の変数の更新からコピーを分離。例の結果29 |
| 2.2 | `aggregate`、`forward`。意味解析 `arrays_tuples_structs_enums_and_lifted_values_use_existing_copy_rules` | 配列・tuple・struct・enumと事前に独立させたcopy値 |
| 2.3 | 意味解析 `capture_rejections_check_root_type_and_declaration_origin`、`dependent_generic_captures_are_rejected_before_instantiation`。CLIのmove field・参照・未使用generic捕捉 | 束縛全体の型と宣言の由来で拒否。slice・別の無名関数を含む |
| 2.4 | API `capture_reads_and_child_flow_keep_the_existing_boundaries`、CLIの配列要素更新・fieldの可変借用 | 捕捉先全体・一部の書き換えと可変借用を拒否 |
| 2.5 | `parameter_shadow`、`helper_names`、`nested`。意味解析 `local_and_parameter_shadowing_exclude_outer_captures` | 仮引数・localを字句スコープで解決。通常関数名を捕捉しない |
| 2.6 | API `capture_reads_and_child_flow_keep_the_existing_boundaries`、`flow_errors_point_to_the_capture_use_move_or_shadow_declaration` | 同一完全式の捕捉rootと可変借用の競合。許される兄弟引数・別文・短絡境界も維持 |
| 3.1 | `recursive`、`recursive_frames`、`forward`、`nested`、`retained_children` | 転送・反復呼び出し・再帰の各環境・異なる長さの環境を区別 |
| 3.2 | 意味解析 `callback_types_are_rejected_in_storage_returns_and_type_arguments`、`unsupported_callable_positions_and_signature_mismatches_are_diagnosed`。CLIの可変letと配列格納 | 返却・集成格納・可変束縛・再代入を拒否 |
| 3.3 | 意味解析 `external_c_boundaries_reject_callback_types`。CLIのextern/export署名、`forward`のexport本体 | 外部Cの署名は拒否し、export本体から内部関数への転送は成功 |
| 3.4 | `unit_defer`、`delayed`、`helper_names`。API `capture_reads_and_child_flow_keep_the_existing_boundaries` | 子自身のdefer、外側defer内で作る子のreturn/defer。子defer内のreturn/deferは禁止 |
| 3.5 | 意味解析 `callback_types_are_rejected_in_storage_returns_and_type_arguments`、`unsupported_callable_positions_and_signature_mismatches_are_diagnosed`、`unannotated_array_elements_use_contextual_callable_checks`。CLIのaliasと比較 | コピー・型引数・比較・演算を使用位置で拒否 |
| 3.6 | `delayed`、`order`、`match`。親の要件例の副作用0の測定 | 先に作った束縛は登録に対応するdeferで同じ値を使う。未選択の枝と作成だけでは本体を実行しない |
| 4.1 | 全15fixture、`controls.py` | 両プロファイルで同じ結果。heap・OSへの新依存なし |

既存CLI tableを6入力から20入力へ拡張し、40条件すべてでexit 1、stdout空、期待する診断・診断数、`.cyt:1:column` の表示を確認した。追加した14入力は型不一致・引数不足・戻り型・戻り値不足・Unit入力・move field捕捉・参照捕捉・配列要素更新・field可変借用・alias・可変let・配列格納・比較・export署名。診断文字列は実際のCLI出力で確かめた。初回は戻り値不足とUnit入力の仮の綴りが実出力と異なり、製品を変更せず正しい診断文へ直した。`cli-first.log` と `diagnostic-probes.json` に途中の観測を残した。

親の独立測定 `../closure-declaration-controls-2sgo_75m/requirement-diagnostics/416c6aece8e39c/results.json` は27入力×2プロファイルを確認している。要件表の全不正系列でCLI exit 1・stdout空となり、あらかじめマークした禁止箇所の範囲内を診断した。上記の恒久試験との対応を確認したうえで、この54条件を補足証拠として再利用した。同じCLIのSHA-256である。

## 実測と証拠

保存先は `target/nc12-evidence/`。`candidate-hashes.json` にHEAD、コンパイラ、Rustソース・実行スクリプト・fixtureのhashを保存した。CLIのSHA-256は `416c6aece8e39cc8a83aa164c3353e4a0ad054540d68d2db8c41dc400fc096ff`。Task 11の最終候補と同じ実体であり、`source-equivalence.*` でもコンパイラ本体とCargoファイルの差分が空であることを確認した。既存互換636条件のバイト一致はTask 11の同一ソース証拠を再利用する。

| コマンド・保存先 | 結果 |
|---|---|
| `python -X utf8 -B tests/nonescaping_closures/runtime.py --output target/nc12-evidence/runtime-submission`、`runtime-submission.log`、`runtime-submission/results.json` | 15入力×16条件の240実行一致。build・CLI生成を含む751コマンド、exit 0 |
| `python -X utf8 -B tests/nonescaping_closures/controls.py --compiler target/debug/cytlusc.exe --output target/nc12-evidence/final-controls`、`final-controls-command.json`、`final-controls/results.json` | 環境交換16条件を検出、object 48個を検査。152コマンド、exit 0、passed true |
| `cargo test --locked --offline --lib --test nonescaping_closures --test nonescaping_closure_flow`、`contracts.*`、`checks.json` | lib 1,136件、flow 3件、公開入口11件、計1,150件成功、exit 0 |
| `cargo fmt --all --check`、`fmt.*`、`checks.json` | exit 0 |
| `cargo clippy --locked --offline --all-targets -- -D warnings`、`clippy.*`、`checks.json` | exit 0 |
| `git diff --check`、`final-diff-check.*`、`final-checks.json` | exit 0 |

実行環境はWindows。PATHに `C:/msys64/clang64/bin` を追加した。ツールの版は `versions.json`、各プロセスのargv・cwd・終了値・stdout/stderr・実行ファイルhashは各ランナーの `results.json` にある。

## 検証が誤りを検出することの確認

`negative-oracles.py` は追跡対象を変えず、scratch fixtureと同じ実装モジュールを使う。実行argv・cwd・終了値は `oracle-efficacy.json`、完全な出力と生成物は各名前のファイル・ディレクトリに保存した。

1. 正常な再帰入力の期待値だけを誤った12にした。`runtime.py` は通常・`-O` の両方で16件のoracle不一致を報告しexit 1。値21のCytlusソースは一切変えなかった。
2. `controls.py` も同じ誤った期待値では通常・`-O` の両方でexit 1。交換後の値12を通常の値と区別できない状態を合格にしない。
3. scratchの期待値を21へ復元した。runtimeは51コマンドでexit 0、controlsは通常・`-O` とも152コマンドでexit 0。追跡対象のソースhashは不変。
4. controlsのscratchコピーだけでlistener呼び出しを消した。`-O` でも必要なextern検出対照が空になることを検出してexit 1。最終提出版はlistenerを呼ぶ元の実装である。

親から、初版のassertが `-O` で消えると負対照の偽成功を招く指摘を受けた。全判定を明示チェックに変更し、上記の両モードで再確認した。製品の意味論やoracleを弱める変更はしていない。

`portable-discovery/results.json` はPOSIXの拡張子なしツール名を使い、gccの同ディレクトリnm、clangの同ディレクトリllvm-nm、PATHのllvm-nm、PATHのnmへのfallbackの4構成・12回の解決を観測した。これはWindows上でPOSIX命名とツール配置を与えた検査であり、Linuxでの実行結果ではない。

## 複雑度と残る範囲

cccc 1.8.0を `--no-cache` で実行した。編集前の `baseline-cccc.json` と `baseline-cccc.txt` は既存のRust試験・runtime.pyの2ファイル・17関数、解析エラー0、exit 0。新設ファイルは開始時に存在しなかった。最終版は同じ2ファイルに新設controls.pyと4個のhost.cを加え、7ファイル・35関数、解析エラー0、exit 0。JSONとtableのargvは `final-checks.json`、出力は `final-cccc-{json,table}.*`。

| 対象 | 認知的複雑度の合計 | 循環的複雑度の合計 |
|---|---:|---:|
| `tests/nonescaping_closures.rs` | 25 → 25 | 30 → 30 |
| 既存 `runtime.py` | 53 → 53 | 31 → 31 |
| 新設 `controls.py` | 46 | 34 |
| 新設4個のhost.c合計 | 0 | 11 |

controlsの最大関数は `object_dependencies` の認知的29・循環的13。依存検査の3入力と16条件、および外部ツールの解決を担当する。数値のための分割はしていない。`.cyt` はccccの対応外で未計測とし、公開CLIと厳密Cコンパイル・実行で検証した。

構造グラフはWと世代 `2026-11-28T00:29:04Z` を確認した。既存Rust範囲はmetadata_changed、runtime.pyはnot_trackedで、runtime配下のcoverageは0件だった。グラフの古い行番号や網羅性には依存せず、関連する意味解析試験・公開API/CLI試験・全fixtureの実ソースを確認した。

採用した要件・設計と今回のコードの食い違いは見つからなかった。Task 11に記録したhostedのUnit mainの既存制約は今回の対象外であり、この行列では全条件で実際にCをコンパイルして実行した。Linuxの実機実行、標準14群、公開文書、Kiroの機能全体の完了判定はここでは主張しない。Task 14の既存互換比較は今回と同じソースなら先行証拠を利用できる。

## 独立レビューと完了確認

独立レビューは APPROVED。提出14ファイルのハッシュを照合し、16条件における再帰時の環境識別、未解決シンボルの陽性対照、27入力の位置診断を確認した。親の独立したreleaseビルドでも、最適化したPythonによる試験は誤った期待値12で失敗し、21に戻すと環境交換16条件とオブジェクト検査48件が成功した。

補足測定は隣接する `../closure-declaration-controls-2sgo_75m/` に保存した。`oracle-verified-m3j0bzl0/verification.json` はこの復元試験、`release-equivalence/results.json` は285入力×2プロファイルのdebug・release間の終了値・出力のバイト一致、`cross-objects/e4243719c4aba6/results.json` は4ターゲット56オブジェクトと外部インポートのないWebAssemblyでの12実行を記録する。Windowsでの実行には生成Cを実際にコンパイル・リンクした。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: タスク12の実行値、位置診断、環境の寿命、生成物の依存を確認した。
- EVIDENCE: 専用240実行、環境交換16条件、オブジェクト検査48件、位置診断54条件、Rust試験1,150件、fmt、Clippy、差分と複雑度の確認。提出時の対象ファイルは `target/nc12-evidence/submission-check.json` に記録した。
- GAPS: 利用文書と掲載例はタスク13、標準14群と機能全体の検証はタスク14で行う。
- NOTES: 正式承認は保留。
