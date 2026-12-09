# Design Document: associated-functions

## Overview

型の `impl` にレシーバなしの関連関数を書けるようにする。パス呼び出しは型の `impl` の関数を選び、レシーバ付きの関数にも第1引数を明示して渡す。解決した呼び出しは通常の直接呼び出しとして、引数検査、汎用関数の具体化、到達可能性の判定、C生成へ渡す。

## Architecture

```mermaid
flowchart LR
    Parse[構文解析と成功した直接importの収集] --> Names[宣言名の採否とソース宣言ID]
    Names --> Resolve[型パスの分類と宣言の照合]
    Names --> Impls[型の関数の登録と署名検査]
    Resolve --> Legacy[既存のトレイト呼び出しと列挙子構築]
    Resolve --> Call[対象が確定した型の関数の呼び出し]
    Impls --> Typing[可視性と実引数の検査]
    Call --> Typing
    Legacy --> Typing
    Typing --> Instances[汎用関数の具体化と再入検査]
    Typing --> Bodies[検証済み本体と評価計画]
    Instances --> Bodies
    Bodies --> Keep[静的到達可能性]
    Bodies --> C[C生成]
    Keep --> C
```

## Boundary Commitments

- 構文解析は、構築式と同じ字面から型名・修飾子・メンバー名・括弧・実引数の位置を確保する。宣言と直接importが揃ってから、既存のトレイトパス判定と型の宣言の照合で意味を決める。
- 型の関数の登録とドット候補の選別を分ける。パスは両種の関数を候補にし、ドットは第1仮引数でレシーバ付き関数を選ぶ。本仕様の要件1が [method-syntax](../method-syntax/requirements.md) の1.2を置き換え、2.3・2.4における型の関数のドット候補をレシーバ付きに限る。参照先は承認ハッシュで固定された要件本文である。
- 解決済みの直接呼び出しは既存の引数検査と評価計画で扱う。呼び出しの位置と表記は宣言時の決定から再入診断まで保持する。互換性の例外は1.1、3.1、5.1〜5.4に従う。
- `trait-bounds` の2.8はドット呼び出し導入前の記述である。6.2の `impl Box<i32>` は、現行では意味解析で型の全体を指して診断する。本仕様の比較基準には開始コミットの振る舞いを使う。[trait-boundsの要件](../trait-bounds/requirements.md)・[method-syntaxの要件](../method-syntax/requirements.md)

## Out of Boundary

- 汎用型・具体化した汎用型への型の `impl`、`impl<T>`、型の関数の型仮引数・呼び出し時の型引数、`T::f()` によるトレイト境界の呼び出し、新たな型推論。
- 定数式での型パス呼び出し、関数値としてのメンバーの取得、新たな暗黙借用、列挙子パターンの変更。

## Allowed Dependencies

- 既存の `TypeSyntax::Named`、`FunctionOwner::Impl`、モジュール結合、型宣言の検索、`TraitTable::type_functions`、関数署名と公開性を使う。トレイトパスの優先順位は `trait_paths` に従う。
- 引数検査、`Worklist`、`ValidatedProgram`、`KeepSet`、C名の割り当てを再利用する。既存のcrateで実装する。

## Revalidation Triggers

- 構築式の回復、`Self` の文脈、トレイトパス、importまたは型仮引数の名前解決を変えたら、2.1〜2.4、2.7、要件3、5.1〜5.3を再検証する。
- `impl` の適格性、署名またはドット候補の選別を変えたら、要件1、2.2〜2.5、3.1、5.4を再検証する。
- 実引数、定数式、関数リテラル、後始末、直接呼び出し辺、到達可能性またはC名を変えたら、2.5〜2.8と要件4を再検証する。文書と実行ハーネスの変更では5.1、5.5、5.6の該当する検査を再実行する。

## Components

### AST と構文解析

