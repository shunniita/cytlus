# Research Log: second-class-references

## Summary

- 分類: 既存compilerへの拡張。light discoveryで型解決・場所・評価計画・C生成の接続点を調べた。新crateと外部APIは追加しない。
- 調査対象: branch `feat/second-class-references`、HEAD `1d9d8ca55a9da97f517eb7657184b0de0b223c8e`。2026-11-09時点の実ソースを読んだ。build・test・cargo checkは実行していない。
- 要件は仮承認済み、設計は未承認。今回の成果物は下書きで、`spec.json`・承認記録・requirementsは変更しない。
- 結論: 参照は値の型に加えず、仮引数の渡し方として表す。場所の評価は既存のanchorを拡張し、実引数の順序化では値と場所のアドレスを区別する。
- 参照を導入すると、後続の呼び出しによって先行する局所値が変わりうる。参照の実引数を含む完全式に限って順序化を強め、参照なしの入力の生成Cを保つ。

## Investigation Method

`kiro-spec-design`のlight discovery・synthesis・review gate、`writing`と`natural-japanese`を参照した。構成は利用者が指定した`defer-statements/design.md`、調査記録は同specの`research.md`に合わせた。

codebase-memory-mcpの`list_projects`で現在のcheckoutの登録は確認できた。`index_status`・`search_graph`・`check_index_coverage`はすべて`MCP tool call requires approval, but approval policy is never`で拒否された。索引世代とcoverageは未確認で、以下の根拠は`rg`と実ソースの直接読取による。索引の完全性は主張しない。評価計画の調査は読み取り専用のネイティブagentにも分担した。

## Investigations

### 型の構文と仮引数のsignature

- 根拠: `src/types.rs:18`の`TypeSyntax`は位置付きのNamed/Array、同`:367`の`ResolvedType`は値の型。`src/semantic.rs:877`の`TypePosition`と`:1667`の`resolve_type`が位置ごとの制約を扱う。`Unknown`により派生診断を抑える。
- `FunctionSignature.params`は現在`Vec<ResolvedType>`である。同`:1195–1268`で仮引数を解決し、公開型の漏出とABIを検査して宣言位置の型を登録する。同`:2008–2031`ではその型を本体scopeへ登録する。
- 決定: signatureの各仮引数を`ParameterType { ty, passing }`へ変える。`ty`と宣言型表には参照先の`T`を置く。`ResolvedType`へのReference追加は、field・配列・算術・型閉包・ABIのすべてに存在できない値の型を流すため採らない。
- 構文のReferenceは保持する。外側だけを`resolve_parameter_type`が取り出し、内側を値の型として解決する。外部ABIの参照はその前に拒否する。一般の`resolve_type`はReferenceを拒否し、内側の参照と配列要素の参照も位置を失わず診断する。
- `src/semantic.rs:380–425`の`collect_params`は名前の前の`mut`を既に拒否する。`p: &mut T`の`mut`とは区別する。

### 束縛と更新権限

- 根拠: `src/semantic/scopes.rs:45–63`の`BindingOrigin`はLocal/Parameterと可変性を持つ。`:288–328`の仮引数登録は、不正な`mut p`から派生する更新診断を抑えるために可変性を残している。
- `src/semantic/typing.rs:2926`の`assignment_place`はrootとpartだけを返す。`:3036–3064`の`check_place_update`はrootの由来を検査し、仮引数には`parameters are immutable`を出す。`:2979`付近で`str`のbyte・lenへの代入を先に拒否する。
- 決定: `BindingOrigin::ReferenceParameter`を追加し、参照先を更新できるかを判定する。既存Parameterの不正入力回復用の可変性は残す。Sharedは既存の仮引数更新診断、Mutableは参照先への更新を許す。`&mut`生成の拒否には操作に合う文言を使い、`cannot assign`を流用しない。
- `binding_declaration`は宣言のSpanを返す。scopeの添字を持つ`BindingId`はscopeを抜けた後の恒久IDにせず、場所のrootの同一性には宣言Spanを使う。codegenへ渡す識別子使用位置にも解決済みの由来を記録し、同名の局所変数のshadowingを区別する。

