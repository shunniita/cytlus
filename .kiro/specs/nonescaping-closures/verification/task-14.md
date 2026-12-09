# Task 14: 最終候補と開始版の比較・機能全体の検証への引渡し

開始版`15de0ddb55024b60f6fa8f13e2ad9bba2ae5bd20`と、最終候補`8a4a27e69518c3c17f4db6195a949995c44b2ec8`を対象にした。作業開始時の`spec/nonescaping-closures`はclean。今回の編集対象はこの記録と`target/nc14-evidence/`だけで、製品の動作変更はない。実装前REDは対象外。

## 契約と証拠の範囲

要件4.1、4.2、4.3に従い、全21項の要件・実装境界・先行タスク・観測を対応付ける。標準14群と専用行列を区別し、先行証拠は現在の入力・ソース・処理系と一致した範囲で再利用する。設計には節番号がないため、「責務境界」「構造とファイル」「型と名前解決」「捕捉と本体の解析」「意味解析から生成器へ渡すデータ」「作成と呼び出しのC表現」「要件と検証」「エラー処理と実装の検証」を参照する。

`spec.json`の仮承認版は要件`f07a6f739a276abea4e4f2511991115bab69491e7ca3f82cf0e83028149d3fa3`、設計`782b3b15f101fdca344ededd6b9b357a4e0c6e6051bab2175443e9739d32065f`、tasks`01b5d6b68499975c3723330e77f00a55618b9d5102f4e268b6a4188094075866`。UTF-8・LFと完了checkboxの正規化後に再照合し、3件すべて一致した。`observations.json`に保存した。正式承認は保留であり、Task 14の記録だけでFEATURE_GOとはしない。

以降、証拠のパスは対象worktreeからの相対パス。`D`は`../closure-declaration-controls-2sgo_75m/`を指す。今回の照合スクリプト・生出力・argv・cwd・exit・対象hashは`target/nc14-evidence/`にある。Task 1–13の検証記録も読み、当時の暫定ゲートや後続タスクへの残件と、最終候補の観測を区別した。

## 全21項の対応

実装境界は現在のファイルを指す。観測欄のruntime名は`tests/nonescaping_closures/runtime/`のfixture、型・フロー試験は`src/semantic/{closures,closure_typing}.rs`と`tests/nonescaping_{closures,closure_flow}.rs`。専用行列・CLI・標準Rust群を組み合わせ、内部APIの受理だけを公開CLIの成功として数えていない。

