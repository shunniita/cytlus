# Research & Design Decisions

## Summary

- **Feature**: `array-value-semantics`
- **Discovery Scope**: Extension（既存のsemantic analysisとCodegenへの拡張。light discovery）
- **Key Findings**:
  - 要件2が対象とする配列値の位置は、既存semanticが型検査している。`generate_initializer`は配列リテラル以外を素のC式として出すため、`const i32 zs[2] = ys;`等の不正なCが生じる。修正の中心はCodegenのC表現である。
  - 配列をstructで包むC表現（案A）は、コピーと`const`をCの代入・初期化へ写せる。ただしC99の関数結果の寿命と、配列型代入の左辺評価順序は、別途計画に基づいて変換する必要がある。
  - 手書きの候補Cを[validation/](validation/README.md)に保存し、GCC・ClangのC99/C11/C17/C23、O0/O2で再実行できるようにした。これはC表現の検証であり、未実装のCodegenの検証ではない。
  - Cの配列のままコピーする案（案B）も成立しうるが、不変local用の要素列挙、コピー元の事前評価、代入用のコピー処理を別々に設計する必要がある。今回はwrapperで表現を統一する。

## Research Log

初稿にあるscratchpadの`p1`〜`p11`、`repA.c`、`repA2.c`、`repA3.c`、`repB.c`の実測記述は、当時の調査記録として残す。完全な実行ログを本specに保存していないため、今回の検証の合否件数や再現可能な証拠には含めない。再実行可能な資料は`validation/`、実行ログは同READMEが示す`target/test-logs/`以下を正とする。

### 現在の生成経路と不正なCの発生箇所

- **Context**: どの経路が不正なCを出すのかを特定し、変更範囲を決めるため。
- **Sources Consulted**: `src/codegen.rs`、`src/semantic/typing.rs`、`src/semantic.rs`、scratchpadのprobe p1〜p11
- **Findings**:
  - `resolve_value`（typing.rs）は`Unit`だけを拒否し、配列型の値を位置によらず通す。let初期値、配列リテラルの要素、structリテラルのfieldは、semantic上は正しく型検査されている。
  - `generate_initializer`（codegen.rs:612）は`ArrayLiteral`だけを波括弧で出し、ほかは`expression_in(.., AssignmentValue)`で素のC式にする。`const i32 zs[2] = ys;`や`{ ys, ys }`、`.values = ys`はここで生じる。
  - `render_expression`の`ArrayLiteral`の分岐は`unreachable!`になっている。配列リテラルは初期化子の文脈にしか現れない、という前提があるためである。この前提は、D7を撤去して配列型の代入を受理すると成り立たなくなる。
  - 配列型fieldを含むstructのコピー（`const Box b2 = b;`）は、現状でも有効なCである。
  - 値としての`if`、配列同士の`==`、配列parameter、配列returnは、既存の診断が拒否する。式文`ys;`は有効なCになる。
- **Implications**: semanticの受理規則は、D7を除いて変えずに済む。修正の中心はCodegenのC表現にある。

### D7（配列型代入の暫定拒否）

- **Context**: 撤去する範囲と、影響するテストを確定するため。
- **Sources Consulted**: `src/semantic/typing.rs:2054-2083`、`src/semantic.rs:3337-3400`
- **Findings**:
  - D7は`check_place_update`の先頭にあり、`ResolvedType::Array`なら`array assignment is unsupported`を報告して可変性の検査を飛ばす。
  - 対応するテストは3件ある。可変・不変の直接代入、fieldと行への代入、長さ不一致との同時報告である。
- **Implications**: 撤去後、受理へ変わるのは「可変で、型も一致する」ケースだけである。不変bindingをrootとする代入は、可変性の診断で拒否される。長さ不一致は型不一致の診断1件だけになる。3件のテストはこの形へ書き換える。

### C表現の実測

