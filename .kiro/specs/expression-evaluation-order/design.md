# Design Document

## Overview

**Purpose**: 承認済みの左から右・各1回の規則を、Cyanの残る式へ適用する。
**Users**: Cyanの式を組み合わせる開発者と、標準Cで生成結果を利用する開発者。
**Impact**: 型検査後の順序計画と既存のコンマ式・一時変数を拡張する。型規則、数値演算helper、配列wrapper、C ABIを変更しない。非定数while条件のC出力は、C11の終了仮定を避けて既存の非終了を保つ形へ揃える。

本書の工程進行は、2026-10-02のユーザー委任 [workflow-delegation.md](workflow-delegation.md) に基づく。要件範囲と設計案を維持してtasks・実装・独立レビューへ進むが、成果物の個別の人間レビュー済みを意味しない。基準checkoutは `aecc795e92616c6de673e41c07b95f95ce3c6293`。

### Goals

- 浮動小数の加減乗算、比較、実引数、literal、添字、代入を一貫して順序化する。
- 短絡・分岐・ループ・再帰で、評価位置と回数を保つ。
- C99以降の標準的な構文だけで実現し、必要な一時領域を型ごと・完全式ごとに管理する。

### Non-Goals

新構文、境界チェック、参照、FFI、型規則・数値意味論・定数畳み込みの拡張、一般最適化IR、実行時の順序管理runtime、build profile flagを導入しない。

## Boundary Commitments

### This Spec Owns

- 順序が観測され得る部分式の判定、型付きの評価計画、追加の一時変数の識別と割当て。
- 未順序だった式の生成、値と代入先の区別、最大access chain内での順序とC99の寿命の両立。
- 既存の配列・call-result・算術計画との合成、whileの非終了をC11の終了仮定から守る生成形、要件に対応する回帰試験と利用者向け文書の更新。

### Out of Boundary

- lexer/parserと受理構文、名前解決・型検査の判定、可変性、数値helperの計算・停止条件。
- 配列wrapperの表現、struct layout、値渡し・戻り値ABI、stack上限の言語規則。
- 境界外添字の扱い、新しい停止原因、global/参照/externの追加。
- 完了済み3コミットの巻き戻し、GitHubへの公開。

### Allowed Dependencies

- `types` の `ResolvedType`、既存の算術・float・cast・配列・call-result計画。
- `SemanticModel` → `ValidatedProgram` → `CNames` → Codegenの単方向経路。Codegenからsemanticの内部表やscopeを参照しない。
- `NameRegistry`、`CTempType`、完全式単位のslot共有、既存 `CExprForm` / `CExprContext` の括弧規則。
- Rust 2024の既存crateと標準ライブラリのみ。新しい外部crate、Cヘッダ、C拡張を追加しない。

### Revalidation Triggers

- global、参照・alias、FFI、volatile値、代入を値として使う機能を追加した場合は、local readを安定とする判定を必ず見直す。
- bounds check追加時は、添字アクセス自体を停止可能として判定に含め、場所確定と検査の時点を再検証する。
- 数値helper、castの停止可能性、Pending数値式の確定経路を変えた場合は評価計画を再検証する。
- `CNames`のキー・slot共有、aggregate accessの描画を変えるため、`c-target-name-safety`、`array-value-semantics`、`array-parameter-semantics`の該当契約を再検証する。
- snapshotの変更は許容するが、既存の末尾改行検証、診断重複抑止、予約overflow名の3修正を回帰対象に含める。

## Architecture

### Existing Architecture Analysis

現在は、semanticが型確定済みの位置別計画を記録し、`ValidatedProgram`が公開し、`CNames`が一時名を先に割り当てる。整数算術・shift・bitwise・float除算は左辺退避のコンマ式を使う。配列型代入は場所のanchor、call-result accessは戻り値のbacking、値位置の配列literalは構築用slotを使う。

未対応のfloat加減乗算、比較、実引数、initializer list、通常の添字・非配列型代入にだけ新しい計画を適用する。既存の算術helperと検査のタイミングを置き換えない。全式型表を公開するための再設計もしない。

### Architecture Pattern & Boundary Map

