# Research & Gap Analysis: numeric-literal-and-terminal-fidelity

## Summary

- **Feature**: `numeric-literal-and-terminal-fidelity`
- **Analysis type**: Brownfield extension / design前ギャップ分析
- **Requirements baseline**: 2026-08-16 にユーザー承認済み
- **Subject verdict**: `conditional`
- **Overall effort**: **M–L**
- **Overall risk**: **Medium**。R1とR3は既存seam上の局所変更で対応できるが、R2は未導入の意味解析との責務境界を選ぶ必要がある。

### Key Findings

1. `0x1e5` の誤拒否は、数値候補の読み取りではなく、その後の `e` / `E` による浮動小数判定が原因である。基数プレフィックスを分類の正本にすれば局所修正できる。
2. `u64::MAX` はLexerで `i64` へ狭める時点で失われる。Token、AST、Codegenまで `i64` が貫通し、期待型を判断するSemantic Analyzerはまだ存在しない。
3. 診断表示は元ソースの列と表示後の列を同じ `column` で表している。制御文字を可視化すると両者がずれるため、元位置と表示投影を分離する必要がある。
4. 数値忠実性と端末忠実性は同じ利用者価値を守るが、変更moduleとfailure boundaryは独立している。同じspec内で2つのvertical sliceとして扱える。
5. 外部libraryは不要である。`Cargo.toml` の依存は空であり、整数変換、Unicode scalar走査、C99の `<stdint.h>` で必要な機能を満たせる。

---

## Scope and Evidence

### Product value

Cyanを書く開発者が、書いた数値を別値へ変えられず、有効な値を内部都合で拒否されず、失敗時には端末を壊さない診断を読めることを守る。これは steering の「Safety by Default」「Clear error messages」「Readable Generated Code」に接続する。

### Capability classification

- **Kind**: `technical_capability`
- **Classification**: `not_applicable`
- **Reason**: コンパイラ内部の数値保持と診断表示であり、business subdomainの `core | supporting | generic` 分類対象ではない。
- **Investment candidate**: `now / medium`。承認済み要件に直接対応し、無言の値変更と端末出力汚染のfailure riskを持つ。ただし最終優先度はdesign approval ownerが決める。

### Evidence baseline

| Status | Evidence | Supports |
|---|---|---|
| confirmed | `src/lexer.rs:237-294` | 基数付き字面の浮動小数誤分類と `i64::from_str_radix` による早すぎる値域確定 |
| confirmed | `src/token.rs:39-52`, `src/ast.rs:106-121` | TokenとASTの整数値が `i64` 固定 |
| confirmed | `src/parser.rs:384-428`, `src/parser.rs:490-533` | 型注釈は初期式より先に読むが、期待型を式解析へ渡していない |
| confirmed | `src/lib.rs:37-55` | 現在のcompile経路は Lexer → Parser → CodeGenerator で、意味解析passがない |
| confirmed | `src/codegen.rs:207-243`, `src/codegen.rs:273-276` | 宣言型と式は同じStatementにあるが、整数のC表現は文脈なしの10進文字列 |
| confirmed | `src/diagnostic.rs:53-113` | 引用行は生の `&str`、元列をcaret padにも流用 |
| confirmed | `src/main.rs:27-34` | `render()` 結果がCLIのstderrへ出る |
| confirmed | current HEAD `a02b060` の `cargo test` | 既存58テストは成功。ただし本specの正例・生control排除は未検査 |

---

## Requirement-to-Asset Map

| Requirement | Existing assets | Gap | Status |
|---|---|---|---|
| R1 基数付き整数の分類 | `Lexer::read_number`, 基数別digit reader, `Token.literal`, 全字面`Span` | 分類順が基数より `e/E` を優先。`0x1e5` / `0x1E5` の正例がない | **Missing** |
| R2 `u64` 全域保持 | `let` の `value_type`, `u64` token, Cの `u64` typedef | Token/ASTが `i64`、意味解析なし、Codegenが型付き整数定数を出せない | **Missing** |
| R3 端末忠実な引用行 | `Span`, pure `render()`, `Location::resolve`, CLI stderr test seam | 引用行が未加工。元列と表示列が未分離。C0/DEL/C1のbyte-level testなし | **Missing** |
| R4 既存契約維持 | diagnostics/CLI/snapshot/E2Eの既存suite | 新しい境界値、基数、制御文字を含む回帰matrixがない | **Constraint** |
| 一般型意味論との境界 | initialized済み `type-system-and-semantic-analysis` spec | requirements未生成・未承認。今回の暫定責務をどこまで置くか未選択 | **Unknown** |