- **Context**: 要件5.1（C99以降でコンパイルできる）と5.2・5.3（不変localの変更不能宣言）を同時に満たす表現を、実際に生成したCで確かめるため。
- **Sources Consulted**: scratchpadの`repA.c`、`repA2.c`、`repB.c`。gcc 16.2.0（MSYS2）、clang 22.1.8。
- **Findings**:
  - 案A（struct wrapper）では、次の形がすべて警告なしに通り、期待値どおりに実行された。
    - `const W zs = ys;`
    - `const W v = make().values;`（実行はできたが、C99の寿命制約については後述の「評価順序とCの規定」を参照）
    - `const W2 m = { { ys, zs } };`
    - `const W row = m.items[0];`
    - `(Box){ .values = ys }`
    - 入替え`xs = (W){ { xs.items[1], xs.items[0] } };`
    - 自己代入`mm.items[0] = mm.items[0];`
    - 左辺の場所を先に評価する`(t = &mm.items[idx(1)], *t = val())`
    - 入れ子リテラル`{ { { { 1, 2 } }, { { 3, 4 } } } }`
    - 要素型がstructの配列
    - 配列を値として受け取り、値として返す関数
  - 案B（Cの配列のまま）でも、`memcpy`、compound literal、要素を列挙する初期化子で同じ結果を得られた。ただし次の条件が付く。
    - `memcpy`を選ぶ実装では`<string.h>`が要る。専用の要素コピー処理ならヘッダ追加は避けられる。
    - 不変localは要素を列挙して初期化するしかない。
    - `make().values`には名前付きの一時struct変数が要る。
- **Implications**: どちらの案もコンパイラ上は成立する。選択は、評価順序・名前安全性・生成Cの量・後続specとの整合で決める（Design Decisions参照）。

### 評価順序とCの規定

- **Context**: 要件4.1〜4.4を、Cの規定に照らして満たせるか確認するため。
- **Sources Consulted**: C99 N1256 §6.5.16.1、§6.5.2.5、§6.5.2.2p5。C11 N1570 §6.7.9p23、§6.5.16.1p3、§6.2.4p8。steering `tech.md`の`EO-POLICY`と`EO-ASSIGN-ORDER`。
- **Findings**:
  - C11 §6.7.9p23では、初期化子リストの要素の評価は互いに不定順（indeterminately sequenced）である。リスト内で一時変数を設定してから参照する書き方は、順序が保証されない。
  - 単純代入の左右のオペランドの評価は、互いに順序付けられない（unsequenced）。左辺の場所を先に評価するには、コンマ演算子で順序点を置く必要がある。
  - struct代入で、格納する値が格納先と重なる場合、重なりが完全一致で型が適合していれば定義された動作になる（§6.5.16.1p3）。compound literalは独立したオブジェクトである。
  - 関数呼出しの結果が持つ配列memberを読み、次の順序点より後にアクセスすると、C99では未定義動作になる（§6.5.2.2p5）。C11は一時オブジェクトの寿命（§6.2.4p8）でこれを改めた。当初は「struct wrapperならmemberの型がstructなので、この問題は生じない」と判断したが、誤りだった（Codexレビュー P1、2026-09-26）。C99の制約は配列memberに限らず、関数呼出しの結果へのアクセス全般にかかる（WG14 N1253）。`make().grid[index()]`の`index()`の呼出しや、隣の部分式の呼出しが、結果の生成とアクセスの間に入りうる。
- **Implications**: 案Aでは、要件4.1を代入そのものの意味で満たせる。4.2は、順序を観測できる添字ごとに、コンマ演算子とポインタの一時変数で確定する。関数呼出しの結果へのアクセスは、表現によらず一時変数で受ける必要がある（Design Decisions参照）。

### 名前安全性と出力順

- **Context**: 新しく導入するCの識別子と型定義の出力順が、承認済みspecの契約に触れるかを確認するため。
- **Sources Consulted**: `c-target-name-safety` requirements 5.9、design.md 67・421・427・450行目。`src/cnames.rs`、`src/struct_graph.rs`、`src/codegen.rs:309-310`。
- **Findings**:
  - コンパイラ導入識別子は`cyan_`で始まり、`NameRegistry`から割り当てる。種類を追加すると、同specのRevalidation Trigger（割当て順の変化）に該当する。
  - 取り込むヘッダはプログラムの内容によらず固定である（codegen.rs:309）。ヘッダを追加すると、全プログラムで予約名の集合が変わる。
  - `struct_graph::contained_struct_id`は配列層を剥がしてstructを探す。struct同士の出力順は、配列fieldを通した包含も既に考慮している。
  - `c-target-fidelity`の承認済み文書は、配列宣言`T x[N]`の出力形を固定していない。