- 現行の `parse_constructor` は括弧付きのパスを `Expression::Constructor` にする。型名、型名の識別子、メンバー名、開閉括弧のspanを使う。構文回復、末尾カンマ、後置演算子、定数式の構文上限は、分類前の現行経路で検査する。
- 型引数なしの非修飾 `Self::NAME(args)` を `impl` 内で読むときは、従来の文脈診断を生成した位置でその診断の識別子を記録する。閉じ括弧まで呼び出しを読めた候補にだけ、所属 `impl` の対象とソース上のメンバー名を紐付ける。外側の式や文が構文回復で失われても記録を使う。壊れたパス、パターン、構造体リテラル、型引数付きパスは `check_self_value_path` の現行経路を通す。
- `impl` の対象は見出しと開き波括弧を読み終えた時点で記録する。型の `impl` の関数は、許可された宣言形、関数見出しと本体の開き波括弧を読み終えた時点で、所属 `impl`、名前と名前のspanを回復用に記録する。見出しに構文診断があれば候補から外す。その際、配列長の `Self::f()` など照合待ちの文脈診断は見出しの採否に数えない。本体で構文解析に失敗して `Program.functions` に入らなくても、完成した見出しは使える。見出しの記録は診断の照合に限り、意味解析の関数表は本体を持つ宣言から作る。
- `compile_with_profile` とモジュールローダーは、構文・読込の診断を返す前に、同じ名前採否の規則で型を照合し、回復用の見出しから該当する型の関数を探す。型名は読み取れた宣言から引く。ローダーは読込処理が実際に解決した直接import辺だけを、宣言元モジュールとimportのソース位置で引く。欠落、循環、重複、無効名、読込失敗の辺を候補から外す。importの初期値 `ModuleId(0)` から辺を推測しない。importを持つ単一ソース入力も現行どおりローダーに委ねる。
- 一致した候補の文脈診断だけを識別子で除く。残る構文・読込診断を従来どおり安定ソートし、同位置では発生順を保つ。残った診断があれば、その時点で返す。診断が空になった入力は通常の分類・意味解析へ進み、型と関数の公開性もそこで検査する。
- 一致したパスは `Expression::Call` にし、calleeに型の関数専用のAST要素を入れる。calleeは型と先行する関数のソース宣言ID、ソースに書かれたパスの構成要素、型名とメンバー名それぞれのspanを保持する。Callは元の括弧と実引数を引き継ぎ、式全体のspanはパスの先頭から閉じ括弧までとする。未一致の型パスは元の `Constructor` とspanを保つ。

### 型の関数の登録と可視性

- `TypeImplHeaders` の現行の形の検査を維持する。パス分類と登録には、名前収集で採用された同一モジュールの非汎用struct・enumのソース宣言IDも必要とする。名前採否は、`ConstIndex::collect_conflicts` のソース順による定数との衝突、非汎用の `collect_globals_with_constants` と `collect_enums`、汎用の `TypeDeclarations` が使う重複・予約名・import名・structとenumの衝突の判定を共用する。各経路で既存の採否と診断順を保つ。先行パス分類と構文回復は採否だけを読み、宣言診断は従来の意味解析の位置で一度出す。
- 採否の結果は `(宣言元モジュール, 宣言名のspan)` をソース宣言IDとして採用した型を指す。同名の拒否済み宣言を候補にせず、採用された別の宣言があればそちらを使う。たとえば `const P` に続く拒否済み `struct P` に対しては、`impl P` の関数を登録せず、`P::f()` を旧構築式経路に残す。名前拒否だけを理由に既存の `TypeImplHeaders` 診断を追加しない。
- どの関数が名前を確保するかは、適格な型の宣言IDとメンバー名ごとにソース順の最初の宣言で決める。通常のコンパイルでは、結合済み `Program.functions` の添字を `FunctionId` とし、採用された関数のソース宣言IDから登録先 `FunctionId` への対応を先に作る。パス分類はこの対応がある箇所だけにcalleeを作る。非汎用・汎用の `resolve_type_impls` は同じ対応を消費して署名と関数表を結び付ける。型検査では名前を引き直さない。署名や本体の意味上の誤りがある先行関数も既存の登録どおり名前を確保する。重複側や構文回復専用の見出しには登録先を割り当てない。
- `resolve_type_impls` の型別・名前別の関数ID表を両種の関数で共有する。第1引数の必須診断を取り除き、署名の第1引数が対象型の値・共有参照・可変参照ならレシーバ付きとする。現行の署名では仮引数の `ty` に参照先の型を、`ParameterPassing` に渡し方を保持する。未知型を含む第1引数は、レシーバなしと確定した場合と区別し、同名候補が壊れているときの既存の探索停止を維持する。
- enumのソース宣言IDが指す同じ宣言から列挙子名を得る。型の `impl` の各関数で、名前表の重複判定に入る前に衝突を検査する。`Entry::Vacant` の外で当該関数名に衝突を1件報告するため、重複側にも衝突1件と従来の重複診断が出る。レシーバと到達可能性に関係なく検査する。トレイトの `impl` には既存の規則を使う。
- 非汎用と汎用型のグローバル解決は、どちらも現行の `resolve_type_impls` を呼ぶ。列挙子名も両経路で同じ宣言から取得する。禁止宣言、公開署名、`Self` の型位置、重複、未到達本体の検査と、トップレベルの裸名検索は現行経路を通す。

