# Design Document

## Overview

move型を通常のstructと同じC表現で渡し、所有状態だけを意味解析で検査する。型付けの後に、解決済みの束縛と型を使う専用passを置く。既存の型付けの走査順、評価計画、名前割当て、Cの値渡しを変更しない。

### Goals

- 属性とfieldからmove型を決め、経路ごとの移動・再初期化・借用・deferを検査する。
- 既存programの受理・診断・生成Cを維持する。
- 要件44基準を静的契約と実生成Cの実行へ対応付ける。

### Non-Goals

自動解放、部分move、move型配列、move型fieldの置き換え、Cへのmove型の受け渡し、一般の未初期化宣言、汎用CFG/SSA、break/continue、borrow checkerを導入しない。

## Boundary Commitments

### This Spec Owns

| 境界 | 所有するもの |
|---|---|
| MoveDeclarations | `#[move]`のAST情報、move型の集合、型宣言とC境界の制限 |
| MoveFlow | 宣言spanで識別した所有状態、式の使用モード、分岐と反復の合流、移動後の診断 |
| MoveReferences | 参照先の利用可能性、部分値の使用制限、同一呼び出しの参照と消費の競合 |
| MoveDefer | 外側束縛の保護、通常終了とreturn時の消費順序 |
| MoveValidation | 契約テスト、runtime matrix、互換性、利用文書と証拠 |

### Out of Boundary

型の推論、名前の解決、通常の可変性、参照同士の競合、AC 4.6の可変参照の完全式規則、C ABIの拡張、戻り値充足の既存判定は変更しない。参照越しのmoveと置き換えだけを新規に拒否する。

### Allowed Dependencies

`moves`はAST・型・宣言表・関数/struct literalの解決表・既存のReferenceTableを読む。名前解決をやり直さず、`ScopeStack`を状態保存に使わない。codegenは意味解析済みの「値を捨てる式文」の位置だけを読み、move型や生存状態を推論しない。外部crateを追加しない。

### Revalidation Triggers

AST属性と意味解析の入口を変えるため、module統合・診断回復・全snapshot・標準14段を検証する。参照/defer/for/短絡の組み合わせは各既存matrixと新規所有テストで確認する。codegenに加える式文の分岐は非move入力の生成比較で固定する。

## Architecture

### Existing Architecture Analysis

`analyze_bodies`は全ての名前・型を決め、DeclarationTypesが宣言spanから型を返す。ReferenceTableは通常の識別子も使用spanから宣言spanへ対応付け、`place_path`でfieldと添字のrootを返す。forの型付け順とdeferの登録時の検査は実行順とは異なるので、所有状態をその場で更新しない。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    Parser --> Ast
    Ast --> Globals
    Globals --> MoveKinds
    Globals --> BodyTyping
    BodyTyping --> ResolvedTables
    MoveKinds --> MoveCheck
    ResolvedTables --> MoveCheck
    Ast --> MoveCheck
    MoveCheck --> Diagnostics
    MoveCheck --> DiscardSites
    DiscardSites --> SemanticModel
    SemanticModel --> EvaluationPlan
    EvaluationPlan --> Codegen