| 要件 | 実装境界 | 依存するタスク | 最終候補に対応する観測 |
|---|---|---|---|
| 1.1 | `parser.rs`、`types.rs`、`semantic/closures.rs`、`cnames/closures.rs` | 2→3→9→11→12 | `empty_unit`、`aggregate`、`order`で0個・複数のcopy引数とUnit戻り。署名の構文回復・型適格性のRust試験も成功。 |
| 1.2 | `semantic/closure_typing.rs`、`semantic/bodies.rs`、`codegen/closures.rs` | 2→4→5→10→11→12 | `snapshot`のlet束縛、`order`の直接リテラル、`aggregate`の集成値。本体を宣言された署名で検査してからCLIがCを出す。 |
| 1.3 | `semantic/evaluation.rs`、`semantic/evaluation/closures.rs`、`codegen/sequencing.rs` | 5→6→8→10→11→12 | `order`の各実引数の副作用列、`match`、`unit_defer`が一致。各引数は左から右に1回、子のreturnはその呼び出しだけを終了。 |
| 1.4 | `closure_typing.rs`、`typing.rs`、既存の戻り値検査 | 2→5→6→11→12 | CLI tableで個数・引数型・戻り型・戻り値不足を両プロファイルでexit 1、位置付き診断、stdout空。親子の戻り値不足をフロー試験でも区別。 |
| 1.5 | `semantic/closures.rs`、`semantic/generic_types.rs`、`semantic/generic_types/globals.rs` | 3→7→9→12 | `callback_components_reject_non_values_and_nested_callback_types`等で参照・slice・move・関数型・未確定型を拒否。Unit入力もCLIで拒否。 |
| 1.6 | 解決済み署名、`closure_typing.rs`、`generic_types/functions/worklist.rs` | 3→5→7→11→12 | `forward`で異なる本体・環境を同じimport先へ転送。`retained_children`で同じ位置のi32/bool具体化。別モジュールの同名型を署名試験で区別。 |
| 2.1 | `scopes.rs`の宣言別捕捉、`codegen/closures.rs`の作成時コピー | 5→8→10→11→12→13 | `snapshot`と公開本文から抽出した例は29。捕捉した3と、その後9に変更した元変数を区別。`parameter_shadow`は値仮引数をコピー。 |
| 2.2 | `closure_typing.rs`と既存copy分類、環境の値field | 5→9→10→11→12 | `aggregate`、`forward`と`arrays_tuples_structs_enums_and_lifted_values_use_existing_copy_rules`で配列・tuple・struct・enum・独立させたcopy値を受理。 |
| 2.3 | `closure_typing.rs`、`scopes.rs`の型・宣言由来 | 5→6→12 | `capture_rejections_check_root_type_and_declaration_origin`等でmove型のcopy field、参照、slice、別の無名関数、未確定型の直接捕捉を拒否。事前に独立させたcopy値は受理。 |
| 2.4 | 捕捉先の不変束縛、既存place検査と子の参照表 | 5→6→12 | CLIで捕捉配列要素の代入・fieldの可変借用を拒否。フロー試験で捕捉全体・部分更新も検査。 |
| 2.5 | `scopes.rs`、本体別宣言と捕捉の対応 | 4→5→11→12 | `parameter_shadow`、`helper_names`、`nested`。local/仮引数を字句スコープで選び、直接呼ぶ通常関数を捕捉せず、孫だけが読む値を中継。 |
| 2.6 | `references.rs`の作成位置に属するroot読取り | 1→6→8→12→14 | `capture_reads_and_child_flow_keep_the_existing_boundaries`で同一完全式の可変借用競合、直接の兄弟引数、別文、短絡境界を確認。既存借用入力は636条件のバイト比較でも維持。 |
| 3.1 | 本体別ID、保持集合、専用環境、記述子の転送 | 4→5→7→9→10→11→12→13 | `recursive`、`recursive_frames`、`forward`、`nested`、`retained_children`。再帰の別フレームは21、環境を交換した負対照は12。公開同期転送例は15。 |
| 3.2 | 許可する型・式の位置、`closure_typing.rs` | 3→5→12→13 | 返却・集成値格納・可変let・再代入を拒否。本文の返却・配列保存例は抽出後も両プロファイルでexit 1、位置付き診断、stdout空。 |
| 3.3 | 通常Cytlusの引数とextern/export署名の境界 | 3→11→12→13 | `external_c_boundaries_reject_callback_types`、CLI extern/export拒否、公開本文のextern拒否。`forward`のexport本体から内部への転送は実行成功。 |
| 3.4 | 子ごとのmove/return/defer状態と描画文脈 | 4→6→8→10→11→12 | `unit_defer`、`delayed`、`helper_names`。外側defer内で作る子自身のreturn/deferは実行可能。子のdefer内のreturn・deferは禁止。 |
| 3.5 | 使用位置の型検査、間接呼出しの型引数制限 | 3→5→12 | 別localへのコピー・型引数・比較・演算を個別に拒否。型注釈なし配列も`unannotated_array_elements_use_contextual_callable_checks`で拒否。CLI alias/比較もstdout空。 |
| 3.6 | defer遅延使用名、作成計画、専用環境の寿命 | 6→8→10→11→12 | `delayed`は93、`order`・`match`・`guard_statement`の未選択枝は副作用なし。登録に対応するdeferが同じ捕捉値を使用。作成だけでは子本体を実行しない。 |
| 4.1 | static helper、型付き記述子、自動記憶域 | 7→9→10→11→12→14 | 15入力×全16条件の240実行一致。環境交換16条件を検出。通常関数・捕捉版・extern対照の48objectを検査しheap/OSの新依存なし。 |
| 4.2 | 従来の直接呼出し・ID・名前・生成順 | 1→2–11→14 | 開始版と候補の363ファイル・318プログラム×2プロファイルで正常566・拒否70条件のexit・生成C・診断がバイト一致。標準14群は下表。 |
| 4.3 | `docs/LANGUAGE_SPEC.md`と`docs.py`の本文抽出 | 13→14 | 本文5例。受理例29/15、返却・配列保存・extern署名の拒否を通常/最適化Pythonの各10 CLI条件・8実行で確認。 |