- **Implications**: 案Aは、wrapper型名とmember名を`cyan_`始まりでregistryから割り当てれば、ヘッダを変えずに済む。案Bはヘッダの追加（`<string.h>`）か型ごとのコピー関数が要る。

## Architecture Pattern Evaluation

| Option | Description | Strengths | Risks / Limitations | Notes |
|--------|-------------|-----------|---------------------|-------|
| A. struct wrapper | すべての固定長配列型を`typedef struct { T cyan_items[N]; } W;`として出す | Cの代入・初期化・`const`がそのまま使える。後続の配列parameter・returnも値渡しで表せる。関数呼出しの結果は、案Bと同じく一時変数で受ける必要がある | 配列を含む既存の生成Cがすべて変わる。添字が`.cyan_items[i]`になり読みにくい。型定義の出力順をstruct以外にも広げる必要がある | 採用 |
| B. Cの配列＋コピーの変換 | 宣言は`T x[N]`のまま、コピーを`memcpy`または専用コピー処理、要素の列挙に変換する | 生成Cの見た目が現状に近い | コピー元の事前評価と要素列挙を組み合わせる必要がある。不変localの初期化用Cが配列長に比例して増える。`memcpy`なら追加ヘッダの予約名も扱う必要がある | 不採用 |
| C. 型の読み替え（`*(W*)&xs`） | 配列はそのまま、コピー時だけstruct型として読む | 変更が小さい | strict aliasingに違反し、未定義動作になる | 不採用 |

## Design Decisions

### Decision: 固定長配列はstruct wrapperで表す

- **Context**: 要件2・4・5を、C99以降の標準Cだけで満たす必要がある。不変localの`const`を保ったまま、配列リテラル以外の配列値で初期化しなければならない。
- **Alternatives Considered**:
  1. 案A: struct wrapper
  2. 案B: Cの配列のまま、コピーを変換する
- **Selected Approach**: 案A。Cyanの固定長配列型は、層ごとに1つのstruct wrapperになる。`[[i32; 3]; 2]`は、`cyan_items[3]`を持つ`[i32; 3]`のwrapperと、それを`cyan_items[2]`として持つ外側のwrapperになる。
- **Rationale**: 案Aは初期化と代入で同じ値表現を使い、既存のstruct処理へ統合できる。案Bでは初期化子の要素間に順序を仮定できないため、コピー元を一度だけ確定する処理を要素列挙から分け、代入には別のコピー処理が必要になる。`memcpy`を選ぶ場合には、固定ヘッダ方針の下で`<string.h>`の予約名を扱う必要もある。案Bを不可能と判断したのではなく、今回の境界では案Aの責務と検証対象が少ないため選んだ。
- **Trade-offs**: 配列を含む既存の生成Cは、すべて字面が変わる。要件6.1・6.2が固定するのは受理結果と実行結果だけで、C の字面は固定していない。
- **Follow-up**: snapshot 7件とCodegenのunit test fixtureを再生成し、目視で確認する。

### Decision: 配列型の代入だけを順序付ける

- **Context**: 要件4.2（左辺の場所を先に評価）。steeringは「一時変数は順序を観測できる箇所にだけ置く」と定めている。
- **Alternatives Considered**:
  1. 添字を含むすべての配列型代入で、ポインタの一時変数を使う
  2. 添字の式が整数リテラルか識別子でない場合だけ、ポインタの一時変数を使う
  3. 添字ごとに整数の一時変数を使う
- **Selected Approach**: 2と、ポインタの一時変数を採る。整数リテラルでも識別子でもない添字を持つ添字アクセスごとに、root側から順にポインタの一時変数へ確定する（anchor）。後のanchorは、前のanchorを`(*t)`として参照する。最後に右辺を評価して書き込む。
- **Rationale**: Cyanには参照もaliasもなく、関数は呼出し側のlocalを変えられない。そのため、識別子と整数リテラルの添字は、右辺の評価に影響されない。逆に、呼出しや検査付き算術を含む添字は、trapや停止の順序を観測できる。
- **Revision（2026-09-26、Codexレビュー P2）**: 当初は、代入先全体を1つのポインタで受ける`(t = &place, *t = value)`とした。この形は代入先全体を右辺より先に評価するが、`m[f()][g()]`の`f()`と`g()`の前後を保証しない（C99 §6.5）。そこで、添字アクセスごとのanchorへ改めた。repA3.cで、gcc・clangのC99で`f`、`g`、右辺の順に評価されることを確かめた。
- **Trade-offs**: 一時変数の宣言に、ポインタという新しい種類が加わる。順序付けの要る添字の数だけ一時変数が増える。
- **Follow-up**: E2Eで、代入先の添字がtrapして右辺が停止しないケースと、外側の添字がtrapして内側の添字が停止しないケースが、どちらもtrapで終わることを確かめる。

