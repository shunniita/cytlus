# Design Document

## Overview

Cyanの型検査で決めた浮動小数値と演算を、標準C99以降の生成物へ保存する。利用者は元の10進字面が型ごとに直接丸められ、対応target上で各演算の結果と除算の停止を再現できる。生成Cを読む利用者には、必要な括弧と宣言だけを残す。

型・値の正本は意味解析、Cの構文と丸め境界はcodegen、対応構成の認定はprojectの検証工程が持つ。公開入口`CodeGenerator::new(&ValidatedProgram).generate()`とCyan CLIのsource-to-C契約を維持する。本書は2026-09-12承認requirementsに対する設計案であり、設計承認・実装完了・release認定を意味しない。

### Goals

- binary32/binary64のリテラル、各四則演算、特殊値、比較、除算の評価・停止契約を保存する。
- 元の型検査、診断、C名の受理・拒否を保ち、不要な括弧とUnit typedefを除く。
- gcc/clang × C99/C11/C17/C23 × O0/O2の16組に対し、生成Cから対応認定まで再現できる検証工程を定める。通常行列とは別に、失敗する陰性対照でcontraction oracleの検出力を校正する。

### Non-Goals

配列長のtarget依存上限、整数演算規則の変更、一般最適化、新しいCyan数値API、動的丸め、浮動小数例外の公開、独自soft-float、target選択CLI、hosted/freestanding profileの追加は対象外。加減乗算のoperandに新しい左から右の評価契約を与えない。

## Boundary Commitments

### This Spec Owns

- literalの解決幅と丸め済みbits、四則演算の幅・演算種別をsemanticからcodegenへ渡す契約。
- 型付きC定数、各演算後の丸め、float除算のzero guardと既存停止入口への接続。
- 現在のASTが生成するC式の括弧、Unit typedefとそのmanifest分類の整理。
- 本機能の対応target構成、検証証拠、再認定条件をrepository内へ記録する受入工程。

### Out of Boundary

- 字句文法、型推論の型決定規則、最大有限値を超えるliteralの診断は既存所有者に残す。
- 整数のArithmeticPlan・cast・trapの意味、C予約名の集合、Unitのscope別の受理・拒否を変更しない。
- 一般IRへの移行、式・文・declaratorの全面分割、生成後のC文字列の最適化を行わない。
- 対応target情報をCyanの受理判断に使わない。認定されていない外部環境だけを理由にC出力を拒否しない。

### Allowed Dependencies

- `numeric`と`types` → `ast` → `semantic` → `validated` → `cnames`・`codegen`の既存方向を保つ。`types`はASTを参照しない。
- `codegen/floats.rs`は共有plan、割当済みの名前、Rust標準ライブラリだけを受け取る。意味解析や名前割当を呼び直さない。
- `codegen.rs`は既存`runtime::trap_entry`と`CNames`を共有する。認定runnerからcompilerを実行するが、compilerから認定情報を読まない。
- `creserved`がheader・typedef・予約由来の正本を持つ。生成Cのincludeは今回増やさず、観測専用headerはC harness側だけで使う。
- 新しいcrate、C compiler拡張、pragmaの実装差に依存する生成機構を追加しない。contraction oracleの校正flagとFTZ/DAZの故障注入に限り、生成物の意味や通常の認定行列を担わないtest専用の処理系機能を使う。

### Revalidation Triggers

literal文法・型確定・Span識別、演算子とlowering、名前registry・prelude・停止入口、C compilerの版・flags・link設定・実行環境が変われば、関連する契約testとtarget構成を再検証する。将来のprofile、C interop、math、float castはこの境界を再確認する。

## Architecture

### Existing Architecture Analysis

原字面は`Token.literal`とAST tokenに残るが、生成は`value: f64`のdebug表記を使っている。型推論はfloatの型を記録し、整数だけにemission/operationの計画を作る。整数のcomma/temp/helperは左から右の単一評価を既に実現している。

`PendingFloat`の確定経路と確定済みfloat経路を同時に拡張する。codegenの再推論で補う方法は使わない。既存helper分割に合わせ、純粋なfloat生成だけをprivate子moduleへ置く。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    Token[元字面] --> Typing[型確定と値域検査]
    Typing --> Model[丸め済み値と演算計画]
    Model --> Gate[ValidatedProgram]
    Gate --> Names[CNames]
    Gate --> Codegen[C式の生成]
    Names --> Codegen
    Codegen --> Floats[型付き定数と演算helper]
    Codegen --> Trap[共有停止入口]
    Codegen --> C[生成C]
    C --> Qualification[構成ごとの実行検証]
    Qualification --> Evidence[対応一覧と証拠]
