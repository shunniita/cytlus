# Task 2.1: 型仮引数と型引数の構文

## Scopeと開始点

- 開始HEAD: `7b448506365786c2c3c481db027b2d5a019f5909`、branch `feat/generic-named-types`。このcommit直後はcleanで、他の作業者の変更を含めていない。
- 原本: `target/generic-named-types/task-2.1/start-7b44850/tracked.zip`、head/status/staged/unstaged出力、69 Rust/Cargoのraw hash。capture時に存在した新規`generic_types_contract.rs`のseedは本taskが作成した差分で、既存の除外変更ではない。直前の`start/`は説明修正前の`ade00f1`の原本として残す。
- 境界: GenericTypeSyntax。8 Rustファイル（既存6・追加2）と、このtaskに必要なspecの境界明確化・進捗証拠を変更。Cargo、lexer token化、既存fixture/期待Cは変更していない。
- 仕様: 要件8群42基準・16実行単位。途中で[cast旧文法の限定修正](cast-grammar-clarification.md)を別担当GO後に反映した。全artifactの現hashと仮の進行許可は`spec.json`、正式human承認は保留。

## 実装

- StructDef/EnumDefへ宣言順の`type_parameters`、Named型へ再帰的な`arguments`を保持する。既存の全構築/比較箇所は空引数列で整合させた。
- `src/parser/generic_types.rs`が仮引数/型引数list、型close位置だけのShr/GtEq分割を担当する。元文字ごとのliteral/絶対Spanを保ち、pending tokenをlexerより先に読む。全既存先読みも同じpendingを含むcursorを利用する。
- 型parserの通常入口とcur/peek契約を維持し、`as`だけ再帰の全階層で型引数を読まない。参照/配列の内側でも比較を奪わず、従来のnamed/unknown/str/Unit等の診断を保つ。
- moduleは既存の`Lexer::with_base`をそのまま使い、仮引数と入れ子型の絶対Spanを検査した。結合後の位置移動処理は加えていない。この点の設計との食い違いは[先行修正](source-position-clarification.md)済み。
- generic宣言はsemantic入口、型引数使用は型解決入口の暫定診断で拒否する。未解決の型引数を生成Cへ流さない。構築syntaxはTask 2.2、具体化/最終公開受理は後続taskで扱う。

## REDと修復

以下の相対pathは`target/generic-named-types/task-2.1/`配下。各`*.command.json`にargv/cwd/timeout/exit/stream hash、対応`.stdout.log`/`.stderr.log`に完全な原ログを保存した。

| log label | 実際の結果と意味 |
|---|---|
| `red-parser` | cargo test exit 101。宣言の`<`と型注釈の`<`を読めず2失敗 |
| `green-parser` | 最初の宣言/nested close契約2 PASS |
| `red-cast-comparison` | exit 101。`x as i32 < 5i32`を型引数と誤読する回帰を検出 |
| `green-contracts` | 7 PASS/1 FAIL/1 ignored。未知escapeの診断位置をliteral全体と誤ったテストの失敗。既存のbackslash位置へ期待を修正し、元ログを保持 |
| `green-contracts-fixed` | 修正前段階の8 PASS/1 ignored |
| `green-parser-unit` | parser 58 PASS。分割tokenとpendingの新unit 2件を含む |
| `pending-public-acceptance` | `--ignored`で明示実行してexit 101。最終公開受理の期待を維持した未達 |
| `red-named-cast-diagnostics` | exit 101。別担当が指摘したnamed castの旧診断とSpanの回帰を再現 |
| `green-contracts-cast-fixed` | 修復後9 PASS/1 ignored。cast診断7case、module位置、入れ子/回復/字句エラー、暫定拒否を含む |

`cast-diagnostic-probes/`の7組は同一絶対入力pathを旧隔離版・未修正版・修復版へ渡した対照。修復前の差を残し、修復版は全7入力で旧版のraw stderrと完全一致、exit 1と空のC出力を確認した。配列の再帰へ文法contextを渡し忘れた場合も検出する。

公開受理テスト`generic_values_compile_through_the_public_entry`は`unwrap()`で成功を要求したまま、Task 6.2までのignore理由を表示する。未達を成功数へ含めず、最終拒否へ期待値を変更していない。castの対象外境界を明確にしたため、型引数ASTの確認は必須利用位置であるlet注釈へ移した。