```

既存の意味解析が診断を出した領域は所有の検査対象から外し、派生診断を抑える。正常な独立した関数は引き続き検査する。診断が一件でもあればValidatedProgramを返さず、Cは生成しない。

### Technology Stack

Rust標準libraryのみを用いる。生成CのABIと必要なheaderは現行と同じ。新しいruntime、設定flag、依存packageはない。

## File Structure Plan

| file | 境界と責務 |
|---|---|
| `src/ast.rs`, `src/parser.rs` | MoveDeclarations。StructDefへmove属性spanを追加し、既存属性列の解析を拡張 |
| `src/semantic.rs` | 宣言解決と本体型付けの結果を所有passへ渡す。分類に従うC境界検査、診断の集約、discard位置の保存 |
| `src/semantic/moves.rs`（新規） | MoveDeclarations。型分類・禁止された型位置の確認、所有検査の入口と小さい共通データ |
| `src/semantic/moves/flow.rs`（新規） | MoveFlow・MoveReferences・MoveDefer。構造化ASTの所有状態と式の解析、deferと反復の処理 |
| `src/semantic/references.rs` | 既存の使用→宣言とplace pathを所有passが読める最小のaccessorだけ追加 |
| `src/semantic/typing.rs` | 必要な場合だけ、代入左辺を含む識別子の解決記録の欠落を共通のrecord_useで補う。移動状態を持たせない |
| `src/codegen.rs` | 値を捨てるmove型の式文とfor更新式だけ`(void)(式);`にする |
| `src/validated.rs` | ValidatedProgramにdiscard位置の読取入口を追加し、SemanticModelへ委譲 |
| `tests/move_types.rs`（新規） | 全要件の静的契約、診断件数・位置・C不出力と生成形、module互換性 |
| `tests/moves/`（新規） | Runtime matrix。`moves.cyt`・`library.cyt`・`harness.c`・`record.c`・`cases.csv`・`run_matrix.ps1`・README |
| `docs/LANGUAGE_SPEC.md`, `README.md`, `README.ja.md`, `.kiro/steering/{tech,product,roadmap,ownership-review}.md` | 利用規則と現在の実装/検証状態 |
| `.kiro/specs/move-types/` | 完了記録、要件対応付け、hashとレビュー結果 |

ASTのStructDefを直接構築する既存fixtureは新fieldを`None`にする。`src/modules.rs`はstructをそのまま統合するため属性の変換器は追加しない。実装中に必要になった呼出元・fixtureはこのAST変更に対応する範囲で修正する。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1, 1.4 | 属性と診断 | MoveDeclarations | StructDef, Parser | 属性列 |
| 1.2, 1.3, 1.5, 1.6 | 分類と禁止型 | MoveDeclarations | MoveKinds | 型解決後 |
| 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7 | 消費と再初期化 | MoveFlow | check_expression | 左から右 |
| 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7 | 部分値と借用 | MoveReferences | ReferenceTable, use mode | 呼び出しと代入 |
| 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7 | 分岐と反復 | MoveFlow | FlowState, check_block | 合流と固定点 |
| 5.1, 5.2, 5.3, 5.4, 5.5, 5.6, 5.7 | 後始末 | MoveDefer | Deferred, unwind | 登録と脱出 |
| 6.1, 6.4 | Cの互換性 | MoveFlow, MoveValidation | DiscardSites | 生成Cの実行 |
| 6.2, 6.3, 6.5 | moduleと診断 | MoveDeclarations, MoveFlow | analyze_semantics | 正常関数の検査 |
| 7.1, 7.2, 7.3, 7.4, 7.5 | 例と検証 | MoveValidation | 契約testとmatrix | 受理/拒否/実行 |

## Components and Interfaces

### MoveDeclarations

**入力**: `Program`、解決済みstruct schema、宣言型、関数signature。**出力**: move型のStructIdの集合と宣言診断。P0依存は型解決、structの循環診断、既存のC境界検査。

- `StructDef.move_span: Option<Span>`を`repr_c`と同様に保存する。`Attribute::Move`の綴りは`move`。未知属性・引数・重複・不正位置の既存の回復に従う。
- 明示moveのstructを起点に、move型fieldを持つschemaへ伝播する。`StructId`で判定し、名前や宣言順を使わない。循環やUnknownがある場合も有限に終了し、元の型診断を重複させない。
- move型を要素に含む配列は全ての型位置で拒否する。型構文がある位置はその配列型のspanを使う。型注釈なし配列literalの既存の拒否はそのまま。
- `#[repr(C)]`との併用・含有は専用診断。extern/exportのmove値は通常の未対応ABIより具体的な一件にまとめる。宣言が無効な型に由来する後続の所有診断は増やさない。

