# Design Document

## Overview

通常の関数の仮引数に`&T`・`&mut T`を書けるようにする。参照は関数signatureの渡し方として保持し、呼び出し先のscopeでは参照先の型Tの束縛にする。呼び出しは`&場所`・`&mut 場所`を明示し、同じ呼び出しへ渡す参照どうしの権限と重なりを意味解析で検査する。生成Cでは`const T *`・`T *`を渡し、仮引数の読み書きを`(*p)`へ写す。

場所の評価と境界検査には既存のanchorを使う。後の実引数より先に確定すべき参照は、値でなく場所のアドレスをtempへ退避する。参照で書き換えうる場所を同じ完全式の別の部分で使うことは要件4.6で拒否するので、既存の評価計画の「局所変数の読み出しは安定」という前提はそのまま成り立ち、完全式全体の計画を強める必要はない。deferは既存どおり1回描画した行を貼り、実行時に場所を評価する。

本書は仮承認済みrequirementsに基づく未承認の下書きである。調査revisionは`1d9d8ca55a9da97f517eb7657184b0de0b223c8e`。外部Cとの参照の境界、NULL、外部向けprototypeは利用者の判断待ちで、初版では参照を拒否する。根拠と比較した案は[research.md](research.md)に残す。

### Goals

- 参照先の読み書き・再受け渡し・再帰を、既存の値の型とroot-binding方式へ接続する。
- 実引数を左から各1回評価し、各境界検査を後の処理より先に完了する。
- 参照を使わない入力の受理・診断・生成Cを保つ。

### Non-Goals

第一級の参照、参照の参照、pointer・unsafe・lifetime注釈、move型、`*p`の構文、`str`のbyte・lenへの参照、外部Cとの参照の受け渡し、一般的なborrow checkerと関数間effect解析。

## Boundary Commitments

### This Spec Owns

- 参照の型構文・実引数構文、書ける位置、signatureの渡し方、参照仮引数の権限。
- 場所の経路によるcall単位の排他性、参照用の場所計画・const pointerのtemp。
- 参照を含む式で必要になる値の捕捉、既存の評価計画・台帳への接続、Cでの参照の描画。
- 診断・生成C・16構成×2profileの検証計画と利用手順。

### Out of Boundary

整数定数式の定義、境界検査の条件と停止の入口、値のコピーと配列wrapperの表現、moduleの公開・解決規則、KeepSetの起点と辺、deferの実行規則は既存契約を使う。外部ABIの参照とNULLの扱いは決定しない。今回の編集は本書とresearch.mdだけで、実装・tasks・承認記録は作成・変更しない。

### Allowed Dependencies

`TypeSyntax`と`TypePosition`、signature解決、`ScopeStack`・`BindingOrigin`、`assignment_place`・`check_place_update`・`place_anchors`、`eval_integer_const`・`BoundsSite`、`OrderedValues`・`AssignmentPlace`・`ReadAccess`、`ValidatedProgram`、CNamesの用途別temp、`render_place_access`・`PlanLedger`、moduleのFunctionIdとused_types、`render_defer`。新crateは追加しない。

### Revalidation Triggers

global変数・保存できるpointer・外部参照の導入、move型、参照仮引数の指し直し、型/場所/整数定数式の変更、評価計画の捕捉条件・temp再利用・台帳の変更、KeepSet・deferの描画と貼り付けの変更では再検証する。特に外部Cへ広げるときは、参照の非NULL性・非保存性・別名の前提を再検討する。

## Architecture

### Existing Architecture Analysis

- `src/types.rs:18,367`は型の構文と値の型を分離する。`src/semantic.rs:955,1195`のsignatureは仮引数の値の型だけを持ち、本体登録は`:2008`から行う。
- `src/semantic/typing.rs:2926,3036`は場所をroot/partに分類してrootの由来を検査する。`:3067`は型付け済みの場所から配列のanchorを得る。`str`のbyte・lenの更新は禁止される。
- `src/semantic/evaluation.rs:103,328,470`はaliasのない局所readをstableとし、停止・副作用のありうるoperandを選んで捕捉する。参照で書き換えうる場所を同じ完全式の別の部分で使うことを要件4.6で拒否するので、この前提は参照の導入後も保たれる。
- `src/codegen/sequencing.rs:288,406`は場所のpointer anchorと値のcaptureを描画する。`src/cnames.rs:743`は型と役割付きkeyでtempを割り当てる。現状はreadonly pointerを区別しない。
- `src/reachability.rs:19`は解決済みcallのFunctionIdとused_typesをたどる。`src/codegen.rs:719`のdeferは行を1回描画して保存する。計画は描画時に1回消費し、貼るときは再消費しない。