## 最終対象と静的確認

最終修復版のsource/test/Cargo 521入力は`tested-inputs-fixed.json`にraw hashを保存した。修復前の`tested-inputs.json`も保持する。入力は検証中に変更していない。検証後に同じ521入力のraw byteを`tested-inputs-fixed.zip`へ保存し、全entryをhash再照合した。zipのSHA-256は`03d177ab07a8effd724e1e6d4ff72326dd5e1120339d092dde96a572f2fbabee`。

- `clippy-cast-fixed`: `cargo clippy --locked --offline --all-targets -- -D warnings`、exit 0。
- `fmt-check-cast-fixed`: `cargo fmt --check`、exit 0。
- `build-cast-fixed`: `cargo build --locked --offline --bin cytlusc`、exit 0。
- `cccc-after-cast-fixed`/`cccc-after-cast-fixed-table`: 同じcccc 1.8.0、同じ設定探索と`--no-cache`、変更Rust 8ファイル、708関数、parse error 0。原JSON/tableを保存した。設定・実体はTask 1と同じ。
- 前後値: `cccc-comparison-cast-fixed.json`。Parser.next_tokenは認知2→3/循環2→3、struct/enum宣言は13/6と20/9のまま。analyze_semanticsは5/6→6/7、resolve_typeは20/13→20/14。旧parse_type_syntaxは16/9、現入口は0/1、共有本体は19/10。入口のwrapper化を複雑度低下とは評価しない。

## 統合検証と別担当確認

修復前の標準実行`compact`は意図的に中断しexit 4294967295。途中成功の11段を全体成功とは扱わず、raw logと`target/test-logs/20261116T163824862Z-9f9d39fe875c4621b6d76df62a060c42/`を保持した。

修復後の`compact-cast-fixed`は標準14段すべてexit 0。完全ログは`target/test-logs/20261116T165154849Z-7f8c569520d34a31bde16829c05a6b4f/`。Rust 1,475成功/1 ignored（上記の未達公開受理）、snapshot 122、算術9,564、gcc/clangのC11/O0/O2各122、C23各1、出力契約1、評価順序runner契約140、評価順序4構成、float 18、float失敗検知47は全成功。対象入力521件の検証後hashも一致した。

その後に直列実行した`compatibility-cast-fixed`もexit 0、開始版に対して636観測がraw byte/exit一致。原ログは`target/generic-named-types/task-1/compare-20261116T170801321910Z/`。全1,138 commandのstream hash、原本/入力/cccc本体を再照合して不一致なし。標準検証とは別の固定7 cast診断対照も一致し、標準corpusにない境界を補った。

別担当`/root/generic_design_integration`は保持contextのread-only review。最初のcast回帰を指摘し、修復後の再帰flag、限定仕様hash、521入力、7 probeとstatic原ログを再確認して必須指摘なし。最終統合証拠と636観測の全1,138 command/streamも照合しAPPROVED。fresh contextではない制約を維持し、重い検証はhostだけが担当した。

## Review Verdict

- VERDICT: APPROVED
- TASK: generic-named-types Task 2.1
- MECHANICAL_RESULTS:
  - Tests: PASS。9契約/1 ignored、標準14段、636観測の完全ログを再利用し直接照合。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。fmt/clippy/build、cccc 8ファイル/708関数/parse error 0、diff check。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 未解決の必須指摘なし。既報のcast診断回帰は全階層の文脈伝播と7対照で解消。
- REMEDIATION: なし。
- SUMMARY: 開始HEAD`7b44850`からの差分はTask 2.1の構文・位置・回復・既存互換の完了条件を満たす。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: generic-named-types Task 2.1の型仮引数/型引数parserと既存互換。
- EVIDENCE: 上記のRED・修復後契約・raw診断対照・static確認、521対象入力、標準14段、636観測と原ログを再読込し、別担当APPROVEDを確認。
- GAPS: generic構築、具体化、最終公開受理とfeature全体の32構成は後続taskで、本taskの完了に含めない。
- NOTES: 次はTask 2.2。generic機能全体の完成・正式human承認・merge・releaseは未判定。
