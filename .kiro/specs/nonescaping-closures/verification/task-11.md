# Task 11: 検証済みの生成経路を公開入口で有効にする

公開APIと通常のCLIから、既存の意味解析を通過した無名関数のCを生成できた。独立レビューを通過した。正式承認は保留。Task 12以降と機能全体の完了判定はこの記録に含めない。

開始HEADは `4548d1009fd2e4d243a30e01f5e3387a607d10a9`。開始時の作業ツリーはclean。要件・設計・tasksの正規化SHA-256は仮承認記録と一致した。完全値は `target/nc11-evidence/approval-hashes.json` に保存した。検証はタスク完了を記録する前の候補に対して行った。

## 受入条件と変更範囲

要件1.2、1.3、1.6、2.1、2.2、2.5、3.1、3.3、3.4、3.6、4.1を対象とした。有効な入力は同じ生成器でCへ変換し、無効な入力は本来の位置付き診断を返し、CLIの終了値を1、標準出力を空に保つ。公開API、ファイルCLI、importを含むCLI、hostedとfreestandingを確認する。

設計に節番号はないため、「型と名前解決」「捕捉と本体の解析」「意味解析から生成器へ渡すデータ」「作成と呼び出しのC表現」「エラー処理と実装の検証」を照合した。既存の型・借用・move・未使用generic本体の検査と到達可能性を保ち、公開入口だけを接続する。

- `src/validated.rs` の `validate_for_compilation` は既存の `analyze_program` の結果をそのまま返す。意味解析後に全関数の署名とリテラルを再走査して臨時診断を作る処理と、その専用collectorを削除した。parser、意味解析、到達可能性、名前割当、生成器は変更していない。
- `src/validated/closure_tests.rs` の共通helperは公開検証入口から得た結果を使う。別途意味解析を行ってから臨時診断を確認する二重実行を除いた。本体・具体化・import先・未使用helperの保持集合に関するassertは残した。
- `tests/nonescaping_closure_flow.rs` と `tests/nonescaping_closures.rs` は、旧ゲートに到達したことを成功扱いしていた入力を、C生成の成功へ移行した。不正な型・捕捉・借用・move・戻り値・未使用generic宣言・構文回復の検査は残した。CLIでは診断の位置表示も確認する。
- `tests/nonescaping_closures/runtime.py` は同じfixture、観測用C、期待値を共有し、公開CLIの標準出力をCとして保存する。CargoのJSON出力から今回ビルドした `cytlusc` の実体を選ぶ。`CARGO_TARGET_DIR` による別のビルド先にも追従する。出力先は絶対化し、fixtureと生成物には保存先に依存しない論理キーを付けてSHA-256を記録する。

## REDと途中の失敗

`target/nc11-evidence/` にargv、cwd、PATH、終了値、完全なstdout/stderr、対象ソースと実行ファイルのSHA-256を保存した。各試験コマンドは `run.py` を経由し、実コマンドは対応するJSONに記録した。

`red-public-api.*` の `cargo test --locked --offline --test nonescaping_closures literal_only_programs_generate_c_including_unused_generic_bodies -- --nocapture` はexit 101。`fn main() { let f = fn() -> Unit {}; }` が `function literals are not yet supported` で拒否され、受理を要求する試験が失敗した。ゲート削除後は同じ試験が成功した。

最初の移行試験では、未使用generic本体に `fn() -> T { return x; }` を置き、診断1件とした新しい入力が失敗した。実際は署名と捕捉の2箇所が不正であり、両方の診断が正しかった。製品の診断を変えず、`fn() -> Unit { x; }` にして不正捕捉だけを確認する入力へ直した。元からある署名検査は保持した。証拠は `green-public-entry.*`。

公開CLIへ切り替えた実行スクリプトの初回は、相対出力先の生成物を絶対ROOTからの相対パスへ変換する箇所で失敗した。証拠は `public-runtime.*`。出力先の絶対化と論理キーへの変更後、最終候補の `public-runtime-candidate.*` は全件成功した。親の別環境検証で指摘された固定ビルド先の参照も、Cargoの実行ファイル情報に置き換えた。

## 最終候補の実測

| 対象 | コマンドと証拠 | 結果 |
|---|---|---|
| libと関連28群 | `cargo test --locked --offline --lib --test nonescaping_closures --test nonescaping_closure_flow` と関連群。全argvは `final-contracts.json` | 29群、1,665件成功、exit 0 |
| 公開CLIからの生成C | `python -X utf8 -B tests/nonescaping_closures/runtime.py --output target/nc11-evidence/runtime-candidate`、`public-runtime-candidate.*`、`runtime-candidate/results.json` | 11入力×16条件の176実行が一致。buildと22回のCLI生成を含む551コマンド、exit 0 |
| 不正捕捉のCLI診断 | `python -X utf8 -B target/nc11-evidence/diagnostics.py`、`capture-diagnostics.*`、`diagnostics/` | move値、参照、未使用generic捕捉、捕捉先の書き換えを両プロファイルで拒否。8件すべて位置付き、CLI exit 1、C出力ゼロ。検証コマンドはexit 0 |
| 既存入力の互換性 | `python -X utf8 -B tests/nonescaping_closures/compat.py run ../wt-readonly-array-slices/target/debug/cytlusc.exe target/debug/cytlusc.exe target/nc11-evidence/compat --trusted-start-sha256 517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5 --negative-controls`、`compatibility.*`、`compat/` | 正常566件・拒否70件の終了値・生成C・診断がバイト一致。負対照3/3検出、復元後も636件一致、exit 0 |
| fmt | `cargo fmt --all --check`、`fmt.*` | exit 0 |
| Clippy | `cargo clippy --locked --offline --all-targets -- -D warnings`、`clippy.*` | exit 0 |
| 差分 | `git diff --check`、`diff-check.*` | exit 0 |