Coverage denominatorはR1–R4の4件、現時点で実装assetまで接続済みは0件である。既存seamはあるが、受入条件を満たすchangeとverificationは未作成のため、実装coverageを過大評価しない。

---

## Current Architecture and Structural Findings

### F1: 数値の字面分類と値変換が一つの分岐に混在

```text
基数別readerは16進の e/E を正しく収集
→ 後段が字面全体の contains(e/E) でFloatへ分類
→ 基数のauthorityが失われる
→ 有効な16進整数が拒否される
```

- **Levels**: local / journey / future_change
- **Owner**: Lexer numeric classification
- **Quality impact**: functional correctness
- **Priority candidate**: now

### F2: 整数値を期待型より前に `i64` へ狭める

```text
Lexerが数学的値を i64 へ変換
→ Token/ASTも i64 のみ保持
→ Parserが後で読んだ u64 注釈を利用できない
→ Cyan型が許す値を内部表現の都合で拒否する
```

- **Levels**: local / system / journey / future_change
- **Owner**: 現在は未確定。Lexer、将来Semantic Analyzer、Codegenの境界選択が必要
- **Quality impact**: functional correctness / modifiability / portability
- **Priority candidate**: now, selection gate pending

### F3: 診断の原位置と表示位置が同じmodelに漏れている

```text
Locationが元ソースのcolumnと生line_textを返す
→ renderが同じcolumnをheaderとcaret padへ使用
→ controlをescapeすると引用行だけ長くなる
→ 元位置またはcaretのどちらかが不正確になる
```

- **Levels**: local / journey / future_change
- **Owner**: diagnostic presentation
- **Quality impact**: functional correctness / usability / terminal safety
- **Priority candidate**: now

### Priority factors

| Factor | Rating | Rationale |
|---|---|---|
| business criticality | Medium | コンパイラの正しい受理・拒否と診断可読性に直結するが、現在の対象は限定された入力境界 |
| expected change | High | 後続の型意味解析と診断拡張が同じ境界を再利用する |
| debt impact | High | 値の早期狭窄と座標混同を残すと、後続featureが例外分岐を増やす |
| failure risk | High | 有効入力拒否、将来の誤受理、端末制御文字の漏出が利用者から観測される |
| remediation cost | Medium | R1/R3は局所的だが、R2はToken–AST–validation–Codegenを横断する |

比較上は着手候補を `now` とするが、R2の方式と後続specとの順序は人間のSelection Gateに残す。

---

## Quality Portfolio and Scenarios

| ID | Quality | Priority | Observable scenario |
|---|---|---|---|
| QA1 | functional suitability / functional correctness | primary | 有効な `0x1e5` と明示的 `u64::MAX` が正しい数学的値のCとして生成される |
| QA2 | functional suitability / functional correctness | primary | `u64::MAX + 1` と不正基数桁が1件の位置付き診断になり、Cを生成しない |
| QA3 | usability / appropriateness recognizability | primary | controlを含む引用行で原因とcaretの対応を読める |
| QA4 | maintainability / modifiability | secondary | 将来Semantic Analyzer導入時に数値構文解析を作り直さず、暫定validatorだけを置換できる |
| QA5 | portability | constraint | 生成Cが標準C99/C11の符号なし64-bit定数として解釈できる |
| QA6 | performance efficiency | intentionally not optimized | 数値字面と診断の1行を線形走査する範囲では、未計測の高速化を目的にしない |

### Planned quality scenarios