```mermaid
flowchart LR
    Syntax[TypeSyntax・ReferenceArgument] --> Typing[signature・scope・callの検査]
    Typing --> Facts[渡し方・識別子の由来・場所の経路]
    Typing --> Candidates[値・場所の型付け済み候補]
    Facts --> Plans[評価計画・完全性検査]
    Candidates --> Plans
    Plans --> Validated[ValidatedProgram]
    Facts --> Validated
    Validated --> Names[CNames・const付きtemp]
    Validated --> Render[値と場所の描画・PlanLedger]
    Names --> Render
    Render --> C[標準C・deferへの行の貼り付け]
```

依存方向は構文→意味解析→検証済み情報→命名/生成とする。codegenはscopeを再解決せず、構文だけから権限・場所の型・constを推測しない。既存compiler内の拡張で完結し、外部libraryや新しい中間言語は導入しない。

## File Structure Plan

以下は実装工程で変更する候補であり、今回編集するファイルの一覧ではない。

| Component | Files | Responsibility |
|---|---|---|
| ReferenceSyntax | 変更`src/types.rs`、`src/ast.rs`、`src/parser.rs` | Reference型構文と実引数node、Span、前置解析・型解析。token/lexerは既存tokenを使う |
| ReferenceTypes | 変更`src/semantic.rs`、`src/types.rs` | ParameterType、位置別の診断、ABI拒否、公開型検査と宣言型表 |
| ReferenceBindings | 変更`src/semantic/scopes.rs`、`src/semantic/typing.rs`、`src/semantic.rs` | 参照先Tの束縛、権限検査、識別子使用位置の由来 |
| ReferenceCalls | 新規`src/semantic/references.rs`、変更`src/semantic/typing.rs` | 場所の経路・型・権限の検査、call単位の排他性。assignmentの場所抽出/anchor投影もここへ共有化 |
| ReferencePlans | 変更`src/types.rs`、`src/semantic/evaluation.rs` | ReferencePlace、値/アドレスcapture、計画の完全性 |
| ReferenceBoundary | 変更`src/semantic.rs`、`src/validated.rs` | 渡し方・識別子使用位置・参照実引数情報の保存と検証済みの公開入口 |
| ReferenceNames | 変更`src/cnames.rs` | readonly pointerのstorage種別、追加のtemp role、新nodeの式/宣言走査 |
| ReferenceCodegen | 変更`src/codegen.rs`、`src/codegen/sequencing.rs` | signature、`(*p)`、場所のaddress化、read backing、台帳。既存のdefer描画を利用 |
| ReferenceIntegration | 変更`src/semantic/evaluation.rs`のbody_expressions、検証追加`src/reachability.rs`・`src/codegen/reachability_tests.rs` | 場所の添字内のcallを含む走査、型保持・到達性・除去対象計画の確認 |
| ContractTests | 新規`tests/second_class_references.rs`、各変更moduleのunit test | 位置/件数/C不出力、受理、生成C、計画の欠落/二重消費、互換性 |
| ReferenceMatrix | 新規`tests/references/references.cyt`・`library.cyt`・`harness.c`・`record.c`・`cases.csv`・`run_matrix.ps1` | module・deferを含む16構成×2profileの出力/更新/停止、完全ログ |
| UsageAndEvidence | 実装時に変更`docs/LANGUAGE_SPEC.md`・`README.md`・`README.ja.md`・`.kiro/steering/tech.md`・`.kiro/steering/roadmap.md`、新規本specの`implementation-validation.md` | 参照の規則と仮引数不変の例外、外部境界の未決定、revision付き検証記録 |

