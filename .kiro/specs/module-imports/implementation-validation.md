# module-imports 実装検証

2026-11-07 JST。branchは`feat/module-imports`（`freestanding-profile`のPR #46の上に積む）。対象revisionは`5be5924a7b4d3557f9bec316085bdf44f8d3fbfd`。工程は[委任](workflow-delegation.md)に基づく仮決定で進めた。この判定はfeature検証であり、利用者の正式承認・merge・releaseを含まない。

環境はWindows 11 Home X64、PowerShell 7.6.9、Rust 1.99.1、MSYS2 UCRT64のGCC 16.2.0・Clang 23.1.3。gccを使う検証はBashツールから`pwsh`で起動した。

## 判定

- DECISION: GO
- 最初の統合レビュー（Codex、読み取り専用、`f8d9b5e`）はNO-GO。Major 2件・Minor 3件を指摘し、Major 2件とMinor 1件を実測で再現した。`3460c09`で修正した。
- 修正の再レビュー（Codex）はNO-GO。大小文字を区別しないファイルシステムでrootを異なる綴りで指定した場合に、moduleがrootを再importして生じる循環の検出位置が要件1.6とずれる（Minor）。`5be5924`で修正した。
- `5be5924`の再レビュー（Codex）はGO。新規の指摘なし。
- 要件とtestの対応表はGemini（agy researcher）が作成した。指摘されたAC 1.2・2.3・2.8・1.8に対するtestの不足（診断の位置やC不出力の未確認、`import 1;`と`fn import()`のtestの欠落）は`3460c09`で補った。

## 検証結果

| 検査 | 結果 | 証拠 |
|---|---|---|
| 標準検証 `pwsh -NoProfile -File tests/run_compact.ps1`（`5be5924`） | 14段すべて成功、全体exit 0（Rust 1,157件、snapshot 120、arithmetic 9,564、gcc/clang E2E × O0/O2 各120、C23名前 各1、出力契約 1、matrix契約 140、matrix 4、float 18、float-release 47） | `target/mod-task34c/standard.log`、`target/test-logs/20261106T152222829Z-75226010c6d14707aff90f8e376c90b2/` |
| `pwsh -NoProfile -File tests/modules/run_matrix.ps1` | exit 0。9 case（`entry_main_shadow`を追加）の変換18件と、16構成×9 caseの`main.cyt`と`flat.cyt`の終了コード・標準出力の一致144件で失敗0 | `target/mod-task34c/modules.log`、`target/test-logs/modules/20261106T153929897Z-19188/summary.json` |
| `pwsh -NoProfile -File tests/freestanding/run_matrix.ps1` | exit 0。構文960（120入力×gcc/clang×C99/C11/C17/C23）、handlerの実行64 | `target/mod-task34c/freestanding.log`、`target/test-logs/freestanding/20261106T154034910Z-45072/` |
| `pwsh -NoProfile -File tests/repr_c/run_matrix.ps1` | exit 0。16/16構成 | `target/mod-task34c/repr_c.log`、`target/test-logs/repr-c/20261106T154254302Z-50828/` |
| `cargo fmt --all -- --check`・`cargo clippy --all-targets -- -D warnings` | どちらもexit 0 | `target/mod-task34c/fmt.log`、`clippy.log`、`summary.txt` |
| cccc 1.8.0（変更Rust 16ファイル、`--no-cache`） | exit 0、1,627関数、解析エラー0 | `target/mod-task34c/cccc_after.json`、`cccc_before.json`（`ca024ea`）、`cccc_diff.txt` |

修正前の`f8d9b5e`でも同じ一式はすべてexit 0だった（`target/mod-task34/summary.txt`）。統合レビューで指摘された欠陥は、既存のどのtestも検出できていなかった。

cccc（認知/循環、`ca024ea`→`5be5924`のうち値8以上）: `collect_globals` 24/16→32/22、`type_struct_literal` 9/9→23/16、`resolve_type` 6/5→17/11、`type_call` 13/10→17/15、`cnames::build` 34/21→35/21、`codegen::generate` 21/19→24/20、新規の`modules::load_file` 20/14、`collect_and_allocate_fixed_names` 15/9、`validate_and_merge_fixed_names` 16/7。`type_assign`は`f8d9b5e`で26/14まで増えていたが、修飾名の診断を`report_qualified_non_value`（3/5）へ共通化して8/9になった。`type_expression`も22/24から4/19になった。残る複雑度の増加はmoduleごとの表引きと固定名の分岐によるもので、関数を分割しても責務が減らないためそのまま残した。

## 統合レビューの指摘と対応