### 呼び出しの型検査

1. 文脈付きの `Self` は2.4の専用分岐で扱う。型またはトレイトの `impl` の対象型の宣言IDを使い、その型自身の関数を探索する。別モジュールで宣言された対象型なら、呼び出し元を基準に型と関数の公開性を検査する。
2. それ以外のパスには `trait_paths::rewrite` のトレイト優先規則を適用する。トレイト名に照合したときは、型引数の個数やトレイトの公開性のエラーも従来のトレイト側で出す。残った型引数なしのパスに型の照合を適用する。
3. 非修飾名は宣言時の型仮引数を先に見る。修飾名は呼び出し元の直接importで解決する。型の照合に必要な宣言の探索を `TypeDeclarations::bind_named` と非汎用側の `NamedTypeResolver` が使う規則と共有する。型仮引数を指すパスは構築式の経路に残し、`collect_body` と `reject_opaque_constructor` が宣言時の診断を出す。未定義・拒否済みの型名、具体化が必要な型は既存経路で検査する。
4. 既存の列挙子があれば、型を明記したパスは構築式の分岐を優先する。`E::V()` の引数が不正でも構築式の診断を出す。関数の候補照合は公開性検査に先立って行い、一致した箇所では型・関数の公開性検査を行う。
5. `type_call` の型パスcalleeの分岐は、登録済みの `FunctionId` から署名を参照する。非公開型は修飾型名で既存の型診断を出し、公開型の非公開関数には `report_private_function` をメンバー名に一度使う。アクセスできる関数で個数が違う場合は、通常呼び出しと同じ個数診断をメンバー名に出す。公開性または個数で拒否した後は `check_call_arguments` に署名を渡さず、すべての実引数を調べて未定義名などの独立した誤りを報告する。たとえば `read(p: &Self, n: i32)` への `Point::read(&mut p)` では個数だけを診断する。個数と公開性が通ったら、暗黙レシーバも明示型引数も指定せず、署名に従って実引数を検査する。
6. ドット側の `resolve_method_callee` は、レシーバなしと確定した候補を除外し、既存のトレイト候補とフィールドの分岐に進む。レシーバ付き候補を選んだ後の非公開・個数・型の誤りは、その候補の診断を出して探索を終える。

`impl E` 内の `E::V(1)` は構築式である。対応する型の関数がない `Self::V(1)` では `Self` の文脈診断を出す。実名が `Self` の型や `module.Self` は通常の型名の分岐で解決する。パターンには既存の `resolve_pattern_enum` を使う。

### レシーバ・move・参照・defer

