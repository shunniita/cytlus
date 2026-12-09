# Design Document: match-patterns

## Overview

`match` のpatternを、enumのvariant・タプル・整数とboolのliteral・`_`・名前束縛・`|` の入れ子へ一般化する。対象にできる型にタプル・整数・boolを加え、網羅性と到達しない候補を、型の値全体を基準に判定する。利用者は `Option<Result<T, E>>` やタプルの組み合わせを1つの `match` で見分け、抜けと無駄なarmをコンパイル時に知る。

既存の `match` の構文・束縛のscope・所有と観察・式/文の生成C・module・`defer` の規則はそのまま使い、patternの解析、位置の型に対する検査、usefulnessによる網羅性判定、patternの木からの条件式生成を差し替える。新しい中間言語や実行時の判定表は導入しない。

対象は `requirements.md`（UTF-8 LF SHA-256 `9e1cbbaf05087b977980cb5eed4270c408bebe47add1d28bea267c0346a8dff4`）。開始版は `3b6eab4b0ff9afc204957746146897c06ea08579`。`workflow-delegation.md` に基づき、独立レビューに合格した版を仮承認として扱い、正式承認は保留する。

### Goals

- 入れ子・複数候補・literalのpatternを、位置の型に対して検査し、選ばれた候補の値だけを束縛する。
- 網羅性と候補ごとの到達性を、enum（型引数付き・同梱Option/Resultを含む）・タプル・bool・整数で判定し、不足をpatternの形の例で示す。
- 本仕様の前に受理されていたprogramの振る舞いを変えず、互換比較の対象一覧に入る入力の生成Cをbyte単位で変えない。

### Non-Goals

guard、範囲pattern、文字列・浮動小数のliteral pattern、struct・配列のpattern、`name @ pattern`、`mut`・`ref`・参照の束縛、名前付きpayload、`..`、定数pattern、`let`・関数仮引数のpatternは実装しない（構文上は未対応として診断する）。決定木へのcompile、型の置き方の制限の緩和、部分moveの導入も行わない。

## Boundary Commitments

### This Spec Owns

- pattern構文（`Pattern` AST）、未対応の形の構文診断、条件位置と文位置での `match` の先読み判定。
- 位置の型に対するpatternの検査、束縛名の重複と `|` 候補間の名前・型の一致、代表束縛の決定。
- `match` の対象にできる型の判定（所有：enum・タプル・整数・bool、観察：enumだけ）。
- 網羅性・到達しない候補の判定と、その診断文・反例の書式。
- `ResolvedPattern`・`MatchSite`・`MatchPlan` の形と、そこから作る判定条件・束縛の取り出しのC式。
- 利用者文書のpattern節と、その例・実行matrixの検証資産。

### Out of Boundary

- arm本体の型付け・結果型の統一・`return` 充足・`defer` の登録と実行・armの区切り構文（tagged-unionsの規則をそのまま使う）。
- move分類・合流・再初期化・参照の重なりの規則そのもの（moves・references の既存規則を新しい束縛表へ接続するだけ）。
- enumのC表現、tag値、名前割当の規則、整数定数のC表記の規則。
- guard・範囲などBoundary Contextで対象外とした機能。後続specが扱う。
- tagged-unionsの58基準とその対応表の構成（`tests/tagged_unions/coverage.json` の基準ID・matrix_cases・document_examples、`.kiro/specs/tagged-unions/acceptance-tests.md`）と既存の44ケースのoracle。本仕様が変えてよいのは、`coverage.json` の `checks` に書かれたtest関数の参照を、改名・置換したtest関数へ付け替えることだけである。

### Allowed Dependencies

- `ast` は構文だけを持ち、意味表へ依存しない。`types` は `ResolvedPattern` と計画を定義し、`ast` へ依存しない。
- `semantic/patterns` は `semantic/typing`（整数literalの値域・接尾辞・診断文、`display_type`）、`semantic/scopes`（束縛の登録）、`semantic/tagged_unions`（enum名とvariantの解決）、`semantic/moves` の `MoveKinds::contains_move` を使う。
- `semantic/patterns/coverage` は `types` と解決済みglobals（enumのvariantとpayload型）だけを読み、診断の出力以外の副作用を持たない。
- flow・evaluation・codegenは `MatchSite`／`MatchPlan` だけを読み、AST patternを再解決しない。codegenは既存の `CNames`（tag・payload・variant・field・tuple member・temp名）を使う。
- Rust標準library以外の依存を追加しない。

### Revalidation Triggers

- `ResolvedPattern`・`MatchSite`・`MatchPlan`・`MatchBindingCapture` の形の変更 → flow・evaluationの整合検査・codegen・generic具体化経路を再検証する。
- 先読み判定の変更 → `if`・`while`・for-each・C形式 `for`・文位置・`defer` 直後の `match` と、`match` という名前の関数呼び出しを再検証する。
- enumのC表現・名前割当・整数定数の出力規則の変更 → 判定条件のCと32構成のmatrixを再検証する。
- 将来のguard追加 → 先読み・`if` の構文診断・網羅性の行列へのarm追加順を見直す。

## Architecture

### Existing Architecture Analysis

- parserは `match` を識別子のまま読み、lexer cloneの先読みで構文を決める。現在の先読みは `_ =>` と `Type::Variant(...) =>` の形だけを認識する。
- 型検査は `check_match_scrutinee` で対象をenumに限り、`MatchArmTracker` が1段のvariant集合で網羅性・重複・末尾wildcardを判定する。束縛はpayload位置の `Bind`/`Ignore` だけ。
- 診断が0件のmatchだけが `MatchSite { enum_id, mode, arms, result_type }` として記録され、flow・evaluation・codegenへ渡る。flowとevaluationはAST patternも読む。
- codegenは対象をtempへ一度取り、armごとに `tag == UINT64_C(n)` の条件と束縛の代入を書く。文matchはif/else連鎖、式matchはcomma式と条件演算子の連鎖。最後のarmは条件なし。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    Tokens --> PatternSyntax
    PatternSyntax --> MatchTyping
    MatchTyping --> PatternTyping
    PatternTyping --> Coverage
    MatchTyping --> MatchSiteTable
    Coverage --> MatchSiteTable
    MatchSiteTable --> MoveFlow
    MatchSiteTable --> EvaluationPlans
    EvaluationPlans --> ValidatedProgram
    ValidatedProgram --> MatchEmission
```

- **Selected pattern**: 既存のpass構成のまま、patternの意味を型検査で `ResolvedPattern` の木へ確定させ、下流はその木だけを読む。
- **New components**: PatternSyntax（構文）、PatternTyping（位置の型と束縛）、Coverage（usefulness）。他は既存componentの変更。
- **Steering compliance**: 依存の追加なし、標準Cだけ、診断0件の計画だけを下流へ渡す、codegenで診断を作らない。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|---|---|---|---|
| Compiler | Rust edition 2024、既存toolchain | 解析・検査・C出力 | Cargo依存の追加なし |
| Target | 標準C99/C11/C17/C23 | `&&`・`\|\|`・`==`・`!`・条件演算子・代入 | GNU拡張を使わない |
| Validation | 既存Rust test、PowerShell runner、Python docs検査、gcc/clang | 診断・出力・実行 | `tests/tagged_unions/run_matrix.ps1` を再利用 |

## File Structure Plan

### Directory Structure

```
src/
├── parser/
│   └── patterns.rs          # pattern文法、未対応形の診断、最初のarmの先読み
├── semantic/
│   ├── patterns.rs          # 位置の型に対する検査、束縛表、ResolvedPatternの構築
│   └── patterns/
│       └── coverage.rs      # usefulness・反例・候補ごとの到達判定と診断文
tests/
├── match_patterns.rs        # 公開compile入口での受理・診断・実行（gcc/clang）
└── match_patterns/
    ├── matrix.cyt           # 実行matrixのfixture。`#[export] fn mp_run(code: i32) -> i32` で選択
    ├── support.cyt          # module修飾patternの検証用module（ModuleInputs）
    ├── driver.c             # `#define tu_run mp_run`・`TU_NAME "mp_run"`・`TU_CASE_COUNT <N>` の後に tagged_unions/driver.c を include
    ├── cases.csv            # id,function,value,expect,trace の固定oracle（function列は mp_run、value は 0..N-1）
    ├── run_matrix.ps1       # tagged_unions/run_matrix.ps1 を -SuiteDirectory $PSScriptRoot -SuiteName match-patterns -SourceName matrix.cyt -ModuleInputs support.cyt -CaseCount N で呼ぶwrapper
    └── compat.ps1           # 互換比較の基準保存と比較（Testing Strategy の対象一覧を固定）
