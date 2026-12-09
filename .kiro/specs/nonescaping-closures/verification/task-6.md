# Task 6 検証記録

## 対象とTask Brief

対象は `spec/nonescaping-closures`、開始HEAD `562bedfddc963d406522ccf436dadfd4c931be05` のTask 6だけ。要件1.3、1.4、2.3、2.4、2.6、3.4、3.6と、設計「捕捉と本体の解析」「意味解析から生成器へ渡すデータ」「要件と検証」を確認した。

要件 `f07a6f739a276abea4e4f2511991115bab69491e7ca3f82cf0e83028149d3fa3`、設計 `782b3b15f101fdca344ededd6b9b357a4e0c6e6051bab2175443e9739d32065f`、タスク `01b5d6b68499975c3723330e77f00a55618b9d5102f4e268b6a4188094075866` の仮承認と一致する。tasksの完了チェックを未完了に正規化して照合した。承認状態・tasks.md・spec.jsonは変更していない。

受入条件は、親の完全式が作成時の捕捉元root全体の読み取りを検査し、子本体の借用・所有・return・defer状態を親から分離すること。兄弟引数のコピーは許し、入れ子・短絡の同じ完全式にある競合は拒否する。子のローカルmove、捕捉先の部分更新・可変借用、親子の戻り値不足、defer内return・defer禁止を既存規則で検査する。外側deferで作るリテラルの捕捉元は後続のshadowから保護し、先に作った束縛を呼ぶだけなら捕捉元を再読しない。

実装・試験・この記録を完成範囲とする。有効な無名関数の公開コンパイルは、Task 11まで既存の位置付き暫定診断で止める。本タスクでは生成Cや実行結果を主張しない。

## 原因と変更

`ReferenceTable::collect_uses` はリテラルを空扱いし、親に捕捉読み取りを渡していなかった。`type_literal` は子の型付け表を保存していたが、子自身の完全式とmoveフローを検査していなかった。外側deferの使用名にも捕捉元が登録されていなかった。

- `references.rs` は作成span・root宣言・自由変数の診断spanを記録する。競合の所属と評価境界には作成spanを使い、診断は該当rootの最初の使用位置を指す。root全体を読むため、捕捉でfield aを使い同じ完全式でfield bを可変借用する場合も拒否する。子本体の借用表は親へ統合しない。
- `closure_typing.rs` は子の完全式をその子の参照表で検査し、既存 `MoveFlow` を新しい状態・deferフレームで実行する。捕捉元はコピー型だけを許す既存判定を再利用し、親の所有状態を消費しない。検査結果は `LiteralTyping.moves` に保持する。
- move検査へ渡す宣言表だけに捕捉型を補う。公開する子の宣言表は子自身の宣言だけを保持する。初版でこの契約の既存テストが失敗したため、期待値を維持してmove入力専用のcloneへ修正した。失敗の要約と修正理由は `first-lib-failure.txt` に保存した。初回の完全ログは成功再実行で上書きしたため、この失敗についてはツール出力の抜粋のみが残る。
- `DeferShadowFrames::record_binding` を既存の名前記録と捕捉元記録で共有する。宣言がdefer登録より前かを調べる既存条件を保ち、defer自身の内部にある後続letを一律に禁止しない。推移捕捉も同じ宣言と名前を中継する。

部分更新・可変借用の拒否とreturn/deferの関数境界はTask 5の実装を再利用した。初回では生成器とgeneric呼び出しworklistは変更しなかった。独立レビュー後の署名準備接続は後述する。

## REDと受入試験

`tests/nonescaping_closure_flow.rs` に42入力を固定し、hosted/freestanding双方の公開APIで検査した。異常系は本来の診断と有効なspanを要求し、暫定診断へ落ちた場合は失敗する。正常系は暫定診断だけであることを要求する。別試験では捕捉、root全体、二度目のmove、shadow宣言の正確なspanを照合する。