タスク間の接続は、構文・型適格性の2→3、本体IDと捕捉の4→5、親子の借用・所有・制御の6、子だけの依存・具体化と保持の7、評価計画の8、宣言・環境・本体描画の9→10、同じ検証済み経路を公開する11、両プロファイルの専用検証12、公開本文13、今回の版固定14である。Task 6で残った子だけのchecked演算とTask 8で残ったC描画は、それぞれ7と9–11で接続された。Task 2–10の暫定ゲートの記述を、最終候補の未実装とは解釈しない。

## 既存636条件の互換性

元の正本は`target/nc11-evidence/compat/`。`identity.json`は開始版、信頼済み開始binary SHA、候補binary SHA、runner/helper/inventory、363入力のhash、318 entry、両プロファイル、Python・OSを固定している。`commands.json`は同じ相対入力名・argv・cwd、`baseline/`と`current/`は各条件のexit・生成C・stdout/stderrの生バイトを保持する。`summary.json`は正常566・拒否70、差分0。負対照3/3と復元後の636一致はTask 11の`compatibility.*`と`compat/negative-controls/`に保存されている。

開始binaryのSHA-256は`517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5`、最終候補は`416c6aece8e39cc8a83aa164c3353e4a0ad054540d68d2db8c41dc400fc096ff`。`D/compat-reuse-6y19rbhx/result.json`のsrc/Cargo全73ファイルと現在の実体は一致。今回も同じ保存観測に`python -X utf8 -B tests/nonescaping_closures/compat.py check target/nc11-evidence/compat`を実行しexit 0。`target/nc14-evidence/compat-check.{stdout,stderr}`と`commands.json`に残した。最終候補を新たに636回コンパイルしたという主張ではなく、入力・処理系・対象ソースが同一である先行測定の再照合である。

## 専用行列・診断・公開文書の再利用

Task 12の`candidate-hashes.json`にある111ファイルは現在と一致。`runtime-submission/results.json`の全34入力とoracleも一致し、751コマンド中の240実行を各生ログ・記録exit・Cytlusから定めたoracleと再照合した。240件すべて一致。GCC/Clang×C99/C23×O0/O2×hosted/freestandingの16条件で、freestandingは`-ffreestanding -fno-builtin`によりobject化して観測hostへリンクしている。厳密Cフラグは`-pedantic-errors -Werror=incompatible-pointer-types -Werror=implicit-function-declaration`。

| 証拠と実コマンド | 対象・観測・終了値 |
|---|---|
| `target/nc12-evidence/runtime-submission{.log,/results.json}`。`python -X utf8 -B tests/nonescaping_closures/runtime.py --output target/nc12-evidence/runtime-submission` | 15入力×16条件、240実行、751コマンド、exit 0。snapshot 29、delayed 93、empty_unit 44、aggregate 108、nested 9、recursive 110、guard_statement 79、unit_defer 123、recursive_frames 21、helper_names 39、retained_children 35、parameter_shadow 38。order/match/forwardはoracleの副作用列も一致。 |
| `target/nc12-evidence/final-controls-command.json`と`final-controls/results.json`。`python -X utf8 -B tests/nonescaping_closures/controls.py --compiler target/debug/cytlusc.exe --output target/nc12-evidence/final-controls` | 152コマンド、exit 0、passed true。環境を交換した16条件で21→12を検出。48objectの未解決symbolは通常版・捕捉版が空、外部listener対照だけlistenerを検出。 |
| `target/nc12-evidence/contracts.{stdout,stderr}`、`checks.json`。`cargo test --locked --offline --lib --test nonescaping_closures --test nonescaping_closure_flow` | lib 1,136、公開入口11、flow 3、計1,150件成功、exit 0。CLI tableは20入力×2プロファイルでexit 1・位置診断・stdout空を確認。 |
| `D/requirement-diagnostics/416c6aece8e39c/results.json` | Task 12で照合済みの補足測定。27入力×2プロファイル、禁止箇所の範囲内に位置診断、exit 1・stdout空。同一CLI実体。 |
| `target/nc13-evidence/final-normal/results.json`と`final-optimized/results.json`、各生ログ。`python [-O] tests/nonescaping_closures/docs.py --compiler target/debug/cytlusc.exe --output target/nc13-evidence/final-{normal,optimized}` | 各37コマンド、CLI 10条件、生成C 8実行、exit 0。GCC/Clang、C99・O2、両プロファイル。公開本文・docs.py・controls.py・CLIの4入力、各実行ツールの実体hashは現在も一致。 |