概念上の内部入口は`MoveKinds::of(program, globals)`と`contains_move(&ResolvedType)`。分類は当該コンパイルで一度行い、実行時にもcodegenにも状態を持ち込まない。

### MoveFlow / MoveReferences

**入力**: 型付け済みAST、MoveKinds、宣言/呼び出し/struct literal/参照の各表。**出力**: 診断と、move型の値を捨てる式文位置。P0依存は既存の名前解決と型の結果。

内部データは次の範囲に限る。

```rust
// 概念上の署名。公開APIを増やさず、既存表の型名を使う。
enum Availability { Available, Unavailable }
struct FlowState { bindings: Vec<(Span, Availability)> }
enum FlowExit { Reachable(FlowState), Unreachable }
enum UseMode { Value, PlaceRead, AssignmentPlace }
struct MoveCheck { discarded_values: Vec<Span> }
```

束縛は宣言spanで識別する。文字列名をkeyにしない。既存の宣言表と同様に小さいVecを使い、Spanにこの検査だけのためのOrd/Hashを足さない。初期化済みmove値の仮引数はAvailableから始まり、参照仮引数は借用先として識別して消費を禁止する。localは初期値の評価後にAvailableへ追加し、scopeを抜けたらそのscopeで宣言したものを除く。

#### 式の契約

- `Value`でmove型のIdentifierを使うと、Availableを要求してからUnavailableにする。copy型は状態を変えない。
- field/indexのrootは場所として読む。射影結果がmove型でValueとして使われたら部分moveを拒否し、rootを勝手に消費しない。copy可能なfieldの取得、参照の作成ではrootの利用可能性だけを検査する。
- struct literalとcallの結果は新しい値であり、結果を読むだけで別の束縛を失効させない。その構築要素と実引数は左から順にValueで評価する。非moveの式でも内側のcallでmoveが起こりうるので、省略せず走査する。
- 呼び出し先と結果の型は既存のCallFunctionTable/StructLiteralTableとschemaから引く。moveに関係するIdentifier、Call、StructLiteral、MemberAccessの型を調べるだけで、数値型付けを複製しない。代入は既存どおりUnitである。
- local全体の代入は左辺の古い値を読み出さず、右辺を評価してからAvailableに戻す。`x = x`は元がAvailableかつ可変なら受理し、Unavailableなら右辺で拒否する。field代入はrootを前後に検査し、右辺でrootを移動した後のstoreを拒否する。
- move型fieldの代入と参照先のmove型全体の代入は、可変性を持っていても拒否する。copy fieldの代入は既存の可変性検査を使う。
- 呼び出しごとに、その呼び出しが受け取る参照の場所と他の実引数で起こりうるrootの消費を比較する。入れ子のcallと短絡の右辺の消費も含む。重なりはReferencePlacePath::overlapsを使う。別の実引数内で完了する借用は外側callの参照として持ち越さない。
- 例として`f(read(&x), consume(x))`は受理するが、`f(&x, consume(x))`は拒否する。`f(x, &x)`も記述順に依存せず拒否する。

同じ不正callで競合と移動後使用を二重に診断しない。まずcallの参照/消費の衝突を調べ、そのrootの後続使用の派生診断を抑える。同じ式に由来しない独立した診断は保持する。診断の重複はspanと原因で除き、反復解析で同じ診断を増やさない。

#### 分岐と反復の契約