```

D1–D6の比較根拠は`research.md`にある。本書ではCの結果境界を型ごとのhelperへ集約し、既存の型推論・名前管理・停止を拡張する案Cを設計案として採用する。

### Technology Stack

| 層 | 選択・版 | 用途 |
|---|---|---|
| Compiler | 既存Rust edition 2024、実験rustc 1.98.0 | `str::parse`とbitsによる直接丸め。依存追加なし |
| 生成物 | 標準C99/C11/C17/C23 | 型付きhex float、自動変数のvolatile保存・読み戻し、commaによる順序 |
| 検証 | 既存PowerShell 7 runner、gcc/clang | 16構成のC生成・compile・run・証拠記録。実験gcc 16.2.0/clang 22.1.8 |

## File Structure Plan

以下は実装段階の変更計画である。設計段階ではcompiler、既存test、CIを変更しない。

### Modified Files

| パス | componentと責務 |
|---|---|
| `src/types.rs` | FloatEmission・FloatOp・FloatPlanの共有型 |
| `src/semantic/typing.rs` | FloatTyping。値域検査後の直接丸め、保留演算を含むplanの記録 |
| `src/semantic.rs` | SemanticModel。body出力を集約し、float表の唯一の保持者となる |
| `src/validated.rs` | ValidatedProgram。検証済みfloat表の参照API |
| `src/cnames.rs` | CNames。float helper・除算tempを既存registryから割当 |
| `src/codegen.rs` | CExpressionEmitter。型付き値・helperの統合、trap出力条件、使用文脈による括弧 |
| `src/creserved.rs` | PreludeManifest。Unit typedef削除と予約由来の分離 |
| `src/codegen/tests.rs` | 生成C契約のunit test、float harness生成のtest入口 |
| `tests/compile.rs`、`tests/diagnostics.rs` | source-to-C、型・診断・名前互換性の公開境界test |
| `tests/snapshot/expected/` | E2Eと共有するfixtureに対する既存56件の意図した出力更新 |
| `tests/e2e/cases/` | float除算・比較・短絡・条件のCyan fixture |
| `tests/run_compact.ps1`、`tests/test_output_contract.ps1` | float認定runnerの要約・失敗伝播を既存入口へ接続 |

### New Files

| パス | componentと責務 |
|---|---|
| `src/codegen/floats.rs` | FloatCEmitter。literal bitsのC表現と型・演算別helper本体の純粋生成 |
| `tests/float/run_float.ps1` | TargetQualification。生成Cの16構成検証と候補証拠の作成 |
| `tests/float/README.md` | 認定手順、形式と環境条件、失敗の読み方 |
| `tests/float/qualification/` | 掲載対象の構成record、固定oracle、実行結果と再現に必要なC/harness。構成ごとのdirectoryが対応一覧の正本 |

lexer・parser・AST・`numeric`・`codegen/runtime.rs`・`codegen/arithmetic.rs`は既存契約を再利用する。新機能のための構造変更は不要。
既存CIが呼ぶ検証入口との接続はtasks時に現在のworkflowを再確認する。今回のFile Structure PlanにはCI変更を含めず、認定は独立したrelease受入commandでも再現できるようにする。

## System Flows

### Float除算

```mermaid
flowchart TD
    L[左operandを一度評価] --> LS{評価が完了}
    LS -->|いいえ| Stop[既存停止入口へ停止]
    LS -->|はい| Temp[関数内tempへ保存]
    Temp --> R[右operandを一度評価]
    R --> RS{評価が完了}
    RS -->|いいえ| Stop
    RS -->|はい| Check{分母が正負zero}
    Check -->|はい| Stop
    Check -->|いいえ| Op[型付き除算]
    Op --> Store[volatile結果へ保存して読み戻す]
    Store --> Result[外側の式へ返す]