| 重さ | 指摘 | 対応 |
|---|---|---|
| Major | 別moduleの仮引数・local・fieldに`main`があると、rootの`main`が`cytlus_main`へ改名されてCの入口が消える | rootの`main`関数を改名しない（`src/cnames.rs`）。unit test 2件、matrixの`entry_main_shadow`でlink・実行まで確認 |
| Major | import名の完全一致（1.5）がrootにも適用され、Windowsで`cytlusc FLAT.cyt`が失敗する（4.7に反する） | 完全一致はimport名だけに適用し、rootはファイルシステムの比較で読む。rootの読み込みの誤りは与えたpathで表示する（4.2） |
| Minor | 予約名で拒否した宣言を修飾名で値・代入先に使うと「undefined name」が追加される | 値・代入先の診断を1つのhelperにまとめ、`Rejected`では診断を出さない |
| Minor | 設計のModuleCNames規則3(c)と実装の範囲が違う | 下の「記録上の差異」に記録（コードに従う） |
| Minor | 設計のSecurity Considerationsはsymlink経由の読み込みを防がない | 下の「記録上の差異」に記録 |
| Minor（再レビュー） | 大小文字を変えて与えたrootへの循環importで、rootを2回読み、循環の位置がずれる | rootを大小文字の違いを許して読んだ場合だけ、完全一致したimport名をrootと照合する（`5be5924`）。test 2件 |

## 要件の対応

| AC | 実装 | test | 実行の証拠 | 文書 |
|---|---|---|---|---|
| 1.1, 1.7, 4.1 | `src/modules.rs` `Loader` | `load_order_is_depth_first`、`diamond_import_loads_file_once_and_assigns_module_ids`、`case_folded_root_cycle_reports_the_closing_import` | matrix `diamond_import` | LANGUAGE_SPEC |
| 1.2, 1.8, 2.2, 2.3, 2.6 | `src/parser.rs` | 構文の各誤りの位置・件数・C不出力、`an_import_without_an_identifier_is_one_diagnostic`、`import_cannot_be_used_as_an_identifier`、`pub_stays_usable_as_an_identifier`、`a_member_access_in_an_if_condition_is_unchanged_without_an_import` | — | LANGUAGE_SPEC |
| 1.3–1.6 | `src/modules.rs` | 重複・不正な名前・欠落・大小文字の不一致・自己/間接/rootの循環（各位置・件数・C不出力）、`root_read_does_not_require_an_exact_directory_entry` | — | LANGUAGE_SPEC |
| 2.1, 2.4, 2.5, 2.11, 2.12 | `src/semantic.rs`、`src/semantic/typing.rs` | 修飾付きの呼び出し・struct・型、moduleの中の修飾なしの参照、rootの`pub` | matrix `struct_cross_module`、`overflow_trap` | LANGUAGE_SPEC |
| 2.7–2.10 | `src/semantic/typing.rs`、`src/semantic.rs` | 非公開・未定義・再公開なし・型の可視性・importしていないstructの値（各位置・件数・C不出力） | — | LANGUAGE_SPEC |
| 3.1, 3.6, 4.8 | `src/cnames.rs`、`src/codegen.rs` | 同名の宣言、固定名との同名、struct定義の依存順、rootの`main`の維持 | matrix `same_named_decls`、`c_name_corner_cases`、`c_name_global_clash`、`entry_main_shadow` | — |
| 3.2, 3.5 | `src/semantic.rs`、`src/semantic/scopes.rs` | module名の隠蔽、root以外の`main`（各位置・件数・C不出力） | — | LANGUAGE_SPEC |
| 3.3, 3.4 | `src/semantic.rs` `validate_and_merge_fixed_names`、`src/cnames.rs` | 同signatureのexternの統合とprototype 1件、各衝突の後の宣言への診断 | matrix `merged_extern`、`export_from_c_main` | LANGUAGE_SPEC |
| 4.2–4.4 | `src/source_map.rs`、`src/diagnostic.rs` `render_in` | 表示path、段階の規則、ファイルをまたぐ順序、`root_read_error_preserves_the_given_path` | — | — |
| 4.5, 4.6 | `src/main.rs`、`src/lib.rs` `compile_program` | CLIの2ファイル・`--freestanding`、in-memoryの`ModuleSource` | matrixの変換 | LANGUAGE_SPEC |
| 4.7, 6.3 | `import`がなければ従来の経路 | snapshot 120件、既存の全test、`root_path_case_follows_the_filesystem_read_semantics` | 標準検証14段 | LANGUAGE_SPEC |
| 5.1–5.3 | — | — | 文書の例の実行（`target/mod-task33/run.log`） | LANGUAGE_SPEC「モジュール」、README×2、steering |
| 6.1–6.4 | `tests/modules.rs`、`tests/modules_cli.rs`、`tests/modules/run_matrix.ps1` | 上記 | 上記 | — |