関連Rust群、fmt、Clippyの実行後に変更したのはPythonの実行スクリプトだけである。Rustソースと試験は同一で、`check-source-equivalence.json` に照合結果を保存した。最終Python版は `public-runtime-candidate.*` で直接実行した。最終候補の通常位置のCLI SHA-256は `416c6aece8e39cc8a83aa164c3353e4a0ad054540d68d2db8c41dc400fc096ff`。

生成Cの実行条件はGCC/Clang、C99/C23、O0/O2、hosted/freestanding。`-pedantic-errors -Werror=incompatible-pointer-types -Werror=implicit-function-declaration` を付け、freestandingでは `-ffreestanding -fno-builtin` でobject化して観測用ホストへリンクした。期待値は既存のCytlus入力から定めたoracleを再利用した。

要件例は29、再帰は110、集成戻りは108、Unitとdeferは123。`forward` は配列・tuple・enumをコピーした2種類の環境を同じimport関数へ渡し、戻り値17/39/89/165と各呼び出しの副作用順が一致した。`order` は複数実引数の左から右の1回評価、`match` と `guard_statement` は選択した枝と捕捉作成位置、`nested` は2つの具体化と内側への捕捉伝播を確認した。

## 複雑度と残る確認

cccc 1.8.0を同じ5ファイル・同じ設定で前後に実行した。`baseline-cccc-{json,table}.*` と `candidate-cccc-{json,table}.*` はすべてexit 0、解析エラー0。前197関数、後194関数で、未計測の対象はない。

| ファイル | 認知的複雑度の合計 | 循環的複雑度の合計 |
|---|---:|---:|
| `src/validated.rs` | 109 → 103 | 209 → 200 |
| `src/validated/closure_tests.rs` | 72 → 72 | 57 → 57 |
| `tests/nonescaping_closure_flow.rs` | 28 → 21 | 22 → 20 |
| `tests/nonescaping_closures.rs` | 25 → 25 | 28 → 30 |
| `tests/nonescaping_closures/runtime.py` | 32 → 53 | 19 → 31 |

`validate_for_compilation` 自体は認知的2→0、循環的3→1。実行スクリプトの `main` は公開CLIのビルド・生成と実行物選択を加えたため認知的27→48、循環的14→26となった。意味のない数値対策の分割はしていない。

構造グラフはWと世代 `2026-11-28T00:29:04Z` を確認した。対象Rustファイルはmetadata変更、Pythonは索引の追跡外であり、古いsnippetの行番号は根拠に使わず実ソースを読んだ。確認した呼び出し元は `compile_program`、`compile_with_profile`、`validate_program` と検証試験。今回採用した仕様と実装の食い違いはない。tasks冒頭にある旧ゲートの説明はTask 11で外すという移行記録であり、固定文書として保持した。

親から、固定コピーでの追加観測を受領した。保存先はWの隣の `closure-declaration-controls-2sgo_75m/`。`public-gate-controls/ba35c836294de0/verification.json` は正常34条件の受理、意味エラー24条件の診断全文一致、従来2条件のC一致を記録する。`outside-task11-runtime-4b2ik7hr/parent-proof.json` と `results.json` は通常位置に旧CLIを残し、別の `CARGO_TARGET_DIR` でビルドし、repo外から相対指定したrepo外の出力先へ保存する551コマンドが成功したことを示す。22回の生成すべてが新しいCLIのargv・実体SHAに一致し、176実行と生成Cの論理hashキーも確認された。これは親の独立検証であり、上表のWでの実測とは区別する。

親の追加コーパス観測では、従来からある `fn main() {}` がhostedで `void main(void)` を生成し、厳密なClang検査が `'main' must return 'int'` と拒否することも確認された。開始版でも同じで、証拠は `symbol-controls/plain-unit-main.*`。今回はこの既存の入口制約を修正していない。今回の176実行は各fixtureに対応する観測用ホストまで含めて実際に実行している。

## 独立レビューと完了確認

タスク11の独立レビューは APPROVED。親は提出6ファイルと仮承認済みの要件・設計・タスクの照合値を確認した。

親が既存の開発用コーパス285プログラムを両プロファイルで旧CLIと比較したところ、以前は仮の診断で止まっていた160条件でCを生成できた。残る410条件は終了値、診断、C出力が一致した。80プログラムのうち29個は前述の `void main(void)` を含む。これらもfreestandingではそのまま厳密Cで受理され、hostedではエントリポイント名を変えた翻訳単位としてのみ再検査した。

要件文書の例をそのまま公開CLIに渡すと16条件で29を返した。`limit = 9` を無名関数の作成前に移すと同じ16条件が9を返す。2つのモジュールで行番号・列番号が同じ箇所に不正な捕捉を置くと、import順を変えても正しいファイルを指した。別の具体化の子本体でだけ使う外部関数は、生成Cに保持されて実行順が4、7、戻り値が35になった。親の独立証拠は `../closure-declaration-controls-2sgo_75m/` 内の `corpus-public/`、`requirements-example/`、`module-sites/`、`retained-children/` 各 `ba35c836294de0/` にある。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: 公開APIと通常のCLIが、有効な無名関数を標準Cに変換し、意味エラーのある入力を位置付き診断で拒否するタスク11が独立レビューを通過した。
- EVIDENCE: Rust 1,665件、公開CLIからの実行176件、互換636件、負対照3件、外部出力先とCargoビルド先を変更した独立検証、および上記の親の測定。
- GAPS: タスク12以降に専用試験・公開利用文書・標準14群と機能全体の検証を残す。
- NOTES: 正式承認は保留。