- パス呼び出しは第1引数からすべて明示引数として扱う。`&Self` に対する `&p` と参照仮引数の転送は通常の参照引数検査を通る。ローカル値 `p` をそのまま渡すと明示参照を求める診断になる。値、move、共有・可変参照、placeと重なりも通常の呼び出しの経路を使う。
- `ValueCandidate::Call` を使い、通常の `Call` の `OrderedValues` と参照の計画で副作用のある引数やアドレスをソース順で必要な位置に退避する。trap・非復帰呼び出し・失敗した `?` で停止または脱出した後の引数は評価しない。
- `defer` と `errdefer` は登録位置の束縛に対する既存の保護検査を適用し、`render_defer` の実行位置で引数と呼び出しを評価する。`errdefer` の発火条件、後始末内の `?` の制限、登録の逆順は現行規則に従う。

### 汎用関数の具体化と再入検査

- 型パスのcalleeは宣言時に決まる。汎用本体と内側の関数リテラルでも同じ宣言を参照し、具体化では宣言時に決めた非汎用の `FunctionId` を使う。
- 引数検査に成功した型パスは `CallTarget::Direct` と宣言本体の `CallFunctions::direct_targets` に記録する。`AnalyzedBodies::direct_call_targets` がリテラル本体の記録も集約し、`dependency_expressions` を使う `Worklist::add_edges` が非汎用関数へ向かう辺を作る。
- `Worklist::reentries` の型引数の同一性判定を使う。`CallSite` に型パスの表記と呼び出しspanを保持する。`reentry_diagnostics` は例えば `Point::hop(...) at main.cyt:行:列` を中継辺に添え、修飾パスと `Self` もソースの表記で示す。CLIとソース入力APIは既存の位置解決器を使う。違反の主spanは異なる型引数で再入する呼び出しに置く。

### 走査・定数式・評価計画

- 分類は関数本体、関数リテラル、後始末、定数初期化子を走査する。名前の採否を確定した後、定数評価と汎用の型使用収集に渡す前に型パスを分類する。既存のトレイトパス書き換えの適用範囲は維持する。
- 配列長は `ConstSyntax::array_length_expressions` の別の式表にある。`const_eval::uses` が元の型使用をたどって配列長のspanに割り当てる宣言元モジュールを使い、同じ走査で型使用を所有する宣言の型仮引数を受け渡す。型仮引数はstruct・enumの宣言または外側の関数の宣言から得る。内側の関数リテラルは外側の型仮引数を引き継ぐ。値の遮蔽名を含む既存の定数評価用の集合とは区別する。同じ長さ式を共有する `Self` の複製は元の `impl` 見出しのモジュールと型環境に従う。所有元を確定できる式だけ分類し、見出しの適格性で除外された型使用を再び検査対象に入れない。
- 配列長に現れた文脈付き `Self` も構文段階の記録から照合する。一致して `Call` になった型パスは `check_syntax` のcallee制限で拒否し、式表に残る構築式表現も現行の定数式の規則で拒否する。
- calleeは値として評価する子式を持たない。通常のCallの子式走査は全明示引数を訪問する。依存走査、参照・move、評価計画、伝播、C名におけるAST分岐を確認し、通常の `CallOperand::Value` と `CallOperand::Reference` を使う。

### 検証済み本体・到達可能性・C名

- C生成は通常のCallで検証済み本体の `FunctionId` を引き、`function_c_name` の結果で直接呼ぶ。calleeの許容形に型の関数の要素を加える。
- `KeepSet::compute` は既存の出力起点から本体の `CallTarget::Direct` をたどる。型の `impl` の関数は到達したときにだけ出力する。パスとドットが同じ `FunctionId` へ向かっても定義は1件となる。単一ソースAPIでも `KeepSet::with_required_selection` が `impl` を持つプログラムを選別する。
- `cnames.rs` の既存の `cytlus_impl_fn_{n}` の割り当てを使う。型、宣言元モジュール、トップレベルとトレイトをまたぐ同名関数を別々のIDで扱う。

## Requirements Traceability