`src/token.rs`・`src/lexer.rs`・`src/modules.rs`・停止helperの本文・`semantic/returns.rs`の規則は変更しない。既存`tests/run_compact.ps1`と新matrixは別の直列コマンドとして実行する。既存runnerへ新matrixを黙って追加せず、feature検証の入口と記録に両方を明記する。

## Components and Interfaces

### ReferenceSyntax

`TypeSyntax::Reference { amp_span, mut_span, referent, span }`を追加する。`referent`は`Box<TypeSyntax>`で、不正な入れ子も位置を保持する。`Expression::ReferenceArgument { token, access, place }`も追加し、Spanは`&`から対象式の終わりまでとする。以下の型名は追加契約を表す。

```rust
enum ReferenceAccess { Shared, Mutable }
enum ParameterPassing { Value, Reference(ReferenceAccess) }
struct ParameterType { ty: ResolvedType, passing: ParameterPassing }
```

- 式のprefix位置のBitAndを参照として読む。続くMutだけがMutableを選ぶ。対象は既存のPrefixの優先順位で読むので、後置のmember/index/callを含み、`&x.f[i]`は`x.f[i]`全体を包む。対象が場所かどうかは意味解析で決める。
- 二項位置のBitAndとAndは既存のinfix解析のまま。式のprefix位置のAndは既存どおり構文の誤りで、二重参照へ読み替えない。
- 型parserはBitAnd/Andも型の開始として扱う。`&`・任意の`mut`・型を再帰的に読む。Andは型位置だけで2つのReferenceとして保持し、内側のamp_spanを元の`&&`のSpanとする。token列を全体で分割しない。
- 括弧は既存どおりASTに残さない。`g((&x))`はcallの直下のReferenceArgumentとなる。`g(&x + 1)`はInfixのoperandにReferenceArgumentを持ち、不正位置になる。
- `g(&(x + 1))`・`g(&make())`も構文として保持し、場所でないことを`&`の位置に1件診断する。parser回復だけで複数件を出さない。

### ReferenceTypes

`FunctionSignature.params`を`Vec<ParameterType>`へ変える。`ResolvedType`は変更しない。宣言型表とused_typesにはTを記録し、渡し方は仮引数の宣言Spanを鍵に別に保存する。

`resolve_parameter_type(syntax, abi_kind, module, resolver, diagnostics)`が通常の仮引数の最外Referenceだけを取り出す。参照先は新しい`TypePosition::ReferenceTarget`で`resolve_type`へ渡す。ReferenceTargetは値を要求し、直下のReferenceは内側のamp_spanに1件出してUnknownにする。Named/Arrayの解決と公開structの検査は既存処理を使う。

一般の`resolve_type`にReferenceの拒否を加える。LetAnnotation・ReturnType・StructField・ArrayElement・ConversionTargetではそのamp_spanに1件出してUnknownを返す。配列要素へ再帰すると位置はArrayElementになるので、`&[&T; N]`の内側も拒否できる。Unitと未知型は既存の値の型の検査を使う。

externまたはexportの仮引数がReferenceなら、ABI検査より先に外側のamp_spanに専用の1件を出す。Unknownを登録して通常のABI型検査・公開型漏出・本体の型不一致からの派生診断を抑える。不正な型nodeの子へ再診断のために降りない。独立した誤りの検査は継続する。名前の前の`mut p: T`は従来どおり拒否し、`p: &mut T`をその可変仮引数の構文と混同しない。

### ReferenceBindings

参照仮引数はTでscopeへ登録し、`BindingOrigin::ReferenceParameter(ReferenceAccess)`を持たせる。Localと既存Parameterのvariantおよび不正な`mut p`に対する診断回復は残す。参照仮引数の束縛そのものは指し直せず、`p = value`はTの参照先へのstoreである。

`check_place_update`のroot検査を、代入とMutable参照実引数で共有する。操作種別を受けて文言を切り替える。代入では既存Local/Parameterの文言を維持し、Sharedにも`cannot assign to … parameter …; parameters are immutable`を使う。Mutableでは参照先の更新を許す。`&mut`が不許可なら「mutable referenceを作れない不変の場所」であることを場所のSpanに出す。