```mermaid
graph TB
    Typing[Typing facts] --> Planner[Evaluation planner]
    Existing[Existing numeric and array plans] --> Planner
    Planner --> Model[SemanticModel]
    Model --> Gate[ValidatedProgram]
    Gate --> Names[CNames]
    Gate --> Sequencing[Sequencing renderer]
    Names --> Sequencing
    Sequencing --> Emitter[Existing C expression emitter]
```

- 型付け中に必要なoperand型だけを記録し、数値型の確定後に計画を完成させる。
- 評価方針の判定はplannerだけが行う。rendererは型付き計画を実行し、Cの字面を作る。
- prefix/tailの分離はaccess chainとaggregate生成のための小さな内部契約に限定する。汎用IRや別の最適化passは導入しない。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|---|---|---|---|
| Compiler | Rust / edition 2024 | 既存の型付け・命名・生成器を拡張 | 外部crateなし |
| Target | 標準C99以降 | コンマ演算子、型付きlocal、struct値コピー | statement expression、typeof、VLA、heap不要 |
| Verification | 既存Cargo・PowerShell・gcc/clang | 構造、trace、停止、値の回帰 | 新しいCyan I/O機能は使わない |

## File Structure Plan

### New Files

- `src/semantic/evaluation.rs` — EvaluationPlanner。観測可能性と完成した順序計画の正本。
- `src/codegen/sequencing.rs` — SequencingRenderer。値capture、aggregate構築、place prefix、access prefix/tailの描画。
- `tests/evaluation_order.rs` — compile APIからの計画適用・生成形・診断互換テスト。
- `tests/evaluation_order/order.cyan`、`order_harness.c`、`order_oracles.csv` — 実生成Cへ計測を加える固定traceと値のoracle。
- `tests/evaluation_order/run_order.ps1`、`test_order.ps1` — 既存CapturedCommandを使う実行器と、順序逆転・重複・短絡破壊を検出する負の対照。
- `tests/e2e/cases/eo_value_order.cyan`、`eo_aggregate_order.cyan`、`eo_index_assignment_order.cyan`、`eo_control_flow.cyan` — 改変しない生成Cでの停止・値・制御フローの検証。
- `tests/snapshot/expected/eo_value_order.c`、`eo_aggregate_order.c`、`eo_index_assignment_order.c`、`eo_control_flow.c` — 上記Cyan fixtureに対応するsnapshot。sourceは既存runnerと同じE2Eディレクトリを使う。

### Modified Files

- `src/types.rs` — 型付き計画、role付き一時キー、castの値域包含判定を定義。
- `src/semantic/typing.rs` — 比較・呼出し・literal・添字・代入の必要型を記録。型推論や診断の判断は変更しない。
- `src/semantic.rs` — 型確定後にplannerを呼び、完成計画だけをSemanticModelへ格納。
- `src/validated.rs` — 完成計画のread-only accessとinvariant検査。
- `src/cnames.rs` — role付きキーを追加し、既存名と衝突しないslotを割り当てる。
- `src/codegen.rs` — 新moduleへのdispatchとinitializer/access文脈の接続、非literal条件whileの恒真loopへの変換。既存数値helper生成は保持。
- `src/codegen/tests.rs`、`tests/c_names.rs` — 括弧・const・slot・名前衝突の回帰。
- `tests/snapshot/expected/` — 意図した順序化で変わる既存期待値だけをレビューして更新。
- `tests/run_compact.ps1`、`tests/test_output_contract.ps1`、`.github/workflows/ci.yml` — trace試験を標準入口とCIへ接続し、集約表示の契約を更新。
- `docs/LANGUAGE_SPEC.md`、`.kiro/steering/tech.md`、`.kiro/steering/roadmap.md` — 実装確認時に適合状況と読み替えを更新。承認済み旧specの本文は書き換えない。

## System Flows

```mermaid
flowchart TD
    Start[Current expression reached] --> Left[Evaluate next required operand]
    Left --> Outcome{Normal completion}
    Outcome -->|No| Stop[Keep existing stop or divergence]
    Outcome -->|Yes| More{More required operands}
    More -->|Yes| Left
    More -->|No| Operation[Apply operation or store]
```

