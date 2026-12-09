# コンパイル時評価は元ASTと型検査を保って追加する

## Summary

- Feature: compile-time-functions。
- Discovery Scope: 既存コンパイラのExtension。外部依存を増やさないため、統合箇所に絞ったlight discoveryを実施した。
- 対象コード: `f44f5957ec1698e727d45e67425d2e9853f0d0ca`。
- 対象要件: LF・UTF-8のSHA-256 `8730aa4341c7b69c7439868837af7332dc7d8e4c4c56a277e41572c40005772a`。requirementsは仮承認。設計は独立レビュー前で、実装は行っていない。
- 定数初期値と配列長は同じ評価器を使える。型付き定数値の使用と通常const fnの呼び出しは、それぞれ既存の式生成と関数生成へ接続する。
- 配列長の評価は型解決前に必要。ASTのソース書換えや、通常本体の解析後だけで行う評価は適さない。

## Research Log

### 調査方法と使用した指示

`kiro-spec-design` のdesign-principles、design-discovery-light、design-synthesis、design-review-gateと、design/researchテンプレートを参照した。文書作成はwritingの曖昧さ・過剰な補足を避ける指示に従う。日本語の点検にはnatural-japaneseを用いる。codebase-memoryスキルのVerify相当で構造を検索し、実ソースで補完した。

親から提供された索引projectは `C-Users-local-user-Documents-GitFiles-newlang_to_C-target-wt-extern-scalar-references`。index_statusはready、世代は2026-11-28T15:19:45Z。対象worktreeとは異なり、確認したpathのcheck_index_coverageはno_recorded_issueかつmetadata_changedだった。索引の完全性は主張せず、ここで結論に用いるソース範囲を対象worktreeで読んだ。

### 両コンパイル経路は検証処理で合流する

Sources: `src/lib.rs:70-104,110-170`、`src/validated.rs:29-40,606-668`、`src/main.rs:99`。

単一ファイルとmodule用APIはanalyze_programへ合流し、CLIはcompile_programを使う。ValidatedProgramはProgramと関数を借用する。内部で一時Programを作って解析し、その参照を返す設計は寿命が成立しない。元ProgramとFunctionIdを保ち、型・値の側表を渡す構成を選ぶ。

### 配列長はliteral互換と式を分ける必要がある

Sources: `src/parser.rs:2234-2251,2387-2407`、`src/types.rs:17-51,120-131`、`src/ast.rs:444-505`。

現在の配列長はIntegerMagnitudeとSpanだけを保持する。parserはi64上限を検査するが接尾辞の型は調べない。したがって `[u8; 300u8]` を長さ300として受理する。新しい式として通常の型検査へ渡すとu8範囲超過となるため、literalを区別する必要がある。

TypeSyntaxはEq、ArrayLengthSyntaxはCopyだが、Expressionはf64を含みPartialEqだけである。Expressionそのものをtypesへ埋め込まず、長さ構文はSpanを保持し、Programの表へ実Expressionを保存する。SpanはEq/Hashを持つ一方Ordを持たないため、BTreeMapのkeyは `(span.start, span.end)` とする。この方法なら既存parserと型推論を再利用でき、typesからastへの依存も不要となる。

### モジュールは名前の書換えを必要としない

Sources: `src/modules.rs:393-397,471-511`、`src/source_map.rs:27-35,50-63`、`src/semantic.rs:1919-1928,1981-1989`、`src/semantic/typing.rs:3380-3416`。

Loaderはbase付きLexerで元Spanを作り、宣言とimportへModuleIdを付けてマージする。新定数も同じ方法で結合し、配列長式表はSpanで結合できる。名前解決のkeyはmoduleと名前とし、pubの検査は修飾参照の境界で行う。公開const fn内部の非公開helperは定義元moduleで解決する。

### 型を値より先に確定できる

Sources: `src/semantic.rs:963-1024,2170-2179`、`src/semantic/typing.rs:571-620,1454-1484,1619-1633,1989-2039`。

通常経路は宣言収集と型解決を本体検査より先に行う。今回の定数とconst fnは明示scalar型だけなので、値や配列長を評価せず署名を用意できる。その署名と定数の宣言型で既存TypingContextを構成し、type_expressionとfinalizeを再利用する。