- ifの条件を評価した後、同じ入口からthen/elseを別に解析する。Reachableな出口のAvailabilityの共通部分を取る。両方Unreachableなら後続もUnreachable。elseなしでは条件後の状態が一方の出口になる。
- `&&`/`||`は左辺後の状態と右辺後の状態を合流する。literalでも両経路を検査する。分岐間の条件相関は追跡しない。
- while/forは頭の状態を入口とbackedgeの共通部分にして、変化がなくなるまで解析する。頭に残る束縛の状態はAvailableからUnavailableにしか変わらないため有限回で収束する。loop内localは毎回初期化され、backedgeから除く。
- forは初期化、条件、本体、更新の順。本体のscopeは更新前に閉じる。本体終了のdeferも更新より先に反映する。return経路はbackedgeへ入れない。
- loop出口は収束した頭で条件を評価した後の状態。条件なし/boolean trueには偽の出口を作らず、後続をUnreachableとする。これは所有検査だけの到達性であり、既存の戻り値充足の検査を変更しない。
- Unreachableでは所有の再使用診断を増やさない。構文・名前・型の既存検査は実行済みのまま残す。

### MoveDefer

**入力**: 型付け済みDeferBody、使用→宣言の対応、現在の所有状態とblockのstack。**出力**: 保護されたrootと、実行後の状態。

各blockのframeは登録順の`Deferred { body, captured_roots }`を持つ。captured_rootsは本体が読み出す・借用する・消費するmove型の宣言spanから、そのdefer本体内で宣言したlocalを除いて求める。抽出にもUseModeを使い、local全体のAssignmentPlaceは古い値を読まないので除外する。field更新のrootとcopy fieldを通じた使用は含め、同名shadowingを名前で混同しない。ReferenceTableに記録されていることだけを理由にcaptureへ含めない。

- 登録時には外側captureだけのAvailableを検査し、保護を有効にする。本体の消費はまだ適用しない。内部localはこの時点の状態に追加しない。
- `defer x = make(); consume(x);`は、deferが古いxを読まないので保護によって拒否しない。逆に`defer x.n = 1; consume(x);`はfield更新がrootを必要とするため拒否する。全体代入の右辺もxを使う場合は、その使用に従って保護する。
- 保護中のrootの移動は拒否する。全体再代入とcopy fieldの更新は許し、以前の値を解放しない。
- 通常のblock終了ではframeのdeferを逆順に実行し、各deferを実行する直前に自分の保護だけを外す。ほかの未実行deferの保護は残す。本体は通常の所有検査で解析し、外側captureへの消費を呼び出し元の状態へ反映する。
- returnは値を先に評価し、その後全frameを内側から順にunwindする。各分岐/loop解析ではframeをその経路に閉じ、片方のreturnで他経路の登録を失わない。
- 同じrootの二つの消費は、後で実行されるdeferの保護によって拒否される。内部localの使用は通常のscopeと初期化順序で解析する。
- 停止と非復帰は既存どおりdeferを実行しない。所有解析は関数の成否/停止を推測しないため、通常の帰還経路を保守的に解析する。

### 統合とC出力

MoveDeclarationsの制限は解決済みの型を使って検査する。所有flowは型付け後・評価計画前に接続する。所有検査への適格性は関数内の既存診断だけで決めず、次の三つを確認する。

1. 関数の宣言から本体末尾までに既存診断がなく、宣言位置に対応するsignatureが存在し、仮引数数が一致する。
2. その関数が使う型と呼び出すsignatureが完全である。Unknown、欠落したstruct schema、無効なstruct宣言（その宣言内の既存診断、循環、moveの禁止型位置を含む）を起点として、field・配列要素・参照先を通じた依存へ無効性を伝播する。型の循環を訪問済み集合で止める。`R { n: Missing }`を仮引数や戻り値・local・call結果・struct literalで使う関数も除外する。関数本体の誤りだけを理由に、その関数の正常なsignatureを使うcallerまで除外しない。
3. 本体が必要とする宣言型・使用先束縛・call先・struct literalの解決記録が揃う。エラー回復中の照会はOptionで行い、欠落時にpanicする既存の成功経路用accessorを呼ばない。関数単位の検査結果を一時保持し、途中で不完全な入力が見つかったら、その関数の所有診断とdiscard位置を破棄する。