```

### Modified Files

| File | Component | 変更する責務 |
|---|---|---|
| `src/ast.rs` | PatternSyntax | `Pattern` を再帰の形へ置き換え、`PatternBinding` を削除 |
| `src/parser.rs` | PatternSyntax | `patterns` 子moduleの登録。分割宣言 `parse_tuple_let_statement` の要素位置の `(`（例 `let (a, (b, c)) = ..`）と、関数仮引数 `parse_function_params` の名前位置の `(`（例 `fn f((a, b): (i32, i32))`）、および `parse_let_statement` と仮引数で名前の後に `::`・`.`・`(`・`|` が続く形、名前の代わりに整数・`-`・`true`・`false`・`[`・`&` が来る形を、既存の「`=` after the variable name」などの汎用構文エラーより先に未対応のpatternとして1件診断する（2.13）。通常の `let x = ..`・`let (a, b) = ..`・仮引数の解析結果は変えない |
| `src/semantic/generic_types/instances.rs`、`src/semantic/generic_types/functions/worklist.rs` | MatchTyping | 宣言時に無効になったpatternの位置（`invalid_match_patterns`）を、既存の `invalid_match_scrutinees` と同じ経路で具体化の検査へ渡す |
| `src/parser/tagged_unions.rs` | PatternSyntax | `parse_match_arms` が新しいpattern parserとguardの予約を使う。旧 `parse_match_pattern`・`peek_match_first_arm_body` を削除し、`is_match_start`・`is_statement_match_start` を新しい先読みへ切り替える。旧parser testを置き換える |
| `src/types.rs` | MatchSiteTable | `ResolvedPattern`・`ResolvedMatchArm`・`ResolvedBinding`・`MatchSite.subject_type`・`MatchArmPlan`・`MatchSubjectCapture::OwnedValue.ty` |
| `src/semantic.rs` | MatchTyping | `patterns` 子moduleの登録、文matchの検査を新しいAPIへ切り替え |
| `src/semantic/tagged_unions.rs` | MatchTyping | 対象の型の許可集合と観察の制限、`MatchArmTracker` の削除、式matchの検査の切り替え。enum名・variant解決（`resolve_pattern_enum`・`resolve_enum_variant`）は残してPatternTypingから呼ぶ。既存unit testの更新 |
| `src/semantic/typing.rs` | PatternTyping | 整数literalのhelper（`integer_type_name`・`integer_emission_of` など）の可視性を `pub(super)` 以上にする |
| `src/semantic/moves/flow.rs` | Ownership | `check_pattern_inputs`・`bind_pattern_moves` をAST walkから `MatchSite` の束縛表の参照へ変更。所有検査の後でCoverageの診断を本流へ合流する（`src/semantic.rs` の呼び出し側も同じ） |
| `src/semantic/evaluation.rs` | EvaluationPlans | `plan_match`・`match_plan_requests`・計画と `MatchSite` の整合検査を新しい形へ変更 |
| `src/codegen/tagged_unions.rs` | MatchEmission | 判定条件と束縛の取り出し式を `ResolvedPattern` から作る |
| `src/semantic/generic_types/functions/tests.rs`、`.../worklist/tests.rs`、`tests/generic_types_contract.rs` | Validation | 対象・patternの診断文の変更に追従 |
| `tests/tagged_unions_contract.rs` | Validation | `PatternBinding` を使うAST test（:1150付近）を新しい `Pattern` へ移行。`empty_mixed_and_malformed_match_arms_are_rejected_and_recover` から、構文として有効になった `match (x) { 1 => 1 }` を外し、意味解析の診断（非網羅）を確かめる別のassertへ移す |
| `tests/tagged_unions/coverage.json` | Validation | 58基準・matrix_cases・document_examples は変えず、`checks` 欄のうち3.5 などで参照する削除・改名したtest関数名（`restricted_pattern_rejects_each_unsupported_form_once` ほか）を新しいtest関数へ付け替える。`docs.py` がtest関数の存在を検査するため |
| `docs/TAGGED_UNIONS.md`、`docs/LANGUAGE_SPEC.md`（冒頭13行目、観察matchの11行目、Phase 5の1947行目「一般のpatternは未実装」）、`docs/GENERIC_TYPES.md`（66行目） | UserDocumentation | pattern節と例、未提供の記述の更新 |
| `tests/tagged_unions/examples.json`、`tests/tagged_unions/docs.py` | Validation | 例の追加、件数定数の更新、拒否例の診断文oracle（`message` 欄）の検査 |
| `.kiro/steering/product.md`、`.kiro/steering/roadmap.md` | UserDocumentation | 「一般のpatternは未実装」の更新（実装完了時） |

references・returns・reachability・cnamesは変更しない。新しいASTのvariantを網羅する `match` が他にあれば、走査の追加だけを行う。

## System Flows

```mermaid
flowchart TD
    Header --> Lookahead
    Lookahead --> ParseArms
    ParseArms --> SubjectCheck
    SubjectCheck --> ArmLoop
    ArmLoop --> PatternCheck
    PatternCheck --> DeclareBindings
    DeclareBindings --> BodyCheck
    BodyCheck --> ArmLoop
    ArmLoop --> CoverageCheck
    CoverageCheck --> RecordSite
```

- armごとにpatternを検査して代表束縛をarm scopeへ登録し、本体を検査する。全armの後に網羅性と到達性をまとめて判定する。到達しない候補の診断は本体の診断より後に並ぶ。
- 対象またはどれかのpatternの解決に失敗したmatchでは、網羅性・到達性を判定しない（派生診断の抑止）。失敗したpatternの束縛名も型Unknownで登録し、本体の使用を未定義として重ねて診断しない。
- `MatchSite` は、型・束縛・本体の検査で診断が0件なら記録する。網羅性・到達性の診断があっても記録し、所有の検査を続ける（5.4、6.1–6.6）。
- Coverageの診断は本流の `diagnostics` へ直接入れず、種類で分けた別のリスト `MatchTable.coverage_diagnostics: Vec<Diagnostic>` に貯める。flowの `check_functions` は「関数の範囲に本流の診断があればその関数を飛ばす」ので、Coverageの診断だけの関数は飛ばされない。同じSpanに型の誤り（例: 値位置の非網羅matchで全armがUnit）があれば、それは本流にあるので従来どおり飛ばされる。所有の検査の直後に、貯めたCoverageの診断を本流へ追加する。この合流は `check_functions` を呼ぶすべての経路（単一file・module・汎用関数の宣言時検査と具体化の検査）で行う。
- referencesの `check_full_expressions` は、関数を診断で飛ばす判定を持たず、`&mut` の参照実引数が1つでもあれば全関数を検査する。本仕様はreferencesを変更しない。
- 評価計画とC出力は既存どおりprogram全体の診断が0件のときだけ作る。

```mermaid
flowchart TD
    Subject --> SubjectTemp
    SubjectTemp --> ArmTest
    ArmTest -->|true| Capture
    ArmTest -->|false| NextArm
    NextArm --> ArmTest
    Capture --> Body
```

実行時は対象をtempへ一度だけ取り、上のarmから判定条件を評価する。条件が真のarmで束縛を取り出し、本体を実行する。最後のarmは条件を評価しない。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1, 1.2, 1.3 | 対象の型の許可・拒否・patternから推論しない | MatchTyping | `check_match_subject` | SubjectCheck |
| 1.4, 1.5 | 観察はenumだけ、場所を一度評価 | MatchTyping, EvaluationPlans | `MatchSubjectCapture::ObservedPlace` | SubjectTemp |
| 1.6 | 対象を最初に一度だけ評価 | EvaluationPlans, MatchEmission | `MatchSubjectCapture` | SubjectTemp |
| 2.1, 2.2 | `_` と名前束縛 | PatternSyntax, PatternTyping | `Pattern::Wildcard/Binding` | PatternCheck |
| 2.3, 2.4, 2.5 | variant・タプルpattern、タプルの形の制限 | PatternSyntax, PatternTyping | `Pattern::Variant/Tuple` | PatternCheck |
| 2.6, 2.7, 2.11 | 整数・boolのliteral、値域・符号・接尾辞 | PatternSyntax, PatternTyping | `Pattern::Integer/Bool` | PatternCheck |
| 2.8, 2.9 | `\|` の候補と誤った `\|` | PatternSyntax, PatternTyping | `Pattern::Or` | ParseArms |
| 2.10 | 形と型の不一致、型仮引数の位置 | PatternTyping | `check_pattern` | PatternCheck |
| 2.12, 2.13 | 名前解決・構文エラー・未対応の形 | PatternSyntax, PatternTyping | 診断表 | ParseArms |
| 2.14 | 構造化診断と回復 | PatternSyntax, MatchTyping, Coverage | `Diagnostic`, `ParseAbort` | 全体 |
| 3.1, 3.2 | 候補の組み合わせごとの重複、候補間の名前・型の一致 | PatternTyping | `BindingSet` | DeclareBindings |
| 3.3, 3.4 | 最初に合った候補の値、copy値の独立 | PatternTyping, MatchEmission | `ResolvedBinding`, 束縛の取り出し式 | Capture |
| 4.1, 4.2, 4.3, 4.4 | 上から順、必要な値だけ、利用者の式を実行しない、停止しない | MatchEmission | 判定条件のC式 | ArmTest |
| 5.1, 5.2 | 網羅性と反例・旧形式の不足variant | Coverage | `check_coverage` | CoverageCheck |
| 5.3 | 候補ごとの到達性 | Coverage | `check_coverage` | CoverageCheck |
| 5.4 | 値の既知性で判定を変えない | MatchTyping, Coverage | 判定は型とpatternだけを入力にする | CoverageCheck |
| 6.1, 6.2, 6.5, 6.6 | 対象全体の消費、move束縛の再所有、候補間の同じ所有、合流と `defer` | Ownership | `MatchSite.arms[].bindings` | ArmLoop |
| 6.3, 6.4 | 観察でmove位置を調べる、copy保証のない束縛の拒否 | PatternTyping, MatchEmission | `contains_move`、pointer経由の判定 | PatternCheck |
| 7.1, 7.2 | 文位置・条件位置の `match` 判定とguardの拒否 | PatternSyntax | `peek_first_arm` | Lookahead |
| 7.3 | 既存programの振る舞いと生成C | MatchEmission, Validation | byte比較 | 全体 |
| 7.4 | hosted・freestandingの標準C | MatchEmission, Validation | 32構成matrix | 全体 |
| 8.1, 8.2, 8.3 | 文書の例・未提供の明記・例の検証 | UserDocumentation, Validation | `docs.py`, `examples.json` | — |

## Components and Interfaces

| Component | Domain | Intent | Req Coverage | Key Dependencies | Contracts |
|---|---|---|---|---|---|
| PatternSyntax | Frontend | pattern文法と先読み | 2.1–2.9, 2.12–2.14, 7.1, 7.2 | Lexer lookahead (P0) | Service |
| MatchTyping | Semantic | 対象の検査とarm検査の進行 | 1.1–1.6, 2.14, 5.4 | PatternTyping (P0), Coverage (P0) | Service |
| PatternTyping | Semantic | 位置の型・束縛・ResolvedPattern | 2.1–2.11, 3.1–3.4, 6.3, 6.4 | typing (P0), scopes (P0), MoveKinds (P0) | Service |
| Coverage | Semantic | 網羅性・到達性・反例 | 5.1–5.4, 2.14 | ResolvedGlobals (P0) | Service |
| Ownership | Semantic | 束縛表をflowへ接続 | 6.1, 6.2, 6.5, 6.6 | MatchSiteTable (P0) | State |
| EvaluationPlans | Semantic boundary | 完成計画とtemp要求 | 1.4, 1.6, 3.3 | MatchSiteTable (P0) | Service |
| MatchEmission | Backend | 判定条件と束縛の取り出しのC | 3.3, 3.4, 4.1–4.4, 6.3, 7.3, 7.4 | CNames (P0), EvaluationPlans (P0) | Service |
| Validation / UserDocumentation | Acceptance | 例・matrix・回帰比較 | 7.3, 7.4, 8.1–8.3 | 既存runner (P0) | Batch |

### Frontend

#### PatternSyntax

| Field | Detail |
|---|---|
| Intent | pattern文法をASTへ写し、未対応の形と先読みを扱う |
| Requirements | 2.1–2.9, 2.12, 2.13, 2.14, 7.1, 7.2 |

**Responsibilities & Constraints**

文法（`|` が最も弱く、タプル要素とpayloadの `,` が区切る）:

```
pattern     := alternative ( "|" alternative )*
alternative := "_" | IDENT
             | path "::" IDENT "(" [ pattern ( "," pattern )* [ "," ] ] ")"
             | "(" pattern "," pattern ( "," pattern )* ")"
             | [ "-" ] INT | "true" | "false"
path        := IDENT [ "." IDENT ]
```

- `IDENT` が `_` 以外で、後に `::`・`.`・`(` が続かなければ常に `Pattern::Binding`。予約語などの名前規則は意味解析が既存の宣言規則で検査する（2.2）。
- `ref` はlexerでは通常の識別子（`src/token.rs` の予約語表にない）なので、`E::V(ref) => ref` は従来どおり名前 `ref` の束縛として受理する。`ref` の直後に識別子が続く `ref x` だけを未対応の束縛として診断する。`mut` は予約語（`TokenType::Mut`）なので、pattern内に現れたら常に未対応として診断する。
- payloadは末尾の `,` を許す。タプルは2要素以上で末尾の `,` を拒否する（2.5）。
- `-` の直後は整数literalだけを許し、`-` は1つだけ。型引数（`Type::<T>::V`）は既存どおり「variant名」の構文エラーになる。
- `parse_match_pattern` はpatternの最後のtokenで止まる。`parse_match_arms` は次が `if` ならguardを未対応として診断し（7.1、2.13）、そうでなければ既存どおり `=>` を要求する。pattern全体と `=>` の間に置けるtokenは `if` の診断以外に存在しない。これがguardのための予約位置になる。
- 構文エラーは既存の `ParseAbort` で返し、宣言の同期点で後続の宣言を回復する（2.14）。1つの誤りにつき1件だけ報告する。

未対応・誤りの形の診断（位置はそのtoken。文言は Error Handling の表）:

| 入力 | 診断 | Req |
|---|---|---|
| 先頭の `\|`、`\|` の後に `=>`・`,`・`)`、`\|\|` | `\|` の誤り | 2.9 |
| `()`、`(p)`、`(p,)`、`(p1, p2,)` | タプルpatternの形 | 2.5 |
| patternの後の `if` | guard未対応 | 2.13, 7.1 |
| `..`・`..=`（literalの後）／先頭の `..` | 範囲／残り未対応 | 2.13 |
| 文字列・浮動小数literal、`[`、`Name {`、`Type::V {`、`@`、`mut`、`ref x`、`&`、`m.NAME`（`::` なし） | 各形の未対応 | 2.13 |
| `let` の後と分割宣言の要素位置、関数仮引数の名前位置で、patternの開始と分かる形（`(` の入れ子、`_` 以外の識別子の直後の `::`・`.`・`(`・`\|`、整数・`-`・`true`・`false`・配列patternの `[`・参照patternの `&`）。例 `let (a, (b, c)) = ..`、`let E::V(x) = e;`、`let 0 = x;`、`let [x] = xs;`、`let &x = e;`、`fn f((a, b): (i32, i32))`、`fn f(E::V(x): E)` | 分割宣言・仮引数のpattern未対応（`src/parser.rs` が所有。その形の最初のtokenで1件） | 2.13 |
| `Name(`（`::` なし） | variant patternの書き方 | 2.12 |
| それ以外の開始token | `expected a pattern` | 2.12 |

**先読み（7.1、7.2）**

```rust
// lexer cloneで `match (...)` の `{` の直後から読む。副作用なし。
fn peek_first_arm(lexer: &mut Lookahead) -> Option<TokenType>;
```

- `()`・`[]`・`{}` と、`::` の直後の `<` から対応する `>` まで（明示的な型引数。`>>` は2つの `>` として数える）の深さを数え、深さ0で `=>` を見つけたら、その次のtokenの種類を返す。深さ0の `,`、`{` に対応する `}`、Eofに先に達したら `None`。
- `is_match_start`: 条件位置（`in_condition`）では `peek_first_arm(..).is_some()` のときだけ `match`。それ以外の位置では常に `match`（7.1、C形式 `for` の条件もこちら）。
- `is_statement_match_start`: `peek_first_arm(..) == Some(LBrace)`。文位置でそうでなければ式matchとして読み、armの誤りは `match` の誤りとして診断する。
- 互換性: 旧判定が `match` と読んだ形（`_ =>`、`Type::V(...) =>`）はすべて新判定でも `match`。旧判定が関数呼び出しと読んだ条件で、新判定が `match` と読むのは、深さ0に `=>` がある場合だけである。`=>` は `match` のarm以外の構文に現れないので、その入力は旧版で構文エラーだった。したがって旧版で受理されたprogramの解析結果は変わらない（7.3）。

**Implementation Notes**
- `src/parser/patterns.rs` に文法・先読み・その単体testを置く。match header・armの区切り・本体は `tagged_unions.rs` に残す。
- 旧 `restricted_pattern_rejects_each_unsupported_form_once` は、受理になる形と未対応の形に分けて新しいtestへ置き換え、`coverage.json` の参照も付け替える。
- parserのtestで次の判定を固定する: `if match(1) {}` と `if match (b) { x; }` は関数呼び出しを条件にした `if` とその本体block、`for i in 0..match(1) { .. }` のfor-each範囲の終端は呼び出し、`if match (b) { true => true, false => false } { .. }` と `while` 条件の同形は `match`、文位置の `match (b) { x => {} }` は文match、文位置の `match (b) { x => 1 };` は式match、C形式 `for (..; match (b) { _ => true }; ..)` は `match`、`let x = match (b) { true if b => 1 };` と条件位置の `{ true if b => .. }` はguard未対応の1件。

### Semantic

#### MatchTyping

| Field | Detail |
|---|---|
| Intent | 対象の型と観察を判定し、armごとのpattern検査と網羅性判定を進める |
| Requirements | 1.1–1.6, 2.14, 5.4 |

**Responsibilities & Constraints**

```rust
pub(super) enum MatchSubject {
    Valid { ty: ResolvedType, mode: MatchMode }, // tyは Enum/Tuple/Int/Bool
    Invalid,                                     // 診断済み。以降の派生診断を抑止
}
pub(super) fn check_match_subject(scrutinee: &Expression, cx: &mut TypingContext<'_>) -> MatchSubject;
```

- 所有の対象は `operand_type(scrutinee, None, cx)` だけで型を決め、期待型を与えない（1.3）。Enum・Tuple・Int・Boolなら `Valid`。Unit・Str・Float・Array・Struct・OpaqueParameterなら対象の位置を診断する（1.2）。Unknownは診断なしで `Invalid`。
- `&place` と参照仮引数の識別子は観察。参照先の型がEnumなら `Valid { mode: Observe }`、それ以外は観察の対象の誤りとして診断する（1.4、1.5）。`&mut place` と一時値への参照は既存の診断を使う。
- 対象の型を `record_used_type` で記録する（タプルtypedefの保持）。
- 文match（`src/semantic.rs`）と式match（`type_match_expression`）の両方が、`check_match_subject` → armごとに `check_arm_pattern`（PatternTyping）と本体の検査 → `check_coverage`（Coverage）の順で呼ぶ。scopeとdefer frameの出し入れは既存どおりarmごとに行う。
- 対象・pattern・束縛・本体の型検査で診断が0件なら `MatchSite { subject_type, mode, arms, result_type }` を記録する。Coverageの診断は記録を妨げない（System Flowsの規則）。
- 汎用関数: 宣言時の検査で無効になった対象の位置（既存の `invalid_match_scrutinees`）に加え、無効になったpatternの位置（`invalid_match_patterns`: pattern全体のSpan）を `source_types` に入れて具体化の検査へ渡す。具体化の検査はその位置のpatternを解決失敗として扱い（束縛はUnknownで登録、Coverageを抑止、診断は出さない）、宣言時に1件報告済みの違反から別の診断を派生させない。例: `enum Box<T> { Some(T), None }` と `fn f<T>(b: Box<T>) { match (b) { Box::Some(0) => {}, Box::None() => {} } }` は宣言時の `0` の型不一致だけを報告し、`T = i32` の具体化で非網羅などを報告しない（2.10、2.14）。
- 値の既知性（構築直後の対象など）を判定に使わない。Coverageへ渡すのは対象の型と解決済みpatternだけである（5.4）。

#### PatternTyping

| Field | Detail |
|---|---|
| Intent | patternを位置の型に対して検査し、束縛表と `ResolvedPattern` を作る |
| Requirements | 2.1–2.11, 3.1–3.4, 6.3, 6.4 |

**Responsibilities & Constraints**

```rust
pub(super) fn check_arm_pattern(
    pattern: &Pattern,
    subject: &MatchSubject,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedMatchArm>; // None: 解決できない位置があった（Coverageを抑止）
```

- 束縛の型は、形・型の検査に成功した位置から取ったものだけを「確定」とする。失敗した位置（形の不一致、未解決の名前、Unknownの位置）の下にある束縛は型Unknownの「未確定」とし、3.2の候補間の型比較から除く。名前集合の比較（3.2）と重複（3.1）は未確定の束縛も含めて行う。例: 対象が `E` のとき `F::A(x) | E::B(x)` は別enumの1件だけを報告し、`x` の型不一致を出さない。
- `None` を返す場合も、patternの全体を最後まで走査し、すべての束縛名を（代表について）登録する。形や型が合わなかった位置の束縛は型Unknownで登録して無効化する（現行の `bind_pattern_payloads(.., None, ..)` と同じ回復）。例えば `match (1) { E::V(x) => x, _ => 0 }` は形の不一致1件だけを報告し、本体の `x` を未定義として報告しない（2.14）。

位置の型 `ty` に対する検査（`ty` がUnknownなら形の不一致を診断せず、名前解決の診断だけを出す）:

| pattern | 受理条件 | 結果 |
|---|---|---|
| `_` | 常に | `Wildcard` |
| 名前 | 常に | `Binding { declaration: 代表Span }` |
| `Type::V(p..)` | `ty` がEnum、`Type` が同じenum宣言、`V` が存在、payload個数が一致。各 `p` をvariantの具体payload型で検査 | `Variant { enum_id, variant, payload }` |
| `(p1..pn)` | `ty` がn要素のTuple。各要素型で検査 | `Tuple(..)` |
| 整数 | `ty` がInt。接尾辞があれば同じ型、unsignedなら `-` なし（`-0` を含む）、`integer_fits(value)` | `Integer { value: i128, ty }` |
| `true`/`false` | `ty` がBool | `Bool(..)` |
| `p1 \| .. \| pn` | 各候補を同じ `ty` で検査 | `Or(..)` |

- `ty` がEnum以外のときのvariant pattern、Tuple以外のタプルpatternなどは、名前を解決せずに形の不一致だけを1件診断する（2.10）。OpaqueParameterの位置も同じ規則で、型仮引数を含む関数は宣言時の検査で診断される（2.10）。
- enum名とvariantの解決は既存の `resolve_pattern_enum`／`resolve_enum_variant` を、期待するenumをその位置の型にして呼ぶ。未定義・非公開・別enum・型仮引数の名前・variantなしの診断は従来の文言のまま入れ子の位置でも出る（2.12）。payloadの型は具体化済みのenum instanceのschemaから取る（2.3）。
- 整数の値は `magnitude` と `-` から `i128` で作る。表記の違う同じ値は同じ値になる（2.6）。値域・接尾辞の診断文は式のliteralと同じ文面を使う（2.11）。

束縛（3.1–3.4）:

```rust
struct BindingSet(Vec<BoundName>);           // 出現順
struct BoundName { name: String, span: Span, ty: ResolvedType }
```

- 各節点の束縛集合を下から作る。Variant・Tupleでは子の集合を順に合わせ、同じ名前が2度目に現れた位置を既存の再宣言の診断（`report_duplicate`、「variable」）で報告する。Orでは各候補の名前の集合を最初の候補と比べ、違う候補を1件診断する。型は名前ごとに、左から見て最初に確定した型を基準にし、それと違う確定型の出現を1件診断する（未確定の出現は比較しない。先頭の候補の `x` が未確定でも、`F::A(x) | E::B(x) | E::C(x)` で `B` の `i32` と `C` の `bool` の不一致を見逃さない）。Orが親へ返す集合は、名前ごとに代表Span（最も左の出現）と、候補を左から見て最初に確定した型を持つ。これにより入れ子のOrでも確定型が外側の比較へ届く（`E::A(F::P(x) | I::Q(x)) | E::B(x)` で `F::P` が型違反でも、`I::Q` の `i32` と `E::B` の `bool` の不一致を報告する）。Orの集合の名前は最初の候補に従う（型は上記のとおり最初に確定した型）。候補間の名前集合が一致するため、この判定は「各候補から1つずつ選んだ組み合わせのどれかで重複がある」ことと同値である（3.1、3.2）。
- 代表Spanは各名前の最も左の出現（最初の候補の側）とする。代表だけを既存の `declare_pattern_binding`（`scopes.declare_binding` による不変local、予約名・shadowing・deferの衝突、`declarations.register`、Unknown型の無効化）へ渡す。他の候補の同名の出現は `Binding { declaration: 代表Span }` として木に残すだけで、宣言にしない。本体の識別子は代表へ解決する。
- 観察のmatchでは、束縛の型が `contains_move` なら束縛の位置を既存の文言（`cannot bind a move payload in an observed \`match\`; use \`_\` to ignore it`）で診断する。arm先頭の名前（対象全体）も同じ（6.4）。宣言時の検査では型仮引数を含む型がmoveと扱われるため（`opaque_is_move`）、copyと保証できない束縛も同じ診断になる。その束縛のpatternは `invalid_match_patterns` に入るので、具体化の型がcopyでもmoveでも、具体化の検査で受理にも二重の診断にもならない。未具体化・copy型で具体化・move型で具体化の3つで、宣言の位置の1件だけになることをtestで固定する。`_`・literal・variant patternはmove位置でも許す（6.3）。

```rust
pub struct ResolvedMatchArm {
    pub span: Span,                     // pattern全体
    pub legacy_variant: Option<Span>,   // 先頭がvariant patternならそのvariant名のSpan（旧文言の位置）
    pub pattern: ResolvedPattern,
    pub bindings: Vec<ResolvedBinding>, // 代表だけ、最も左の出現順
}
pub struct ResolvedBinding { pub declaration: Span, pub ty: ResolvedType }
```

`ResolvedPattern::Or` の各候補はsource上のSpanを持つ（Data Models）。Coverageはこれと `ResolvedMatchArm.span`・`legacy_variant` だけで診断の位置を決め、ASTを読まない。

#### Coverage

| Field | Detail |
|---|---|
| Intent | 網羅性と候補ごとの到達性を判定し、反例付きで診断する |
| Requirements | 2.14, 5.1–5.4 |

**Responsibilities & Constraints**

```rust
pub(super) fn check_coverage(
    match_span: Span,
    subject_type: &ResolvedType,
    arms: &[ResolvedMatchArm],          // pattern・Span・legacy_variant を使う
    globals: &ResolvedGlobals,
    current_module: ModuleId,
    diagnostics: &mut Vec<Diagnostic>,
);                                      // diagnostics には MatchTable.coverage_diagnostics を渡す
```

- 入力は型と解決済みpatternとSpanだけ。呼び出し側は対象が `Invalid` か、どれかのarmが `None` なら呼ばない。
- 内部表現は `Wild | Ctor(ctor, fields) | Or(alts)`。名前束縛は `Wild`。構築子の集合は位置の型で決まる。Bool: `true`・`false`。Enum: 宣言順の全variant（引数はinstanceのpayload型）。Tuple: 1つ。Int: 値ごとの構築子で、相異なる値の個数を `u128` で数え、`1u128 << bits`（`u64`・`i64` では 2^64）と等しいときだけ完全。それ以外の型（Struct・Array・Str・Float・OpaqueParameter）は構築子を持たず、`Wild` だけが覆う。
- `useful(rows, query) -> Option<Witness>` は Maranget の有用性判定と反例構成に従う。先頭列の構築子が完全なら構築子ごとに特殊化し、不完全なら既定行列で判定して欠けた構築子を反例に使う。Orは行では候補ごとの行へ展開し、問い合わせではどれかの候補が有用なら有用とする。整数の列は値ごとに行をまとめてから特殊化する。
- 到達判定は上のarmから順に行い、判定後にそのarmを行列へ加える（将来のguard付きarmは「判定するが加えない」とすればよい）。
  - armに `|` がなければarm全体を1候補とし、`useful(前のarm, arm)` が `None` なら到達しない。
  - `|` があれば、arm内のすべての候補Aを判定する。Aの祖先のOrを根から `O1..Ok`（AはOkの候補）、各Ojで経路が通る候補を `c_j` とする。
    - 問い合わせ `P_A`: armのpatternで `O1..Ok` をそれぞれ `c_1..c_k`（Okでは A）に固定したもの。祖先でないOr（兄弟の位置のOr）はそのまま残す。
    - 除外行: 各段 `j` とOjでAの経路より前の各候補Bについて、`O1..O(j-1)` を `c_1..c_(j-1)` に固定し、Ojを B に置き換えた行。兄弟の位置のpatternはそのまま残す。同じarmのより後ろの候補や、Ojより後ろの候補は加えない。
    - 行列は「前のarm全体」と「除外行」。`P_A` が有用でなければAは到達しない（5.3）。
    - 例: `(0 | 1, false) | (_, _)` の内側の `1` は、`P = (1, false)`、除外行は `(0, false)` だけなので到達する。`(0, _) | (0, false | true) | (_, _)` では2番目の外側の候補と内側の `false`・`true` がそれぞれ到達しないので、3件を報告する。外側の候補を報告した後も内側の候補を判定する。
- 網羅性は全armの後に `useful(全arm, [_])` で判定する（5.1）。

診断（5.2、5.3）:

| 状況 | 文言 | 位置 |
|---|---|---|
| 対象がenumで、どのarmの先頭（`|` は候補へ展開する）も名前・`_` でなく、先頭に一度も現れないvariantがあり、現れるvariantはpayload側で網羅されている | `non-exhaustive \`match\` on enum \`E\`: missing variant(s): A, B; \`<反例>\` is not covered`（variantは宣言順で全部、反例は最初の不足variantの `Type::A(_, ..)`） | match全体 |
| それ以外の不足 | `non-exhaustive \`match\`: \`<反例>\` is not covered` | match全体 |
| `\|` のないarmが到達しない。先頭が `E::V(..)` でpayloadがすべて名前・`_`、かつ前のarmに先頭が名前・`_` のものがない | `unreachable pattern: variant \`E::V\` is already covered` | `legacy_variant` |
| `\|` のないarmが到達しない（上記以外） | `unreachable \`match\` arm` | `ResolvedMatchArm.span` |
| `\|` の候補が到達しない | `unreachable pattern` | その候補のSpan |

- 反例はpatternの書き方で書き、そのmatchを書いたmoduleでそのまま書ける形にする。
  - enumは `Type::V(..)`。`Type` は型引数なしで、宣言が同じmoduleなら名前だけ、直接importしたmoduleなら `import名.名前`。
  - そのmoduleから名前で書けないenum（宣言moduleを直接importしていない、またはpayloadの型として間接に届いたもの）の位置は `_` にする。例えば `outer.E::A(_, false)`。
  - タプルは `(a, b)`、boolは `true`／`false`、整数は10進（負なら `-`）。`_` に戻すのは、反例を作る時点でその列のどの行にも構築子が一度も現れなかった列（全行が `_`・名前、または構築子を持たない型）だけである。構築子が1つでも現れて不完全な列では、欠けた構築子を必ず書く（boolで `true` だけが書かれた列は `false`、`u8` で255値が書かれた列は残りの値、enumは欠けたvariantの `Type::V(_, ..)`）。そのmoduleで名前を書けないenumは、patternにも書けないので常に構築子の現れない列になり、`_` に戻る。
- 整数の反例は、その列の型の値域の中から選ぶ。列挙された値の集合にない値のうち、0以上で最小のもの、なければ（0から最大値まですべて列挙済みなら）0未満で0に最も近いもの（符号なしでは0未満を探さない）。`u8` で255個を列挙したときは残る1つ、`i8` で `0..=127` を列挙したときは `-1` を示す（5.2）。
- 旧programで出ていた網羅性の診断は表の1行目に入る。文言は旧文言を先頭にそのまま含み、反例を後ろに足す。到達性の診断は3行目・4行目に入り、文言と位置は変わらない。旧programの診断文の変化はTesting Strategyの互換比較の「期待される差」に列挙する。

### Ownership / References

| Field | Detail |
|---|---|
| Intent | 新しい束縛表を既存のmove・参照の規則へ接続する |
| Requirements | 6.1, 6.2, 6.5, 6.6 |

- flowの `check_pattern_inputs`・`bind_pattern_moves` は、ASTではなく `matches.match_at(site)` の `arms[i].bindings` を読む。対象の消費（所有は `UseMode::Value`、観察は `UseMode::PlaceRead`）、armを同じ入口状態から始めること、arm終了での束縛の除去、合流、loop・短絡・`defer` の扱いは変えない（6.1、6.6）。
- move型の束縛は代表1つにつき1つの新しい所有値として積む。どの候補が合っても同じ代表へ値が入るので、候補間で所有の結果は同じになる（6.2、6.5）。`_` はmove位置でも何も積まない。
- 部分moveは導入しない。対象全体は所有matchで一度だけ消費される。
- referencesのphase判定はarmの範囲だけを使うため変更しない。
- flowの `check_functions` は関数の範囲に本流の診断があればその関数を飛ばす。Coverageの診断は所有の検査の後まで別リストにあるので（MatchTyping）、この判定に入らない。referencesは診断による関数のスキップを持たないため変更しない。これにより、網羅性・到達性の誤りがあるmatchでも、そのmatchと関数内の所有・参照の誤りを報告する（5.4、6.1–6.6）。例: 非網羅のmatchの後で消費済みの変数を使う関数は、非網羅と使用済みの2件を報告する。

### Semantic boundary

#### EvaluationPlans

| Field | Detail |
|---|---|
| Intent | `MatchSite` から完成計画とtemp要求を作る |
| Requirements | 1.4, 1.6, 3.3 |

```rust
pub enum MatchSubjectCapture {
    OwnedValue { ty: ResolvedType, key: TempKey },
    ObservedPlace { enum_id: EnumId, access: ReferenceAccess, anchors: Vec<PlaceCapture>, key: TempKey },
}
pub struct MatchArmPlan { pub pattern: ResolvedPattern, pub bindings: Vec<MatchBindingCapture> }
pub struct MatchBindingCapture { pub declaration: Span, pub ty: ResolvedType, pub key: TempKey }
pub struct MatchPlan { pub subject: MatchSubjectCapture, pub arms: Vec<MatchArmPlan>, pub result_type: ResolvedType }
```

- 束縛のkeyは代表の宣言Spanから `key(declaration, TempRole::MatchBinding, 0)`。temp要求の順は現行の `match_plan_requests` と同じく、観察なら場所のanchor（source順）→対象のpointer、所有なら対象の値、続いてarm順・束縛の出現順。旧patternではこの順が旧実装のpayload順と一致する。
- 対象のtemp要求の型は所有なら `subject_type`、観察なら従来どおり `Enum(enum_id)` の読み取り専用pointer。
- 計画と `MatchSite` の整合検査（arm数、patternの一致、束縛のkey・型）を新しい形で行う。

### Backend

#### MatchEmission

| Field | Detail |
|---|---|
| Intent | 判定条件と束縛の取り出しを標準Cで書く |
| Requirements | 3.3, 3.4, 4.1–4.4, 6.3, 7.3, 7.4 |

**判定条件** `test(p, path)`（`path` は対象からの位置のC式。所有は `t`、観察は `(*t)` に相当し、memberは所有 `t.`、観察 `t->` から始める）:

| pattern | 条件 |
|---|---|
| `_`・名前 | なし |
| `Variant` | `path.tag == UINT64_C(v)`、続いて各payload `path.payload.<variant>.<field i>` の条件 |
| `Tuple` | 各要素 `path.<tuple member i>` の条件 |
| `Integer` | `path == <定数>` |
| `Bool` | `path`（true）／`!path`（false） |
| `Or` | `(c1) \|\| (c2) \|\| ..`、条件のない候補があれば全体が条件なし |

- 条件は深さ優先・左から右に `&&` で結ぶ。条件の項が1つだけのarmは括弧を付けずにその項だけを書く（旧出力 `t.tag == UINT64_C(n)` と同じ文字列）。項が2つ以上の `&&`、および `||` の各候補は括弧で囲む。条件が1つもないarmは `1`。tagの比較が常にpayloadの読み取りより前に来るため、有効でないvariantのpayloadは読まれない（4.2）。条件は比較と論理演算だけで、利用者の関数や停止する演算を含まない（4.3、4.4）。
- 整数の定数は既存の規則で書く（`i64` 最小値は `INT64_MIN`、`i64::MAX` を超える `u64` は `UINT64_C(n)`、負の値は `(-n)`、それ以外は10進）。
- 観察では対象をpointerで読み、move型の値を含む位置もpointer経由の比較だけで調べ、値全体をコピーしない（6.3）。

**束縛の取り出し** `value(p, name, path)`:

- 名前の出現する子へ降りて位置の式を作る。Orでは `test(c1) ? value(c1) : test(c2) ? value(c2) : .. value(cn)` とし、最後の候補の判定を省く。合わなかった候補の位置は条件演算子により評価されない（3.3、6.5）。
- 代入は `temp = <値>` と `(void)temp` の組で、既存の文字列と同じ形にする。tempへの代入で値は独立したcopyになる（3.4）。arm先頭の名前は所有なら `t`、観察なら `*t` を代入する。

**文・式の形**: 既存の構造をそのまま使う。文matchはif/else連鎖（最後のarmは `else`、armが1つなら `{`）、式matchはcomma式の後に `cond ? (束縛, 値) : 残り` の連鎖。最後のarmは条件を評価しない（網羅性により到達した値は必ず最後のarmに合う）。単一armで束縛がないときだけ `(void)subject` を出す（4.1）。

**互換性の保証（7.3）**: 旧patternだけのmatchでは、条件は括弧なしの `tag == UINT64_C(n)` の1項、束縛の代入はpayload順の `temp = ..`・`(void)temp`、temp要求の順（anchor→対象→束縛）とkeyも同じになる。本設計は、Testing Strategy の「互換比較の対象」に列挙した、本仕様の前に受理されていた入力の生成Cがbyte単位で同一であることを保証し、その一覧で比較する。一覧の外にある入力については、意味（終了値・出力・停止）の同一性を保証の対象とする。

### Acceptance

#### Validation / UserDocumentation

| Field | Detail |
|---|---|
| Intent | 受理・拒否・実行・互換・文書例を再現可能に検証する |
| Requirements | 7.3, 7.4, 8.1, 8.2, 8.3 |

- `docs/TAGGED_UNIONS.md` にpatternの節を追加し、受理例（終了値つきの完全なprogram）と拒否例を `<!-- tu-example: id -->` blockで置く。末尾の未提供一覧から「入れ子pattern・複数pattern・literal条件」を除き、guard・範囲・文字列と浮動小数のliteral・struct/配列・`@`・`mut`/`ref`/参照・名前付きpayload・`..`・定数・`let`/仮引数のpatternを未提供と明記する（8.1、8.2）。`LANGUAGE_SPEC.md` の冒頭と観察matchの記述（「move payloadの観察は `_` に限ります」）、`GENERIC_TYPES.md` の同じ記述を更新する。
- `tests/tagged_unions/examples.json` に例を足し、`docs.py` の件数定数（総数・受理数・拒否数）を合わせる。既存の抽出・ビルド・実行・診断1件とC非出力の確認をそのまま使う（8.3）。拒否例には `message`（期待する診断文の部分文字列）を持たせ、`docs.py` は stderr の `error:` 行がそれを含むことも確かめる。本仕様で足す拒否例は `message` 必須、既存の拒否例にも現在の文言で `message` を付ける。
- `docs.py` は `coverage.json` が参照するtest関数の存在を検査するので、改名・削除したtest関数の参照を同じ変更で付け替える。
- `tests/match_patterns/` の実行matrixは既存runnerで gcc/clang × C99/C11/C17/C23 × O0/O2 × hosted/freestanding の32構成を回す（7.4）。

## Data Models

### Domain Model

```rust
// src/ast.rs
pub enum Pattern {
    Wildcard(Span),
    Binding(Identifier),
    Variant { type_name: TypeSyntax, variant: Box<Identifier>, payload: Vec<Pattern>, open: Span, close: Span },
    Tuple { elements: Vec<Pattern>, open: Span, close: Span },
    Integer { minus: Option<Span>, token: Token, magnitude: IntegerMagnitude },
    Bool { value: bool, span: Span },
    Or(Vec<Pattern>), // 2候補以上
}

// src/types.rs
pub enum ResolvedPattern {
    Wildcard,
    Binding { declaration: Span },
    Variant { enum_id: EnumId, variant: VariantId, payload: Vec<ResolvedPattern> },
    Tuple(Vec<ResolvedPattern>),
    Integer { value: i128, ty: ResolvedType },
    Bool(bool),
    Or(Vec<ResolvedAlternative>),
}
pub struct ResolvedAlternative { pub span: Span, pub pattern: ResolvedPattern } // spanは候補のsource範囲
pub struct MatchSite {
    pub subject_type: ResolvedType,
    pub mode: MatchMode,
    pub arms: Vec<ResolvedMatchArm>,
    pub result_type: ResolvedType,
}
```

不変条件:
- `Pattern::Or` と `ResolvedPattern::Or` は2候補以上。`Pattern::Tuple` と `ResolvedPattern::Tuple` は2要素以上。
- `ResolvedPattern::Binding.declaration` は同じarmの `bindings` のどれかの `declaration`。`bindings` の名前は1つのarm内で一意。
- `Integer.value` は `ty` の値域内。`Variant.payload` の長さはvariantのpayload数に等しい。
- `MatchSite` に `Unknown` を含む型・patternはない。観察なら `subject_type` はEnum。
- `ResolvedMatchPattern`・`ResolvedPatternBinding`・`MatchArmPatternPlan`・`MatchSite.enum_id` は削除し、呼び手を移行する。
- `MatchTable` は `MatchSite` の表に加え、`coverage_diagnostics: Vec<Diagnostic>`（所有検査の後で本流へ合流する）と、汎用関数の宣言時に無効になったpatternの位置 `invalid_patterns: HashSet<Span>`（具体化の検査へ `source_types.invalid_match_patterns` として渡す）を持つ。

## Error Handling

既存の `Diagnostic`・`Span`・`SourceMap`・`ParseAbort` を使う。診断の所有者は、構文がPatternSyntax、型・束縛・観察がPatternTyping／MatchTyping、網羅性・到達性がCoverage。codegenは診断を作らない。

新しく導入する文言（既存の文言は上の各componentで示したものを変えない）:

| 文言 | 位置 | Req |
|---|---|---|
| `expected a pattern` | 開始token | 2.12 |
| `a variant pattern must be written as \`Type::Variant(...)\`` | 名前 | 2.12 |
| `a pattern cannot start with \`\|\`` | `\|` | 2.9 |
| `expected a pattern after \`\|\`` | `\|` の次のtoken | 2.9 |
| `use \`\|\` to separate pattern alternatives` | `\|\|` | 2.9 |
| `expected an integer literal after \`-\` in a pattern` | `-` の次 | 2.12 |
| `a tuple pattern needs at least two elements` | `(` から `)` | 2.5 |
| `a tuple pattern cannot end with \`,\`` | `,` | 2.5 |
| `\`match\` guards are not supported` | `if` | 2.13, 7.1 |
| `range patterns are not supported`／`rest patterns are not supported` | `..`・`..=` | 2.13 |
| `string literal patterns are not supported`／`floating-point literal patterns are not supported`／`array patterns are not supported`／`struct patterns are not supported`／`named payload patterns are not supported`／`\`@\` patterns are not supported`／`\`mut\`, \`ref\`, and reference patterns are not supported`／`constant patterns are not supported` | 該当token | 2.13 |
| `patterns are not supported in \`let\`; use a flat list of names`／`patterns are not supported in function parameters` | patternの形の最初のtoken | 2.13 |
| `\`match\` scrutinee must be an enum, a tuple, an integer, or \`bool\`, found \`T\`` | 対象 | 1.2 |
| `an observed \`match\` subject must be an enum, found \`T\`` | 対象 | 1.5 |
| `a variant pattern cannot match \`T\``／`a tuple pattern cannot match \`T\``／`an integer literal pattern cannot match \`T\``／`a \`bool\` literal pattern cannot match \`T\`` | pattern | 2.10 |
| `expected a tuple pattern with N elements, found M` | pattern | 2.10 |
| `\`x\` must be bound in every alternative` | 不一致の候補 | 3.2 |
| `\`x\` has type \`B\` here but \`A\` in the first alternative` | 出現 | 3.2 |
| 網羅性・到達性（Coverageの表） | — | 5.2, 5.3 |

既存の `\`match\` scrutinee must be an enum, found \`T\`` と `expected a variant pattern or \`_\`` は上の新しい文言に置き換わり、旧形式の不足variantの診断は末尾に反例が付く。影響するtestと検証資産は File Structure Plan の Validation 行に挙げたものに限る。

## Testing Strategy

### Unit Tests

- `src/parser/patterns.rs`: 7種のpatternと入れ子・payloadの末尾 `,`・`|` の結合を往復で確かめる。2.5・2.9・2.13の各入力が該当tokenで1件だけ診断されること。`peek_first_arm` が `true => true,`・`0..=1 =>`・`true if b =>` を `match`、`{ x }`・`{ f(a) }` と `match(1)` の後の非arm blockを呼び出しと判定すること（7.1、7.2）。
- `src/semantic/patterns.rs`: `(x, x)`・`(x | x, x)` の拒否と `(0, x) | (x, 1)` の受理（3.1）、名前集合・型の不一致の候補位置（3.2）、代表Spanが最も左の出現であること、`u8` の `1`・`0x1`・`1u8` が同値で `-0`・`256`・`1i8` を拒否、`i64` 最小値の受理（2.6、2.11）、`match (1) { 1u8 => .. }` の型不一致（1.3）、観察でmove位置のvariant patternを許し名前束縛を拒否（6.3、6.4）。
- `src/semantic/patterns/coverage.rs`: bool・enum・タプル・入れ子Option/Resultの網羅と反例、`u8` 256値の網羅と255値での残り1値、`i8` で `0..=127` を列挙したときの反例 `-1`、`u64`・`i64` の値の個数比較が溢れないこと、5.3の3つの例、`(0 | 1, false) | (_, _)` の内側 `1` が到達すること、`(0, _) | (0, false | true) | (_, _)` で外側と内側の3件を報告すること、旧形式の不足variant一覧（反例付き）になる条件と、ならない条件（payload側の不足）、直接importしていないmoduleのenumを `_` に戻した反例。診断の位置が候補・variant名・pattern全体のSpanであること。`u8` 全列挙の判定時間を確かめる。
- `src/semantic/patterns.rs`（回復）: `match (1) { E::V(x) => x, _ => 0 }` が形の不一致1件だけ。
- 汎用関数の宣言時の検査: `match (b) { Box::Some(0) => {}, Box::None() => {} }`（`b: Box<T>`）を持つ関数を `T = i32` で具体化しても、宣言時の `0` の1件だけになること。持ち越しが欠けると具体化で非網羅（`Box::Some(1)` が不足）が出るので、この例で欠落を検出できる。観察で `T` の値を束縛した関数が、未具体化・copy型で具体化・move型で具体化のいずれでも宣言の位置の1件だけになること（2.10、6.4、2.14）。
- 所有と網羅性の両立: 非網羅のmatchの後に消費済み変数を使う関数が2件を報告すること、到達しないarmの中の所有の誤りも報告されること（5.4、6.1）。
- `src/semantic/evaluation.rs`: 計画と `MatchSite` の整合検査、temp要求の順序（anchor→対象→束縛）。
- `src/codegen/tagged_unions.rs`（生成Cの構造検査、4.2–4.4）: 判定と取り出しは、文字列にする前に `Cond` 木（`Test { path, check }`・`And`・`Or`・`Select { cond, then, otherwise }`・`Read { path }`）として組み立て、検査はこの木とarm列の上で行う。
  - (a) 各 `Read` と各 `Test` が読む位置について、その位置へ到達する経路の条件から得られる事実で、経路上のすべてのvariant payloadのtagが確定していること。事実は、`And` の右側では左側の `Test`、`Select` の `then` では `cond`、`otherwise` では `cond` の否定、armの束縛ではそのarmの条件（最後のarmは条件を出力しないが、網羅性によりそのarmの条件が成り立つので事実として使う）と前のarmの条件の否定から得る。同じ `&&` 連鎖の中にtag比較があることは要求しない（外側の `&&` やarm選択で守られる読み取りも正しい）。
  - (b) `|` を含む束縛の取り出しで、各候補の位置の `Read` がその候補の `Select` の枝の中にだけあること。
  - (c) 文字列化した条件と取り出しに関数呼び出しが現れないこと。識別子の直後の `(` を呼び出しとみなすが、標準の整数定数macro `UINT64_C`・`INT64_C` は許可リストで除く。`cytlus_` で始まるtrap・checked系のhelper名も現れないこと。
  - (d) 1項の条件に括弧が付かないこと。
  - (e) 出力した文字列が木と同じ構造を表すこと。生成Cの条件と取り出しの文字列を、括弧・`&&`・`||`・`!`・`?:` だけを解釈する小さなparserで木に読み戻し、(a)〜(c) を検査した `Cond` 木と一致することを確かめる。括弧の誤りで `tag && (a || b)` が `(tag && a) || b` になった出力は、Cとしては警告なしに通るため、この照合で検出する。

### Integration Tests

- `tests/match_patterns.rs`（公開 `compile` 入口、gcc/clangで `-std=c11 -Wall -Wextra -Werror -pedantic-errors`）: Introductionのprogramが42、`(0, x, _) | (_, 1, x)` に `(0, 1, 9)` で `x == 1`（3.3）、本体で元の値を更新しても束縛が変わらない（3.4）、上から順の選択と非選択armの未実行（4.1）、対象の副作用が1回（1.6）、観察の添字の境界停止が通常の規則どおり（1.4、4.4）、式・文・`defer` 内のmatch、generic instanceと宣言時の検査（2.10、6.4）、move型のpayloadの再所有とmatch後の使用の拒否（6.1、6.2）、module修飾のpattern（2.3、2.12）。拒否例は単独違反で1件、後続の独立した宣言の回復（2.14）。
- 互換比較（7.3）は `tests/match_patterns/compat.ps1` が行う。開始版（`3b6eab4`）でbuildした `cytlusc` で基準を `target/test-logs/match-patterns/compat-baseline/` に保存し、変更後の `cytlusc` の結果と比べる。
  - **対象一覧**: (1) `tests/**` と `examples/**` の `.cyt` のうち、各suiteのentry（`tagged_unions.cyt`・`matrix.cyt`・`smoke.cyt`・snapshot入力など）を、support moduleを同じdirectoryに置いた状態でhostedとfreestandingの両profileで変換したもの。(2) `tests/tagged_unions/examples.json` と `tests/generic_types/examples.json` の文書例（support blockを含む）。(3) Rust testに埋め込まれた受理source（`tests/tagged_unions_codegen.rs`、`tests/tagged_unions_contract.rs`、`tests/generic_types_codegen.rs`、`tests/standard_option_result.rs`、`tests/snapshot_format.rs` のうち `match` を含むもの）を、開始版で一度抽出して `compat-baseline/embedded/` にファイルとして固定したもの。一覧とSHA-256は `compat-baseline/inventory.json` に保存し、変更後は同じ一覧を変換する。
  - **判定**: 開始版で受理された入力は、生成Cのbyte一致を要求する。開始版で拒否された入力は、`inventory.json` に「期待される変化」を明記したものだけ変化を許す。明記するのは、新しく受理になる入力（bool・整数・タプルの対象、`match (x) { 1 => 1 }` のような旧構文エラーで、受理または意味解析の診断になるもの）と、文言が変わる診断（対象の型、`expected a pattern`、旧形式の不足variantへの反例の追加）。それ以外の差は失敗とし、自動で許可しない。
  - 既存の `tests/tagged_unions` 44ケース、`tests/standard_option_result`、`tests/generic_types` のmatrixと `tests/snapshot` も回帰に使う。

### Execution Matrix

`tests/match_patterns/` は既存runnerの契約に合わせる。

- `matrix.cyt` は先頭で `import support;` と、C側で定義されるtrace関数・停止関数を `extern "C" fn record(value: i32);`・`extern "C" fn tu_stop();` として宣言する（`tests/tagged_unions/tagged_unions.cyt` と同じ）。`record` の実体はrunnerがlinkする、hostedでは `tests/references/record.c`、freestandingでは `handler.c`、`tu_stop` は `tests/tagged_unions/driver.c` が持つ。`#[export] fn mp_run(code: i32) -> i32` が `code` に応じたケースを実行する。
- `driver.c` は `#define tu_run mp_run`、`#define TU_NAME "mp_run"`、`#define TU_CASE_COUNT <N>` の後に `../tagged_unions/driver.c` をincludeする。
- `run_matrix.ps1` は `& "$PSScriptRoot/../tagged_unions/run_matrix.ps1" -SuiteDirectory $PSScriptRoot -SuiteName 'match-patterns' -SourceName 'matrix.cyt' -ModuleInputs @('support.cyt') -CaseCount <N>` を呼び、`exit $LASTEXITCODE` する。`-SuiteDirectory` を省くとrunnerは `tests/tagged_unions` のfixture・CSV・driverを読むので必須。
- `cases.csv` の `function` 列は `mp_run`、`value` は `0..N-1`。runnerは生成Cを `generated/`、ケースごとの実行記録を `observations/` に保存する（既存の出力配置）。


固定oracleで、入れ子enum・タプル・bool・整数（`u8` 境界、`i64` 最小値、`u64` 最大値）・`|` の束縛選択・観察でのmove位置の検査・非選択payloadを読まないこと・式/文・`defer`・停止の順序を、32構成で実行する（4.1–4.4、7.4）。freestandingでは判定の途中でtrap handlerが呼ばれないこと（`trap` を期待しないケースでtrap出力がないこと）を既存runnerの出力検査で確かめる。期待値はfixtureの定数と規則から決め、実行結果から生成しない。

### Documentation

`docs.py` で文書の受理例の終了値と、拒否例の診断1件・期待する診断文（`message`）・C非出力を確かめる（8.3）。例はIntroductionのprogram、タプルと整数、観察とmove payload、拒否例として非網羅（反例）、到達しない候補、候補の束縛不一致、guardを含める。

### 完了条件

`tests/run_compact.ps1`、上記matrix・docs検査、fmt、warnings-denied clippy を直列に実行する。変更したRustファイルは `cccc --no-cache --table` で計測し、Coverageの再帰関数の複雑度を記録する。

## Migration Strategy

1. 開始版で `compat.ps1` により互換比較の基準（対象一覧、生成C、診断）を保存する。
2. `types` と `ast` の形を変え、既存のpatternを新しい形で表す（この時点で出力は不変）。
3. parserの文法と先読みを入れ、PatternTypingとCoverageで新しい形を受理する。
4. flow・evaluation・codegenを新しい木へ接続し、互換比較を通す。
5. 実行matrix・文書・既存testの文言を更新し、標準検証を通す。

各段階の後に独立レビューを行う。正式承認・push・merge・releaseは本設計の完了条件に含めない。

## Supporting References

- [要件](requirements.md)、[工程進行の委任](workflow-delegation.md)、[調査記録](research.md)
- [tagged-unions 設計](../tagged-unions/design.md) — C表現・MatchSite・MatchPlanの前提
- L. Maranget, "Warnings for pattern matching", JFP 17(3), 2007 — usefulnessと反例構成
- [WG14 N1256](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf) 6.5.13–6.5.15 — `&&`・`||`・条件演算子の評価順と評価されないオペランド