保留された整数式は外側の期待型や既知のoperand型を受け取る。期待型がない場合はi32へ確定する。この処理をCTFE専用に再実装すると、前方参照・複合式・let-inの推論がずれるため採用しない。

type_expressionはKnown型をBodyTableへ記録するため、空の表を渡すだけでは呼び出せない。TypingContextの記録先を実BodyIdとConstRootで区別し、型・直接callの記録をmethodに集約する設計とする。これにより、定数初期値へ架空のruntime本体を割り当てずに既存推論を再利用できる。

signature_of_inは元FunctionIdを署名Vecの添字に使うため、facadeのVecは元の全関数・externに対応する長さを持たせる。const fn以外のslotは名前索引から公開しないUnknown署名とし、元IDを保持する。新しい構文情報はProgram.const_syntaxのSomeにだけ保存し、NoneならprepareはO(1)で空の情報を返す。旧プログラムの全関数をCTFEの有無のために走査しない。

### 静的ゼロ除算と到達時失敗は別である

Sources: `src/semantic/typing.rs:29-45,2304-2328`、`src/semantic.rs:8099-8106`。親の既存CLI証拠: `target/ctfe-design/runtime-numerics-cy6prw5g/results.json`。

既存eval_integer_constはリテラルと単項負号だけを扱う。静的に除数が0なら、未選択枝でも型検査が診断する。一方、通常の整数超過式は型検査で拒否せず、実行時に検査する。既存helperの対象を広げると古い式の診断が変わる。

親のresults.jsonを読んだ。static_zeroとtype_mismatch、const_spellingはCLI終了1、dynamic_zero_unused・short_circuit・signed_division・unsigned_maxはCLI終了0でGCC/Clangの終了値6だった。親の説明ではC99 O2。これは既存挙動の証拠で、CTFE実装が通過した証拠ではない。CTFEの新しい評価器だけが、必須文脈の到達した演算に対して追加の値域・ゼロ検査を行う。

### genericと本体所有者への接続

Sources: `src/semantic/generic_types.rs:515-538`、`src/semantic/generic_types/functions.rs:100-170`、`src/semantic/generic_types/instances.rs:38-98`、`src/semantic/generic_types/instances/validation.rs:46-74`、`src/types.rs:730-763`。

配列長には通常resolve_type以外にTypeDeclarations::bindの処理もある。両方へ同じ長さ表を渡す。generic要素型Tとは独立に長さを評価し、具体化後の既存サイズ検査を利用する。SourceTypeUsesは元Spanと具体化別FunctionIdを保持するので、CTFEのために関数やSpanを複製・再採番しない。使用定数値はSemanticModelの本体ごとに記録する。

### runtime localのshadowは型位置にも適用する

Sources: `src/semantic/typing.rs:1760-1794`、`src/semantic.rs:3970-4001`、`src/semantic/scopes.rs:261-299`、`src/semantic/generic_types/uses.rs:85-107`。

通常のlocal注釈は新束縛を宣言した後に解決される。したがって配列長だけglobal名へ短絡すると、同名の仮引数やInitializing localを誤って無視する。専用の型位置collectorがlexicalなruntime名の集合を保存し、長さ式では依存を拒否する。通常の値参照はlocalがあるかを先に検査してからglobal定数へ解決し、定数をcapture用localとして扱わない。

### Cの数値出力とサイズ検査は既存経路を使う

Sources: `src/codegen.rs:181-187,1713-1722`、`src/semantic/typing.rs:346-364`、`src/semantic.rs:1326-1363`。

i64最小はINT64_MIN、広いu64はUINT64_Cで出力する既存契約がある。定数値の出力もこの分類を共用し、値の宣言型のcastを追加する。配列長は数値にした後で既存ResolvedTypeへ渡す。要素型のサイズとpaddingをCTFE独自に計算しない。

評価IRでも、既存型検査が負号付きリテラルとした式は一つの負値literalにする必要がある。i64最小値の大きさ2^63を正のi64の子nodeとして作ると、正しい最小値を評価前に拒否してしまう。

### 複雑度の確認

