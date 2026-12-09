# 型の具体化と既存コンパイラの接続

2026-11-17 JST。現行の要件審査版は`3239b07e12273c63d51c79c0e54fb0a36c37a6538a5138b7c496d6db2a075578`。設計の調査と採用判断を記録する。設計hashと工程進行の記録は[設計審査](verification/design.md)を参照する。実装の検証結果ではない。

## 調査範囲

`kiro-spec-design`、design-discovery-light、design-synthesis、design-principles、design-review-gateを参照する。既存の型解決と具体schemaの拡張として調査する。外部crate、ABI、runtimeは追加しない。構造上の変更は、templateの宣言と具体型のIDを分けるために必要な範囲に限る。

## 具体型を完成させてから既存の検査へ渡す

hostは`src/types.rs`のTypeSyntax/ResolvedType、`src/ast.rs`の宣言、`src/semantic.rs`の`analyze_semantics`、`src/lib.rs`の単一/複数module入口を直接読んだ。ソース位置を保ったProgramを使い、具体化したfield/payloadのschemaだけを型引数別に作る方針を調査する。関数本体を複製しないため、本体の既存Span表は一つの型を保持できる。generic field/payloadの型は具体schemaから読み、同じ宣言Spanへ複数型を登録する設計を避ける。

nativeの別担当`/root/generic_design_integration`が`3e51c4e`の実ソースを読み、全静的型使用の事前収集、具体型ID、宣言とinstanceの対応、未使用template、再帰停止、可視性、C ABI、C名と保持の接続を調べた。以下は調査結果に基づく設計候補で、まだ設計承認ではない。

### 宣言IDと具体型IDを分ける

`NamedTypeDeclId::{Struct(usize), Enum(usize)}`は元のProgram宣言を指し、既存のStructId/EnumIdは具体schemaを指す。具体化のoriginとして元宣言と順序付き型引数を持つ。同じ宣言・型引数列を同じkeyへinternし、phantom引数も型同一性に残す。非genericのsingletonを従来順に予約してからgeneric具体化を加え、非genericだけの生成順・命名を変えない。

### 全静的な型使用を収集して凍結する

現在の`src/semantic.rs:751`以降のcollect/resolve間へ、templateの検査と具体型の構築を置く。signature、非generic field/payload、local注釈、全式中のstruct/enum構築、cast先を収集する。`body_expressions`はconstructorを拾えるがlocal注釈は拾わないのでstatementも走査する。template内の閉じた型式も検査用seedにし、未使用template内の非依存エラーを見逃さない。

sourceの使用位置には解決結果または失敗を一度だけ記録し、signatureや本体の検査は同じ結果を読む。templateのfield/payloadは同じSpanへ異なる型を持つのでこの表へ入れず、具体schemaにだけ型を保存する。builder内はkeyごとにExpanding/Ready/Failedを持ち、失敗keyを再展開しない。診断後も独立seedの検査を続ける。

`DeclarationTypes`のfield登録は`src/semantic.rs:1451`、payload登録は`src/semantic/tagged_unions.rs:109`にある。productionの読み手はfield/payloadの型をschemaから読むため、両登録を除ける。`declared_array_types_in_declaration_order`のschema Span除外も不要になる。通常関数本体は一度だけ解析し、既存のlocal・param・return・patternの表を保つ。

### 具体化による配列と有効性の違いを追う

`src/semantic/moves.rs:124`の配列検査は、現在は型構文自体もArrayの場合だけ行う。型仮引数を配列に置換した場合もresolved型を走査し、元の型引数またはfield/payload位置へ診断する必要がある。

同ファイル`:146`以降の有効性判定は、宣言範囲内の診断を別の具体化へ伝播させてはいけない。template共通の不正と具体key固有の不正を区別する。copy/moveの伝播は具体field/payloadだけをたどり、phantom型引数そのものからは伝播しない。

### C名・保持・可視性をoriginへ接続する

`src/cnames.rs:1332`、`:1572`、`:1601`等のProgram添字を使う型名割当ては、宣言originと具体型の対応へ接続する。非genericの割当て順は維持し、generic内部名は安定した具体IDとNameRegistryを使う。表示用の`Pair<i32, bool>`をC識別子へ直接流さない。

`src/reachability.rs:84`のroot seedは非generic singletonだけにする。genericを含むprogramではimportなしのKeepSet::Allの早期returnも見直し、保持関数・型から必要な具体化をたどる。C定義のclosureは実field/payloadをたどり、phantom引数を不要なstorage定義の依存にはしない。一方、公開型の可視性はoriginの型引数も再帰検査し、phantomのprivate型を見逃さない。

ABIとrepr(C)属性の添字参照はorigin経由にし、generic具体化の直接・間接の流入を拒否する。struct literal/enum構築は宣言名だけの検索を具体型選択へ変更し、match patternは対象EnumIdのoriginに対して宣言IDを照合して対象schemaのpayload型を読む。

## 無限展開と有限の型を区別する

設計調査中、同じtemplateが異なる型引数で展開stackへ現れただけで拒否する案には反例が見つかった。

```text
struct A<T> { value: B<A<i32>> }
struct B<U> { value: i32 }
```

`A<bool>`は`A<i32>`へ一度移り、その後は同じ具体化へ収束する。BはUをfieldに使わないため、値としての包含循環もない。単純なactive-template禁止や任意の展開深さ上限では、こうした有限型まで拒否してしまう。