### Decision: 関数呼出しの結果を起点とするアクセス列は一時変数で受ける

- **Context**: C99 §6.5.2.2p5は、関数呼出しの結果に次の順序点より後でアクセスすることを未定義動作とする。`make().grid[index()]`では、`index()`の呼出しの前に順序点がある。`make().x + g()`でも、処理系は`g()`の呼出しを`make()`とmemberの読み取りの間に置ける。要素がwrapperでもこの制約は変わらない（WG14 N1253）。C11 §6.2.4p8は、配列memberを含むstructの一時オブジェクトの寿命を完全式の終わりまで延ばしたが、本specの下限はC99である。
- **Alternatives Considered**:
  1. 添字に順序点が入りうる場合だけ一時変数で受ける
  2. 要素の型によらず、呼出しの結果を起点とするアクセス列をすべて一時変数で受ける
- **Selected Approach**: 2。`(t = call, t.field…)`として出す。
- **Rationale**: 1は、隣の部分式の呼出しが間に入る場合（`make().x + g()`）を防げない。2なら、呼出しの結果そのものへのアクセスが生成Cから消える。テストでは直接アクセスの除去だけでなく、呼出しの一回評価、設定位置、添字や引数にある別の計画との合成も確認する。
- **Trade-offs**: 配列を含まないプログラムの生成Cにも影響する（`make().x`）。既存のcorpusには該当する形がない（2026-09-26確認）。
- **Storage**: 一時変数の宣言だけを関数先頭に置き、設定は元の式内に置く。これで短絡・ループ・再帰の意味を維持できる。当初は呼出し位置ごとに別の変数としていたが、call siteの数だけ領域が積み上がるため、完全式をまたいで共有する方式へ改めた（次のDecision）。
- **Follow-up**: 実行結果ではこの違反を検出できないので、unit testで生成Cの形を確かめる。

### Decision: 型定義の出力順をstructと配列wrapperの合併にする

- **Context**: wrapperの要素がstruct Sならwrapperの前にSが、structのfieldがwrapperならstructの前にwrapperが要る。
- **Selected Approach**: `struct_graph`が決めたstructの順序を保ったまま、各structの直前に、そのfieldが必要とするwrapperを内側の層から挿入する。localの宣言にだけ現れる配列型は、すべてのstructの後に出す。
- **Rationale**: 循環の検査とstruct同士の順序は、既存の`struct_graph`がそのまま正しい。wrapperは循環を作らないので、合併は挿入で決まる。
- **Trade-offs**: `struct_emission_order`はstructだけの順序なので、生成側は`type_definitions`へ移し、古い公開経路は削除する。

### Decision: 計画は主経路単位で記録し、添字・引数では合成する

- **Context**: 代入先のrootがbindingでも、`m[pick().i] = make().values`のように添字内部に呼出し結果が現れる。2つの計画表を排他的とする初稿の不変条件は成立しない。
- **Selected Approach**: PlaceAnchorはbindingから代入先までの主経路だけを対象とする。CallResultはbaseのexact spanの計画を外側のアクセスへ昇格させ、添字内部の別の計画を残す。Codegenでは局所的な`Span → CExpr`置き換えを渡し、現在の計画ノードだけ再判定を迂回する。子ノードの変換は維持する。
- **Integration**: anchorの型は、rootの解決済み型からschemaのfield型・配列要素型を順に読む。ScopeStackに読み取り専用accessorを1つ追加する。添字式の再型付けや全式の型表は不要である。
- **Validation**: `m[pick().i] = make().grid[other().i]`、`make(pick().i).values`、算術の計画との混在、shadowing、置き換えのscope、一回評価を独立した期待spanと生成形で検証する。