### 前置の構文と括弧

- 根拠: `src/lexer.rs:150–156`は`&`をBitAnd、`&&`をAndにする。Mutは既存token。`src/parser.rs:904–985`のprefix解析に前置`&`はなく、括弧は中のExpressionをそのまま返す。型の解析は`:1336–1374`で再帰する。
- 決定: 診断可能な`Expression::ReferenceArgument`を加える。prefixの位置のBitAndを受け、Prefixの優先順位で後ろの式を読む。member/index/callはその内側に入り、二項演算は外側になる。`&x.f[i]`は場所全体を包む。
- 呼び出しの直下の実引数だけがこのnodeを受理する。一般の型付け入口はnodeの`&`を診断する。したがって`g((&x))`は受理し、`g((&x) + 1)`はoperand位置の誤りになる。呼び出し専用parserだけでは括弧をまたいだ判定と位置の診断が複雑になるため採らない。
- 型位置のAndは、その型の読取中だけ連続した2つの参照として保持する。内側の診断Spanは元の`&&`全体とする。式のlexer・二項`&`・論理`&&`は変えない。

### 場所の経路と排他性

- 根拠: `assignment_place`は構文上のrootの抽出までで、経路は返さない。`src/semantic/typing.rs:3067–3144`の`place_anchors`は型付け済みの主経路をrootからたどり、必要な配列要素のpointer先型を得る。添字の内部には降りない。
- `src/semantic/typing.rs:34–44`の`eval_integer_const`はinteger literalと単項`-`だけをi128で評価する。括弧は既に消えている。二項の定数畳み込みはしない。
- 決定: root宣言Spanと`Field`/`Index`の列を参照実引数の検査用に記録する。実行用anchorと静的な重なり判定の経路は、同じ主経路の抽出を共有するが別の情報として持つ。
- 重なり判定はrequirementsの用語定義を使う。動的添字で即座に配列全体へ切り上げず、後続の異なるfield・定数添字まで比較する。これにより`a[i].x`/`a[0].y`と`m[i][0]`/`m[0][1]`を受理できる。
- 判定対象はそのcallの直下の参照実引数だけ。後の参照を先の有効な参照と比較し、競合があれば後の位置に1件出す。入れ子のcallと値の実引数を混ぜない。

### 場所のアドレスと順序化

- 根拠: `src/types.rs:283–359`の`ValueCapture`と`EvaluationTempKind`は、値とPlacePointerを既に区別する。ただしOrderedValuesは値captureだけで、const pointerの種別もない。
- `src/semantic/evaluation.rs:390–460`は非配列代入の場所を計画し、`:470–508`は感受的な値operandの最後以外を退避する。Runtimeの添字には`:440`付近でanchorを要求する。
- `src/codegen/sequencing.rs:288–336`の`render_place_access`はanchorごとに元storageへのpointerを作り、`:340–403`のrooted projectionでfield/indexへ進む。値のread経路に戻さない。`:406–460`のOrderedValues描画は子を完成させ、後続のtailでtempへ置換する。
- 決定: ReferencePlace計画は主経路のanchorを持つ。OrderedValuesのcaptureをValue/ReferenceAddressの和にし、先行する参照実引数は最終場所のアドレスを退避する。`g(&mut a[i()], j())`で値を退避すると元の要素を更新できない。pointerを退避すれば、先の添字評価・検査を`j()`より前に完了できる。
- Shared用のanchorとアドレスtempは`const T *`、Mutable用は`T *`。既存PlacePointerはmutableのまま残し、ReadOnlyPlacePointerを追加する。
- Runtimeの各段をroot→leafで検査・anchor化する。最終アドレスの捕捉と中間anchorは用途の異なるkeyを使う。値のread用ReadAccessと同じ主経路を二重消費しない。

### 局所値の安定性の前提が変わる

