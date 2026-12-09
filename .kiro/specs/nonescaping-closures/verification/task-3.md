# タスク3：呼び出せる署名と宣言位置

## 対象と契約

対象は `spec/nonescaping-closures` の `08b633864c87cb49771db26bd241a1af8fd83208` からの差分。要件 `f07a6f73`、設計 `782b3b15`、タスク `01b5d6b6` の仮承認を確認した。要件1.1、1.5、1.6、3.2、3.3、3.5、設計「型と名前解決」「意味解析から生成器へ渡すデータ」「エラー処理と実装の検証」と、タスク3の境界「宣言と型の適格性」を対象とする。承認状態、tasks.md、stage、コミットは変更していない。

Task Brief：通常の名前付き仮引数で関数型を解決し、順序付きの引数型列と戻り型で同一性を判定する。具体的なcopy値を引数・戻り型に使え、Unitは戻り型に限って許す。通常のpub関数とgeneric宣言にも適用する。参照・スライス・move値・関数型・未確定型を署名に含めず、格納・返却・型引数・外部C境界も拒否する。型引数がフィールドに現れない名前付き型も検査する。公開入口は本来の意味診断を優先し、有効な新構文は位置付き暫定診断で止める。

リテラル本体の解決、捕捉、間接呼び出しの意味、専用の評価計画とC表現は後続タスクで扱う。

## 実装と受入条件

- `src/types.rs` のResolvedType::Functionが解決済みの型列と戻り型を保持する。既存のStructId・EnumIdで名義型を比較し、位置や捕捉レイアウトを同一性に含めない。
- `src/semantic/closures.rs` が許可する宣言位置と署名のcopy適格性を検査する。通常経路は既存のMoveKindsを使う。generic経路は `src/semantic/generic_types/globals.rs` で型全体のmove判定、具体型引数、フィールドを調べる。既訪問の型IDを記録し、Phantomを介する有効な再帰型を無限にたどらない。
- `src/semantic.rs` と `src/semantic/generic_types.rs` が構成型を既存の名前解決に通す。SymbolicTypeの段階で型仮引数への依存を拒否するため、具体化によってMarker<T>の依存が消えることはない。戻り位置と引数位置を分け、Unit・tuple・参照の既存規則を使う。
- 両global署名検査で既存の公開型検査を関数型の構成型へ広げる。extern/exportは既存のABI検査で関数型を拒否する。`src/semantic/typing.rs` は構成型を既存の修飾表示で描き、別モジュールの同名型を区別できる診断を出す。従来の値型の表示は変えていない。
- `src/semantic/generic_types/instances.rs` が具体署名を組み立てる。growth.rsは、格納・型引数では既に拒否される関数型を成長辺にしない。
- `src/validated.rs` が意味解析成功後、関数型のある仮引数へ暫定診断を返す。タスク2のresolve_typeとbindにあった暫定診断はこの位置へ移した。リテラルの暫定診断はtypingに残る。通常関数へ仮引数を転送すると既存の値計画が使われるため、evaluationの型不変条件にも解決済み関数型とその構成型を認識させた。C名・C生成・格納物サイズの既存入口は、到達しない型を明示する。

| 要件 | 試験と観測 |
|---|---|
| 1.1、1.5 | 内部の意味解析で、0引数、複数引数、copyの配列・tuple・struct・enum・str・浮動小数、Unit戻りを受理。Unit引数、参照・スライス、入れ子の関数型、move値を位置付きで拒否した。 |
| 1.5 | 未使用generic宣言と明示的な具体化を持つ宣言で、T、配列内T、Marker内T、二重Marker内Tを拒否した。空の型の具体move引数と、フィールドの内側にあるphantom move引数も拒否した。 |
| 1.6 | 同じ署名は一致し、引数順・戻り型・別モジュールの同名型では一致しない。通常・generic両方の実際の転送で、別型を引数位置で診断する。import先のpub関数は具体署名を受理し、非公開型の漏出は従来の公開型診断となる。 |
| 3.2、3.5 | 通常・generic宣言のstruct/enum格納、ローカル注釈、戻り型、配列・tupleの内部、名前付き型の型引数、明示的な関数型引数を拒否した。 |
| 3.3 | extern宣言とexport関数の関数型仮引数を、通常型・具体化済み名前付き型の両方で拒否した。 |
| 公開入口 | 両プロファイルで、有効な署名・通常の転送は暫定診断となる。独立した型エラーと不明型は本来の診断を優先し、暫定診断を追加しない。拒否例のC出力は空、終了値は1、位置付き診断となり、内部エラーは出ない。 |

## 検証証拠

実際のargv・cwd・終了コードは `target/nc3-evidence/commands.json` と `cccc-commands.json`、完全なstdout・stderr・exitは同ディレクトリに保存した。`tested-files.json` は対象HEAD、コンパイラ、ソース・試験・ビルド入力のSHA-256を記録する。実行環境は `versions.json` にある。Cを使う関連試験にはPowerShell runtime、ucrt64、clang64をPATHへ追加した。重い試験は直列に実行した。

REDは `cargo test --locked --offline --lib semantic::closures::tests::concrete_callback_declarations_use_the_semantic_pipeline`。通常の有効な仮引数が `function types are not yet supported` で拒否され、1件失敗、exit 101だった。`red.stdout`、`red.stderr`、`red.exit` に保存した。初回のPython文字コード設定失敗後の0件実行はREDに数えていない。