- **Q1 / QA1**: `0x1e5`, `0x1E5` をcompileし、診断なし・生成Cの値485をoracleとする。
- **Q2 / QA1, QA5**: `let x: u64 = 18446744073709551615;` をcompileし、Cコンパイラで同値を保持することをoracleとする。
- **Q3 / QA2**: `18446744073709551616` をcompileし、全字面Spanの診断1件、stdout空、非0終了をoracleとする。
- **Q4 / QA3**: 対象前・対象内・対象後にC0/DEL/C1を配置し、生controlなし、元line/column維持、投影後caret一致をoracleとする。
- **Q5 / QA4**: 将来Semantic Analyzerへ切り替える変更simulationで、数値構文parserと受入testを変更せず暫定validatorを削除できることを確認する。

---

## Architecture Options

### O0: Do nothing

- **Kind**: `do_nothing`
- **Benefit**: 変更コストなし。
- **Risk**: R1–R3を満たさず、承認済みproblemを残す。
- **Verdict**: 不適合。比較baselineとしてのみ保持。

### O1: Existing components only / do minimum

- Lexerの分類順だけを修正する。
- `i64` 超の値に専用Token variantを足し、Parserが直接の `let: u64 = literal` だけを特別扱いする。
- `render()` 内でprefix、対象range、suffixを個別にescapeして文字数を再計算する。

**Strengths**

- 変更ファイルが少なく、R1と単純なR2/R3例を早く通せる。
- 既存 `Int(i64)` を多くの経路で維持できる。

**Risks / degradation**

- Parserに型文脈の例外が入り、括弧や中置式へ拡張しにくい。
- escape規則を複数のsubstring計算で同期するため、caret mappingの再発riskが高い。
- 将来の意味解析で削除すべき一時処理が分散する。

- **Effort**: S–M
- **Reversibility**: reversible

### O2: Lossless magnitude + narrow context validation + private display projection

数値側は `Radix` と `IntegerMagnitude(u64)` を唯一の無損失表現とし、Lexerは基数・桁・suffix構文・`u64` 上限だけを所有する。Parserは値をASTへ運び、Parser後の狭いcontext validatorが当面「直接の明示的 `u64` 初期値だけ `i64` 超を許可」し、それ以外の既存拒否を維持する。Codegenは型文脈から移植可能な `u64` 定数表現を選ぶ。

診断側はprivateな `DisplayProjection` を設け、1回の走査でterminal-safe text、caret offset、caret widthを生成する。`Location` は元line/columnを保持し、公開 `render()` と5行formatは変えない。

**Strengths**

- R1/R2/R3のauthorityを分離し、一般意味解析を先取りしない。
- 将来は狭いvalidatorをSemantic Analyzerへ置換できる。
- `render()` の純関数test seamと通常Unicodeの既存挙動を維持する。

**Risks / degradation**

- `TokenType::Int` とAST payloadの変更は内部Rust APIに波及する。
- 暫定validatorに明示的な削除条件がないと二重意味解析になる。
- C定数表現は `ULL` または `UINT64_C` のportable contractを設計で確定する必要がある。

- **Effort**: M–L
- **Reversibility**: reversible if transition/removal condition is explicit
- **Recommendation**: **preferred candidate, not approved**

### O3: Full typed AST / Semantic Analyzer first

型の内部表現、期待型付き整数リテラル、Semantic Analyzer、resolved AST/HIRを先に導入し、その解決済み型だけをCodegenへ渡す。診断は公開renderer policyまで一般化する。

**Strengths**

- 長期の責務分離が最も明確で、型推論・幅適合・演算へ拡張しやすい。

**Risks / degradation**

- 未承認の `type-system-and-semantic-analysis` の大部分を先取りする。
- 今回の限定problemに対してAST、型文字列、配列宣言、Codegenまで広範囲に変更する。
- 複数rendererやJSON出力など、未確認のvariantへ過剰設計する。

- **Effort**: L以上
- **Reversibility**: costly

---

## Recommended Target Boundaries (Proposed)

O2をdesign候補に進める場合のauthorityは次とする。