既存診断は全て保持し、完全な独立関数は引き続き所有検査する。型の無効性は所有passの入力適格性としてのみ使い、型解決や既存診断をやり直さない。

discard位置は到達性にかかわらず構文上の全式文/for更新から集める。型がmoveであるものだけをSemanticModelに保存し、ValidatedProgramに読取入口を置く。codegenはその位置の式文を`(void)(生成した式);`にする。これで`x;`を正しく評価して捨て、厳密なC警告でunused-valueにしない。非move式文の生成は変更しない。

その他のmoveは通常のstructコピーで表現できる。元のC変数をゼロにする処理、drop flag、破棄関数は生成しない。値の消費を最適化で省略する仕組みも追加しない。

## Error Handling

診断は既存のDiagnostic/Spanを使い、source順に整列する。属性は属性位置、禁止配列は型位置、部分moveと移動後使用は使用位置、参照と消費の競合は競合する実引数の位置を示す。複数の解析反復からの同じ違反は一件にする。

単独の不正fixtureは一診断・C不出力を要求する。複合入力では独立関数や宣言の誤りを保持し、型付け失敗に基づく所有の派生診断は増やさない。無効な全体宣言を持つ入力でもpanicしない。

## Testing Strategy

### 静的契約

`tests/move_types.rs`は初めにREDを保存し、少なくとも次の組を持つ。

- 明示/暗黙move、空struct、属性順/重複/誤配置、通常識別子move、逆宣言順とmodule伝播、禁止配列の全位置、repr(C)/extern/export。
- 初期化・代入・値引数・return・field初期値・式文の消費、二重消費、copy field読取、部分move、参照再借用、値仮引数の不変性、可変local再初期化、自己代入、RHSでrootを移動するfield書込。
- callの参照/消費の両順序と入れ子、完了した内側借用、短絡の右側で消費、参照先の更新禁止、copy field更新。
- thenだけの消費、両分岐消費、return側の消費、再初期化、相関を推測しない条件、zero-iteration、二回目の反復、条件/更新での消費、body-localとshadowing、無限loopの後続。
- deferの外側capture保護、内部local/内部shadowing、複数のdeferの両順序、return先行、内側deferによる外側値の消費、loop内defer、保護中の全体/field更新、古い値を読まない全体代入だけのdeferとfield代入の保護の違い。
- 単一/複数moduleの診断位置・件数・C不出力、回復、既存型の同一生成。無効field型を持つstructと、その型を使う関数に派生診断を出さず、同一入力の独立した正常型の関数で移動後使用を報告する。未解決call・重複宣言・循環structでもpanicしない。

### 実行

新matrixは`tests/references/`のrunnerとharness契約を最小変更して再利用する。CSVは`id,function,value,expect,trace`。Cからはmove型を含まないexport入口を呼び、その内部で所有型を構築・移動・借用・消費する。case数をCSVとharness/runnerで照合する。

値とtraceで、fieldの値、構築/消費の回数、評価順序、再帰、module越し、分岐/loopとdeferを観測する。hosted/freestandingの16構成で実行し、空stderr、停止marker、観測件数を既存形式で保存する。値を捨てる式文を含む厳密警告付きbuildも検証する。

### 回帰と証拠

標準は`pwsh -NoProfile -File tests/run_compact.ps1`。参照、defer、evaluation-order（C99/C11/C17/C23）、array-bounds、module、freestanding、repr(C)、reachabilityの関連証拠を同じ対象入力・生成結果・環境に対応付け、必要なものだけ再実行する。E2Eの変更前binaryは開始版`79d745a`から別worktree/targetでbuildし、`tests/e2e/compare_baseline.ps1`で全caseを比較する。

fmt/clippyと同じcccc版/対象/設定の変更前後比較を保存する。重い検証は一担当が直列実行し、完全ログ・終了コード・入力hash・対象revision/diffを`target/test-logs/`へ保存する。全44基準の対応と独立統合レビューを揃えて初めてFEATURE_GOを判定する。