要件6.4を「必要な具体型の集合が有限に定まらない場合」の拒否へ明確化し、限定再審査GOを確認した。初回審査と再審査のhash・contextの制約は[要件審査記録](verification/requirements.md)に保存した。

候補は型仮引数の依存graphである。nodeは宣言と仮引数の位置、辺は使用先templateの各引数への仮引数依存とし、実引数内でarray/named型constructorに包まれた依存へgrowth印を付ける。growth辺を含む強連結成分へ具体化要求が到達した場合に診断する。固定`A<i32>`への遷移に仮引数依存はなく、使用側の有限の`Holder<Holder<i32>>`からtemplate依存辺は作らない。同一の具体keyへの到達は予約済みIDを返し、実field/payloadの循環は既存のstruct_graphで診断する。

辺の構築候補は、template Dのfield/payload型式に出現する全Apply Eを入れ子も含めて列挙し、Eの各実引数内に現れるDの仮引数からEの対応仮引数へ辺を張る方法である。実引数のrootから仮引数までにArrayまたはApplyがあればgrowthとする。E自身のheadは包むconstructorとして数えない。

例えば`P<T, U>`がphantom型`Ph<P<U, T>>`を持つ場合は、引数の入替えだけなので有限の二つのPへ収束する。`Ph<P<U, [T; 1]>>`に変えるとgrowthを含む仮引数の循環が生じる。同じkeyへ戻る`A<T> { value: A<T> }`はgrowthがなくても、値包含循環で拒否する。

この判定は実装前の重点審査項目にする。直接/相互/仮引数入替えを伴うgrowth、定数引数への収束、同じkeyへのphantom参照、有限の入れ子を対にして検証する。正当な有限型を拒否する簡易判定へ置き換えない。

## 設計の採用判断

一般化はstruct/enumで共通の型引数解決と具体keyを使う範囲にとどめる。Option/Resultだけの組込特例や汎用関数の先行実装は追加しない。

既存のschema、struct_graph、move固定点、評価計画、NameRegistry、C描画を利用する。外部の型システムや依存crateを採用すると、Cytlusのmodule・位置制約・source診断へ大きな適合が必要になるため、既存の型解決を拡張する。新しい製品依存はない。

簡素化としてAST複製、Span書換え、関数本体のinstance別解析、runtime dispatch、表示文字列からのC名生成を避ける。parserの型引数処理とsemanticの型具体化をそれぞれ一つの専用moduleへ置き、個別用途のwrapperや設定flagは設けない。

設計本文はhostが統合し、別担当が既存の調査contextで読み取り審査してGOとした。fresh contextを作れない制約は審査記録に明記した。設計の42基準の対応と境界・file配置は機械確認済みである。

無限展開の補助モデルは10例でgraphと具体型の列挙結果を照合し、exit 0。scriptは`target/generic-named-types/growth_probe.py`、SHA-256は`5635255138ed35d9976b54f2175366bc2cab2332680c3ee1f8bdc38a13d3c26b`。stdoutのSHA-256は`268370a92b08664df3eb436132fa1227535be8607d7ca61ffc75145d3eedfe20`。列挙の48件の観測上限を製品に導入せず、例の照合と製品の受入検証を分ける。

## 型の閉じを読むときだけ複合tokenを分ける

`src/parser.rs`の`parse_type_syntax`はpeekから型を読み、最後のtokenをcurへ残す。`next_token`が字句エラーを一度だけ記録する。`src/lexer.rs`は`>>`をShr、`>=`をGtEqにまとめるため、型引数の閉じを期待する位置だけで`>`と残りのtokenへ分ける方法を調査する。lexerの式token化は変更しない。`Holder<Holder<i32>>`、型注釈直後に空白なく`=`が続く場合、既存shift/比較、tokenごとのSpanと回復を検証対象にする。

型の`<...>`と式の`::<...>`は同じ型引数構文を使う。構築の先読みは、型引数を読んだ後の`{`と`::Variant`を区別する。patternは要件どおり型引数を受理しない。

## 一次資料と本プロジェクトでの判断

[Rust Compiler Development GuideのMonomorphization](https://rustc-dev-guide.rust-lang.org/backend/monomorph.html)は、必要な具体化を収集してからコード生成する流れを説明している。[rustcのcollector文書](https://doc.rust-lang.org/stable/nightly-rustc/rustc_monomorphize/collector/index.html)は、宣言と具体化を区別し、保持起点から使用をたどる設計を示す。2026-11-17 JSTに確認した。

Cytlusではtrait・関数具体化・MIR・drop glueを導入しない。既存の意味検査は未使用関数も調べるため、検査に必要な具体型の収集と、生成Cに保持する型の選別を分ける。これは既存のCytlus契約からの設計判断であり、Rustの実装をそのまま移植する提案ではない。

## 索引の制約

主要pathのcoverageは[discovery.md](discovery.md)のとおりmetadata_changedだった。追加のparser構造検索はgeneration `2026-11-16T15:34:17Z`。`parse_type_syntax`の両方向traceは11 caller・9 callee、検索結果は5件でhas_more=falseだった。`src/parser/tagged_unions.rs`もcoverageのfreshnessがmetadata_changedだったので、parser・lexer・tokenを直接読んだ。検索で得たtest helperの`parse_type`を実コンパイラの入口と取り違えない。