公開本文はTask 13の提出manifestと同じで、作成時コピー・同期転送・型と保存の制限を説明する。本文のしきい値だけ10へ変えたscratchでは期待29に対し9となり、通常・`-O`双方でexit 1、復元後はexit 0。Task 12の誤ったoracle 12、環境交換、listener消去の負対照と復元も通常・最適化Pythonで確認済み。生ログは各タスクの`oracle-efficacy.json`、`validation-records-v2.json`と各runディレクトリに保持する。

Task 13の提出manifestに対する差は`verification/task-13.md`への独立レビューと完了結果の追記だけで、公開本文・抽出試験・測定入力は一致した。`observations.json`に旧・現hashと理由を記録した。

## 標準14群・fmt・Clippy

標準検証は親が対象worktreeで`pwsh -NoProfile -File tests/run_compact.ps1`を1回実行した。開始2026-11-28T02:49:54Z、終了03:06:28Z、全体exit 0。`D/standard-14-5q5cybb3/{start.json,result.json,standard.stdout,standard.stderr}`が正本。開始時HEADは`004e5e1b9a6974db4153c6d40f927bb76da7019c`だが、Task 13の最終本文・runnerを含む853入力を開始時に固定している。終了HEADは最終候補`8a4a27e`、`changed_inputs: []`。今回も853入力を現在の実体と照合し、一致した。HEADの差でなく実際に検証したバイト列を再利用の根拠にした。

各群は直列実行。生ログは`target/test-logs/20261128T024955924Z-2058c5f4a5d44ceeac4a28c082308383/<群名>.{stdout,stderr}.log`の28ファイル。下表は標準runnerの実行対象と結果であり、前節の専用16条件を含むという意味ではない。実argvは固定した`tests/run_compact.ps1`にある。PowerShellの子スクリプトはすべて`-NoProfile -File`で起動する。

| 群 | 実行対象・引数 | 成功件数 | exit |
|---|---|---:|---:|
| rust | `cargo test --all-targets --no-fail-fast` | 2,019 | 0 |
| snapshot | `tests/snapshot/run_snapshot.ps1` | 124 | 0 |
| arith | `tests/arith/run_arith.ps1` | 9,564 | 0 |
| gcc-e2e | `tests/e2e/run_e2e.ps1 -Compiler gcc` | 124 | 0 |
| clang-e2e | 同runner、`-Compiler clang` | 124 | 0 |
| gcc-e2e-o2 | 同runner、`-Compiler gcc -Opt O2` | 124 | 0 |
| clang-e2e-o2 | 同runner、`-Compiler clang -Opt O2` | 124 | 0 |
| gcc-e2e-c23 | 同runner、`-Compiler gcc -Std c23 -Filter 25_*` | 1 | 0 |
| clang-e2e-c23 | 同runner、`-Compiler clang -Std c23 -Filter 25_*` | 1 | 0 |
| contract | `tests/test_output_contract.ps1` | 1 | 0 |
| order-contract | `tests/evaluation_order/test_matrix.ps1` | 142 | 0 |
| order | `tests/evaluation_order/run_matrix.ps1 -Standards c11` | 4 | 0 |
| float | `tests/float/run_float.ps1` | 18 | 0 |
| float-release | `tests/float/test_release.ps1 -CandidateLog <同runのfloat.stdout.log>` | 55 | 0 |

全群で失敗0・skip 0、Rustのignoredも0。各生ログの存在・hash・標準全体の終了値と853入力の照合は`target/nc14-evidence/standard-validation.json`に記録した。

最終版に対して`cargo fmt --all --check`と`cargo clippy --locked --offline --all-targets -- -D warnings`を実行し、ともにexit 0。Clippyは標準14群の終了後に実行した。`target/nc14-evidence/{fmt,clippy}.{json,stdout,stderr}`に実argv・cwd・exitと全119 Rustソース・試験およびCargo 2ファイルのhashを保存した。2検証の入力は一致し、最終提出時にも変更されていない。

## 複雑度