短絡の右辺と分岐内のprefixは、その枝が選ばれるまで実行しない。宣言だけを関数先頭へ置き、設定式は元の完全式の中に置く。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1 | float加減乗算・比較 | EvaluationPlanner / SequencingRenderer | ordered group | operands→operation |
| 1.2 | 引数の記述順 | 同上 | call capture plan | arguments→body |
| 1.3 | literalの記述順 | 同上 | aggregate plan | source fields→value |
| 1.4 | 配列式→添字 | 同上 | access plan / prefix-tail | root→indices→projection |
| 1.5 | 入れ子・全使用位置 | SequencingRenderer | recursive rendering | local expression |
| 2.1 | 場所→右辺 | EvaluationPlanner / SequencingRenderer | place anchors | place→value |
| 2.2 | 完成値を書込み | SequencingRenderer | value copy / final store | value→store |
| 3.1 | 到達部分式を各1回 | Planner / CNames / Renderer | unique keys and replacement scope | ordered sequence |
| 3.2 | 停止時に後続を抑止 | SequencingRenderer | comma sequence | stop |
| 3.3 | 非終了時に後続を抑止 | SequencingRenderer / 既存文生成器 | comma sequence / constant-control loop | divergence |
| 3.4 | 論理短絡 | SequencingRenderer | sealed RHS | C logical operators |
| 3.5 | 分岐・反復維持 | SequencingRenderer / CNames | complete expression slots | branch and loop |
| 4.1 | C処理系・最適化間の一致 | SequencingRenderer / OrderValidation | standard C / matrix | all |
| 4.2 | 隣接契約維持 | 全component / OrderValidation | existing helpers and copies | regression |
| 4.3 | 受理・診断・範囲維持 | Planner / ValidatedProgram / OrderValidation | clean gate only | diagnostics before codegen |

## Components and Interfaces

| Component | Domain | Intent | Requirements | Dependencies | Contracts |
|---|---|---|---|---|---|
| EvaluationPlanner | semantic | 型確定後に順序計画を作る | 1.1, 1.2, 1.3, 1.4, 2.1, 3.1, 4.3 | typing・types P0 | Service / State |
| CNames | naming | 型・用途を区別して一時名を割当てる | 3.1, 3.5, 4.2 | ValidatedProgram P0 | Service |
| SequencingRenderer | codegen | 計画を標準Cの局所的な順序へ写す | 1.1–1.5, 2.1–2.2, 3.1–3.5, 4.1–4.2 | plans・names P0 | Service |
| OrderValidation | tests | 実生成Cで回数・順序・値を確認する | 1.1–4.3 | compile API・CapturedCommand・C compilers P0 | Batch |

### EvaluationPlanner

**Inbound P0**: 同一ASTの必要型、既存numeric/cast/array/call-result計画。**Outbound P0**: 完成したEvaluationTable。外部依存はない。

型付け中の候補は、親のsite、operandのspan、解決済み型、使用位置を持つ。比較はoperand型、callは各実引数型、literalは構築する型、indexは配列と添字型、assignmentは代入先型を記録する。全式の型表を新設せず、scopeを再解決しない。

`PendingInt` / `PendingFloat` の確定後、既存のArithmeticTable / FloatPlan / CastPlanを参照して計画を完成させる。特に接尾辞なしfloatの入れ子は `type_infix` の早期returnを通るため、Known経路だけで判定を終えない。float演算の型は最終FloatPlanから読む。

**順序感受性**は、現在の言語で停止・非終了の順序が観測され得るかを表す。

- すべてのユーザー関数呼出し、既存checked整数演算・shift、float除算、範囲検査のある整数castは感受性あり。
- その他は子の感受性のOR。literal、local/parameter read、検査不要cast、bitwise、比較、float加減乗算そのものは新しい停止原因を持たない。
- castの判定は `CastPlan` の型の値域包含から決める。semanticからcodegenの文字列生成を呼ばない。helperに検査があることとの一致を全型組合せで固定する。
- 定数式を新たに計算して「停止しない」と証明する最適化はしない。新しいAST種別は網羅的matchの更新を要求し、黙って安定扱いしない。
- 現在の関数は呼出し側localを書き換えず、代入はUnitでoperandにならない。したがって感受性のないreadは兄弟式と交換してもCyanの観測結果を変えない。この前提はRevalidation Triggersに結び付ける。