### 再現可能な設計検証（2026-09-26）

- **資料**: [validation/README.md](validation/README.md)、同ディレクトリのC fixtureとPython標準ライブラリだけのrunner。候補Cを手書きしており、Cyanコンパイラの出力ではない。
- **条件**: GCC 16.2.0、Clang 22.1.8、C99/C11/C17/C23、O0/O2。`-pedantic-errors -Wall -Wextra -Werror`。コピー独立性、自己代入、入替え、計画の合成、一回評価、短絡、ループ、再帰、順序を反転した対照、const書込み拒否を確認する。
- **結果**: 正のコンパイル48件、実行80件、const拒否48件、入力安定性1件の177件が成功。C99の寿命は実行成功だけでは保証できないため、名前付きstruct一時変数へ受けてからアクセスする生成形とWG14 N1253を併せて根拠とする。
- **資源測定**: 4096個の`int`とscalar fieldを持つstructを外部関数から受け、scalarだけを読む1か所／2か所の呼出しを`-fstack-usage -c`で比較した。16条件すべてで静的frameの報告を取得した。C規格の保証やプログラム全体の最大stackではなく、閾値による合否判定は行わない。

| 処理系 | 最適化 | 1 call site | 2 call sites |
|---|---|---:|---:|
| GCC 16.2.0 | O0 / O2 | 16,448 B | 32,848 B |
| Clang 22.1.8 | O0 | 32,808 B | 65,592 B |
| Clang 22.1.8 | O2 | 16,424 B | 16,440 B |

このfixtureでは4つのC標準モードで値が一致した。処理系と最適化で差が大きく、最適化で一時領域が消えることを設計の前提にはできない。完全ログは`target/test-logs/array-value-design-20260926T132652305438Z/summary.json`に保存した。ログの入力hashはその実行時点の文書に対応する。最終版の検証記録は[review.md](review.md)に記載する。

### 一時領域の比較（2026-09-26）

- **Context**: 呼出し結果の一時変数を呼出し位置ごとに作ると、4096要素のstructを読む関数でスタック使用量が大きく増える、とCodexが指摘した。戻り値の受け渡し領域（一時変数がなくても処理系が確保する）と、本specが上乗せする領域を分けて比べる必要がある。
- **Sources Consulted**: `validation/stack_strategies.c`。GCC 16.2.0、Clang 22.1.8、`-std=c99 -pedantic-errors -Wall -Wextra -Werror -fstack-usage -c`。関数単位の静的frameの報告で、実行時の最大stackではない。
- **Findings**（単位はバイト。`Big`は4096個の`int`と1つの`int`を持つstruct、`W`は4096要素のwrapper）:

| 関数 | 内容 | GCC O0 | GCC O2 | Clang O0 | Clang O2 |
|---|---|---:|---:|---:|---:|
| `base3` | 参照形。3つの文で`make().x`を直接読む（C99では安全でない） | 49,248 | 49,248 | 49,208 | 16,440 |
| `top3` | 呼出し位置ごとの一時変数を関数先頭に宣言（旧設計） | 49,248 | 49,248 | 98,376 | 16,440 |
| `shared3` | 1つの一時変数を3つの文で共有 | 32,848 | 16,448 | 65,592 | 16,440 |
| `block3` | 文ごとのブロックに一時変数を宣言 | 16,448 | 16,448 | 98,376 | 16,440 |
| `two_in_one` | 1つの完全式に2つの呼出し結果（2変数が必要） | 32,848 | 32,848 | 65,592 | 16,440 |
| `lit_cl` | 3つの文で配列リテラルをcompound literalとして代入（旧設計） | 65,600 | 8 | 65,576 | 0 |
| `lit_block` | 同上を文ごとのブロックで囲む | 32,832 | 8 | 65,576 | 0 |
| `lit_shared` | 共有の一時変数へ要素ごとに組み立ててから代入 | 32,816 | 8 | 32,808 | 0 |

  - GCCは、戻り値を名前付きの一時変数へ直接書き込む。旧設計でも参照形と同じ使用量だった。
  - Clangの`-O0`は、戻り値の受け渡し領域と一時変数を別々に確保する。旧設計で使用量が倍になった。
  - 文ごとのブロックは、GCCには効くがClangの`-O0`には効かない。`let`文はブロックで囲めない（宣言した名前を後続の文で使う）ので、全文には適用できない。
  - 共有の一時変数は、どの処理系・最適化でも、一時変数の個数を文の数に比例させない。Clangの`-O0`での上乗せは、参照形に対して一時変数1つ分になる。
  - compound literalは、`-O0`では代入文の数だけ領域が積み上がる。共有の一時変数へ組み立てる方式は、どの処理系でも2つ分（代入先と一時変数）で一定になる。