`cccc --no-cache src/parser.rs src/semantic.rs src/semantic/generic_types.rs src/semantic/typing.rs src/modules.rs` は終了0。file_count=5、function_count=1269、parse_error_count=0。認知/循環複雑度はparse_program 15/16、parse_type_syntax_context 27/16、collect_globals 14/9、analyze_pipeline 9/8、resolve_type 38/24、generic bind 20/15、resolve_qualified_callee 8/7だった。評価器本体はこれらへ埋め込まず専用moduleへ置く。

`git diff --quiet f44f595 -- src` は終了0。ソースを変更せずに調査した。新機能の実装・テストは行っていない。

## Architecture Pattern Evaluation

| Option | Description | Strengths | Risks / Limitations | Notes |
|---|---|---|---|---|
| ソース置換 | constや長さ式を文字列で置換 | 単一ファイルの試作は短い | Span、module、shadow、診断、型が失われる | 不採用 |
| AST全体の正規化 | literalへ置換したProgramを生成 | 後段を流用しやすい | 借用寿命、本体所有者、接尾辞・宣言型の維持が必要 | 不採用 |
| 独自scalar型推論 | CTFE文法だけで型を決める | 小さく開始できる | 保留整数式やlet-inの推論が二重化する | 不採用 |
| 元ASTと型・値表 | 既存型検査、型付きIR、結果表を接続 | 所有者・位置・通常挙動を保持 | 両generic経路への明示的な受渡しが必要 | 選択 |

## Design Decisions

### Decision: 必須文脈だけを共通評価器へ渡す

初期値と配列長は同じ純粋なscalar計算であり、長さの結果制約だけが異なる。新しい評価器を作る一方、型推論・C整数定数・サイズ検査は既存処理を採用する。通常callを評価対象に含めず、runtimeの検査を維持する。CTFE専用の算術計画をruntimeのhelperや到達可能性へ混ぜない。

### Decision: 表のkeyには元Spanを使う

ModuleIdとsource baseが既に存在するため、名前のmangleや新しい式IDのmodule間再採番を加えない。Programの配列長式表をASTの所有者とし、ArrayLengthSyntaxはそのkeyだけを保持する。flat IRは評価用に所有し、元のruntime関数は変更しない。

### Decision: 深さと計算量は明示的に制限する

依存グラフの循環検査だけでは、大きな非循環計算を止められない。グラフと評価を明示的スタックにし、frame・根のstep・全体step・静的node数を制限する。深い式は新文脈のparserで制限する。具体的上限はdesignドラフトのConstEvaluator節で固定し、境界をテスト可能にする。定数値cacheだけを保持し、引数別関数cacheは作らない。

## Risks & Mitigations

- facadeが完全な意味解析器の複製になる危険がある。scalar署名を与えて既存type_expression/finalizeを呼ぶ範囲に限定し、型推論と演算受理規則を移植しない。
- genericの型使用やliteral本体で長さが未収集になる危険がある。全型位置のcollectorと列挙試験を用意し、missing resultを0へ補完しない。
- 深い依存でRust stackがあふれる危険がある。依存解決・VMを非再帰にし、parser・型検査前の高さ制限を合わせる。
- 定数参照をlocalとして登録するとcaptureやborrowが生じる。global定数を値として解決し、ConstantUseへだけ記録する。
- 定義時とgeneric再検査の診断が重複する危険がある。同じ元Spanと規則keyを保ち、CTFE準備の診断は共通入口で一度合流する。

## References

- [要件](requirements.md) — 仮承認対象の17項目。
- [利用例と開始版の観測](brief.md) — 親が保存した開始版の測定。
- [技術指針](../../steering/tech.md) — 整数・型・生成C・検証の既存契約。
- [構造指針](../../steering/structure.md) — 意味解析と生成器の境界。
- 詳細な実ソースはResearch Logのrepo相対pathと行を参照する。新しい外部技術を採用しないため、外部Web調査は実施していない。

文書の機械点検では17項目の対応表と参照先を確認した。natural-japaneseのlintはuvのcacheへのアクセス拒否で終了2、通常Pythonもsudachipy未導入で終了1だったため、manual-checklistで見出し・具体例・語句を点検した。自動lintの成功として扱わない。独立設計レビューは親が実施する。