| 要件 | 設計と検証 |
| --- | --- |
| 1.1 | 第1引数の必須診断を撤去。0引数と、引数を取るレシーバなし関数を検査。 |
| 1.2 | 解決済み署名の第1引数と渡し方。`Self`、対象型名、値、共有、可変の分類を検査。 |
| 1.3 | `TypeImplHeaders`、宣言・署名・重複・本体の既存検査。禁止宣言と未到達本体を検査。 |
| 1.4 | レシーバなしの除外で従来のトレイト・フィールド探索へ進む。選択後の拒否を検査。 |
| 1.5 | トップレベルの裸名探索。型の関数と同名のトップレベル関数を呼び分ける。 |
| 2.1 | トレイト優先、宣言時の型名と型仮引数、列挙子優先。型仮引数による隠蔽と両種の関数を検査。 |
| 2.2 | 直接importと型・関数の公開性。直接・間接・未importを検査。 |
| 2.3 | 修飾型名とメンバー名の診断。非公開の型・関数と独立した未定義名を検査。 |
| 2.4 | 成功した直接importと本体から独立した見出しで `Self` を照合し、構文回復後の診断列を検査。 |
| 2.5 | 通常の引数検査。個数不一致後は署名なしで実引数を検査。戻り値、明示参照と転送も検査。 |
| 2.6 | 通常の評価計画と後始末の実行位置。副作用の順序と停止、登録後の更新、保護を検査。 |
| 2.7 | 宣言時の直接呼び出し記録と `Worklist`。同じ型引数・異なる型引数、経路の表記と位置を検査。 |
| 2.8 | `check_syntax`。定数初期化子、配列長、`const fn` 本体の拒否を検査。 |
| 3.1 | 同じenum宣言の列挙子を各関数で重複判定前に検査。重複側、未到達、レシーバ付きの衝突の件数と範囲を照合。 |
| 3.2 | 列挙子優先と現行の構築式検査。型を明記した正常・不正な構築を検査。 |
| 3.3 | パターンと括弧なしパスの現行経路を検査。 |
| 3.4 | トレイトパスへの優先振り分け、型引数個数の診断、型自身の関数の探索を検査。 |
| 3.5 | `impl` 外の通常の型名探索。実名の `Self` と未定義の `Self` を検査。 |
| 3.6 | 未一致の構築式経路と `Self` の文脈診断を開始版と比較。 |
| 4.1 | 解決済みIDからの直接呼び出しを生成Cで確認。 |
| 4.2 | 静的な直接辺とID単位の定義出力。同じ関数へのパス・ドット両経路を検査。 |
| 4.3 | ルートと子モジュールそれぞれの未到達の公開関数を生成Cで検査。 |
| 4.4 | 既存のC名割り当て。同名の型・関数をモジュールと名前空間をまたいで検査。 |
| 5.1 | `0582f2f` との両プロファイルの終了値、生成C、診断のバイト比較。 |
| 5.2 | 旧構築式診断の件数・文言・順序・範囲を含む固定入力。 |
| 5.3 | 一致するパスの旧診断と新しい検査を個別に照合。独立した引数・後続診断を含む。 |
| 5.4 | 新規受理宣言の旧診断の撤去と、同じ本体に残る誤りを個別に照合。 |
| 5.5 | 受理する文書4例の32構成と固定終了値。 |
| 5.6 | 二つの文書の更新、掲載例と行列入力の一致、拒否例の診断の範囲までの比較。 |

## File Structure Plan

