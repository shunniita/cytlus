# タスク5：自由変数のコピーと無名関数の呼び出しの型付け

## 対象と契約

対象は `spec/nonescaping-closures` の `f5f39c3b619338d32ea293a324ad5484adec137f` からの差分。要件 `f07a6f73`、設計 `782b3b15`、タスク `01b5d6b6` の仮承認を確認した。要件1.2、1.3、1.4、1.6、2.1、2.2、2.3、2.5、3.1、3.2、3.5と、設計「型と名前解決」「捕捉と本体の解析」「意味解析から生成器へ渡すデータ」「エラー処理と実装の検証」のうち、境界「束縛・捕捉・呼び出しの型付け」を扱う。stage、コミット、tasks.md、spec.json、承認状態は変更していない。

Task Brief：リテラルの署名と本体を実際に型検査し、宣言の同一性と作成地点の字句環境から捕捉を記録する。copy集成値、shadow、祖先値の中継、対応する仮引数への再転送、不変let、束縛名からの呼び出しを許す。不適格な捕捉、署名・実引数の不一致、別名コピー・返却・格納・比較などは使用位置で拒否する。結果をTask 4のBodyIdで保持し、公開コンパイルの一時拒否を保つ。

## 実装と受入条件

- `src/semantic/closure_typing.rs` は、実際のリテラル署名の各型位置を解決し、既存のanalyze_statementsへ子本体を渡す。子の宣言、参照、数値確定、演算、呼び出し、集成値・アクセス等の型付け結果を親と分離して保存する。合成した署名spanを型使用のregistryへ照会しないため、通常関数が具体的なgeneric集成型を使う経路でも解析できる。
- `src/semantic/bodies.rs` のBodyTableは、構造解析に加えてBodyId別のLiteralTypingを保持する。公開BodyAnalysisは署名、捕捉、確定済み式の型、呼び出し対象を持つ。宣言型や数値の確定結果は子の既存型表にも保持する。通常関数・extern・具体化のFunctionIdは追加・再採番しない。
- `src/semantic/scopes.rs` は、リテラル作成地点の束縛状態を複製し、外側へ解決した宣言と使用位置を最初の使用順で記録する。同じ宣言の使用をまとめ、名前の綴りをキーにしない。宣言の元の由来を捕捉可否に使い、捕捉先の場所検査には不変なローカルとして見せる。
- 各捕捉は元宣言のBodyId・spanと、作成時に読む直近の親のBodyId・spanを持つ。孫だけが祖先値を使う場合も途中の本体へ同じ宣言を伝える。後から同名ローカルが宣言されても再解決しない。元のxを1で捕捉した親の中で孫を作り、その後にローカルxを100と宣言し、元のxを10へ変える例では、孫の入力は親の捕捉を経由する。実行値1の実証ではなく、その宣言・経由元を型表で検証した。
- 捕捉可否は投影前のroot全体と宣言の由来で決める。参照仮引数は値型がi32等へ解決済みでも拒否し、スライス要素、move型のcopy field、無名関数、未初期化、未確定型も検査する。先に独立したcopy値を作った場合は許す。
- 捕捉は既存のstorage全体のcopy分類を使う。実フィールドを持たない型引数がOwnedでも `Tag<Owned>` 自体がcopyなら捕捉を許す。一方、`Tag<T>` の未確定型引数と、実フィールドを経由してOwnedを持つ型は拒否する。署名には型引数もcopyであるという別の制約を適用する。
- 呼び出し対象はCallTargetのDirectか、Callableの宣言キーと署名で記録する。間接呼び出しを既存の直接FunctionId表へ登録しない。実引数の型付けを共有し、個数・型・戻り型・明示型引数の誤りを診断する。間接呼び出しの配列・タプル結果の要素アクセスは既存のCallResultTableへ記録する。直接呼び出しの従来のタプルアクセス制約は保持した。
- 通常のletへの別名コピー、返却、代入、集成値への格納、比較等では値としての使用を拒否する。型注釈のない入れ子の配列・タプル等でも、無名関数の使用位置を検査する。初期化に失敗した束縛は既存のInvalid状態を使う。
- `src/validated.rs` は通常の意味エラーがない場合にだけ一時拒否を返す。関数型仮引数がないプログラム、未使用generic定義、同一位置の2具体化、入れ子もリテラルを列挙して拒否する。不正入力には先に通常診断を返し、Cを出力しない。