実装前の `cargo test --locked --offline --test nonescaping_closure_flow` はexit 101。42入力のうち14入力で本来のエラーがなく暫定診断になった。入れ子・推移捕捉・別field競合、deferの捕捉元shadow、短絡AND/OR、子のdouble move・分岐move・defer保護move、捕捉や入れ子リテラルの後のmoveを含む。`target/nc6-evidence/red.log` と `red.exit` に保存した。

修正後は42入力×2プロファイルと位置試験が成功した。兄弟引数、別root、別文、if本体の分離、先に作った束縛のdefer呼び出し、defer内部の後続let、子自身のdefer、move後の再代入も正常対照に含む。

## 初回の検証結果

以下の保存先はすべて `target/nc6-evidence/`。コマンドごとの `*.json` にargv・終了値・実行時間・cwd・PATH、`*.stdout` と `*.stderr` に生出力を保存した。

| 検証 | コマンド・ログ | 結果 |
|---|---|---|
| ライブラリ | `cargo test --locked --offline --lib`、`lib-tests.*` | 1108件成功、exit 0 |
| 専用統合 | `cargo test --locked --offline --test nonescaping_closures --test nonescaping_closure_flow`、`related-tests.*` | 既存11件と新規2件成功、exit 0 |
| 関連契約 | `cargo test --locked --offline --test second_class_references --test move_types --test defer_statements --test readonly_array_slices --test generic_function_diagnostics --test generic_function_modules --test generic_types_contract --test diagnostics --test type_diagnostics --test modules_cli`、`boundary-contracts.*` | 10群281件成功、exit 0 |
| 実CLI | `python -X utf8 -B target/nc6-evidence/cli.py`、`cli.*`、`cli-results.json`、`cli/` | 42入力×両profile、84/84。すべてexit 1、stdout空。本来のエラーと正常入力の暫定停止を区別 |
| 互換比較 | `tests/nonescaping_closures/compat.py run`、`compatibility.*`、`compat/` | Task 1の636件すべて一致。負対照3/3検出、復元後も636件一致、exit 0 |
| 互換証拠再検査 | `python -X utf8 -B tests/nonescaping_closures/compat.py check target/nc6-evidence/compat`、`compatibility-check.*` | exit 0 |
| fmt | `cargo fmt --all --check`、`fmt-check.*` | exit 0 |
| Clippy | `cargo clippy --locked --offline --all-targets -- -D warnings`、`clippy-final.*` | exit 0 |
| build | `cargo build --locked --offline`、`build.*` | exit 0 |
| 差分 | `git diff --check`、`diff-check.*` | exit 0 |

互換比較は固定開始実体 `../wt-readonly-array-slices/target/debug/cytlusc.exe` の信頼済みSHA-256 `517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5` と候補 `target/debug/cytlusc.exe` を絶対パスで渡した。`compatibility.json` が完全なargvを持つ。`--negative-controls` を付け、開始版自身の観測から採取したbaselineと候補の終了値・生成C・診断を比較した。

親が同じ候補実体で実行した独立CLI観測も読み取った。`../closure-flow-controls-9d4_4ivn/70c74d80bebe/result.json` は52/52、`../closure-defer-flow-1mf20bkh/70c74d80bebe/results.json` は32/32、同ディレクトリの `places-70c74d80bebe/results.json` は複数root・孫本体を含む位置診断14/14。これらは親の観測であり、上記の自分の実行とは分ける。JSONのコピーを専用証拠フォルダにも保存した。

## 初回実体・環境・索引

初回候補のSHA-256は `70c74d80bebe6efdb2cf39dcdf83f0c1cd9af53dd80049ca66257a5141bc53e2`。`provenance.json` はHEAD・変更ファイルのハッシュ・差分ハッシュ・toolchainを持つ。初回のファイル別ハッシュは `pre-review-tested-source.json` に保存した。src・tests・Cargo・build.rsの803ファイルを対象とし、正規化一覧のfingerprintは `ec5fccba536e0c13de6e7fac81c8a0f53d70912fa4092dc6517c0b6b07ae1339`。初回検査で不変を確認した。