- 根拠: `src/semantic/evaluation.rs:103–104`はalias導入時の再検証を明記する。現状Identifierは`:328–333`でstable、aggregateは`:526`付近で感受的な要素が2個以上のときだけ順序化される。
- `g(x, update(&mut x))`では最初の`x`をコピーしてからupdateを呼ぶ必要がある。比較、float加減乗算、struct/配列literal、str比較にも同じ問題がある。
- 決定: ReferenceArgumentを含む完全式だけ順序化を強める。call・比較・float加減乗算のoperandは最後以外を値またはアドレスとして退避し、aggregateは記述順に構築する。子は通常入口を通し、短絡右辺を外へ持ち上げない。
- `src/codegen.rs:1083–1098`のchecked整数・bitwise・float除算は既に左値をtempへ退避する。その経路を再利用し、二重の退避計画を作らない。
- `src/codegen/sequencing.rs:219–223`のreadはrootが束縛なら元storageをそのまま射影する。感受性を変えるだけでは`a[update(&mut a)]`の配列値が先に固定されない。strictな完全式のreadでは最初のindexへ渡すarray/strの基底値を先に固定する。`a.rows[i()]`ならa.rowsを捕捉し、型とSpanは最初のAccessCandidate.arrayから得る。struct全体のコピーや新しい全式型表を避けられる。参照と代入の場所は元storageのままにする。
- `src/codegen.rs:1248–1276`のstr添字もobject/indexをCの2実引数にするので、同じreadの順序化に含める。既存call-result/aggregate backingがあれば再利用する。
- 根拠となる既存契約: `expression-evaluation-order/requirements.md`の1.1–1.5、2.1–2.2。旧designはstable rootの配列コピーを省くが、参照導入時の再検証を明記する。新しい入力に対してこの最適化の前提を外す。

### Cの宣言・名前・module・defer

- 根拠: `src/codegen.rs:202–250`のC宣言は配列をwrapper型、Strを既存の文字列型にする。`:647–672`でprototypeと定義が同じsignature描画を使う。`:1043`のIdentifierは現在名前だけを描画する。
- `src/cnames.rs:743–844`はtempの型・用途でslotを割り当てる。同じ完全式の別要求は別slot、別完全式は同じ型のslotを再利用する。`:800–801`にreadonly pointer種別を加えればconstを落とさず管理できる。
- 決定: 参照仮引数の使用位置を意味解析から受け取り、Identifierを`(*p)`へ写す。名前の文字列から参照仮引数かどうかを推測しない。通常の束縛名・functionのC名の割当ては変えない。
- `src/reachability.rs:19–98`はbody内のcallのFunctionIdをたどり、used_typesの閉包を取る。`:148–178`の型閉包には参照型を追加する必要がない。参照先Tを既存used_typesへ記録し、新nodeの場所・添字内のcallを`body_expressions`へ含める。
- `src/codegen.rs:719–737`の`render_defer`はCの行を一度描画して保存する。`src/codegen/sequencing.rs:22–48`のPlanLedgerは計画ごとの二重描画とkept計画の未描画を拒否する。新計画も同じ台帳へ記録し、deferは保存済みの行だけを貼る。pointerへの代入は貼られた場所で実行されるので、defer文の時点では場所を捕捉しない。

## Design Decisions

| 決定 | 代わりの案 | 理由・代償 |
|---|---|---|
| signatureの渡し方と値の型を分離する | ResolvedTypeに参照を追加 | 禁止位置へ参照型が流れない。signature・scope・ValidatedProgramに渡し方の情報が必要 |
| ReferenceArgumentをASTに保持する | 実引数専用の構文だけで受理 | 括弧と不正位置を同じnodeで検査できる。Expressionの各walkerへ追加が必要 |
| 宣言Spanを場所のrootにする | 名前文字列、scope内の添字 | shadowingとscope再利用に左右されない |
| 既存の場所射影を参照にも使う | 値readを描画して先頭に`&`を付ける | 値tempのアドレスを渡す誤りと検査の二重描画を防ぐ |
| 参照を含む完全式だけ順序化を強める | 全入力の全readを感受的にする、関数間のalias解析 | 既存Cを保ち、解析の追加を局所に収める。新しい式ではtempや値コピーが増える |
| C pointerのconstをstorage種別に残す | `void *`、castでconstを外す | 不変局所変数の`&x`とconstなfield/配列の参照を正しく渡せる |