`str`のbyte・lenは既存の代入診断を権限検査より先に使う。Mutableなstr全体の置き換えは許すが、byte・lenの更新は許さない。

生成に必要な参照仮引数の識別子使用を、型付け時に使用Span→宣言Span/ReferenceAccessとして記録する。後のshadowingを名前だけで判定しない。意味解析中のscopeはcodegenへ渡さない。

### ReferenceCalls

通常のcall解決とarity検査を先に行い、FunctionIdのsignatureに従って実引数を左から検査する。`pub`・import・同名関数の解決は既存の規則を使う。参照仮引数の通常の値readもTなので、`g(p)`は値の仮引数へコピーを渡す。参照の仮引数へ渡すには必ず`&p`または`&mut p`を書く。

| 仮引数 | 直下の実引数 | 検査 |
|---|---|---|
| Value(T) | 通常の式 | 既存の期待型Tで型付け |
| Value(T) | ReferenceArgument | 実引数のSpanに1件拒否 |
| Reference(access, T) | 同じaccessのReferenceArgument | 場所・権限・参照先の型を検査 |
| Reference(access, T) | 通常の式、異なるaccess | 実引数のSpanに1件拒否。暗黙の借用/権限の弱化はしない |

一般の`type_expression`へ来たReferenceArgumentは、`&`のSpanに実引数以外の位置という1件を出しPoisonedを返す。callの専用検査だけがこの拒否を迂回する。wrapping builtinの実引数は値位置なので参照を拒否する。解決できないcalleeにも通常の値型不一致を重ねず、参照の対象の独立した誤りだけを検査する。

参照対象は既存assignmentのroot抽出を共有し、型付けを1回行う。member/indexの各段を型で確かめ、strのbyte・lenを場所から除外する。rootを持たないcall/literal/演算結果は`&`の位置に拒否する。成功した対象Tと宣言Tの不一致には、既存の`expected …, found …`を実引数のSpanに出す。Sharedは任意の有効な場所、MutableはLocal(Mutable)またはReferenceParameter(Mutable)だけを許す。

静的な場所の契約は次の形とする。添字は識別子や式の構文の同一性を比較しない。

```rust
struct ReferencePlacePath { root_declaration: Span, projections: Vec<PlaceProjection> }
enum PlaceProjection { Field(String), Index(Option<i128>) }
```

root_declarationは解決済み束縛の宣言Spanである。Indexは`eval_integer_const`の結果を使い、Noneは動的添字を表す。Fieldの名前は型付けで同じstructのfieldであることを確認済みとする。実行時の場所計画には別に各index accessのSpanと結果型を残す。

同じcallの直下の有効な参照だけを記述順に蓄積する。rootが異なれば重ならない。同じrootでは経路を比較し、異なるfieldまたは異なるSome定数が1段でもあれば重ならない。それ以外は比較を続け、一方の経路の終端まで分離できなければ重なる。少なくとも片方がMutableのときだけ拒否し、後の参照実引数に1件出す。先の参照と複数競合しても同じ後の実引数へは1件までとする。

`a[i].x`/`a[0].y`と`m[i][0]`/`m[0][1]`は非重複、`a[i]`/`a[0]`と`a`/`a[1].x`は重複となる。値の実引数と入れ子のcallの参照はこの集合へ入れない。実引数を評価する途中の借用の寿命を延ばす検査は追加しない。

### ReferencePlans and ReferenceBoundary

参照の検査結果はSemanticModelに保存し、ValidatedProgramから読み取り専用で公開する。入口は`parameter_passing_at(declaration)`、`reference_parameter_use_at(use_span)`、`reference_argument_at(argument_span)`とする。後者にはT・access・場所の経路・型付きの主経路情報を含める。評価候補は意味解析内部に留め、codegenへは完成計画だけを渡す。

`ValueCandidate::Call`の直下operandも値と参照を区別し、値は従来のTypedOperand、参照は実引数Span・参照先T・accessを記録する。参照を「Tの値」としてValueCaptureへ流さない。比較・float・wrappingの候補は値operandのままにする。

#### 場所とアドレスの計画