Cが順序を保証しない兄弟群に感受性operandが2つ以上あるとき、その順序を固定する。二項・callは最後の感受性operand以外を左から値captureし、最後は元の式に残せる。内部に計画を持つ式も外側から1つのoperandとして扱う。`&&` / `||` は兄弟群の一括capture対象にしない。

**共有型の契約（詳細実装名はtasks時に固定）**:

```rust
struct TempKey { owner: Span, role: TempRole, ordinal: usize }
enum TempRole { Legacy, OperandValue, AggregateValue, AccessIndex, PlaceAnchor }
struct ValueCapture { operand: Span, ty: ResolvedType, key: TempKey }
enum EvaluationPlan {
    OrderedValues { captures: Vec<ValueCapture> },
    OrderedAggregate { ty: ResolvedType, key: TempKey },
    ReadAccess { indices: Vec<ValueCapture> },
    AssignmentPlace { anchors: Vec<PlaceAnchor> },
}
```

この列挙はplan種別の契約である。必要に応じて同じsiteに複数種別を持てる表とし、最大access chainとliteral構築の同時適用を排他的にしない。plan内の型はUnknown/Unitを含まない。captureは直下のoperandまたは明示した主経路内に属する。型・site・役割の重複や欠落をValidatedProgramに到達する前に検査する。

サービス境界は `plan_evaluation(program, typed_candidates, existing_plans) -> EvaluationTable`、公開側は `evaluation_plans_at(site)` と `evaluation_temp_requests()`。ユーザー診断がある入力にはCodegenを呼ばない。計画不整合はcompiler内部のinvariant違反であり、新しいユーザー診断や未順序のfallbackへ置き換えない。

### CNames

**Inbound P0**: 完成したtyped temp requests。**Outbound P0**: `temp_for(TempKey)`、既存宣言の `temps_of(function)`、追加宣言の `evaluation_temps_of(function)`。rendererは接続済みの計画が実際に使う追加slotだけを宣言し、未使用の宣言を先行して出さない。

Spanだけでは同じaccessの「callの戻り値struct」と「射影後の配列capture」を区別できない。新計画はrole付きキーを使い、既存 `temp_at(Span)` はLegacyキーに対応させる。既存の名前割当順と役割を可能な限り維持し、最終名は常にNameRegistryから得る。

追加slotは既存aggregate slotと同じ共有規則を、独立した追加poolで用いる。Legacyの割当てを終えてから新規名を配り、旧slotとの統合最小化は行わない。同一完全式内では同じ型でも別slot、完全式間だけ型と出現ordinalにより再利用する。値とplace pointerは型が同じでも別種別である。算術・bitwise・float除算の従来slotをついでに共有化しない。

完全式は `let` 初期値、`return` 値、`if` / `while` 条件、通常の式文。文としての `if` 全体を完全式にせず、条件と内部の文を別に扱う。追加のstorageは関数activationごとのlocalであり、再帰の外側値と共有しない。

### SequencingRenderer

**Inbound P0**: AST、ValidatedProgram、CNames。**Outbound P0**: 既存CExprForm/Contextで表せるC式。内部の小さな契約は `AccessRender { prefix, rooted_tail }` と `AccessUse::{Read, Place}`。prefixは現在の完全式内でだけ使い、文の外へ持ち出さない。

#### 値captureと数値式

概念例（最終名はregistryが決める）:

| Cyan | 生成Cの形 |
|---|---|
| `f() < g()` | `(t = f(), t < g())` |
| `ff() + gf()` | `(t = ff(), cyan_float_add_f64(t, gf()))` |
| `h(f(), g(), k())` | `(t0 = f(), t1 = g(), h(t0, t1, k()))` |

capture型は元のCyan operand型とし、f32をf64へ広げない。floatの丸め・volatile result・NaN/zeroの既存helperを保持する。演算の再結合、融合、直接C演算への置換を行わない。順序はvolatileに頼らず、コンマ演算子が保証する。