公開入口の途中版では、通常関数へ仮引数を転送するとevaluationの型不変条件でpanicした。`public.*` に失敗を保存し、同じ試験が最終の関連統合試験で成功することを確認した。同名型の転送診断は、修正前に期待型・実際の型がともに `fn(Marker) -> Unit` と表示された。`red-identity.*` にexit 101を保存し、修正後の `identity-green.*` と最終内部試験で `fn(left.Marker) -> Unit` と `fn(right.Marker) -> Unit` を表示することを確認した。

| 確認 | 実行と完全なログ | 結果 |
|---|---|---|
| 内部試験 | `cargo test --locked --offline --lib`、`identity-lib.*` | タスク3の9件を含む1088件成功、exit 0 |
| 関連統合試験 | `cargo test --locked --offline --test nonescaping_closures --test readonly_array_slices --test generic_function_diagnostics --test generic_function_modules --test generic_types_contract --test diagnostics --test type_diagnostics --test modules_cli`、`identity-contracts.*` | 専用9件を含む162件成功、exit 0 |
| 書式・Clippy | `cargo fmt --all -- --check`、`cargo clippy --locked --offline --all-targets -- -D warnings` | `final-fmt.*`、`identity-clippy.*`、双方exit 0 |
| 候補実体 | `cargo build --locked --offline --bin cytlusc`、`final-build.*` | exit 0 |
| 実CLI | `python -X utf8 -B target/nc3-evidence/cli_evidence.py`、`final-cli.*`、`cli/commands.json` とraw入力・出力 | 両プロファイル48ケース成功、exit 0 |
| 互換性 | compat.pyのrunとcheck、`final-compat.*`、`final-compat-check.*`、`target/nc3-final-compat/` | 636ケースの終了値・生成C・標準エラーがバイト一致。負対照3/3検出、復元後も636一致、双方exit 0 |
| 差分 | `git diff --check`、`final-diff.*` | exit 0 |

最終候補実体は `393b275f71970d3d0990a76d6096c3ad5ab9d6766d300805cf0f723855f4e2f7`。比較開始実体は `../wt-readonly-array-slices/target/debug/cytlusc.exe`、SHA-256は `517f8f6f52043b45c8c508244ca60b18f47e1821422027068b4cce0b78cf76a5`。同じ363ファイル・318プログラムを同じ相対argvで両プロファイルに渡し、受理566・拒否70ケースを比較した。最後の診断修正で実体が変わったため、その候補でCLIと互換性を再実行した。

## 複雑度と残る範囲

cccc 1.8.0を同一設定・対象で実行した。変更前はHEAD `08b6338` のgit showで取得した12ファイルを `target/nc3-evidence/before/` へ保存し、元のblobとSHA-256を `baseline-provenance.json` に記録した。コマンドは `cccc --no-cache --table <files...>` と同じ対象のJSON出力。全実行exit 0、変更前12ファイル2047関数、変更後12ファイル2067関数、新規1ファイル18関数で、すべてparse_error_count 0。`cccc-before.*`、`final-cccc-after.*`、`final-cccc-new.*` に保存した。

| 関数 | 認知的複雑度 前→後 | 循環的複雑度 前→後 |
|---|---:|---:|
| resolve_type | 31→38 | 21→24 |
| TypeDeclarations::bind | 15→20 | 13→15 |
| resolve_symbolic_use | 25→29 | 15→18 |
| assert_value_type | 5→11 | 6→9 |
| validate_for_compilation | 3→4 | 3→4 |
| signature_copy_type内check | 新規6 | 新規11 |
| closures::check_signature | 新規5 | 新規5 |

Codebase-memoryで専用worktreeとHEAD・索引世代を確認し、関数検索、呼び出し元、型束縛のソース片を参照した。根拠にした既存pathのcoverageに記録された解析欠落はなかった。freshnessはmetadata_changedのため実ソースで補った。新設closures.rsは実ファイルを読み、ビルド・試験・ccccで検査した。

## 独立レビュー

独立レビュアーは要件6項目、対象差分と保存ログを照合し、タスク3を承認した。記録した803ファイルのハッシュはすべて一致した。

追加の実CLI試験33件では、外部Cの署名、通常の公開関数、再帰するコピー型、空の型を介して含まれるmove型、既存の型エラーを確認した。さらに通常関数とgeneric関数への転送をhosted・freestandingで8件比較し、同名型を取り違えたときに期待型 `fn(left.Marker) -> Unit` と実引数の型 `fn(right.Marker) -> Unit` を区別して表示することを確認した。生ログはこの作業ツリーから見て `../closure-signature-boundaries-ru8jq8x7/result-393b275f7197.json` と `../closure-signature-pair-j12l2y8n/identity-393b275f7197.json` にある。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: タスク3の署名同一性、宣言位置と型の適格性、公開入口の暫定拒否、既存入力の互換性を実装・検証した。
- EVIDENCE: 内部1088件、関連162件、実CLI48ケース、最終実体で636ケース一致と負対照、fmt・Clippy・全変更Rustのcccc、保存したrawログと入力・実体ハッシュ。
- GAPS: 標準14群は親が最終候補で実行する。独立レビューとタスク欄の更新は親の担当。リテラル本体・捕捉・間接呼び出し・専用評価計画・C生成は後続タスクであり、FEATURE_GOは主張しない。
- NOTES: stage・コミット・承認記録・tasks.mdは変更していない。対象の設計と既存コードの食い違いは見つからなかった。
