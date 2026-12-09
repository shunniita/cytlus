# Task 9: 署名、環境、helperの標準C宣言

Task 9の実装・対象試験・独立レビューが完了した。本体のC描画と実行はTask 10、公開CLIの有効化はTask 11に残る。開始HEADは `205bf15c18f5922637ce81ffdb7eb88bfcb48664`、開始時の作業ツリーはcleanだった。次の測定はタスク完了を記録する直前の候補に対して行った。

## Task Briefと対象契約

要件1.1、1.5、1.6、2.2、3.1、4.1、4.2を確認した。設計には節番号がないため、「型と名前解決」「意味解析から生成器へ渡すデータ」「作成と呼び出しのC表現」「エラー処理と実装の検証」を参照する。

受入条件は、検証済みプログラムから必要な完全型、具体署名ごとの記述子、リテラルごとの環境型と専用保存先、static helperのprototypeを順に生成すること。同じ署名を共有し、別moduleのnominal型と別の具体化を区別する。配列・タプル・struct・enumの値型、構造体や配列の戻り値、Unit戻り、空環境を扱い、未使用moduleと生成名の衝突を除外する。公開CLIの暫定診断と既存入力のCを保持する。

要件・設計・tasksのLF正規化と完了checkbox正規化後のSHA-256は、仮承認の `f07a6f73…`、`782b3b15…`、`01b5d6b6…` と一致した。完全値は `target/nc9-evidence/approval-hashes.json` にある。

## 検証済みの生成経路へ宣言を接続した

- `src/cnames/closures.rs` は具体署名とBodyIdに対応する名前を既存NameRegistryから確保する。署名の比較にはResolvedTypeを使い、捕捉レイアウトを含めない。環境型、保存先、helper、環境引数、捕捉fieldを記録する。空捕捉では環境型と保存先を確保しない。
- `src/cnames.rs` は既存の名前をすべて割り当てた後に無名関数の名前を追加する。リテラルの仮引数と内部ローカルも占有名と既存の改名処理の対象にした。環境の保存先を式tempの共有slotへ登録しない。
- `src/codegen/closures.rs` は型付き関数ポインタと `const void *` を持つ記述子、型付き捕捉fieldを持つ環境型、static helperのprototype、親BodyIdごとの自動記憶域の宣言を生成する。関数ポインタのキャストを使わない。引数0個でも環境引数は残り、Unit戻りはvoidになる。
- `src/codegen.rs` のgenerate_declarationsは、既存の完全型、記述子と環境型、通常prototype、helper prototypeの順に描画する。generate_functionは通常本体の専用環境を関数フレームへ宣言する。値の初期化と子本体の描画は今回追加していない。
- `src/validated.rs` のhas_callablesで、リテラルを持たず関数型の仮引数だけを持つプログラムも判別する。新構文の生成器はdefaultと明示KeepSetの双方で同じ保持集合を使う。解析済みモデルを既存の解析処理から取得できるよう、analyze_programの可視性をcrate内へ広げた。公開CLIは引き続きvalidate_for_compilationの暫定診断で停止する。
- `src/struct_graph.rs` は署名内の引数・戻り型も完全型の収集対象にした。従来のappend_aggregate_definitionsはFunctionを再帰しなかったため、署名だけに現れる `[i16;3]` と `([i32;5],bool)` のwrapperが欠落していた。共通の型収集処理で修正した。

内部試験は実際に解析したValidatedProgramをCodeGeneratorへ渡し、generate_declarationsとgenerate_closure_storageを呼ぶ。テストだけの代替生成器や公開CLIの解除flagは追加していない。

## REDと対象試験

`target/nc9-evidence/` に、各コマンドのargv・cwd・PATH・終了値・時間・実体SHA-256と、完全なstdout/stderrを保存した。実装前の受入試験は `red-layout.*`。`cargo test --locked --offline --lib closure_declarations_share_signature -- --nocapture` が関数型のC表現のunreachableでexit 101になった。最初に公開側validate_programを使った試験が暫定診断で止まった記録も `red-declarations.*` に保持した。

`red-signature-aggregates.*` は署名内だけの集成型を使う受入試験でexit 101。「Arrayのwrapper名なし」を検出した。関数型への再帰を追加後、`green-signature-aggregates.*` で成功した。実装途中のコンパイルエラー、fixtureのgeneric呼び出し構文の誤り、通常の具体化prototypeも数えた試験の誤りは初回ログに残した。最終試験は各helperのprototypeを個別に照合する。

恒久試験7件は `src/codegen/closures.rs`。同署名の2環境、署名内だけの集成型、Unitとゼロ捕捉、入れ子を含む2具体化、別moduleの同名struct、未使用module、extern・export・typedef・内部変数との名前衝突を検査する。配列・enum・tupleを捕捉する2環境には既存 `tests/nonescaping_closures/evaluation/{aggregate,lib}.cyt` を使う。保存先が式tempに含まれないこと、親BodyIdが異なる保存先を混ぜないことも検査する。

## 検証結果