| Boundary | Proposed authority |
|---|---|
| Numeric syntax | Lexerが基数、許可桁、suffix構文、`u64` を超える値の拒否を所有 |
| Mathematical magnitude | `IntegerMagnitude(u64)` がToken→AST間のsource of truth |
| Temporary contextual acceptance | 狭いvalidatorが明示的な直接 `u64` 初期値と旧拒否のみを所有 |
| General type compatibility | 将来のSemantic Analyzerが型適合、型なし推論、式全体の型を所有 |
| C literal representation | Codegenが解決済み文脈をportableなC表記へ変換し、値域判断はしない |
| Source coordinates | `Span` と `Location` が元ソースのbyte/line/columnを所有 |
| Terminal presentation | private `DisplayProjection` がescape後text/caret mappingを所有 |
| CLI I/O | `main.rs` は完成したrender結果をstderrへ書くだけとする |

### Transition and removal condition

1. R1の基数分類を独立したreversible sliceとして実装・検証する。
2. R3の表示投影を独立したreversible sliceとして実装・検証する。
3. R2では無損失magnitudeと狭いvalidatorを導入し、明示的 `u64` direct initializerだけを通す。
4. `type-system-and-semantic-analysis` が各整数リテラルへ解決済み型を付与し、同じR2 contract testを通過した時点で暫定validatorを削除する。

不可逆なdata migration、dual write、deployment transitionは存在しない。各stepはGit差分でrollback可能である。

---

## Selection Gates

### SG1: R2を今回どの責務で成立させるか

- **Owner**: spec owner (`shunniita`)
- **Status**: satisfied
- **Candidates**:
  - `O2`: 狭い暫定validatorを今回導入し、後でSemantic Analyzerへ置換する（推奨候補）
  - `O3-sequenced`: `type-system-and-semantic-analysis` の設計・承認を先行させ、R2実装を依存させる
- **Selection evidence**: ユーザー回答「んじゃO2で」（2026-08-16）。
- **Selected candidate**: `O2`。狭い暫定validatorを今回導入し、後でSemantic Analyzerへ置換する。

### SG2: portableな `u64` C定数表現

- **Owner**: spec owner
- **Status**: pending
- **Candidates**: `<stdint.h>` の `UINT64_C(...)`、または規格上の条件を明記した `ULL` suffix
- **Recommended test**: gcc/clangでpedantic compileし、`u64::MAX` のruntimeまたはstatic comparisonを行う。
- **Discovery evidence**: Windows上のgcc 16.2.0とclang 22.1.8で、`_Static_assert(UINT64_C(18446744073709551615) == UINT64_MAX)` をC11 `-pedantic-errors -Wall -Wextra` でcompileし、両方runtime exit 0を確認した。これは設計選択の技術根拠であり、生成compiler featureの実装成功Evidenceではない。
- **Impact if unresolved**: 値をRust側で保持できても、生成Cの移植性を主張できない。

### SG3: CRLF行末の扱い

- **Owner**: diagnostic presentation design
- **Status**: pending
- **Issue**: 現在の `trim_end_matches('\r')` は行末のCRをすべて除去する。CRLFの区切りとしてのCRだけを除外し、ソース内容としてのCRは `\\r` として可視化する必要がある。
- **Confirmation method**: LF、CRLF、EOF直前CRのfixtureで期待表示を承認する。
- **Impact if unresolved**: R3.1/R3.2の「全C0」と既存CRLF表示の両立が曖昧になる。

---

## Implementation and Verification Assets

### Expected files

- Numeric: `src/lexer.rs`, `src/token.rs`, `src/ast.rs`, `src/parser.rs`, `src/lib.rs`または新しい狭いvalidator module, `src/codegen.rs`
- Diagnostic: `src/diagnostic.rs`
- Tests: `src/lexer.rs`, `src/diagnostic.rs`, `tests/compile.rs`, `tests/diagnostics.rs`, `tests/cli.rs`, `tests/e2e/`, `tests/snapshot/`

### Test obligations