```

生成の形は`(temp = lhs, div_helper(temp, rhs))`。tempは演算Spanごとに1個、関数本体先頭で宣言する。
comma右側へ進む前に左評価と保存が完了する。helper呼出し前にrhs評価が完了し、helperはzero検査を除算より先に行う。
この式全体は短絡の右辺、while条件、call引数、initializerなど元の使用位置に残す。式を文へhoistして実行条件を変えない。

## Requirements Traceability

各行は1件の契約項目で、IDを`CI-<要件ID>`とする。Summaryを観測可能なconditionとして扱い、後節の詳細契約とtest oracleで補う。
level・authority・入口検証はComponentsの共通定義を適用する。全行の根拠は承認済み`requirements.md`の同番号で、適用状態はrequired、設計状態はproposedである。

| Requirement | Summary | Components | Interfaces | Flows / test |
|---|---|---|---|---|
| 1.1 | binary32/64の形式を固定 | FloatTyping / FloatCEmitter（実装） / TargetQualification（検証） | FloatEmission / emit_float / Q-FORMAT | T1 |
| 1.2 | FPUの有無で数値規則を分岐しない | FloatTyping / FloatCEmitter（実装） / TargetQualification（検証） | FloatEmission / float_helper / Q-FORMAT・Q-ROUND | T1, T5–T7 |
| 1.3 | 全設定・環境・意味検証を構成recordへ記録 | TargetQualification | Q-RECORD | T2 |
| 1.4 | 欠損・失敗構成を掲載しない | TargetQualification | Q-RECORD | T2 |
| 1.5 | targetに合わせてCyanの形式を変えない | FloatTyping | FloatEmission | T1, T3 |
| 1.6 | releaseに16組すべての対応構成を要求 | TargetQualification | Q-MATRIX | T2 |
| 1.7 | 外部認定情報無しでも既存入力をCへ変換 | ValidatedProgram | validate_program | T11 |
| 1.8 | 定数伝播とruntime経路を固定bitsで弁別 | TargetQualification | Q-ROUND | T5 |
| 2.1 | 値域内の元字面を幅へ直接丸める | FloatTyping | FloatEmission | T3 |
| 2.2 | 非中点で最近接値を選ぶ | FloatTyping | FloatEmission | T3 |
| 2.3 | 中点で偶数側を選ぶ | FloatTyping | FloatEmission | T3 |
| 2.4 | f32のf64経由丸めを禁止 | FloatTyping | FloatEmission | T3 |
| 2.5 | bitsを再現する決定的なhex定数を出す | FloatCEmitter | emit_float | T4 |
| 2.6 | unaryを含む全使用位置でf32型を維持 | CExpressionEmitter | float_emission_at | T4 |
| 3.1 | 各四則演算後に式型へ丸める | FloatCEmitter | float_helper | T5 |
| 3.2 | contractionと内部精度が中間丸めを飛ばさない | FloatCEmitter / TargetQualification（検証） | float_helper / Q-ROUND | T5 |
| 3.3 | 正負zeroの表現を保持 | FloatCEmitter | emit_float | T6 |
| 3.4 | 正負zeroを数値比較で等価とする | CExpressionEmitter | render_expression | T6 |
| 3.5 | subnormal入力・結果を保持 | FloatCEmitter | float_helper | T6 |
| 3.6 | 最小subnormal未満を最近接丸めしzero符号を保持 | FloatCEmitter | float_helper | T6 |
| 3.7 | 各演算のIEEE zero符号規則を維持 | FloatCEmitter | float_helper | T6 |
| 3.8 | 正しく丸めて有限でない結果を無限大にする | FloatCEmitter | float_helper | T7 |
| 3.9 | 指定の無効演算をNaNにする | FloatCEmitter | float_helper | T7 |
| 3.10 | zero分母以外でNaNを伝播 | FloatCEmitter | float_helper | T7, T8 |
| 3.11 | NaNを含む等価・大小比較はfalse | CExpressionEmitter | render_expression | T7 |
| 3.12 | NaNを含む不等比較はtrue | CExpressionEmitter | render_expression | T7 |
| 3.13 | unary minusで符号を反転しNaNを保持 | CExpressionEmitter | render_expression | T6, T7 |
| 3.14 | 通常の無限大算術と符号を保存 | FloatCEmitter | float_helper | T7 |
| 3.15 | 非NaN比較の有限・無限大の大小を保存 | CExpressionEmitter | render_expression | T7 |
| 4.1 | 左の評価完了後に右を評価 | CExpressionEmitter | division lowering | T8 |
| 4.2 | 到達したoperandを一度だけ評価 | CExpressionEmitter | division lowering | T8 |
| 4.3 | 左停止時に右へ進まない | CExpressionEmitter | division lowering | T8 |
| 4.4 | 右停止時に検査と後続処理へ進まない | CExpressionEmitter | division lowering | T8 |
| 4.5 | 両辺評価後、除算前に分母を検査 | FloatCEmitter | float_helper | T8 |
| 4.6 | 正負zero分母で除算せず停止 | FloatCEmitter | float_helper | T8 |
| 4.7 | 定数zeroを受理しruntimeで停止 | FloatTyping | FloatPlan | T8, T11 |
| 4.8 | 分子NaN・無限大よりzero分母検査を優先 | FloatCEmitter | float_helper | T8 |
| 4.9 | 非zero分母では浮動小数算術結果を返す | FloatCEmitter | float_helper | T7 |
| 4.10 | 結果・後続文・caller復帰を抑え停止を置換させない | CExpressionEmitter | trap_entry | T8 |
| 4.11 | hostedで正常終了と区別できる状態を返す | CExpressionEmitter・runtime::trap_entry / TargetQualification（検証） | division lowering・trap_entry / Q-STOP | T8 |
| 4.12 | profileで評価・検査・結果を分岐しない | CExpressionEmitter | division lowering | T8, T11 |
| 5.1 | 優先順位・結合・grouping・C構文を保存 | CExpressionEmitter | render_expression | T9 |
| 5.2 | 構文または指定警告に必要な括弧だけを出す | CExpressionEmitter | CExprContext | T9 |
| 5.3 | if・else if・while条件の不要な二重括弧を除く | CExpressionEmitter | CExprContext::Condition | T9 |
| 5.4 | 整形で値・副作用・回数・順序・診断を変えない | CExpressionEmitter | render_expression | T8, T9, T11 |
| 6.1 | Unit typedefを出さない | PreludeManifest | TYPEDEFS | T10 |
| 6.2 | Unit戻り値を既存どおりvoidへ変換 | CExpressionEmitter | c_base_type | T10 |
| 6.3 | Unit削除で型・診断・call規則を変えない | PreludeManifest | builtin reservation | T10, T11 |
| 6.4 | 他宣言・include・名前の受理拒否を保持 | PreludeManifest | TYPEDEFS・予約分類 | T10 |

## Components and Interfaces

| Component | 層・意図 | 要件 | 主依存 | 契約 |
|---|---|---|---|---|
| FloatTyping | 型確定時の値・演算計画 | 1.1, 1.2, 1.5, 2.1, 2.2, 2.3, 2.4, 4.7 | numeric・types P0 | Service |
| SemanticModel / ValidatedProgram | 同一ASTに由来する計画の保持・公開 | 1.7, 2.6 | FloatTyping P0 | State |
| CNames | 生成名の一意な割当 | 4.1, 4.10 | ValidatedProgram・creserved P0 | Service |
| FloatCEmitter | 型付きC値と丸め境界 | 1.1, 1.2, 2.5, 3.1, 3.2, 3.3, 3.5, 3.6, 3.7, 3.8, 3.9, 3.10, 3.14, 4.5, 4.6, 4.8, 4.9 | types・割当済み名 P0 | Service |
| CExpressionEmitter | 式位置、評価順序、括弧 | 2.6, 3.4, 3.11, 3.12, 3.13, 3.15, 4.1, 4.2, 4.3, 4.4, 4.10, 4.11, 4.12, 5.1, 5.2, 5.3, 5.4, 6.2 | ValidatedProgram・CNames・FloatCEmitter P0 | Service |
| PreludeManifest | typedefと予約理由の正本 | 6.1, 6.3, 6.4 | 既存分類 P0 | State |
| TargetQualification | 対応一覧と再現証拠。1.1、1.2、3.2、4.11は実現せず外側から検証 | 1.1, 1.2, 1.3, 1.4, 1.6, 1.8, 3.2, 4.11 | cyanc・gcc/clang・runtime P0 | Batch |

### FloatTypingと検証済み境界

```rust
pub enum FloatEmission { F32(u32), F64(u64) }
pub enum FloatOp { Add, Sub, Mul, Div }
pub struct FloatPlan { pub op: FloatOp, pub width: FloatWidth }