コンマをargumentの区切りとして出さない。既存Contextがcall引数・initializer・条件・returnに応じて必要な括弧を付ける。既存の警告条件を維持し、警告を消すために順序を弱めない。

#### 配列・struct literal

感受性のある複数要素を含むliteralは、privateな型付きaggregate slotへ、ソース記述順のコンマ式で構築する。配列要素はwrapper member、struct fieldは名称で対応させる。field宣言順へ並べ替えない。

例: `P { b: f(), a: g() }` → `(p.b = f(), p.a = g(), p)`。別slotで全値を完成させてから最終値としてコピーする。`const`を持つユーザーlocalを部分書込みで構築しない。配列自己代入の右辺も元配列を読み終えるまで書込み先を変えない。

nested literalにOrderedAggregate計画がある場合は、その計画を1回構築して完成値を親へコピーする。計画がないnested literalだけを従来の再帰書込みで構築する。旧array builderが新計画を飛ばして未使用slotを残す形にはしない。

実装の増分でもC99の寿命契約を維持するため、順序付きliteralの導入と同じtaskで、そのrootを持つ最大read chainへ構築prefixと名前付きbackingのprojectionを接続する。この段階では一般のAccessIndex captureを消費せず、後続taskで同じprefix/tail境界へ統合する。

既存の値位置配列literal・配列代入literalには既に構築slotがある。同じliteralを二重に計画・割当てせず、そのslotと描画経路を再利用する。感受性が不足する普通のinitializerは従来のbrace/compound literal形を保持できる。すべてのfieldが型検査済みであることを前提とし、新しい空配列や欠落fieldの受理を加えない。

#### 読み出しaccess chain

最大のmember/index chain単位でrootと添字を処理する。binding rootは元のlvalue、call rootは既存CallResultPlanのbacking、順序付きliteral rootは構築slotを使う。CallResultまたはOrderedAggregate rootを持つ最大chainでは、member-onlyなど添字captureが0件でもReadAccess計画を保持し、prefix/tail統合を指示する。必要な添字値をroot→leafの順にcaptureし、最後に安定したrootからprojectionする。読み出しのためにmutable pointerを作ったり、大きな元配列全体をコピーしたりしない。

`(t = make(), t.items[f()])` のようにprefixを最大chainの外に残す。`(t = make(), t).items[f()]` や `(p.b=f(), p.a=g(), p).grid[i()]` は禁止する。C99ではcomma結果はlvalueではなく、aggregateの一時結果内の配列を次のsequence point後に読む危険がある。後者は `(p.b=f(), p.a=g(), p.grid[i()])` のように名前付きstorageからのaccessへ統合する。

添字の内部に別のcall-resultやaccess planがある場合は、その部分式を独立して描画する。外側のroot置換を別の添字や右辺へ漏らさない。prefixを単純に全子から連結せず、前operandの値評価を終えてから次operandのprefixへ進む。

#### 代入先の場所

配列型代入の既存 `PlaceAnchor` を共通部品として使い、非配列型にも同じ場所の固定を適用する。mutable bindingをrootに、主経路の各必要な添字を左から確定して、型付きpointer anchorで場所を保持する。rootが関数結果の場合は既存の可変性/代入先診断で拒否する。

`m[i()][j()] = v()` は概念上 `p0=&m[i()]`、`p1=&p0->items[j()]`、`*p1=v()` をコンマで順序付ける。添字がliteral/identifierだけの場合など、現在の言語で順序を観測できない箇所にanchorを追加しない。右辺は通常の値式として一度評価する。

配列型は既存ArrayAssignPlanを正本にし、新しい非配列型planと排他的に選ぶ。anchor描画は共通化する。場所を値コピーしてそのコピーへ書く実装、constを外すcast、右辺にplace replacementを再利用する実装は禁止する。