Windows x86_64-pc-windows-msvc、rustc/cargo 1.100.0、Python 3.14.9、cccc 1.8.0、PowerShell 7.6.9。`run.py` は `C:/build/.cache/codex-runtimes/codex-primary-runtime/dependencies/native/powershell`、`C:/msys64/ucrt64/bin`、`C:/msys64/clang64/bin` をPATHの先頭へ追加して子プロセスへ渡す。Rustはprofileのcanonicalize警告を出したが、上記の成功コマンドはすべてexit 0。検証群は直列実行した。

graphのlist_projects/index_statusで対象worktreeと索引世代 `2026-11-27T22:53:13Z` を確認した。参照完全式とmove検査のsearch_graph・trace_path・snippetを調べたが、coverageは既存5ソースがmetadata_changed、closure_typingと新規試験がnot_trackedだった。根拠は実ソースで補完した。索引にないことをコードの不存在とは扱っていない。

## 初回の複雑度

同じ7ファイルをcccc 1.8.0で変更前後に `cccc --no-cache --table <files>` とJSON出力で測定した。`cccc-before.*`、`cccc-after.*`、`cccc-delta.json` に保存。両方exit 0、7ファイル、parse_error_count 0。関数数857→861。認知的複雑度・循環的複雑度の順で、`type_literal` は24/18→28/20、`collect_uses` は33/23→38/25。新設 `check_literal` は3/3、`record_binding` は3/3。数値を下げるための責務分割は行っていない。

## 独立レビュー後の修正と最終検証

独立レビューの必須指摘を採用した。子本体の前後に確定した二度のmoveがあっても、`id::<i32>(2)` が1回あると所有検査全体が止まり、暫定診断だけになっていた。子のgeneric呼び出しtargetが署名準備へ届かず、呼び出しの型情報が欠けるため、MoveFlowの全体事前検査が不成立になっていた。

未完成の表を渡すことや未解決呼び出しの読み飛ばしは行わず、署名情報の欠落を直した。`AnalyzedBodies::generic_call_targets` は親子の独立した意味表から署名準備用targetだけを集める。`collect_block_calls` は子・孫でも、所有する通常関数の型文脈と既存の `prepare_call` / `substituted_signature` を使う。未使用generic宣言にも適用するため、明示型引数呼び出しの検出入口を子へ再帰させた。`check_body` の準備完了確認も、子自身の表に記録された型付け済み呼び出しを認識する。

これはTask 6の正常な所有検査へ不可欠な署名情報の接続である。MoveFlowの完全な入力を要求する条件は維持し、未解決型をcopyと仮定していない。署名と実際の宣言IDを既存の規則で扱い、架空の実体IDを作っていない。Task 7のworklistの辺追加、子からのみ呼ぶ関数の実体予約、展開停止検査との接続、保持集合は本修正の対象外。生成器も変更していない。

追加受入試験は16種類の所有状態を、通常関数・子・孫・未使用generic宣言・具体化済みgeneric関数の5文脈と2プロファイルで照合する。前後・間にあるgeneric呼び出し、型注釈、条件分岐と復帰、defer保護、再初期化、`pass::<Handle>(h)` による同じ根の消費と戻り値の再使用、`look::<Handle>(&h)` による参照渡しを含む。二度目の使用箇所の正確なspanを要求する。

`cargo test --locked --offline --test nonescaping_closure_flow generic_signatures_preserve_known_move_paths_in_each_body -- --nocapture` は修正前にexit 101。子の二度目のmoveに対し暫定診断だけだった。`review-red.*` に完全な生ログを保存した。途中で準備完了判定によるpanicと未使用generic宣言の入口欠落も検出し、`review-green.*` と `review-green-3.*` に失敗を保持した。修正後の160観測は `review-green-4.*` で成功している。期待値は弱めていない。

以下は最終候補 `23591c07d90528ae36db895c8c2a015bd246780cca09b8b1caa0c766c026b75d` の結果。完全なargv・終了値・生出力は従来と同じ証拠フォルダに保存した。