impl ValidatedProgram<'_> {
    pub fn float_emission_at(&self, literal: Span) -> FloatEmission;
    pub fn float_plan_at(&self, expression: Span) -> Option<&FloatPlan>;
    pub fn float_operation_sites(&self) -> &[(Span, FloatPlan)];
}
```

literal参照の事前条件は、同じValidatedProgram中のFloatLiteral tokenのSpanである。成功後は有限値またはzeroの正しい幅のbitsを必ず得る。
欠損をf64やraw Cへfallbackしない。内部不変条件違反は既存の検証済みaccessorと同じくpanicとし、利用者の型エラーは既存Diagnosticで検証境界に達する前に返す。
`float_plan_at`のNoneはfloat四則でない式だけに許す。

`record_float`は既存の厳密上限検査を通った元字面からunderscoreと`f32`/`f64` suffixを、`float_literal_exceeds`と同じ既存の正規化規則で除き、その10進桁列を`parse::<f32/f64>()`へ渡してbitsを保存する。ASTの`value: f64`はこの機能の値の正本に使わない。
suffix確定経路と文脈・既定型による確定経路の両方を接続する。`PendingFloat`には演算SpanとFloatOpの保留一覧を持たせ、mergeで連結しfinalizeで幅を確定する。確定済みoperandの経路も同じFloatPlanを記録する。
比較operandの内部、call・return・配列・structの文脈、unary minus列のliteralにも適用する。型の既定値や受理規則自体は変えない。

契約CI-2.1–CI-2.4はvalue_objectレベル、意味解析のinvariant authorityが所有する。入口のdefensive validationは既存の字句・値域検査。SemanticModelが表のsource of truthで、body解析がwriter、ValidatedProgramとcodegenがreaderである。外部状態、retry、duplicate配送は存在せず、keyや保存機構は非該当。同一入力での値・計画の決定性は必要である。

### FloatCEmitter

```rust
fn emit_float(value: FloatEmission) -> String;
fn float_helper(plan: &FloatPlan, name: &str, trap: Option<&str>) -> String;
```

helperの左引数・右引数・結果は、利用者の宣言を含まない独立したstatic関数scope内で`lhs`、`rhs`、`result`と固定する。file scopeのhelper名とtrap名だけをCNamesで割り当てる。Divのときだけtrap名が必要であり、それ以外では使用しない。planと割当済み名は検証済み内部入力で、ここに文字列ベースの型解釈や再予約検査を置かない。

literalはbitsを整数仮数Mと2の指数Eに分け、`0x<M>p<E>f`またはsuffix無しの同形を出す。normalは隠れた先頭bitをMへ含め、subnormalはfractionだけをMとし、指数をf32で-149、f64で-1074にする。zeroは`0x0p+0f`/`0x0p+0`。Cyanの符号は元のunary式で保存する。NaN・無限大はliteralの範囲検査を通らないため、literal emitterの入力には存在しない。

四則helperは幅ごと・演算ごとに最大8個で、使用する組だけを生成する。各helperの演算本体は次の契約形を持ち、引数とblock局所名もこの固定名を使う。

```c
static inline float op(float lhs, float rhs) {
    volatile float result = lhs + rhs;
    return result;
}
```

doubleも同形。Divは演算前に`rhs == 0.0f`または`rhs == 0.0`を検査し、真なら既存trapを呼ぶ。分子の分類や定数性でguardを迂回しない。
`return result = lhs + rhs`へ短縮しない。独立したvolatile保存と読出しが外側の演算との境界になる。
比較とunary minusは型付きoperandにC演算子を適用する。NaNのpayload・符号を補正する処理は入れない。

CI-3の演算結果とCI-4.5–CI-4.9の検査はuse_caseレベルの生成契約で、FloatCEmitterがauthoritative enforcementを持つ。target環境条件は次節の認定工程が所有し、C emitterの内部入力検証へ混ぜない。

### CNamesとCExpressionEmitter

FloatPlanのhelper名をCNamesへ追加する。除算tempは既存の`temp_at`/`temps_of`へfloat型の1個を追加し、整数tempとの合併後に既存Span順で割り当てる。関数局所なので再帰呼出し間で共有しない。
trapの出力条件へ「float Divが1件以上」を加える。整数・castとの併用時もtrap定義は1個で、既存の`abort`予約・改名契約を共有する。
加減乗算は型別helperへの呼出しにし、元のoperandを各1回引数として評価する。左から右を保証するtempは除算だけに用いる。

括弧の判断は`codegen.rs`内の小さい描画結果と文脈で行う。新しいC ASTや全式IRは作らない。

```rust
struct CExpr { text: String, form: CExprForm }
enum CExprForm { Atom, Postfix, Prefix, Binary(CBinaryOp), Assign, Comma }
enum CExprContext { Value, AssignmentValue, Condition,
                    Operand { parent: CExprForm, side: OperandSide } }