開始版から最終候補までの全変更ファイルを`git diff --name-only <開始版> HEAD`で列挙した。対応言語はRust・Python・Cの57ファイル。開始版に存在する28ファイルと、最終57ファイルの実体をそれぞれ`target/nc14-evidence/complexity-{before,candidate}/`へ固定した。同じcccc 1.8.0、設定、`.gitignore`、`--no-cache`でJSONと`--table`を実行し、4コマンドすべてexit 0。正確な対象一覧・hash・argv・cwdは`complexity.json`と`commands.json`、全出力は`{before,candidate}-cccc-{json,table}.{stdout,stderr}`。

| 対象 | ファイル数 | 関数数 | 認知的複雑度のsummary合計・最大 | 循環的複雑度のsummary合計・最大 | 解析エラー |
|---|---:|---:|---:|---:|---:|
| 開始版に存在する変更対象 | 28 | 3,070 | 4,029・53 | 6,543・49 | 0 |
| 最終候補の全対応対象 | 57 | 3,466 | 4,724・55 | 7,423・52 | 0 |

新設29ファイルには開始版の値がない。上表はccccの`summary`値をそのまま記録し、ファイルごとの値はJSONに残した。Task 12時点の`D/final-complexity-3j0lkhvv/`の開始28・候補56ソースはすべて今回とhash一致し、Task 13でdocs.pyの1ファイル・7関数が加わった。helper_namesと各host.cも一致した。

最大関数は`src/codegen.rs::render_expression_without_ordered_values`の認知的55・循環的52。`semantic.rs::analyze_statements`は54・31、`semantic/evaluation.rs::validate_blocks`は54・24。新設docs.pyの`check`は26・15、ファイル合計41・32。数値だけを下げる分割はしていない。`.cyt`は非対応のため未計測。Markdown・JSONもコード複雑度の対象外として`complexity.json`に列挙し、CytlusはCLI・厳密Cコンパイル・実行で検証した。

今回の証拠照合だけに使う`target/nc14-evidence/{audit,observations}.py`も別枠で測定した。2ファイル・8関数、認知的summary合計13・最大10、循環的合計15・最大6、解析エラー0。JSON/tableともexit 0で、`evidence-cccc*`に保存した。これらは製品の57ファイルに含めていない。

## 環境・制約と独立検証への引渡し

実行環境はWindows 11、rustc/cargo 1.100.0、Python 3.14.9、GCC 16.2.0、Clang 23.1.3、PowerShell 7.6.9、cccc 1.8.0。先行測定の版と実体は各`results.json`と`target/nc12-evidence/versions.json`、標準実行のツールパスは`D/standard-14-5q5cybb3/start.json`にある。今回の照合は同じworktreeと同じbinaryで行った。

構造グラフは対象worktreeと世代`2026-11-28T02:38:58Z`を確認した。先行記録の`00:29:04Z`から更新されているが、全57対象のうち56件はmetadata_changed、docs.pyはnot_tracked。scopesのcaptureの検索・両方向trace・snippetと全対象のcoverageを確認し、根拠は現在の実ソースと版固定したタスク記録・試験で補った。`coverage.json`に保存した。semantic配下には対象外の`patterns/coverage`除外領域もある。古いグラフの行番号や網羅性に依存しない。

今回、採用済み要件・設計と最終コードの新たな食い違いは見つからなかった。Task 13で旧文書の「関数を値として扱う構文は未提供」を通常関数名とC関数ポインタについての記述へ修正済み。Task 11にあるhostedのUnit mainが`void main`となる既存制約は開始版にもあり、今回の行列は観測hostまで実際にコンパイル・リンク・実行した。Linux実機・実UNC共有・公開先への投稿は今回確認していない。

機能全体の独立検証では、この版の実装・全21項の表・証拠の同一性と残る制約を判定する。正式承認、FEATURE_GO、タスクcheckbox、コミットは親担当であり、本記録の作成者は変更していない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: タスク14の最終候補と開始版の比較、標準検証、専用試験、全21項の対応表が独立レビューを通過した。
- EVIDENCE: 独立担当者が標準検証の853入力と28生ログ、専用行列の実行結果、本文例、fmt・Clippyの121入力、提出証拠のハッシュを照合した。互換比較を再照合して636条件差分0、開始28・候補57ファイルのccccを再実行して保存出力と一致した。
- GAPS: 機能全体の独立検証は後続の判定とする。
- NOTES: 全14タスクの完了を記録した。正式承認は保留。