- `EvaluationPlan::ReferencePlace { access, anchors }`をReferenceArgumentのSpanに持つ。主経路はread扱いにせず、添字の内部は通常の値計画で訪問する。Runtimeのindexと順序固定が必要なindexはroot→leafでanchor化し、既存BoundsSiteのsignednessと長さで検査する。
- 実行時の検査は`index→bounds→その段のaddress確定→次のindex`と進む。全経路を一度にCの`&a[f()][g()]`へ残さない。整数定数の範囲外は既存の型付けで拒否する。
- `OrderedValues`のcaptureを`Value(ValueCapture)`と`ReferenceAddress { argument, ty, access, key }`の和にする。後者はReferencePlaceのprefixを完成してから最終場所のaddressをtempへ代入する。ReferencePlaceは途中のanchor、ReferenceAddressは最終pointerのstorageを所有する。
- `TempRole::ReferenceAnchor`・`ReferenceAddress`を既存roleの末尾に追加する。参照anchorのkeyは実引数Span/ReferenceAnchor/indexの記述順ordinal、最終addressは実引数Span/ReferenceAddress/0とする。既存assignmentのkeyは変えない。
- Mutableのpointerは既存PlacePointer、Sharedは新規ReadOnlyPlacePointerを要求する。参照先Tは値の型のままで、pointerそのものをResolvedTypeに入れない。

`g(&mut a[i()], j())`の概念的なCは次の順になる。実際の名前はCNamesが割り当てる。1段目と最終段が同じでも、中間anchorと最終pointerは別用途として扱う。

```c
i32 *cytlus_anchor;
i32 *cytlus_argument;
(cytlus_anchor = &a.cytlus_items[cytlus_index_i64(i(), 4)],
 cytlus_argument = cytlus_anchor,
 g(cytlus_argument, j()));
```

最初の検査で止まればjもgも実行しない。後の実引数が停止・非終了する場合も、それより前の場所の評価を終える。場所の値のコピーを渡す案では更新先が変わるため、必ずアドレスを捕捉する。

#### 完全式の中の別名（要件4.6）

既存の評価計画は、束縛を起点とする局所の読み出しを「安定」とみなし、後のoperandが停止・副作用を持つ場合でも捕捉しない（`src/semantic/evaluation.rs`）。参照が入ると、`&mut`の参照の実引数を持つ呼び出しは呼び出し元の局所を書き換えうるので、同じ完全式の中のほかの読み出しの結果がCの評価順に左右されうる（`g(x, update(&mut x))`の`x`）。本specはこれを計画の強化ではなく静的な規則で防ぐ。

- `ReferenceCalls`は完全式ごとに、`&mut`の参照の実引数の場所（`ReferencePlacePath`）を、それを持つ呼び出しのSpanとともに集める。
- 同じ完全式の中で、その呼び出しの実引数の外にある、束縛を起点とする場所の使用（読み出し、代入の左辺、参照の実引数）のうち、重なる（用語の定義どおり）ものを、使用の位置に1件診断する。同じ呼び出しの兄弟の値の実引数（`f(&mut a, a[0])`）は対象外（要件4.4）。
- 完全式は、`let`の初期値、`return`の値、`if`・`while`の条件、式文、forの初期化・条件・更新、deferした処理の各文。代入は左辺と右辺を同じ完全式として扱う。
- これにより、`&mut`で渡した場所は、その呼び出しの外では同じ完全式に現れない。既存の安定性の前提はそのまま成り立ち、ReadAccessの基底値の捕捉や完全式全体のcaptureは要らない。参照を使わない入力の計画は変わらない。

参照の実引数自体の順序（`g(&mut a[i()], j())`で、`a[i()]`の添字の評価と境界検査を`j()`より先に終える）は、既存の`OrderedValues`に上の`ReferenceAddress`のcaptureを加えて扱う。値のcaptureと同じく、後のoperandが停止・副作用を持つときだけ捕捉する。

#### 計画の不変条件

計画生成と`validate_completeness`を同時に拡張する。型付き候補と参照表の対応、call直下operandへの所属、場所の主経路、root→leafの順、pointerのconst、key/role/ordinalの一意性、requestとの型一致、ReadAccessとplaceの主経路の重複禁止を検査する。