共通化するのはrootからの場所の投影と権限検査までとする。第一級参照、一般的なborrow checker、関数間effect解析の基盤は作らない。既存の型解決・anchor・temp割当て・台帳を採用し、外部libraryは導入しない。

## Requirements and Steering Differences

- `OWN-REF`の再受け渡しの例にある`p`は、requirementsの2.2では参照の実引数にならない。`g(p)`はTのコピー、参照の受け渡しは必ず`g(&p)`または`g(&mut p)`とする。
- `OWN-REF`の「実行時に決まる添字は配列全体と重なる」はrequirementsの定義より粗い。後のfield・定数添字で分離できる経路まで拒否しない。
- ownership-reviewの実装順序には外部Cの`T*`対応も書かれているが、requirementsの1.4とbriefは初版で拒否する。外部ABI・NULL・C側prototypeの決定へは進まない。
- 「仮引数は不変」という既存規則と診断は値の仮引数とSharedに残す。Mutableは参照先だけを更新する例外で、pointerの指し直しはない。defer designの参照をNon-Goalとする境界も、本specからの合成として扱う。

## Risks and Validation Follow-up

- readとplaceを混同すると、元の場所でなくコピーが更新される。生成Cの形と元の値の更新を両方検証する。
- constを落とすanchorは不変配列・structでCの警告になる。両C compilerの厳格な警告設定で確認する。
- 完全式の範囲、ReadAccessのroot backing、str比較・添字、短絡、配列代入の既存計画との重複が重点箇所。semanticのcompletenessとcodegenの台帳を両方拡張する。
- 将来のmove型、global変数、pointer保存、外部ABI、lifetime、非復帰の追加は本判断を再検証する契機になる。
- `tests/references/`は新規。既存`tests/defer/`のrunnerと同形で16構成×hosted/freestandingを検証する。今回の調査から実行成功やFEATURE_GOは主張しない。

## Draft Validation

- requirementsの節番号と各Acceptance Criteriaから45個のIDを抽出し、designの対応表の45行と照合した。欠落・余分なIDはなかった。
- 静的な別agentレビューで、readの基底値の型を得る方法を具体化した。最初のAccessCandidate.arrayを使う案を反映し、存在するREADMEの名前とroadmapのpathも確認した。追加の重大な設計欠落は報告されなかった。正式承認とは別の下書きの確認である。
- 日本語lintは`ModuleNotFoundError: No module named 'sudachipy'`で実行できなかった。同じ依存を使う用語分析も未実行。outline抽出は成功し、構成と文面を直接確認した。依存packageの追加や指定外のファイルの書込みは行っていない。

## 担当agentによる変更（Codexの下書きの後）

- 下書きは、参照で局所の読み出しが「安定」でなくなる問題（`g(x, update(&mut x))`）を、参照を含む完全式の評価計画を強める（readの基底値の捕捉、全operandの捕捉）ことで解決していた。担当agentは、これを要件4.6の静的な規則（ある呼び出しの`&mut`の場所と重なる場所を、同じ完全式の中のその呼び出しの実引数の外で使うことを誤りにする）に置き換えた。上の「strictな完全式のread」の記述は採らない。
- 理由: 規則があれば既存の安定性の前提がそのまま成り立ち、評価計画の変更が参照の実引数のアドレスの捕捉に限られる。拒否されるのは、結果が評価の順に左右される書き方だけで、`product.md`の「80%の安全性を簡単に」に合う。`f(&mut a, a[0])`（同じ呼び出しの兄弟の値の実引数）は要件4.4どおり受理する。