**read/placeの優先度**: 代入主経路は `AccessUse::Place` で描画し、同じsiteのReadAccess計画を適用しない。完成plannerは代入主経路のReadAccessとそのtemp要求を省き、添字内部の独立ReadAccessは保持する。anchorはprefixを分離したaddressableな `rooted_tail` にだけ `&` を付ける。`&(i = f(), m.items[i])` のようにcomma結果へaddress-ofする形は禁止する。添字式の内部は `Value` / `Read` 文脈へ戻し、内部の独立したReadAccess・CallResult・captureを抑止しない。

**計画の二重適用防止**: 最大access chainの主経路に対するplanを1度だけ消費する。描画時の抑止は現在のplanの識別子に限り、同じsiteの別役割の計画や独立した子式まで止めない。既存の `recognize_current_call_result` の一律な拡大や、spanだけを全計画へ共通の抑止キーとして使う実装を避ける。

#### 短絡・制御フロー

`lhs && rhs` / `lhs || rhs` の右辺は、右辺自身のコンマ式として閉じたままCの論理演算子へ渡す。右辺のcaptureを左辺の前へ移さない。`if`のbranch本体・`else if`条件も元の位置で評価する。loop条件slotは各判定時に再設定される。

C11 6.8.5p6は、非定数条件でI/O・volatile・atomic等のないloopを終了すると仮定することを許す。したがって `fn spin(flag: bool) -> i32 { while flag {} return 1; }` の非終了は、現行の `while(flag)` とコンマ順序だけでは保証できない。

新しい言語規則は作らず、既存のwhileを次の標準C形へ写す。sourceのbool literal条件 `true` / `false` はCでも定数なので既存形を保持し、それ以外は `while (1) { if (!(condition)) { break; } body }` とする。外側loopの制御式を定数にし、元条件を各反復の先頭でちょうど1回評価する。条件がfalseなら本体を実行せず、trap/非終了なら本体と後続へ進まない。条件内の短絡やprefixはそのif内に閉じる。volatile変数、global、副作用runtime、optimizer flagは追加しない。

この変換は有限loopの判定回数・本体順序・scopeを維持する。Cyanには現在break/continue構文はなく、生成breakは変換したloopだけを抜ける。将来それらを導入する際は、continue先が条件の再判定になることを再確認する。

### OrderValidation

**Inbound P0**: compile APIの実出力、固定fixture/oracle。**External P0**: gcc/clang。出力は既存ログ領域と終了コード、集約結果。

Cyanの現行機能だけでは正常に戻る関数の実行回数を十分観測できないため、実生成Cの関数入口にテスト専用traceを挿入する。source/C/oracle/hashと置換件数を保存し、挿入対象が一致しない場合は失敗する。生成の順序式自体は変更しない。C側counter/I/Oは検証機構だけであり、新しい言語機能ではない。

停止は改変しない生成CのE2Eでも確認する。計測版だけの成功、タイムアウトだけ、空の標準出力だけを順序保証の証拠にしない。手書きdesign probeは生成器のcoverageの代わりにしない。

## Error Handling

名前・型・可変性・不正入力の診断は既存経路のまま。追加のplanningは診断0件の入力に対して完成させる。trapは既存runtime入口へ流す。内部plan/keyの不一致は単体試験で検出し、Cの未規定順序へ黙ってfallbackしない。未知AST種別や新しい副作用は分類更新を必須にする。

## Testing Strategy

### Unit and Compile API Tests

- **Planner（1.1–1.5, 4.3）**: 0/1/複数の感受性operand、nested checked/float/cast、PendingFloat、比較bool結果とoperand型の区別。新しい診断を出さないこと。
- **CNames（3.1, 3.5）**: 同一spanのcall-resultと射影値capture、同じ完全式の別slot、完全式間再利用、nested call、recursion、衝突名と63文字制約、型別pointer/value区別。
- **Renderer（1.1–2.2）**: 全6比較、f32/f64の3演算、0/1/多引数、scalar/struct/arrayの引数、field宣言順と逆のliteral、nested literals、initializer/return/condition文脈。
- **Access/Place（1.4, 2.1–2.2）**: 多次元read、call-root、ordered-struct-literal-root、field/index混在、index内部の別call、scalar/struct/array代入、自己入替え、root const保持、call-resultへの代入拒否。代入主経路のReadAccess抑止と、添字内部のReadAccess維持を対にして確認する。
- **構造対照（3.1–3.5）**: 子式が1回だけ出現すること、禁止comma-result accessがないこと、短絡RHS/branch/loop外へのhoistがないこと。source上の呼出しcountだけでは実行回数の証明にしない。