| ID | Requirement | Oracle | Layer |
|---|---|---|---|
| V1 | R1.1–R1.3 | `0x1e5` / `0x1E5` がInt magnitude 485、compile成功 | Lexer + compile |
| V2 | R1.4, R4.2 | 不正基数桁が全字面Spanの診断1件、Cなし | Lexer + diagnostics + CLI |
| V3 | R2.1–R2.2 | `u64::MAX` が同値のportable C定数となる | compile + snapshot + gcc/clang E2E |
| V4 | R2.3–R2.5 | `u64::MAX+1` 拒否、`i64::MAX` の値維持 | Lexer + diagnostics + regression |
| V5 | R3.1–R3.4 | C0/DEL/C1の投影後textとcaret offset/widthが一致 | diagnostic unit |
| V6 | R3.2, R4.3 | CLI stderr byte列に引用由来の生controlなし、stdout空、非0 | CLI integration |
| V7 | R3.5–R3.6, R4.4 | 元line/column、通常Unicode、5行構成、診断順を維持 | render + diagnostics regression |
| V8 | R4.1 | 既存snapshot/E2Eが同じ数学的値を保持 | full suite |

### Effort decomposition

- R1 classification: **S**
- R3 display projection: **S–M**
- R2 lossless value + contextual validation + portable Codegen: **M–L**
- Regression matrix and gcc/clang verification: **M**

---

## Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| `Int(i64)` を単純に `u64` へ置換 | 符号付き・型なし文脈の意味を無承認で変更 | magnitudeと型適合を別phaseにし、非`u64`の旧拒否をcharacterization testで固定 |
| 直接initializerだけの暫定validatorが恒久化 | 型意味論がParser後に二重化 | owner、削除条件、置換先Semantic Analyzerをdesign/tasksに明記 |
| 裸の10進 `u64::MAX` をCへ出力 | C99/C11 compiler間の移植性低下 | SG2でportable表現を選び、gcc/clang pedantic E2Eを必須化 |
| 引用行全体へ無条件 `escape_default()` | 通常UnicodeまでescapeされR3.6違反 | C0/DEL/C1だけを選択的にescapeするprojectionを単一ownerにする |
| 元columnをescape後caret padへ再利用 | controlより後ろのcaretがずれる | source coordinateとdisplay coordinateを別fieldにする |
| CRLFのCRと内容中のCRを同一扱い | control漏出または既存Windows表示の回帰 | 行区切りのCRだけを構造として除外し、内容のCRは可視化するfixtureを追加 |

---

## Decision

```yaml
decision:
  status: awaiting_approval
  artifact_readiness: ready
  engineering_status: planned
  release_status: not_applicable
  decision_maturity:
    status: proposed
    owner: shunniita
    scope:
      - numeric-literal-and-terminal-fidelity target boundaries
      - temporary numeric context validation
      - portable u64 C literal representation
    evidence_status: confirmed
    approval_evidence: []
    baseline_version: ""
    change_control: requirements -> design -> tasks approval workflow
  next_phase:
    name: technical design
    status: awaiting_approval
    reasons:
      - O2 is selected and the generated technical design still requires approval
    human_approvals_required:
      - approve the generated design before tasks
  evidence:
    - approved requirements.md
    - current source paths and symbols listed in this research
    - current 58-test green baseline at HEAD a02b060
  assumptions: []
  unknowns:
    - id: U2
      subject: portable C spelling for resolved u64 literals
      confirmation_method: SG2 plus gcc/clang pedantic experiment
      impact_if_unresolved: generated-C portability remains unverified
      owner: shunniita
      evidence:
        - stdint.h is already emitted
    - id: U3
      subject: distinction between CRLF delimiter CR and source-content CR
      confirmation_method: SG3 fixture review
      impact_if_unresolved: R3 control-range contract is ambiguous at line endings
      owner: shunniita
      evidence:
        - diagnostic.rs currently uses trim_end_matches('\\r')
  contradictions: []
  failed_gates: []
  unexecuted_validation:
    - id: UV1
      reason: implementation has not started
      required_runner: cargo test and gcc/clang E2E runners
      planned_commands:
        - cargo test
        - pwsh tests/e2e/run_e2e.ps1 -Compiler gcc
        - pwsh tests/e2e/run_e2e.ps1 -Compiler clang
      owner: implementation phase
  residual_risks:
    - O2 temporary validator must have an enforced removal condition
    - cross-platform terminal byte behavior requires CLI-level verification
  human_approvals_required:
    - approve the generated design, including SG2 and SG3 technical choices
```