実行時の証拠がなくtestだけで示すACは、拒否の規則（1.2–1.6、2.3、2.7–2.9、3.2、3.4、3.5）と診断の表示（4.2–4.4）である。いずれもCを出力しないことをtestで確かめている。

## 記録上の差異（コードに従った）

2026-11-07、以下のうち設計に関する5件（3(c)の範囲、rootの`main`、完全一致とrootの扱い、symlink、`TypeSyntax::Named.module`の型）は、design.mdをコードに合わせて改めた（承認時のhashは`spec.json`の`reviewed_artifact_sha256`に残す）。

- 設計のModuleCNames規則3(c)は「別のmoduleのいずれかの位置で使われている綴り」と規定しているが、実装は別moduleの仮引数・local・fieldだけを(c)で扱い、トップレベルの同名は(b)（読み込み順で後の宣言だけを改名）で扱う。生成Cの衝突は起きない（`same_named_decls`は`Item`と`cytlus_Item`を出す）。
- 設計の規則3–4は「rootの宣言も3の規則に従う」とするが、rootの`main`関数はCの入口なので改名しない。rootはどのmoduleからもimportできないため、別moduleの`main`という局所名に隠されても参照先は変わらない。
- 設計のModuleLoaderはファイルを「解決したpathで1回だけ読む」とし、名前の完全一致を`exists_exact`で確かめるとする。実装は完全一致をimport名だけに適用し、rootは与えられたpathをファイルシステムの比較で読む。大小文字を許して読んだrootは、完全一致したimport名と大小文字を無視して照合する（ASCIIのみ）。
- 設計のSecurity Considerationsは「root外のファイルを読まない」とするが、`..`と区切り文字を含む名前を拒否するだけで、同じdirectoryのsymlinkが外部を指している場合はその先のファイルを読む。
- 設計は`TypeSyntax::Named.module`を`Option<Identifier>`とするが、実装は`Option<String>`（`types`から`ast`への依存を避けるため。task-1.2の記録）。
- `fn import() {}`は診断が2件になる（関数名の誤りと、`import`の位置の誤り）。`fn struct() {}`や`fn extern() {}`と同じ既存のエラー回復の挙動であり、testは現在の2件を期待値として固定している。
- tasks.mdは承認後にチェックボックスだけが変わった（`[x]`を`[ ]`へ戻すと承認時のhash `c5b716af…`と一致する）。requirements.mdは承認時のhashのまま。design.mdは上記5件を実装に合わせて改訂しており、改訂後のhashと変更内容は`spec.json`に記録している。
- 個別taskの独立レビューは、2.4・3.1・3.2で省き、1.3は修正後の再レビューをしていない。feature全体の差分をCodexが統合レビューし、2回の再レビューまで行った。

## 未確認

- 大小文字を区別するファイルシステムでの実機の実行。2026-11-07、Windowsの`cytlusc`（`5be5924`以降）でWSLのext4（`\wsl.localhostUbuntu...`、大小文字を区別する）上の入力を読み、rootを`ROOT.cyt`と指定すると従来どおり「Error reading file」で失敗すること、完全一致のrootはexit 0、`import Geo;`と`geo.cyt`の組はimport名の位置に「not found」を出すことを確かめた。PRのCI（Ubuntu）でも`cargo test`は成功した。さらにWindows上で`x86_64-unknown-linux-musl`向けに静的linkした`cytlusc`（`rust-lld`）をWSL（Ubuntu）で直接実行し、同じ3件と、rootへ戻る循環（`a.cyt`の`import main`に`main -> a -> main`）を確かめた。生成Cのbuildと実行は、CI（ubuntu-24.04、gcc-14・clang-18）に追加した`tests/modules/run_matrix.ps1`の段で確かめた（`03c81bd`のrun 42292575424で成功）。
- symlinkを含むdirectoryでの読み込み。Linuxの`cytlusc`はsymlink（`a.cyt -> ../outside/a.cyt`）の先を読み、root外のファイルのmoduleをcompileする（exit 0）。designのSecurity Considerationsの改訂どおり、読み込み先の物理的な位置は検査しない。WindowsのbinaryからWSL上の相対symlinkは解決できず、読み込みの誤りの診断を出してCを出力しない。
- 個別task 2.4・3.1・3.2の独立レビュー（上記）。
- 利用者の逐語レビュー。`human_reviewed=false`のまま。