| ファイル | 変更 | 責務 |
| --- | --- | --- |
| `src/ast.rs`、`src/parser/tagged_unions.rs`、`src/parser/traits.rs`、`src/parser.rs` | 変更 | 型パスcalleeのASTとspan、文脈付き `Self` 候補の記録と構文回復。 |
| `src/lib.rs`、`src/modules.rs` | 変更 | 単一ソース・モジュール読み込みでの候補照合と構文診断の返却。 |
| `src/trait_paths.rs`、`src/associated_paths.rs` | 変更・新設 | トレイト優先の既存処理と、型宣言を照合するパスの分類。既存の式走査を共有する。 |
| `src/semantic.rs`、`src/semantic/generic_types.rs`、`src/semantic/traits.rs`、`src/semantic/generic_types/globals.rs`、`src/semantic/const_eval/index.rs` | 変更 | 共用する名前採否、ソース宣言IDと登録済み `FunctionId` の対応、両グローバル経路での登録。 |
| `src/semantic/tagged_unions.rs`、`src/semantic/generic_types/instances.rs` | 流用・接続 | enumの名前採否と列挙子照合、パターンの `resolve_pattern_enum`、型仮引数の `reject_opaque_constructor`。 |
| `src/semantic/typing.rs` | 変更 | 公開性と引数検査、ドット候補の選別、直接呼び出し情報の記録。 |
| `src/semantic/generic_types/functions/worklist.rs` | 変更 | 汎用再入の辺にパスの表記と位置を記録。 |
| `src/parser/const_syntax.rs`、`src/semantic/const_eval.rs`、`src/semantic/const_eval/check.rs`、`src/semantic/const_eval/uses.rs`、`src/semantic/generic_types/uses.rs` | 流用・接続 | 構文上限、配列長の宣言元と型仮引数、定数文脈の拒否、引数と旧構築式の型使用走査。 |
| `src/semantic/references.rs`、`src/semantic/moves/flow.rs`、`src/semantic/evaluation.rs`、`src/semantic/evaluation/propagation.rs`、`src/semantic/bodies.rs` | 流用・接続 | 通常のCallの参照・move・評価・依存走査。calleeの追加に伴う分岐を補う。 |
| `src/codegen.rs`、`src/codegen/sequencing.rs`、`src/codegen/propagation.rs`、`src/cnames.rs` | 変更・流用 | 直接呼び出しの出力。既存のオペランドの評価とID別のC名を流用する。 |
| `src/validated.rs`、`src/reachability.rs`、`src/entry_point.rs` | 流用・検証 | 本体の呼び出し辺と既存の出力起点からの到達可能性。 |
| `tests/associated_functions.rs` | 新設 | 名前解決・診断・汎用再入・生成Cの結合テスト。 |
| `tests/associated_functions/compat.py`、`tests/associated_functions/compat/inventory.json`、`tests/associated_functions/compat/` | 新設 | 開始版のCLIとの比較、追加入力の一覧・ハッシュ、個別に期待値を持つ変更対象。 |
| `tests/associated_functions/matrix.ps1`、`tests/associated_functions/matrix/` | 新設 | 32構成の実行と文書外の実行入力。 |
| `tests/method_syntax/compat.py`、`tests/match_patterns/compat.py`、`tests/method_syntax/matrix.ps1`、`tests/test_support/CargoArtifact.psm1`、`tests/test_support/CapturedCommand.psm1`、`tests/traits/matrix/handler.c` | 手本・流用 | 互換比較と実行行列の手本、共通ヘルパーとfreestanding実行用ハンドラ。 |
| `docs/TRAITS.md`、`docs/LANGUAGE_SPEC.md`、`tests/traits/docs.py` | 変更 | 文書例と制限、複数ファイルの取出し、終了値と診断範囲の照合。 |
| `tests/run_compact.ps1`、`.kiro/specs/associated-functions/validation.md` | 流用・新設 | 標準検証セットの実行入口と最終版の検証記録。 |

実装時は最初に互換比較を作り、同一コミットの別ビルドで比較器を検証する。次に、宣言とパスの分類・診断、直接呼び出しと汎用再入、生成Cを順に検証する。行列に渡す受理例を先に掲載し、行列の実行後に拒否例と利用説明をそろえる。中間段階でも旧経路のバイト比較と実装済みの差分検査を行う。

## Error Handling