## 要件との照合

| 要件 | 今回の観測 |
|---|---|
| 1.2、1.4 | リテラルの実際の戻り値と署名を照合し、誤ったbool戻り、実引数の個数・型、対応する関数型の引数列・戻り型の不一致を診断した。通常の戻り値充足判定も子本体へ適用した。 |
| 1.3、3.1 | ローカル・仮引数の間接呼び出し、対応する引数への転送と再転送を型付けし、Callableの宣言・署名を記録した。実引数の一回評価や実行結果は後続工程の検証である。 |
| 1.6 | 異なる本体・捕捉を持つ同じ署名を同じ関数へ渡せる。直接importした公開関数への転送も型付けした。別モジュールの同名Pointは異なる解決済み型として署名不一致となる。 |
| 2.1、2.2 | 作成時の元宣言と直近の親からの入力を記録した。配列・タプル・struct・enum・値仮引数、先に読み出したcopy値を許した。具象phantom型引数と実storageのmoveを区別した。 |
| 2.3 | 参照仮引数の渡し方、投影前のmove型・スライス・別の無名関数・未確定型を拒否した。未使用generic宣言でも未確定の捕捉を検出し、後のcopy具体化で許可しない。 |
| 2.5 | 仮引数・ローカルのshadow、tuple分解、for-each、ORパターンの左端宣言を確認した。通常関数名を捕捉せず、孫だけが使う元宣言を途中の本体へ中継した。 |
| 3.2、3.5 | 可変let、返却、別名コピー、集成値への格納、比較、間接呼び出しの型引数を通常診断で拒否した。 |

## 検証証拠

コマンドのargv・cwd・終了コード・PATH接頭辞と完全なstdout・stderrは `target/nc5-evidence/commands.json` と同ディレクトリのログに保存した。最初のREDだけは `red.log` にstdout・stderrをまとめ、`red.exit` と対応付けている。ソース・試験と候補実体のSHA-256は `tested-files.json`、環境は `versions.json` にある。PowerShell runtime、MSYS UCRT64、Clang64をPATHへ追加し、試験群は直列に実行した。

REDは `cargo test --lib semantic::closure_typing -- --nocapture`。実装前の受入試験2件がexit 101となり、呼び出し可能な仮引数が「変数なので関数ではない」と拒否され、本体の戻り型誤りの代わりに一時拒否だけが返った。`red.log` に保存した。最終のライブラリ試験には、実際の意味解析経路を使うTask 5の試験14件が含まれる。

初回の全ライブラリ試験はCツールのPATH不足で5件失敗したため、指定環境で再実行した。Task 4の内部試験と専用統合試験に残っていた「内部意味解析でも一時拒否」「型誤りと一時拒否を同時に返す」という旧期待は、新しい型付け契約に合わせて更新した。型誤りの期待値は保持し、公開入口では有効入力の一時拒否と不正入力の通常診断をそれぞれ検証している。初回ログは `lib-initial.log`、`integration-initial.*` に残した。

| 検証 | 実行コマンドとログ | 結果 |
|---|---|---|
| 内部型付け・回帰 | `cargo test --lib`、`lib.*` | 1106件成功、exit 0 |
| 専用統合・両profileのCLI | `cargo test --test nonescaping_closures -- --nocapture`、`integration.*` | 11件成功、exit 0 |
| 関連する既存の契約 | `cargo test --test readonly_array_slices --test generic_function_diagnostics --test generic_function_modules --test generic_types_contract --test diagnostics --test type_diagnostics --test modules_cli`、`contracts.*` | 153件成功、exit 0 |
| 書式 | `cargo fmt -- --check`、`fmt-check.*` | exit 0 |
| Clippy | `cargo clippy --all-targets -- -D warnings`、`clippy.*` | exit 0 |
| 候補コンパイラ | `cargo build --bin cytlusc`、`build.*` | exit 0 |
| 実CLIの境界 | `python target/nc5-evidence/cli.py target/debug/cytlusc.exe`、`cli.*`、`cli/results.json` | 両profileで64/64成功、各argv・stdout・stderr・exitを保存 |
| リテラルだけの実CLI | `python target/nc5-evidence/extra-evidence.py`、`extra-evidence.*`、`literal-cli/results.json` | 関数型仮引数のない14入力×両profile、28/28成功。exit 1、C出力は空、一時拒否だけ |
| 互換比較 | `tests/nonescaping_closures/compat.py run`、`compat-final.*`、`target/nc5-final-compat/` | 636件一致、負例対照3/3検出、復元後も一致、exit 0 |
| 差分 | `git diff --check`、`diff-check.*` | exit 0 |