| 対象 | コマンド・生ログ | 結果 |
|---|---|---|
| 全libと関連28群 | `final-contracts.*`。`cargo test --locked --offline --lib` と28個の `--test`。完全argvはJSON | lib1,134件、統合529件、計1,663件成功、exit 0 |
| 実C宣言と保存先 | `c-declarations.*`、`c-layout.json`、`c-layout/`。`python -X utf8 -B target/nc9-evidence/check-c.py` | 12入力×GCC/Clang×C99/C23の48件でオブジェクト化成功、exit 0 |
| 既存入力の互換 | `compatibility.*`、`compat/`。`tests/nonescaping_closures/compat.py run` に信頼済み開始実体と候補、`--negative-controls` を指定 | 566正常・70拒否、計636件の終了値・生成C・診断が一致。負対照3/3検出、復元後636件も一致、exit 0 |
| 互換記録の検査 | `compatibility-check.*`。`python -X utf8 -B tests/nonescaping_closures/compat.py check target/nc9-evidence/compat` | exit 0 |
| build | `build.*`。`cargo build --locked --offline` | exit 0 |
| fmt | `fmt.*`。`cargo fmt --all --check` | exit 0 |
| Clippy | `clippy.*`。`cargo clippy --locked --offline --all-targets -- -D warnings` | exit 0 |
| 差分 | `diff-check.*`。`git diff --check` | exit 0 |

C宣言の試験は実生成した型・prototype・保存先を使い、`-pedantic-errors -Werror=incompatible-pointer-types -Werror=implicit-function-declaration -c` で検査した。freestanding入力には `-ffreestanding -fno-builtin` を指定した。この検証は宣言の妥当性を対象とし、無名関数本体のC実行を検証済みとはしない。

## 親による独立測定

親の `../closure-declaration-controls-2sgo_75m/candidate-qb9zrq6v/` は、defaultと明示KeepSet、両profile、署名だけの入力、未使用module、型名と変数名のshadow等36条件を検査した。GCC/ClangとC99/C23の144コンパイルが成功した。実生成nominal記述子に署名の一致する試験用helperを与えた正対照8件は成功し、異なる引数型・戻り型のhelperへ置き換えた負対照8件はCコンパイルが拒否した。実生成名をextern、型、import関数、リテラル内変数へ戻す4系統でも衝突回避を確認した。

根拠は同ディレクトリの `c-contracts/results.json`、`nominal-abi/results.json`、`collision-results.json`、`snapshot.json`。現在の71 Rustソースと比較し、差は `src/codegen/closures.rs` のテスト部分だけで、本番部分は同一であることを照合した。これは親の測定であり、上表の担当者による48コンパイルとは区別する。

## 複雑度、照合値、未確認範囲

cccc 1.8.0で既存4ファイルを開始HEADの複写と最終候補で比較した。`baseline-full-cccc-{table,json}.*`、`final-cccc-{table,json}.*` は同じ対象・設定、`--no-cache` で実行した記録である。全コマンドexit 0、4ファイル681→685関数、解析エラー0。新設2ファイルは `new-cccc-{table,json}.*` で32関数、解析エラー0、exit 0だった。合計6ファイル717関数を測定した。

認知的複雑度／循環的複雑度は、既存build_with_keep_setが47/29→47/29、append_aggregate_definitionsが12/7→17/9、with_keep_setが1/2→5/5。新設add_bodyは4/3、generate_closure_typesは2/3、generate_closure_prototypesは0/1、generate_closure_storageは1/2だった。型収集の再帰と保持集合の判定が増えた分を示す。数値だけを下げる分割は行っていない。

MCPの専用checkoutと世代 `2026-11-28T00:29:04Z` を確認し、名前割当の呼出元と生成器のsnippetを参照した。変更先はno_recorded_issueだが既存はmetadata_changed、新設はnot_trackedのため、実ソースで補った。索引の完全性は主張しない。

`provenance.json` にHEAD、6ファイルのSHA-256、ツール版を記録した。`baseline/` と `final/` は変更コードの複写、`task.diff` は既存ファイルの差分である。Windows、Rust/Cargo 1.100.0、Python 3.14.9、GCC 16.2.0、Clang 23.1.3を使用した。最終Rust試験のソースfingerprintは `251a81f04e720815cd3d1960f703276125e5bc264852e7db596118b82e3a92ac`。候補CLIのSHA-256は `aec486567e23b297e31eeb6d17f2c9767da1681f7da469ea031b0ddd5fbfd3eb`、信頼済み開始実体は `517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5`。

日本語の補助lintは `document-{lint,calques}.*` でSudachiPy不足によるexit 1、スキル指定のuv経由も `document-{lint,calques}-uv.*` でユーザー共通cacheへのアクセス拒否によるexit 2だった。本文は目視で点検した。補助lintを成功扱いにはしていない。

## 独立レビューと完了確認

独立レビューは APPROVED。査読者は提出版と検証記録811ファイルを照合し、6つのRustファイルを再計測した。受入条件を妨げる指摘や、対象仕様とコードの不一致はなかった。親が提出版と同じ71個のRustファイルから作った `../closure-declaration-controls-2sgo_75m/candidate-e3id7d8a/` でも、宣言36条件、144コンパイル、ABI正対照8件・負対照8件、名前の衝突4系統を確認した。

未統合の引数パターン等を合わせた試験用コピーでは、無名関数の仮引数の名前をパターンの束縛から列挙する調整が1か所必要だった。調整後のライブラリ試験は1,179件成功した。差分とログは `../completed-features-integration-check-8bnd8oe8/task9-declarations-qo8balfz/` に保存した。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: タスク9のC型宣言、関数プロトタイプ、捕捉値の専用保存先が受入条件を満たした。
- EVIDENCE: Rust試験1,663件、既存入力の互換636件、互換の負対照3件、実装者のCコンパイル48件、親と独立査読者が照合した上記の提出版の測定。
- GAPS: 無名関数本体を生成したCの実行はタスク10、公開CLIとの接続はタスク11、機能全体の標準検証はタスク14で扱う。
- NOTES: 正式承認は保留。