- 直接importした非公開型は修飾型名全体、公開型の非公開関数はメンバー名に1件報告する。`support.Point::read(missing)` ではその後に `missing` の未定義診断も出す。
- 一致したパスでは、旧構築式・文脈付き `Self` と旧引数解釈に由来する診断を、選択した関数の診断に置き換える。別の箇所の診断と独立した引数エラーは既存の規則で扱う。`Point::read(p)` で不足した明示参照の位置は `p` とする。
- 個数の診断はメンバー名に出す。個数不一致時に参照アクセスなど署名に依存する診断は出さず、独立した実引数の診断は残す。
- 未一致の従来診断は `` `Point` is a struct, not an enum `` を `Point` または `support.Point` 全体に、 `` enum `E` has no variant `f` `` を `f` に出す。文脈付き `Self` の未一致は `` `Self` can only be used as a type here `` を `Self` に出す。従来の診断段階、件数、順序、強調範囲も比較する。
- 新規の列挙子との衝突は関数名に表示する。文言は `` type function `V` conflicts with variant of enum `E` `` とする。意味解析のエラーがあれば既存の検証ゲートでC出力を止める。

## Testing Strategy

- 構文と名前解決。非修飾・直接import・間接import・未import、非公開型・非公開関数、同名の型仮引数、トレイトパスの型引数不足、`Self` という実名を試す。`impl E` 内の `E::V(1)` と `Self::V(1)`、`module.Self`、`Self { … }`、パターン、括弧なし、型引数付きと、未一致のパスに続く独立した構文エラーを検査する。`Box::<i32>::new()` と型仮引数の `T::new()` も旧経路に固定する。
- CLIと単一ソースAPIで診断列を固定する。ルートに `P::f` を置き、`import missing;` に続く `impl Trait for missing.P` 内の `Self::f()` と後続の独立した構文エラーを入れる。開始版と同じ未解決import、`Self`、独立エラーを同じ順と範囲で返す。別の入力では `impl P` の `f` の本文に `Self::f()` と後続の独立した構文エラーを入れ、`f` が `Program.functions` から脱落しても文脈診断だけが消えることを確認する。関数名または見出しを壊した負の例では文脈診断を残す。成功した直接importへの照合もCLIで検査する。
- `const P` と後続の `struct P` の名前衝突は、汎用・非汎用の両経路で `P::f()` のASTと開始版の診断を照合する。配列長は別モジュールの同名型と、同名の型仮引数を持つ宣言で分類結果を検査する。個数不一致は、参照アクセス違反になり得る実引数と、独立した未定義名を含む実引数で別々に検査する。
- 宣言と呼び出し。0引数と第2引数以降に対象型を取る宣言、禁止宣言、公開署名、未到達本体、enum衝突、同名トレイトとフィールドの探索を試す。明示した第1引数を含む個数と型、参照の明示と転送、move、競合する参照、引数中の未定義名を確認する。`const` 初期化子、配列長、`const fn` は個別の拒否ケースを用意する。
- 実行と生成C。副作用の記録で左から一度ずつ評価することを調べる。途中のtrap・非復帰・伝播では、後続引数の副作用が起きないことを観測する。`defer` と `errdefer` は登録後に値を変え、後始末が発火した時点の値を確認する。保護された値のmoveの拒否と `errdefer` が発火しない経路も確認する。パスとドットを併用した生成Cで定義1件と直接呼び出しを確認し、未到達の公開関数の除外と別IDの同名関数の呼び分けを検査する。
- 再入。`g::<bool> → Point::hop() → g::<bool>` は再帰を終える入力で実行し、`g::<bool> → Point::hop() → g::<i32>` は拒否する。後者では診断経路の `Point::hop(...)` と呼び出し位置、再入箇所の主spanを照合する。修飾パスと文脈付き `Self` の表記、および具体化されない汎用本体と内側のリテラル本体の宣言時検査も確かめる。

### 開始版との互換比較