- **Implications**: 最適化に頼らずに一時領域の上限を示せるのは、共有方式だけである。

### Decision: 本specが導入する一時変数は完全式をまたいで共有する

- **Context**: 上の比較。配列長の上限を扱う後続specだけでは、コンパイラが上乗せする一時領域を抑えられない。
- **Alternatives Considered**:
  1. 呼出し位置ごとの変数を関数先頭に宣言する（旧設計）
  2. 文ごとのブロックに宣言し、処理系の領域再利用に任せる
  3. 完全式のアクセス列が値全体である場合（`let v = make().values;`）だけ、一時変数を省く
  4. 関数ごとに、種類と完全式内の出現順の組でslotを作り、完全式をまたいで共有する
- **Selected Approach**: 4。配列リテラル代入も、compound literalをやめて共有slotへ要素ごとに組み立てる。
- **Rationale**:
  - 4だけが、一時変数の個数を生成Cの構造で上から抑える。値は完全式の中で読み終えるので、完全式の終わり（順序点）を越えて共有しても値を壊さない。同じ完全式の中では、出現順ごとに別の変数を使う。
  - 2は処理系依存で、`let`に使えない。
  - 3はClangの`-O0`でslot 1つ分を減らせるだけである。そのうえ、C99の寿命制約に触れない条件を完全式ごとに判定する必要がある。
- **Trade-offs**:
  - Clangの`-O0`では、戻り値の受け渡し領域とは別に、slotの数だけ領域が残る。
  - 配列リテラル代入の要素が左から順に評価されるようになる。これは要件6.4の範囲外の事実で、新しい約束にはしない。
- **Follow-up**: 実装後、Cyanの生成Cで同じ比較を行う（design.md Testing Strategy）。

## Risks & Mitigations

- **生成Cの全面的な字面の変化** — 要件6.1・6.2の範囲内。snapshot・unit fixtureを一度に再生成し、差分がwrapper導入によるものだけであることを目視で確かめる。
- **配列リテラル代入の一時領域** — compound literalをやめ、共有slotへ組み立てる。上乗せはslotの数で決まり、代入文の数に比例しない。場所から場所へのコピーには一時領域が要らない。
- **呼出し結果の一時領域** — memberを読むだけでも戻り値struct全体を保持する。共有slotにより、個数は完全式あたりの同時使用数で決まる。戻り値の受け渡し領域は処理系が別に確保しうるので、プログラム全体のメモリ上限は保証しない。測定値は配列長上限の将来検討へ渡す。
- **wrapperのpadding** — Cは`struct { T a[N]; }`の末尾paddingを禁じていない。Cyanに`sizeof`やC ABIの公開はないので、利用者からは観測できない。C ABIの公開を扱う将来のspecのRevalidation Triggerとする。
- **名前の割当て順** — 新旧の一時変数は従来のtempフェーズでspan順に割り当て、wrapper型名と共有member名は既存の割当ての後に追加する。新しい計画を含む入力ではtemp番号が変わりうる。安全性と決定性を検証し、番号の保存を言語の互換性と混同しない。

## References

- [C99 draft N1256](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf) — §6.5.2.2p5（関数結果へのアクセス）、§6.5.2.5（compound literal）、§6.5.16.1（単純代入）
- [WG14 N1253](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1253.htm) — 関数呼出しの結果の寿命。配列memberに限らない問題であること
- [C11 draft N1570](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1570.pdf) — §6.2.4p8（一時オブジェクトの寿命）、§6.7.9p23（初期化子の評価順序）
- `.kiro/steering/tech.md` — `EO-POLICY`、`EO-ASSIGN-ORDER`
- `.kiro/specs/c-target-name-safety/design.md` — コンパイラ導入識別子の割当て規則