初回候補のSHA-256は `444c5c2027caaf267d3b4b826c3de32151e68f16cc0b25456718ae15611a6d79`。互換比較の開始実体は `../wt-readonly-array-slices/target/debug/cytlusc.exe`、SHA-256は `517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5`。363ファイル・318プログラムの同じ相対argvを両profileへ渡し、受理566・拒否70の終了値、生成C、標準エラーがバイト一致した。

## 複雑度と調査範囲

cccc 1.8.0を同じ設定で実行した。変更前の追跡ファイル11本をHEADから `target/nc5-evidence/before/` へ取り出し、同じ対象のJSONと `--no-cache --table` を保存した。最終対象は新規closure_typing.rsを加えた12本である。`cccc-before-final.*`、`cccc-before-table.*`、`cccc-after.*`、`cccc-after-table.*` はすべてexit 0。変更前は11ファイル1610関数、変更後は12ファイル1678関数、両方parse_error_count 0。

| 関数 | 認知的複雑度 前→後 | 循環的複雑度 前→後 |
|---|---|---|
| analyze_statements | 49→54 | 28→31 |
| type_call | 30→32 | 23→25 |
| type_argument | 11→13 | 10→12 |
| type_array_literal | 5→7 | 5→7 |
| plan_evaluation | 1→5 | 2→4 |
| 新規type_literal | 24 | 18 |
| 新規type_indirect_call | 11 | 9 |

Codebase-memoryで専用checkoutと索引世代 `2026-11-27T22:53:13Z`、対象関数、呼び出し方向とソース片を確認した。coverageに記録された欠落はなかったが、既存pathはmetadata_changed、新規pathはnot_trackedだったため実ソースで補った。索引の完全性は主張しない。

## 後続工程との境界

借用の完全式検査、moveフロー、子の独立した後始末・遅延使用の統合はTask 6に残る。子からのworklist依存収集と到達可能性、作成・呼び出しの評価順、環境やhelperのC生成も実装していない。子本体の型表はそれらに渡せる形で保存しているが、検証済み所有フローや実行計画とは扱わない。

既存評価器はリテラルを扱えないため、リテラルまたは関数型仮引数を含む本体だけを計画化から外す。候補型表を保持し、同じプログラムの通常本体では既存の候補消費と完全性検証を続ける。通常関数の評価計画がリテラル併存時にも同じになる対照試験を実行した。公開コンパイルは一時拒否で止まるため、この未完成の表からCを生成しない。

標準14群は親が最終候補を対象に実行する。独立レビュー、タスク完了記録、正式承認は親の工程である。新設・変更した仕様条項はなく、今回の境界では未解決の仕様とコードの食い違いはない。

## 独立レビュー指摘への修正

初回の独立レビューで、要件3.5と設計「型と名前解決」に対する指摘を採用した。`let xs = [f == f];` が、束縛fの使用位置ではなく配列全体の「型注釈なし」だけで拒否されていた。補助検査が集成値と直接の束縛名だけをたどり、比較・単項演算・添字・呼び出しなどを検査しなかったことが原因である。関連して、`[f(1)]` の引数不一致も見失っていた。

実CLIのREDを `review-red-cli.*` と `array-uses-444c5c2027ca/` に保存した。15入力×両profileのうち正常対照12件は成功し、違反側18件では使用位置・引数の診断が欠落した。検査スクリプトの終了値は1。追加した内部試験も `f == f` の使用位置欠落でexit 101となった。`review-red.*` に保存している。