ReferencePlaceは空anchorでも1計画として描画を記録する。OrderedValues・ReadAccessは各親の描画時に記録し、子の計画は子を描画したときだけ記録する。referenceのaddress capture後は実引数node全体をtempへ置換し、tailで再描画しない。placeの置換は添字の内部・右辺・別の実引数へ漏らさない。PlanLedgerの二重描画とkept計画の未描画の検査をreleaseでも維持する。

### ReferenceNames and ReferenceCodegen

prototypeと定義は同じsignature描画を使う。Tは既存`c_base_type`の型名を使い、Valueは従来の宣言、Sharedは`const T *p`、Mutableは`T *p`とする。配列のTはwrapper struct型、strのTは既存の文字列型である。内部関数のpointer規約であり、外部ABIへの公開ではない。

識別子使用位置が参照仮引数なら`(*p)`をAtomとして描画する。memberは`(*p).f`、配列要素は`(*p).cytlus_items[index]`になる。値位置ではこの式がTのコピーを渡す。`p = value`は`(*p) = value`であり、配列全体の代入は既存のwrapper代入計画を使う。

ReferenceArgumentの描画は`render_place_access`のprefixとaddressableなtailを受け取り、tailだけに`&`を付ける。コンマ式全体のaddressを取らない。再受け渡し`&p`/`&mut p`は`&(*p)`に統一する。Cでは元のpと同じaddressを渡せるので、特別なC名やpointer-to-pointerを作らない。

Sharedの参照経路のanchorも最終tempも`const T *`にする。`const T x`として生成される不変局所変数は`&x`をSharedにだけ渡せる。Mutableな参照を`&p`で弱めた場合もconst pointerとして扱う。constを除去するcast、void pointer、restrictは追加しない。strのbyte列の不変性も既存の型のままとする。

CNamesはReadOnlyPlacePointer(T)をPlacePointer(T)と別のslot型にする。新roleは旧roleの順序を変えず、内部名は既存の衝突回避を使う。ReferenceArgumentを式/宣言のwalkerと`expression_at`でたどる。defer内の一時領域も既存の関数先頭の宣言と完全式単位のslot再利用を使う。

### ReferenceIntegration

callのFunctionIdは従来どおり記録する。body_expressionsはReferenceArgumentの場所と添字内まで降り、defer内を含むcallをKeepSetへ渡す。仮引数と実引数の参照先Tをused_typesへ記録するため、参照でしか使わないstruct・array wrapper・strも保持できる。型閉包には新しい参照型を追加しない。非保持関数の計画は既存kept範囲の台帳検査から外すが、意味解析の診断は省略しない。

defer内のcall・代入も通常と同じ型付け・計画・名前割当てを通す。`render_defer`はその行を1回だけ描画し、各脱出点へ保存済みの行を貼る。pointer tempへの代入とbounds checkは貼られた行を実行するときに起きる。returnは値を先に退避し、その後でdeferの参照先を更新する。再帰時はtempも参照仮引数も各C関数呼び出しのlocalなので共有しない。hosted/freestandingは同じ参照の描画と既存の停止入口を使う。

## Requirements Traceability