### Generated-C Trace and E2E

- traceの固定期待値で、正常系のsource順と各1回を確認する。混合引数、逆順struct field、多次元添字、place→value、nested call、短絡、loop判定回数、再帰を含める（1.1–3.5）。bool literalだけでなく関数引数を条件にしたwhileのfalse終了・true非終了、bodyで条件が変わる有限loop、条件呼出しの回数を含める。
- `boom()`→`spin()` では先行trapと後続未到達、逆順では先行側から先へ進まないことを、traceとbounded process timeoutの組合せで区別する。二つのtrap順序も計測版の入口markerで区別する。
- 順序を逆転、同じoperandを二度評価、短絡を解除、非定数whileを保護前の形へ戻す構造対照、同一完全式slotを衝突させる負の対照を用意し、oracleが退行を拒否することを確認する。
- gcc/clang × C99/C11/C17/C23 × O0/O2の16構成で新規fixture群を確認する。標準入口ではC11の両compiler・両最適化とharness契約を実行し、全matrixはCI/feature検証で行う。重い群は直列実行する。

### Regression and Completion Evidence

- `pwsh -NoProfile -File tests/run_compact.ps1`、`cargo fmt --check`、既存のarray生成C/const/slot確認とparentheses検証を最終変更に対応して実行する。
- 既存floatのrounding、contraction、subnormal、signed zero、NaN、trap oracleは変えず同じoracleで再確認する。helper本文の変更を必要条件にしない。
- snapshot更新は新しい順序式、whileの非終了保護、必要な命名変化に限定し、末尾改行契約を維持する。3件の既存局所修正の試験を含める。
- 非典型C compilerすべてでの実測とは言わない。標準Cの根拠、対応構成の実測、生成器の構造coverageを分けて記録する。feature完了はKiroの既存検証手順で判定する。

## Performance and Migration

新規slotはLegacyとは別の追加poolで、1関数内の1完全式に必要な型・Value/PlacePointer別最大要求数を上限に再利用し、文の総数や反復回数に比例して増やさない。同一完全式内のliveness最適化は行わない。大きな値引数・struct/array literalにはコピーとstackのコストがあり、固定の時間・byte上限を本specで追加しない。必要なcapture以外の全operand退避は避ける。

生成Cは変更されるが、Cyan sourceの移行や新flagは不要。隣接specの古い「評価順序は対象外」はroadmapのSuperseded Ownershipで本specへ読み替える。`docs/LANGUAGE_SPEC.md`の配列型代入だけに限定した説明とsteeringの古い適合状況は、実装検証後に更新する。

## Implementation Readiness

要件判断の未解決事項はない。今回のユーザー委任によりtasksの品質レビュー後に実装へ進み、各工程で人間の返答は待たない。型付き計画とkeyの契約を先に確定し、planner・命名・renderer・試験を小さく分ける。同じ `typing.rs`、`cnames.rs`、`codegen.rs` の接続を並行編集しない。工程進行・draft PR公開の許可はworkflow-delegation.mdに記録し、mergeは行わない。

## Supporting References

- [requirements.md](requirements.md) / [requirements-approval.md](requirements-approval.md) — 要件15項目と会話承認の対応。
- [research.md](research.md) — 調査と比較。設計判断の正本は本書。
- [C99 TC3 N1256](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf) — 6.5.17の順序点と非lvalue、6.5.2の一時aggregate、6.7.8の初期化子順序。
- [WG14 DR 436](https://www.open-std.org/jtc1/sc22/wg14/www/docs/dr_436.htm) — 非定数loopの終了仮定と例外条件。
- [C11 draft N1570](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1570.pdf) — 6.5.2.2、6.5.13–17、6.7.9。
- [design-probes/validation.md](design-probes/validation.md) — 手書きC形状の確認。コンパイラ実装の検証ではない。