`evaluation::walk_node` を既存の完全なAST走査の入口として切り出し、check_untyped_storageから式全体を調べる。リテラルまたは型が関数型と分かっている束縛が関与する場合だけ、要素を通常のtype_expressionへ渡す。名前の出現自体を拒否せず、callee・対応する仮引数・matchアームの字句環境は通常の型付けが判定する。一般的な配列型推論は追加せず、正常な要素であっても注釈がなければ既存の配列診断を返す。無名関数に関係しない式は追加の型付けを行わない。

再検証した候補のSHA-256は `76e510826b8dc7e985818ef83c8c1dbce99c05348c72e3e72adf0a9796afb86f`。以下はこの実体に対応する。

| 検証 | ログ | 結果 |
|---|---|---|
| 使用位置・呼び出しの内部試験 | `review-green.*`、最終の `review-lib.*` | REDからGREEN。内部試験は違反11式と正常7式を含む。最終libは1108件成功、exit 0 |
| 専用統合 | `review-integration.*` | 11件成功、exit 0 |
| 関連する既存の契約 | `review-contracts.*` | 初回と同じ7群153件成功、exit 0 |
| 実CLI | `review-cli.*`、`array-uses-76e510826b8d/results.json` | 30/30成功。違反18件と正常対照12件はすべてexit 1、C出力0。診断位置を照合 |
| fmt・Clippy・候補build | `review-fmt-check.*`、`review-clippy.*`、`review-build.*` | すべてexit 0 |
| 互換比較 | `review-compat.*`、`target/nc5-review-compat/` | 636件一致。負例対照3/3検出、復元後も一致、exit 0 |
| 複雑度・差分 | `review-cccc-before.*`、`review-cccc-before-table.*`、`review-cccc-after.*`、`review-cccc-after-table.*`、`review-diff-check.*` | すべてexit 0。最終12ファイル1682関数、parse_error_count 0 |

修正前の対象2ファイルは `target/nc5-evidence/review-before/` に保存した。check_untyped_storageは認知的複雑度10→1、循環的複雑度9→2。新設walk_nodeは1・3、walk_bodyは0→1・1→2で、既存の式・文の走査順を保つ。ccccの低下だけを目的とした分割ではなく、同じAST走査を本体と単一式から使うための入口変更である。

親から受け取った同一実体の独立CLI結果も確認した。既存境界64/64は `../closure-capture-positions-y9yf86_1/candidate-76e510826b8d/results.json`、配列30/30は `../closure-flow-controls-9d4_4ivn/array-uses-76e510826b8d/results.json`、matchアームのshadow・未shadow対照16/16は `../closure-flow-controls-9d4_4ivn/match-array-valid-76e510826b8d/results.json`。これらは親の追加観測として扱う。

初回fingerprintは `tested-files-pre-review.json` に残し、現在の802入力と試験実体9本は `tested-files.json` に更新した。標準14群と独立再レビューは引き続き親の工程である。

## 独立再レビュー

タスク5の再レビュー結果は APPROVED。修正後のコンパイラと802入力・9試験実体が検証記録と一致した。型注釈のない配列中でも、比較で使った無名関数の名前や誤った呼び出し引数に診断が付く。正常な間接呼び出し・転送と、matchアーム内で外側の名前を隠す場合の診断も確認した。未解決の指摘は0件。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: タスク5の自由変数の捕捉、間接呼び出しと転送の型付け、使用位置の制限を実装し、独立再レビューを通過した。
- EVIDENCE: 候補76e510826b8dで内部1108件、専用統合11件、関連統合153件、互換636件と負例対照3件が成功。親のCLI検証は既存の64件、配列の使用位置30件、matchの束縛16件が成功。生ログ・実体ハッシュは上記の各記録にある。
- GAPS: 借用・所有・制御フローの統合はタスク6、クロージャのC生成・実行と機能全体の標準14群は後続工程で確認する。
- NOTES: 要件・設計・タスク本文の仮承認版との一致を確認した。正式な仕様承認は保留。