| 検証 | ログ | 結果 |
|---|---|---|
| `cargo test --locked --offline --lib` | `review-lib.*` | 1108件成功、exit 0 |
| 専用統合2ファイル | `review-integration.*` | 既存11件、新規3件成功、exit 0。新規試験は42入力×両profile、4位置×両profile、16所有状態×5文脈×両profileを検査 |
| 前掲の関連10群 | `review-contracts.*` | 281件成功、exit 0 |
| 従来42入力の実CLI | `review-cli.*`、`review-cli-results.json`、`review-cli/` | 84/84成功、実コンパイラexit 1、C出力なし |
| 追加80入力の実CLI | `review-generic-cli.*`、`generic-cli-results.json`、`generic-cli/` | 160/160成功。正常な通常関数はexit 0とC出力、正常な無名関数は暫定停止、違反は正位置の所有診断でexit 1、C出力なし |
| 互換比較と負対照 | `review-compatibility.*`、`review-compat/` | 636件一致、負対照3/3検出、復元後636件一致、exit 0 |
| 互換証拠check | `review-compatibility-check.*` | exit 0 |
| fmt、Clippy、build | `review-fmt-check.*`、`review-clippy.*`、`review-build.*` | 前掲と同じコマンド、すべてexit 0 |
| 差分 | `review-diff-check.*` | exit 0 |

`review-provenance.json` に開始HEAD、変更した9ソースと試験ファイル、候補実体、差分のハッシュを保存した。`tested-source.json` と `tested-source.sha256` は最終候補に更新し、803ファイルの正規化一覧のfingerprintは `1f0c1fb96e32121593b937b2327cf3f510c1b45bdc9af5c6e9fbef0a018c7763`。最終検査で不変を確認した。初回実体の証拠は `pre-review-*` と既存の初回ログに残した。

追加3ソースのcoverageもmetadata_changedのため、実ソースで補完した。複雑度は同じ最終10ファイルをcccc 1.8.0、同じ設定で再測定し、`review-cccc-before.*`、`review-cccc-after.*`、`review-cccc-delta.json` に保存した。両方exit 0、10ファイル、parse_error_count 0、関数数977→983。新設 `generic_call_targets` と `has_typed_call` は認知的複雑度1・循環的複雑度2、`collect_block_calls` は7・6。既存の `collect_body_calls` は4・5から0・1となり、再帰するblock走査へ委譲する。複雑度低下を目的とした分割ではない。

親の同一候補実体による独立CLI観測も確認した。従来52件、defer32件、位置14件、追加の通常関数と子の所有フロー60件がすべて成功。元JSONは `../closure-flow-controls-9d4_4ivn/23591c07d905/result.json`、`../closure-defer-flow-1mf20bkh/23591c07d905/results.json`、同親ディレクトリの `places-23591c07d905/results.json`、`independent-move-23591c07d905/results.json`。コピーを `review-parent-*` に保存した。

## 独立再レビュー

タスク6の再レビュー結果は APPROVED。所有検査で使うジェネリック関数の置換済み署名を子と孫の本体にも渡すことで、指摘された二重moveを実際の再使用位置で検出した。通常関数・子・孫・未使用のジェネリック関数宣言・具体化した関数を含む追加160件で、誤って正常な参照渡しや再初期化を拒否しないことも確認した。実体予約と到達可能性はタスク7に残る。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: 捕捉元の読み取りを作成時の完全式で検査し、子本体の借用・所有・戻り値・deferを検査するタスク6の実装が独立再レビューを通過した。
- EVIDENCE: 修正候補23591c07d905の内部1108件・専用14件・関連281件、CLI244件、既存入力636件の互換と負対照3件を確認した。親の独立CLIは158件成功。レビューで803入力・候補実体・対象文書を照合した。詳細は上記の検証記録にある。
- GAPS: 子本体の依存収集、具体化と到達可能性はタスク7で扱う。子または孫だけが使うchecked演算でのコンパイラ異常終了は同工程の再現入力として保存した。生成Cの実行と機能全体の標準14群は後続工程で確認する。
- NOTES: 要件・設計・タスク本文は仮承認時の版と一致する。正式な承認は保留。