| Requirement | Components / Decision |
|---|---|
| 1.1 | ReferenceSyntax、ReferenceTypes: 通常仮引数の最外Reference |
| 1.2 | ReferenceTypes: 非仮引数位置のamp_spanで拒否 |
| 1.3 | ReferenceSyntax、ReferenceTypes: 内側ReferenceとAndのSpan |
| 1.4 | ReferenceTypes: ABI前の専用拒否 |
| 1.5 | ReferenceTypes: 参照先Tの既存値型解決 |
| 2.1 | ReferenceCalls: accessの一致と場所検査 |
| 2.2 | ReferenceCalls: 明示構文・accessの厳密一致 |
| 2.3 | ReferenceCalls: ValueへのReferenceArgumentを拒否 |
| 2.4 | ReferenceSyntax、ReferenceCalls: call直下以外を拒否 |
| 2.5 | ReferenceCalls: 型付き場所の判定とstr除外 |
| 2.6 | ReferenceBindings、ReferenceCalls: rootの更新権限 |
| 2.7 | ReferenceBindings、ReferenceCalls: Mutableから両access |
| 2.8 | ReferenceBindings、ReferenceCalls: SharedからShared |
| 2.9 | ReferenceCalls: Tの不一致の既存形式の診断 |
| 3.1 | ReferenceBindings、ReferenceCodegen: Tで型付けしdereference |
| 3.2 | ReferenceBindings、ReferenceCodegen: Mutableのstore |
| 3.3 | ReferenceBindings: Sharedへの既存仮引数診断 |
| 3.4 | ReferenceBindings: str代入の既存診断を優先 |
| 4.1 | ReferenceCalls: 後の競合実引数に1件 |
| 4.2 | ReferenceCalls: field/定数の分離を経路全体で判定 |
| 4.3 | ReferenceCalls: Sharedどうしを許可 |
| 4.4 | ReferenceCalls、ReferencePlans: 値を排他集合から除外し先にコピー |
| 4.5 | ReferenceCalls: 入れ子のcallごとに集合を分離 |
| 4.6 | ReferenceCalls: 完全式の中で`&mut`の場所と重なる外側の使用を拒否（完全式の中の別名） |
| 5.1 | ReferenceCodegen: 元storageへのstore |
| 5.2 | ReferenceCodegen: 使用時のdereference |
| 5.3 | ReferenceBindings、ReferenceCodegen: 値位置はTのコピー |
| 5.4 | ReferencePlans、ReferenceCodegen: anchor・address・実引数の順序 |
| 5.5 | ReferencePlans: 各段の検査を後の評価より先に完了 |
| 5.6 | ReferenceBindings、ReferencePlans: 参照先配列の既存BoundsSite |
| 5.7 | ReferenceCalls、ReferenceCodegen: 明示的な再受け渡し |
| 5.8 | ReferenceNames、ReferenceIntegration: 呼び出しごとのlocal |
| 5.9 | ReferenceIntegration: deferの1回描画、実行時の場所評価 |
| 5.10 | ReferenceCodegen、ReferenceMatrix: 両profileの共通規則 |
| 6.1 | ReferencePlans、ReferenceNames、ContractTests: 旧入力の生成経路を保持 |
| 6.2 | ReferenceSyntax、ContractTests: 既存infix token/優先順位を保持 |
| 7.1 | UsageAndEvidence: 読み書きと仮引数不変の例外 |
| 7.2 | UsageAndEvidence: 禁止位置と呼び出し外へ出せない理由 |
| 7.3 | UsageAndEvidence: 重なりの受理/拒否例 |
| 7.4 | UsageAndEvidence: 外部ABI・NULLの未決定 |
| 8.1 | ContractTests: 各拒否入力の位置・件数・C不出力 |
| 8.2 | ContractTests: 各受理規則の正例 |
| 8.3 | ReferenceMatrix: 更新値とtrace、module・再帰・defer |
| 8.4 | ReferenceMatrix: 16構成×hosted/freestanding |
| 8.5 | ContractTests、UsageAndEvidence: snapshotと全既存E2Eのbaseline比較 |
| 8.6 | UsageAndEvidence: 標準検証と完全command/出力/revisionの保存 |

## Error Handling

ユーザー入力の誤りはparserまたは意味解析のDiagnosticで報告し、Cを出力しない。位置と優先順位は次のとおりとする。単独の拒否caseで件数を1件に保つため、失敗した参照nodeから通常の値型不一致を派生させない。

| 誤り | 診断位置・処理 |
|---|---|
| 禁止位置の型、外部ABIの参照 | その`&`。外部ABIは先に拒否してUnknown |
| 参照の参照 | 内側の`&`、連続tokenは`&&`全体 |
| 実引数以外の前置参照、場所でない対象 | `&`。対象の型不一致・更新権限を重ねない |
| 渡し方の不一致、Tの不一致 | 実引数全体。Tの不一致は既存の形式 |
| Mutableにできないroot | 場所のSpan。代入の場合は既存の仮引数/不変局所の形式 |
| strのbyte・lenへの代入 | 代入先のSpanに既存のstr診断 |
| 重なる競合参照 | 後の実引数全体。無効な実引数は重なり検査へ入れない |
| `&mut`の場所と重なる、同じ完全式の外側の使用（要件4.6） | その使用の位置 |
| 定数/実行時の配列範囲外 | 既存の診断/停止入口。検査の追加や別の停止理由は作らない |