fn render_expression(&self, expr: &Expression) -> CExpr;
fn in_context(expr: CExpr, context: CExprContext) -> String;
```

`CBinaryOp`は現在生成するC二項演算の有限enum、`OperandSide`はLeft/Right。優先順位と結合はこのenumの関数へ置く。派生したCExprFormが正本で、元のCyan operatorだけから判断しない。整数とfloatのhelper呼出しはPostfix、順序付けた除算はCommaになる。

1. 子の結合力が弱ければ括弧を付ける。同順位ではCの結合方向とASTのgroupingが異なる側を囲み、算術的な結合則を仮定して外さない。
2. 関数引数・初期値・struct fieldなどassignment-expressionを要求する位置ではCommaを囲む。添字・returnなどexpressionを許す位置では余分な外括弧を付けない。
3. Conditionはif/else if/whileの構文側が外括弧を1組付ける。トップレベル比較へ追加の括弧を付けない。代入を条件として許す既存経路では警告に必要な内括弧を保持する。
4. `||`の子の`&&`、比較の連鎖・関係演算と等価比較の組合せなど、指定警告が要求する括弧を保持する。C99/C11/C17/C23のgcc/clangで警告testを行い、現在の演算子だけの有限な規則表を固定する。
5. prefixを隣接させて`--`など別tokenを作らない。空白で分離できる場合は空白を使う。member/index/callの基底のgroupingとcompound literalのC構文は保持する。

再帰的な式描画の全callsiteを新しい契約へ移し、旧String返却のfallbackを残さない。配列・struct initializerは式の括弧判断へ参加させず、既存の専用生成経路に残す。値として不適法なinitializerを新規受理しない。
CI-4.1–CI-4.4、CI-4.10、CI-4.12、CI-5のauthorityはCExpressionEmitter。公開型・診断の防御はValidatedProgramにあり、描画時の型検査を増やさない。副作用済みoperandを停止後に巻き戻す保証は無い。禁止遷移は停止からrhs・演算・caller・後続文への復帰である。再試行・duplicate実行の自動化は非該当。

### PreludeManifest

TYPEDEFSのUnit行を削除する。予約分類の`PreludeType`は実際に出すtypedefと一致させ、Unitの組込み予約根拠を別の内部分類で表す。voidはC keywordの既存根拠を使う。
semanticのUnit固有診断とscope条件を維持し、field名Unitの既存受理を壊さない。出力時のフィルタ、予約名の追加、他header・typedefの並替えを行わない。
CI-6のstate/source-of-truth authorityは`creserved`、writerはmanifest定義、readerは名前検証・生成・整合test。型表現は既存c_base_typeを利用し、重複したUnit変換規則を作らない。

### TargetQualification

compilerとは別のBatch契約。初期対象はCのfloat/doubleで形式・算術を満たすhosted構成である。FPUの存在は判定項目にしない。softwareで実現するC処理系も同じ条件とoracleを通す。

- Q-FORMAT: `CHAR_BIT == 8`、float/doubleのサイズ4/8、radix 2、仮数桁24/53、最小・最大指数、`FLT_EVAL_METHOD == 0`、`fegetround() == FE_TONEAREST`を観測する。これらは初期生成方式の十分条件の一部で、IEEE算術を単独で証明しない。
- Q-ROUND: 各演算の境界値、contractionのconstant/runtime 2経路、内部二重丸め反例、zero/subnormal/無限大/NaNを生成C上で確認する。特殊値とsubnormalはoptimizerが見通せないprocess入力からoperandを作るruntime経路を必須とし、subnormal入力・subnormal結果・half-minimumのzero丸めを別々に観測する。例外trapとsubnormal modeの設定値を移植不能なAPIで推定せず、invalid・overflow・subnormal演算が完了して固定oracleへ一致したことを環境の適合証拠にする。
- Q-STOP: hosted trapを独立processで実行し、正常成功と区別できる終了状態と後続処理の不実行を確認する。OS固有の終了コード値は契約にしない。
- Q-MATRIX: gcc/clang × 4規格 × 2最適化の全16組で少なくとも1つ成功構成が必要。古いcompilerのC23未対応をskip成功へ変換しない。
- Q-RECORD: 下記の必須fieldと全testの成功を満たすrecord directoryだけを掲載する。未知はunverified、実測失敗はnonconformingと区別する。

入力は現在のcyanc、C compilerの実パスと引数配列、実行環境の説明、固定fixture/oracle。runnerはCyanからCを生成し、C compilerを起動して実行する。compilerへ新しいtargetフラグは渡さない。
通常の検証は`target/test-logs/float/<run-id>/`へ候補recordを作る。maintainerは成功した構成の完全な証拠を`tests/float/qualification/<record-id>/`へ配置し、通常のrepository reviewで公開する。runnerは既存の掲載recordを書き換えない。release確認`-Release`はこのdirectoryを列挙し、16組、必須証拠、重複構成hash、認定対象sourceとのhash一致を検査する。

| record field | 必須内容 |
|---|---|
| identity | schema版、target ID、Cyan commitとsourceのhash、生成C/harness/oracleのhash |
| compiler | 実行ファイル、version出力、target triple、C言語版 |
| build | 順序を保つ全compile/link引数、追加入力・library、影響する環境設定 |
| runtime | OS・CPU/architecture・ABI・C runtime、`fegetround`の観測値、runtime入力によるsubnormal・例外演算の適合結果 |
| evidence | 各test ID・期待値・実測値・終了状態・stdout/stderr・生成物・再現command |
| result | qualified / unverified / nonconforming、理由、実行日時 |

同一設定の再試行も時刻とPIDを含む新run-idで記録し、成功結果を失敗した新結果で黙って書き換えない。重複構成hash、欠損record、部分書込み、hash不一致はrelease検査で拒否する。公開は既存のrepository reviewに従うため、独自のindex、公開lock、再試行機構、DBは不要。
CI-1.3、CI-1.4、CI-1.6、CI-1.8はworkflow/environmentレベルで、認定runnerが検証recordのstate authority、project maintainerが掲載・releaseの判断ownerである。CI-1.1とCI-1.2のsemantic invariant authorityはFloatTypingで、FloatCEmitterは確定済みFloatEmissionをCへ実装する。CI-3.2のauthoritative enforcementはFloatCEmitter、CI-4.11のhosted停止enforcementは既存`runtime::trap_entry`で、CExpressionEmitterは除算からその入口へ接続する。TargetQualificationはこれら4条件を実現せず、生成Cと子processの結果を独立oracleで検証する。
対応構成の設定変更は別構成として全検証を行う。数値規則を守れない環境は掲載対象外にし、Cyanの数値をその環境へ合わせない。

## Error Handling

値域外・型矛盾は既存DiagnosticとSpanのまま返しCを出さない。既存の型検査を通る定数zero除算はCを出し、runtimeで停止する。検証済みplanの欠損を黙って補完しない。
認定runnerのcompiler不在、非zero終了、timeout、欠損結果、期待値不一致はその構成の認定失敗として記録し、一覧へ掲載しない。stdout/stderrは既存CapturedCommandの仕組みで保持する。

## Testing Strategy

以下は実装後の契約test仕様で、全件planned / not_run。所有者は各componentの実装・review担当。C実行は対象構成のnative runnerで行う。
CI参照は上のtraceabilityと次の表を結合する。すべてのCIにtestとoracleがあり、requirement coverage 49/49、contract定義49/49、test計画49/49。実装済み契約testのcoverageは今回0/49で、設計実験から昇格させない。

| Test | Given / When | Then / oracle |
|---|---|---|
| T1 | f32/f64を含む生成Cを各構成でcompile/run | `CHAR_BIT=8`、size=4/8、radix=2、mantissa=24/53、min/max exponent=-125/128・-1021/1024、`FLT_EVAL_METHOD=0`、`FE_TONEAREST`を個別に記録。compiler生成はFPU情報や認定recordを入力にせず、未対応構成でもCyan型を変更しない |
| T2 | 完全/field欠損/失敗/timeout/空結果/15組だけの認定record、途中中断、重複構成hash、source hash不一致 | `qualification/`の16組すべてが完全成功したときだけrelease可。欠損・失敗は非掲載、既存record保存、重複や古いsource証拠を拒否 |
| T3 | suffix、文脈、既定型、unary、保留merge内のliteralを型確定 | 厳密中点・直前直後・normal/subnormal・zeroを固定bitsで比較。f32二重丸め反例は3f800001。最大有限値を数学的に超える字面は既存診断1件 |
| T4 | 丸めたliteralを比較6種、unary、call引数、return、代入、struct、配列、index文脈へ生成 | 型付きhex定数の値が同一。`a: f32=2.6; a<2.6`と`-a > -2.6`はfalse。negative zeroはsignbit。出力を再生成して一致 |
| T5 | 各四則の中点・直前直後、nested式を生成Cで実行し、別途contraction感度を校正 | 独立固定bitsへ一致。f32/f64の融合反例は正zero、広い内部精度反例は3ff0000000000001。constantとruntimeを別々に実施。test専用のcontraction有効flagsではvolatile helperが成功し、volatile保存だけを除いた陰性対照が融合bitsで失敗する |
| T6 | optimizerが見通せないprocess入力から正負zero、最小normal、最小subnormal、half-minimumを生成関数へ渡し、四則・unary・比較を実行 | C99 signbitとmemcpyによるbitsでzero符号、subnormal入力、subnormal結果、half-minimumのzero丸めを個別に比較。zero除算を符号観測に使わない |
| T7 | optimizerが見通せないprocess入力から最大有限値、正負無限大、NaNを作り、四則・unary・6比較へ渡す | overflow境界の有限/無限、無効演算、NaN伝播とunary minus後のNaN、通常無限大算術を固定分類/符号/真偽値へ照合。NaN具体bitsは比較しない |
| T8 | operandに観測可能な副作用・nested停止、明示的な±zero分母、丸めでzeroになったliteral分母、NaN/無限大分子、短絡の非到達除算、whileの反復を置く | 生成Cのtraceが左1回→右1回→検査。停止位置以降のtraceなし。production trapを別processで起動し、C compile成功と子processの非zero終了を別に記録する。helperのtest trapと実trapを別検証し、abort/exit名のユーザー定義でも置換不可 |
| T9 | 現ASTの全演算子の親子・左右、call/assign/condition/member/index/initializer文脈を生成 | grouping・値・副作用が一致。指定warningを明示して16構成で0件。トップ比較条件は外括弧1組、Comma引数は保護、unaryが別tokenにならない |
| T10 | Unit型return・省略return・呼出し、既存scope別予約名入力を生成 | Unit typedefなし、void戻り値維持、他prelude文字列不変。TYPEDEFSとPreludeTypeを双方向照合。field Unitの既存受理を維持 |
| T11 | 既存入力を外部認定情報無しで変換し標準検証を実行 | 元の診断と受理・終了値を保持。float zeroはruntime停止。profileを見て浮動小数契約を分岐する経路が無い |

T5のconstant経路は非volatileのCyan変数を含む関数全体を同じtranslation unitへ置き、C optimizerから初期値を見えるままにする。runtime経路はCyanで定義した非volatile仮引数の関数を通常に生成し、C harnessからprocess引数由来の値を渡す。入力注入だけを外側で行い、測定対象の式を手書きCへ置き換えない。constant経路の成功だけをcontraction抑止の証拠にしない。

T5のoracle校正は通常の16構成と分け、FMAを実行できるx86-64のcalibration host上でgccとclangの各1構成に`-O2 -mfma -ffp-contract=fast`を使用する。同じfixtureについて、生成helperは演算ごとの丸めbitsへ一致し、volatile保存だけを除いたtest専用の陰性対照は融合bitsへ分岐することを要求する。flagとFMAは陰性対照を失敗可能にするtest設備であり、FMA命令の有無だけを適合根拠にしない。校正結果はcompiler実行ファイル・version・hostと結び付け、compiler更新時に再実行する。calibration hostの不在や陰性対照の成功はunverifiedとし、通常16構成の成功で補わない。校正用flagは生成Cの必須機構や通常16構成の設定へ持ち込まない。

T6・T7もT5のruntime入力境界を共有し、`-O2`で値が翻訳時に確定しないようにする。subnormal、zero、最大有限値、無限大、NaNの各oracleはruntime経路を必須とし、constant経路を補助証拠に限る。oracleは整数bitsまたは分類・符号・boolで固定する。同じtargetの別のfloat式、FMA命令数、移植不能なFTZ/DAZ照会から期待値を作らない。

T8は現在のCyanで表現できる代入・配列経由の副作用を使い、必要な観測を生成Cのharnessで補う。stdoutのbuffer消失を不実行の根拠にしない。test trapによる到達traceとproduction trapの独立process結果を併用する。
最終検証は既存`tests/run_compact.ps1`に認定runnerを接続し、snapshot、arith、gcc/clang E2Eを維持する。C23未対応などのskipは本機能の成功条件に含めない。

## Integration & Migration Notes

1. M1: 型・semantic・ValidatedProgramを同じ変更単位で接続する。T3で保留式の全planを確認する。単独の未接続accessorを完成扱いにしない。
2. M2: CNames・FloatCEmitter・CExpressionEmitterを接続し、T4–T8のCyan→C→実行を通す。旧f64 debug出力とfloat raw四則経路を同時に除く。
3. M3: 括弧・manifestを更新し、T9–T11と全snapshotを確認する。生成後フィルタや新旧の選択flagを残さない。
4. M4: 認定runnerと証拠公開を接続し、T1–T2と16組を通す。releaseの判断はmaintainerが行う。

各段階のownerは上記componentの実装担当で、preconditionはdesign/tasks承認と前段の契約検証。失敗時はその段階の変更を戻し、生成Cと証拠を取り直す。永続利用者データのmigration、dual writer、不可逆cutoverは無く、外部release済み成果物の取下げは別のrelease判断とする。
最初の縦断確認は「原字面のf32比較を型確定し、型付きCを出し、exit 0を得る」。単なる内部表の追加で完了扱いにしない。

## 設計判断の検証状態

minoのContract Packageは上のCI項目・authority・T1–T11、Architecture Strategy PackageはD1–D6とM1–M4へ統合した。別の仕様正本を作らない。
対象はtechnical capabilityであり、core/supporting/genericの事業分類は非該当。価値P1は利用者の数値予測、P2は生成Cの可読性で、根拠はrequirementsのObjective。
project固有品質Q1は数値・停止の再現性をprimary、Q2は可読性をsecondary、Q3は標準Cと依存追加無しをconstraintとする。命令数最小化は今回最適化しない。これは承認済みの意味保存とbriefの制約に沿う設計提案であり、新たな品質trade-offの人間承認ではない。

| Trace | 価値→品質scenario→現状→案→設計→移行→検証 |
|---|---|
| AT1 | P1 → Q1のliteral比較一致 → f64描画反例 → C → D1/D2 → M1/M2 → T3/T4 |
| AT2 | P1 → Q1の演算丸め・停止 → raw四則とplan欠損 → C → D2/D3/D6 → M2/M4 → T1/T2/T5/T6/T7/T8 |
| AT3 | P2 → Q2/Q3の構文保存と宣言削減 → 二重括弧・Unit typedef → C → D4/D5 → M3 → T9/T10/T11 |

優先対象はユーザーが指定した本specである。比較要因は、数値誤りによる利用者影響が大きいこと、今後float cast/interopがこの境界に依存すること、現状の型と生成の分断、実測の誤比較、16組の検証を要する変更コストである。新しい負債の順位づけは行わない。

現時点の意味・制約は承認記録に基づくconfirmed、設計方式はproposed。AIの理解は「既存受理を保ち、承認済みfloat意味と生成Cの可読性を既存境界内で実現する」で、requirementsとの意味差を追加しない。独立reviewの結果は`design-review.md`と後続の`design-review-round*.md`へ記録する。

- Contract subject_verdict: sufficient。49項目のcondition・owner・計画oracleを定義済み。
- Boundary subject_verdict: separated。semantic authority、C生成、target検証、掲載判断を分離し、test専用の故障注入を生成機構へ漏らさない。
- Architecture subject_verdict: coherent。値の正本、依存、停止、認定の責務と移行が接続している。
- decision: mode=design、artifact_readiness=ready、decision_maturity=proposed、engineering_status=planned、release_status=not_ready。
- next_phase: designの人間承認待ち。その後のtasks生成・tasks承認・implementationを別工程で行う。
- 未実行UV1: 実装後の生成Cに対するT1–T11。ownerは各component担当、runnerはgcc/clangを備えたnative環境、commandは`tests/run_compact.ps1`と新設`tests/float/run_float.ps1`。
- 未確認U1: 初期Windows実験以外の個別target構成。確認方法はQ-FORMAT/Q-ROUND/Q-STOP、ownerはproject maintainer。未確認の構成は対応一覧へ掲載できない。
- Windowsの候補helper実験だけをexecutedとする。Linux/macOSの実行証拠は無く、OS横断の適合は未認定。要求は16 compiler構成であり、各OSを追加必須条件にはしない。

## Supporting References

[Rust FromStr](https://doc.rust-lang.org/std/primitive.f32.html#impl-FromStr-for-f32)は直接丸め、[C99 N1256 §6.4.4.2](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf)はhex定数、[C11 N1570](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1570.pdf)は評価形式とvolatile、[GCC Volatiles](https://gcc.gnu.org/onlinedocs/gcc/Volatiles.html)は保存と読み戻しの区別の根拠。具体的な実行結果と制約は`research.md`に記録した。