- 開始版は `0582f2fae2df50e94b453ce927086d46b4339ab4`。実装段階でこのコミットのdetached worktreeを `target/associated-functions-base-src/` に作る。そのworktreeで `cargo build --target-dir <絶対パス>/target/associated-functions-base-build --message-format=json-render-diagnostics` を実行し、Cargoの出力から `cytlusc` を取得する。実装版は別のtargetディレクトリでビルドし、両実行ファイルの絶対パスとSHA-256を記録する。
- [method-syntaxの比較入口](../../../tests/method_syntax/compat.py)を手本に、`tests/associated_functions/compat.py <start-exe> <current-exe> <logs> <fresh-run-dir> [--negative-controls]` を用意する。開始コミットから既存の `tests/match_patterns/compat/inventory.json` と `tests/method_syntax/compat/inventory.json` を取り出し、固定した追加入力を合わせる。既存の `specialization` は今回の開始版と実装版の観測を通常ケースとして比較する。入力ファイルと支援モジュールのハッシュを確認し、両版で同じ入力、相対パス、実行ディレクトリを使う。
- hostedとfreestandingの各ケースで終了コード、stdout、stderrを保存する。5.1対象は受理した入力の生成Cと拒否の完全な診断を既存の `assert_compatible` に通す。5.1の例外も両版で実行し、パスの照合、1.1で受理した宣言、3.1の衝突のうち該当する根拠をケースごとに固定して両版の期待結果を照合する。公開性・引数で拒否した一致パスや、後続の独立診断が残るケースを含める。単純パス、修飾名、空白・コメント、型引数付き、`Self` の形、構文回復、列挙子のペイロード型・個数の失敗は通常比較にも含める。
- 実行一覧、件数、入力・検査器・実行ファイルのハッシュと両版の観測を `target/test-logs/associated-functions/` 以下に保存する。生成Cと診断を別々に1バイト変えた負の対照で比較器が失敗し、元の観測で成功することを確かめる。

### 実行行列と文書

- [method-syntaxの行列](../../../tests/method_syntax/matrix.ps1)と同じE2E警告フラグを使う。GCC・Clang、C99/C11/C17/C23、`-O0` / `-O2`、hosted/freestandingを掛け合わせ、各例32構成で警告ゼロと終了値を検査する。freestandingは `-ffreestanding -fno-builtin -c` で生成Cをオブジェクト化し、既存のハンドラとリンクする。コマンド、版、終了コード、両ストリームを保存する。追加の実行テストの後に `pwsh -NoProfile -File tests/run_compact.ps1` を通す。
- 5.5の4例を `docs/TRAITS.md` に掲載する。例のIDは `associated-introduction`、`associated-import`、`associated-trait-self`、`associated-enum` とする。導入例は要件書のコードと一致させる。行列は掲載ブロックと支援ファイルを取り出して実行する。終了値はそれぞれ `42 - 0`、構築した点から読む `42`、実装対象型の関数が返す `42`、列挙子のペイロード `42` とソースの意味から固定する。4例で合計128実行を確認する。
- [トレイト文書の検査](../../../tests/traits/docs.py)の `traits-example` マーカー、支援ファイル対応、期待終了値の読取りを流用する。既存の実行入口はC11検査を続け、新規受理4例のfreestandingでは行列と同じ `tests/traits/matrix/handler.c` をリンクする。正常終了42とtrapによる終了43を区別し、trapを起こす負の入力で検査が失敗することを確かめる。行列からは同じ取出し処理を使う `--stage-examples <directory>` を呼び、4例の入力ファイルとケースID・入口の相対パスを列挙した一覧を取得する。この入口はファイルの取出しまでを担当し、行列がCargoビルドと32構成の実行を担う。行列の終了値は5.5の固定値と文書の期待終了値の両方に照合する。
- 拒否例は列挙子衝突、ローカル値を渡した明示参照不足、直接importした公開型の非公開関数、未一致の文脈付き `Self` を掲載する。`check_diagnostics` は現在、順序を含む文言と任意の開始位置を比較する。新規拒否例ではファイル名・行・開始列・強調範囲を必須にし、診断出力のキャレットと対象ソースを照合する。件数・順序・文言、両プロファイルで終了値1とC出力なしも確認する。言語仕様に対象型名でのレシーバ表記を補い、両文書の型の関数・メソッドの節と該当する未対応項目を更新する。`docs/LANGUAGE_SPEC.md` から `docs/TRAITS.md` の受理例と拒否例の両方へリンクする。