完成計画の欠落・不正なtemp型・二重描画はcompiler内部の契約違反として既存のassertで止める。台帳を無効化したり、不明な場所を値描画へfallbackしたりしない。

## Testing Strategy

今回の下書き作成では実行しない。以下は実装後の検証契約である。

- 診断と受理は`tests/second_class_references.rs`から実compiler入口を通す。1.2–1.4、2.2–2.6、2.9、3.3、3.4、4.1は位置・件数・C不出力を個別に検証する。戻り値/let/field/要素、`& &T`/`&&T`/`&mut &T`、extern/export、`g(p)`とaccess違い、operand/return/代入右辺の`&`、call/literal/演算/strのbyte・len、各不変rootを含める。
- 正例は1.1、1.5、2.1、2.7、2.8、3.1、3.2、4.2–4.5を個別に確認する。全整数型・bool・float・str・struct・固定長/入れ子配列、括弧付き参照、field・要素、Sharedどうし、動的添字の後の分離、値の実引数との重なり、入れ子callを含める。`str`全体の置き換えとbyte/lenの禁止を分ける。
- 生成Cはconst整合、wrapper/str pointer、`(*p)`とfield/要素、`&(*p)`、immutable localの`&x`、名前衝突、shadowing、複数の脱出点に貼るdeferを確認する。参照先の値tempのaddressを渡していないことを検査する。deferでだけ呼ぶimport先と、除去される参照関数の計画も確認する。
- 評価計画は値/addressの種別、Runtime各段の順、元storageとreadコピーの区別を検証する。`g(&mut a[i()], j())`、多次元の先の範囲外で後の添字/callが動かないcase、短絡右辺の未実行を含める。欠落したReferencePlace・address capture、誤ったconstのrequest、台帳の未描画/二重描画を拒否する負例も作る。
- 要件4.6の診断は、`g(x, update(&mut x))`、`update(&mut x) + x`、`x = update(&mut x)`、`a[update(&mut a)]`、`S { first: x, second: update(&mut x) }`、`h(&a, g(&mut a))`を拒否し、`f(&mut a, a[0])`、別のfield（`g(s.a, update(&mut s.b))`）、別の完全式での使用を受理することで確かめる。
- 実行matrixは`tests/defer/`と同形にする。Cからは参照なしのexport wrapperだけを呼び、その内部で参照を使う。`library.cyt`はmodule越しの参照関数を提供する。cases.csvにcase ID・入口・入力・期待する更新値/戻り値・trace・停止を記録する。scalar/struct/array/field/要素、再帰、権限を弱める再受け渡し、defer実行時の添字、戻り値コピー後のdefer更新を出力で識別する。
- gcc/clang×C99/C11/C17/C23×O0/O2の16構成でhostedとfreestandingの両方を実行する。厳格な警告設定とfreestanding handlerは既存runnerの方式を使い、停止時のtrace prefixと後続の未実行も比較する。32組の結果を欠測なく記録する。
- 境界caseにはsigned/unsignedの実行時添字、長さ300の配列にu8の添字を渡すcase、定数の範囲内/外を含める。case表には添字型・配列長・read/placeの別を残し、単なる実行成功だけで境界検査を確認した扱いにしない。
- 互換性は参照なしの既存snapshotを更新せず比較し、全既存E2Eの終了コードとstdoutを空出力も含めbaselineと比較する。baselineには実装前revisionと入力hashを記録する。既存の標準検証`pwsh -NoProfile -File tests/run_compact.ps1`と新matrixを直列で成功させる。
- 完全command・対象revision/dirty状態・compiler version・入力/生成C・stdout/stderr・終了コード・構成ごとの結果を`target/test-logs/references/<run-id>/`等の完全ログへ保存する。検証記録にはログとの対応を残す。テスト成功から正式承認・FEATURE_GOを自動で導かない。