O2はユーザー選択済みである。`UINT64_C` とCRLF policyは設計案として提示し、`design.md` の承認までは実装baselineとして扱わない。

---

## 2026-08-16 O2選択後のDesign Synthesis

### Generalization

- 基数付き整数と`u64`最大値は、どちらも「期待型より前に数学的値を失わず運ぶ」という同じ値契約へ統合する。
- source locationとterminal display locationは異なる座標系として扱い、公開`Span`を広げずprivateな表示投影で接続する。
- interfaceは将来の型解決へ接続できる形にするが、実装対象は明示的な`u64` direct initializerに限定する。

### Build vs. Adopt

- 新しい外部crateは採用しない。Rust標準libraryのchecked integer parseと`char::escape_default`で要件を満たせる。
- 生成Cのwide `u64`表現には、既にincludeしている`<stdint.h>`の`UINT64_C`を設計候補として採用する。gcc/clang実行検証を承認後の実装gateにする。

### Simplification

- typed AST、HIR、一般Semantic Analyzer、公開renderer policyは導入しない。
- 暫定validatorは専用moduleへ隔離し、Semantic Analyzerが同じR2 oracleを満たした時点で削除する。
- 数値と診断は別vertical sliceとして実装可能だが、単一compiler binaryのfidelity contractとR4 validation gateを共有するため、このspec内に保つ。
- R2の「整数リテラルを初期値として使用」は、Parserが透明な括弧を処理した後の`Statement::Let.value`が`Expression::IntegerLiteral`であるcaseと解釈する。`let x: u64 = (1);`は含み、`let x: u64 = 1 + 0;`のような整数式は一般的な期待型伝播が必要なため含めない。

---

## 2026-08-17 Task ReviewからのDesign差し戻し

### 発見事項

- 現行Parserは配列型sizeの`TokenType::Int`を直接文字列化し、`Expression`としてASTへ残さない。式だけを走査する暫定validatorでは、`i64::MAX`超の配列sizeが検証を迂回する。
- `IntegerMagnitude`のfieldをprivateにする設計に対し、Codegenがchecked valueを読むinterfaceが定義されていなかった。
- class diagramは`ResolvedIntegerLiteral`がmagnitudeを所有する形だったが、service interfaceはSpanとemissionだけを持ち、AST側の値を読む設計と不一致だった。
- snapshot/E2E runnerはfixture metadataまたはexpected不足を`SKIP`してexit 0にする。command成功だけでは「SKIPなし」を証明できない。
- 現環境では`cargo`、`pwsh`、`gcc`をcommand解決できるが、`clang`はPATH上にない。Clang E2Eは環境前提が満たされるまで未実行扱いにする必要がある。

### 修正判断

- 一般Type ASTは導入せず、現行唯一の非式数値位置である配列sizeに期限付き`ParserWideIntegerGuard`を置く。`fits_legacy_signed_range()`を共有し、wide値を全字面Spanの範囲外診断にする。
- `IntegerMagnitude`にchecked value読取とlegacy境界判定の最小interfaceを追加し、再parseやcastを不要にする。
- `ResolvedIntegerLiteral`は値を重複所有せず、ASTのmagnitudeとSpanごとのemission contextを組み合わせる。class diagramの誤った所有関係を削除する。
- runnerはSKIP件数を失敗へ変換し、expectedとmetadataの欠落をfull validationで非0終了にする。
- Clangの導入・PATH設定はrepository変更から分離し、final validation前の明示的な環境gateとする。

### Gate結果

利用者向けのO2方針、許可するdirect `u64` initializer、複雑な式を当面拒否する挙動は変わらない。技術的な境界を追加した改訂designは、2026-08-17 JSTにユーザー回答「おｋ、承認」で再承認された。
