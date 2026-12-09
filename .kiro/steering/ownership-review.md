# 所有権・defer・参照 審議メモ

## 状態

- 判断状態: **仮決定**（利用者は未承認）。すべてのゲートは、実装specを作る前に利用者の確認を受けることが望ましい
- 経緯: 2026-11-09 JST、利用者は`/goal`で「現状を確認して、次の仕事にとりかかってください。承認はいつもの仮承認で後回しで。とにかく前に進めてください。」と指示し、続けて「codexとgeminiも使ってね」と伝えた。担当agentは、`array-bounds-checks`のローカルFEATURE_GOの後、`product.md`のPhase 4の最初の項目「所有権セマンティクスの設計文書を先行作成」を次の仕事に選び、本メモを作った。この選定と各ゲートの案は利用者の個別指示ではない
- レビュー: 初版をCodexとGeminiが読み取り専用でレビューした。必ず消費する規則（線形型）が`product.md`の方針に反する、move型の配列を消費し終える手段がない、読み取り参照と同じ値のmoveを1つの呼び出しへ渡せる、などの指摘を受けて推奨を改めた。改訂版のCodexの再レビューは、前回の指摘の解消を確認し、P2の2件（複数のdeferがあるときのmove禁止を外す時点、参照の仮引数から`&mut`を作る条件）を指摘した。この2件も直した
- 現行の正本: `tech.md`のMemory Management・Safety Features・Open Design Questions。本メモは比較と仮決定の記録で、実装や承認を意味しない
- 構文の例は説明のためのもので、拘束しない。構文は各実装specで決める

## 決めること

`tech.md`のOpen Design Questionsが「Phase 4の実装前」と「defer実装前」に決めるとした3点と、それに答えるための前提1点。

1. どの型の値がmoveされるか（所有の対象）
2. move後の変数を使った場合を、compile時の誤り・実行時の検査・未規定のどれにするか
3. 参照の生存期間を追跡しないか、限定的に追跡するか
4. deferの実行の規則（scope、評価の時点、順序、脱出の種類）と、deferとmoveの競合

`Option`/`Result`、`errdefer`、allocatorのAPI、所有する文字列、slice、unsafe blockは、本メモの決定を前提にする後続の話題で、ここでは決めない。

## 確認できた事実

### Cytlusの方針と現状

- `product.md`の原則: Rustより学習が易しいこと、「完全な安全性を難しく」より「80%の安全性を簡単に」、初心者が1週間で理解できること。Rust並みの厳格さの完全なメモリ安全性は非目標
- `tech.md`の方針: GCなしの手動管理、軽量な所有権（moveあり、borrow checkerなし、Rustより単純）、参照は読み取り専用と可変の2種、Zig風の明示的なallocator、NULLの代わりにOption、生のC操作はunsafe block
- 値はすべてコピーで受け渡す。整数・bool・`f32`/`f64`・struct・固定長配列は代入・実引数・戻り値で独立したコピーになる（`array-value-semantics`、`array-parameter-semantics`）。`str`は静的な文字列リテラルを指す不変のテキストで、何も所有しない。structのfieldに非公開の指定はない
- 束縛は`let`が不変、`let mut`が可変で、fieldと要素への代入もrootの束縛に`mut`を要求する。仮引数は不変（roadmapのMutability Policy）
- pointer・参照・heap・allocatorはない。外部Cとは固定幅整数・bool・`#[repr(C)]` structを値で受け渡すだけ。参照渡しは`array-parameter-semantics`が「将来の参照specで明示構文として導入する」とし、roadmapは「pointer/参照の安全境界」を後続specに分けている
- 意味解析が持つ初期化の状態は、`let`の初期値を解析している最中かどうか（`src/semantic/scopes.rs`の`Initializing`）だけで、制御flowに沿った確定代入の解析はない。move後の使用を静的に検査するには、この解析を新しく作る必要がある
- 関数の中の制御の脱出は、blockの終わり、`return`、`break`・`continue`（ループ内）、検査の失敗による停止、外部Cの関数から戻らないこと（終了・異常停止・非終了、`docs/LANGUAGE_SPEC.md`の外部C関数の呼び出し）。停止は巻き戻しをしない。hostedは`abort`、`--freestanding`は`cytlus_trap_handler`を1回呼んで止まり続ける

### 他の言語

一次資料を担当agentが読んで確かめたものに「確認」、Geminiの調査（job `research-mw843iam-72c78d94`）やCodexのレビューの読み取りだけのものに「未確認」と付ける。

- **Go**（確認、[Defer statements](https://go.dev/ref/spec#Defer_statements)）: `defer`文を実行した時点で関数値と引数を評価して保存し、呼び出しは外側の関数が戻るとき（`return`、本体の終わり、panic中）に、deferした逆順で行う。block単位ではない
- **Zig**（確認、[defer](https://ziglang.org/documentation/master/#defer)・[errdefer](https://ziglang.org/documentation/master/#errdefer)）: deferは式をscopeの終わりで無条件に実行し、複数のdeferは逆順に実行する。実行に到達しなかったdeferは実行されない。defer式の中の`return`は誤り。`errdefer`は関数が誤りを返す経路でだけ実行する。`break`・`continue`での実行は未確認
- **Austral**（確認、[spec](https://austral-lang.org/spec/spec.html)）: 線形型の値は「1回だけ、必ず」使う。外で定義した線形の変数は、`if`の中ではどの枝でも使わないか、各枝でちょうど1回使う。loopの本体には書けない。borrow式はそれを書いた文の外へ出られず、borrow文の本体では借りた元の変数を使えない。参照型は`Free` universeに属し、`loadRead`は参照を返す。参照をrecordへ格納できるかは未確認
- **Swift**（確認、[issue #76388](https://github.com/swiftlang/swift/issues/76388)）: Swift 6.0で、`defer`の中でnoncopyableの値を消費すると「escaping closureに捕捉された値は消費できない」という誤りになると報告されている。2024-09に起票された未解決のbug報告で、言語の規則として定められたものではない。noncopyable型と`consume`は[SE-0390](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0390-noncopyable-structs-and-enums.md)・[SE-0366](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0366-move-function.md)（未確認）
- **Rust**（未確認、[Destructors](https://doc.rust-lang.org/reference/destructors.html)、[Drop Flags](https://doc.rust-lang.org/nomicon/drop-flags.html)、[`mem::forget`](https://doc.rust-lang.org/std/mem/fn.forget.html)）: move後の使用はflowに沿った解析でcompile時の誤り。条件付きでmoveした値の破棄は実行時のdrop flagで決める。deferはなく、通常のscopeの終わりではDropで解放するが、safeな`mem::forget`や参照カウントの循環で漏れうるので、漏れのなさは保証しない
- **Mojo**（未確認、[Ownership](https://docs.modular.com/mojo/manual/values/ownership)）: `^`で所有を移した変数の使用はcompile時の誤り。最後の使用の直後に破棄する
- **C++**（未確認、[[lib.types.movedfrom]](https://eel.is/c++draft/lib.types.movedfrom)）: 標準libraryの型のmove後の値は「有効だが未規定」で、事前条件のない操作だけを使える。利用者定義の型の状態は型による
- **Hylo**（未確認、[papers](https://www.hylo-lang.org/pages/papers/)、[Bindings](https://hylo-lang.org/docs/user/language-tour/bindings/)）: 参照は第一級の値ではなく、仮引数（`let`・`inout`）と、`inout x = &point.0`のような局所的な射影の束縛の間だけ存在する
- **D**（未確認、[DIP1000](https://dlang.org/spec/memory-safe-spec.html)、[scope guard](https://dlang.org/spec/statement.html#ScopeGuardStatement)）: `scope`の付いた参照はscopeの外への脱出を静的に禁止する。`scope(exit)`はblock単位・逆順
- **Vale**（未確認、[Generational References](https://vale.dev/guide/references#generational-references)）: 確保に世代番号を持たせ、参照の使用時に照合して不一致なら停止する

## 候補

### 1. 所有の対象

- **1A**: すべての型をmoveされる型にし、整数などだけをcopyableにする（Rust方式）。既存のstruct・配列の値コピーの意味が変わる
- **1B**: 既存の型はすべてcopyableのまま、copyできない「move型」を新しく加える。move型のfieldを持つstructもmove型。将来の所有する文字列やallocatorのbuffer、利用者が宣言する資源の型（例: `#[move] struct File { fd: i32 }`）が該当する
- **1C**: moveを持たない（Zig・Odin）。`tech.md`の「Move semantics available」に反する

### 2. move後の使用

- **2A**: flowに沿った解析でcompile時の誤りにする（Rust・Swift・Mojo・Hylo）。分岐の片方だけでmoveした値は、合流後は「moveされたかもしれない」として使えない。代入し直せば使える。scopeの終わりまでに消費されない値は誤りにしない
- **2B**: 2Aに加えて、move型の値は必ず1回消費する（Austral）。scopeの終わりまでに、どの経路でも消費されない値は誤り
- **2C**: 実行時のflagで検査し、move後の使用で停止する
- **2D**: 未規定とする（C++）

### 3. 参照の生存期間

- **3A**: 追跡しない（C・Zig・Odin）。参照を自由に保存でき、danglingは未定義動作
- **3B**: 第二級参照。Hyloを参考に、Cytlusでは参照を仮引数の型にだけ書けるものとし、変数・field・要素・戻り値にできないとする（Hyloの局所的な射影の束縛も持たない）。呼び出しの間だけ生きる
- **3C**: `scope`修飾子と局所的なescape解析（D）
- **3D**: 実行時の世代検査（Vale）
- **3E**: borrow checker（Rust）。`tech.md`の「No borrow checker」に反する

### 4. deferの規則とmoveとの競合

- **4A**: blockの終わりで実行し、deferした文の式は実行の時点で評価する（Zig）。逆順
- **4B**: 関数の終わりで実行し、引数はdefer文の時点で評価する（Go）
- **4C**: deferを持たず、型に結びついた破棄（Drop・destructor）で解放する（Rust・Mojo・C++）。`tech.md`のdefer方針に反する

moveとの競合（`defer free(ptr)`の後で`ptr`をmoveする場合）:

- **4-i**: deferが使う変数は、そのdeferが有効な間moveできない
- **4-ii**: 4-iに加えて、deferの中でmove型の値を消費してよい
- **4-iii**: deferの中では消費できない（Swift 6.0の報告された挙動。規則ではない）

## 比較

| 観点 | 推奨: 1B＋2A＋3B＋4A＋4-ii | 1B＋2B＋3B＋4A＋4-ii | Rust（1A＋2A＋3E＋Drop） | Zig（1C＋3A＋4A） |
|---|---|---|---|---|
| 既存programの意味 | 変わらない | 変わらない | struct・配列の値コピーが変わる | 変わらない |
| 所有値の二重使用（同じ値の2回のclose等） | compile時に防ぐ | compile時に防ぐ | compile時に防ぐ | 利用者の責任 |
| 解放漏れ | 利用者の責任（deferで書く） | compile時に防ぐ | 通常のscopeの終わりで自動解放 | 利用者の責任 |
| dangling参照 | 参照は呼び出しの外へ出ないので起きない | 同左 | borrow checkerで防ぐ | 利用者の責任 |
| 書き手の負担 | moveした変数を使わない。参照を返せない | 加えて、全経路で必ず消費、分岐で揃えて消費、loopの外の値をloopで消費できない | lifetime注釈とborrowの規則 | なし |
| 標準Cへの変換 | moveはbitのコピーで、元は静的に死ぬ。drop flagは不要。参照は`const T*`・`T*`の仮引数。deferは各脱出点への複製 | 同左 | drop flagと破棄の挿入 | deferの複製だけ |
| 新しく作る解析 | 確定代入とmoveの状態のflow解析、呼び出しの排他性 | 同左と消費の完全性 | 同左とborrow checker | なし |

## 推奨

### `OWN-KINDS`: 1B（初版はmove型の配列を禁止）

既存のprogramの意味と生成Cを変えずに、資源を表す型にだけ所有の規則を課せる。copyableな型だけを使うprogramは、本メモの規則の影響を受けない。

move型を要素に持つ配列は、初版では誤りにする。要素だけを移すことを禁止するので（`OWN-PARTIAL`）、要素を1つずつ消費する手段がないため。必要になれば、配列全体の分解や全要素を消費する操作とともに後続specで加える。

### `OWN-MOVE-CHECK`: 2A

move型の値は、代入・初期化・値渡し・`return`で移り、元の変数はflowに沿った解析で使えなくなる。分岐の片方だけでmoveした変数も、合流後は使えない。代入し直せば使える。loopの外の変数をloopの中でmoveするには、次の反復の前に代入し直す必要がある。

scopeの終わりまでに消費されない値は誤りにしない。破棄を暗黙に呼ばないので、解放はdeferか明示的な呼び出しで書き、書き忘れは利用者の責任になる。`product.md`の「80%の安全性を簡単に」とRust並みの厳格さを非目標とする方針に従い、必ず消費する規則（2B）は採らない。

**この検査が保証する範囲**: 同じ所有値を2回使うこと（moveした後の使用、2回の消費）をcompile時に防ぐ。資源の解放は保証しない。copyableなfield（`file.fd`）を取り出してCの解放関数へ2回渡すことも防げない。資源型の正しさは、その型を実装するコードと外部Cを信頼する境界になる。fieldの非公開の指定はいまないので、境界の強さは後続specで検討する。

### `OWN-PARTIAL`: 部分moveと要素のmoveを禁止する

move型のstructからfieldだけを移すことと、配列の要素を移すことは誤り。値は全体でだけ移る。copyableなfieldの読み出し（`file.fd`）は値を移さない。Rustは部分moveを許すが、全体でだけ移るほうが規則も解析も単純になる。

### `OWN-REF`: 3B

- `&T`（読み取り専用）と`&mut T`（可変）は仮引数の型にだけ書ける。実引数は場所への`&x`・`&mut x`（`x.f`・`x[i]`を含む）
- 場所を変更・`&mut`で渡せるかは、場所のrootで決まる。rootが通常の束縛なら`let mut`であること、rootが参照の仮引数なら`&mut T`であることを要する。`&T`の仮引数から`&mut`を作ること（権限の昇格）は誤り
- 参照の仮引数の束縛そのものは不変で、別の場所を指し直せない。`&mut T`の仮引数は、参照先とそのfield・要素の更新と、同じかより弱い権限での別の呼び出しへの受け渡し（`p`や`&mut p.x`を`&mut`か`&`へ）ができる。`&T`の仮引数は`&`へだけ渡せる
- 参照を通してmove型の値を移すことも、代入で置き換えることもできない（初版）。copyableなfieldは読み書きできる
- 参照は変数・field・配列の要素・戻り値にできないので、呼び出しが終われば消え、lifetimeを追跡しなくてもdanglingが起きない。そのかわり、fieldや要素への参照を返す関数（getter）は書けず、値のコピーを返すことになる
- **排他性**: 1つの呼び出しの実引数の中で、参照（`&`と`&mut`のどちらも）が指す場所と、別の実引数がmoveする値の場所が重なってはならない。`&mut`が指す場所は、同じ呼び出しのほかの参照の実引数（`&`・`&mut`）の場所と重なってはならない。copyableな値を読んでコピーする実引数との重なりは許す（値の実引数は呼び出しが始まる前にコピーとして評価を終えるので、呼び出し先からの更新と競合しない。`second-class-references`のrequirementsで、初版の「値の読み出しとも重ならない」をこの形に絞った）。重なりはrootの束縛とfield・添字の経路で静的に判定し、実行時に決まる添字どうしはその段だけでは区別せず、後続の異なるfieldや異なる定数添字があれば分離する（例: `a[i].x`と`a[0].y`）。完全式内の別名の規則は`second-class-references`のAC 4.6に従う
- 呼び出し先では、参照の仮引数をその型`T`の変数として読み書きする（`*p`のような間接参照の構文は持たない。`*`は乗算のまま）。`&mut T`の仮引数への代入・field・要素への代入は参照先を書き換え、`&T`の仮引数への代入は不変の束縛と同じく誤り
- 標準Cでは`const T*`と`T*`の仮引数になる。参照を保存したい用途は、後続のunsafeのpointerで扱う

### `OWN-DEFER`: 4A

- `defer`に続く文（またはblock）を、deferを書いたblockを抜けるときに実行する。同じblockの複数のdeferは逆順に実行する。実行に到達しなかったdeferは実行しない
- deferした文の式は、実行する時点で評価する（Goのようにdefer文の時点で引数を保存しない）
- blockの終わり、`return`、および `break`・`continue` で実行する。`return`では戻り値を評価して一時領域に置いてから、内側のblockから順にdeferを実行し、その後で戻る。`break`・`continue` では、脱出元から対象ループ（または次反復）までの各blockに登録されたdeferを内側から順（LIFO）に実行する
- **検査の失敗による停止と、外部Cの関数から戻らない場合（終了・異常停止・非終了）はdeferを実行しない**。停止の入口は後続の処理を行わない既存の規則（`checked-integer-arithmetic`、`freestanding-profile`）に従い、巻き戻しをしない
- deferの中に`return`と`defer`は書けない（Zigと同じく、脱出の経路を増やさないため）
- 標準Cでは、deferした文を各脱出点（blockの終わり、各`return`、`break`、`continue`）へ複製して展開する。`break`・`continue` による脱出時にも抜けるblockのdefer処理を展開した上でラベルへジャンプする

関数単位（4B）は、loopの中のdeferが関数の終わりまで溜まり、資源を早く返せない。

### `OWN-DEFER-MOVE`: 4-ii

- deferが使う変数は、読み出し・参照・消費のどの使い方でも、そのdeferがまだ実行されていない間moveできない。`return`の値としてmoveすることも含む。`return`ではdeferより先に戻り値を評価するので、許すとdeferがmove後の値を使うため
- blockを抜けるときは、まず戻り値（あれば）を評価し、続いてdeferを実行する順（逆順）に1つずつ解析する。各deferは、自分自身による禁止を外し、まだ実行していないdeferによる禁止を保ったまま解析し、その後のmoveの状態を次のdeferへ引き継ぐ。たとえば`defer close(file); defer inspect(&file);`は、`inspect`の後で`close`が消費するので許す。順を逆にした`defer inspect(&file); defer close(file);`は、`close`の消費の後でまだ実行していない`inspect`が`file`を使うので誤り
- deferの中でmove型の値を消費してよい（`defer close(file);`）。消費は、deferが属するblockを抜ける時点で起きたものとして扱い、外側のblockで宣言した変数なら、それ以後は使えない
- これが`tech.md`の「`defer free(ptr)`した後に`ptr`をmoveした場合」の答えで、compile時の誤りになる
- そのため、「途中で失敗したら閉じ、成功したら呼び出し元へ返す」形は、deferでは書けない。`Option`/`Result`と`errdefer`を導入する後続specで扱う

## 実装の順序（案）

1. `defer-statements`: `OWN-DEFER`だけ。move型がまだないので`OWN-DEFER-MOVE`は空で、外部Cの資源（整数のhandle）の後始末に使える。2026-11-09にローカルFEATURE_GO、正式承認は保留（[実装検証](../specs/defer-statements/implementation-validation.md)）
2. `second-class-references`: `OWN-REF`。2026-11-10に全taskと文書・統合検証を完了し、ローカルFEATURE_GO（[検証記録](../specs/second-class-references/implementation-validation.md)）。正式承認は保留。初版は外部Cとの境界の参照を拒否し、外部Cの`T*`との対応・NULLの扱いは利用者の判断待ち
3. `move-types`: `OWN-KINDS`・`OWN-MOVE-CHECK`・`OWN-PARTIAL`・`OWN-DEFER-MOVE`。確定代入とmoveの状態のflow解析を新しく作る
4. その後にallocator、所有する文字列、slice、`Option`/`Result`（tagged unionに依存）と`errdefer`

## 選択ゲート

- `OWN-KINDS`: **仮決定**。1B: 既存の型はcopyableのまま、move型を加える。初版はmove型の配列を禁止する
- `OWN-MOVE-CHECK`: **仮決定**。2A: move後の使用をflowに沿ってcompile時の誤りにする。消費されない値は誤りにしない
- `OWN-PARTIAL`: **仮決定**。部分moveと要素のmoveを禁止し、値は全体でだけ移る
- `OWN-REF`: **仮決定**。3B: 参照は仮引数だけ。参照越しのmove型の移動と置き換えを禁止し、呼び出しの実引数の排他性を静的に検査する
- `OWN-DEFER`: **仮決定**。4A: blockの終わりで逆順、実行時に評価、停止と外部Cの非復帰では実行しない
- `OWN-DEFER-MOVE`: **仮決定**。4-ii: deferが使う変数はdeferが有効な間moveできず、deferでの消費は許す

利用者の確認を特に要する点: 解放漏れをcompile時に防がないこと（2Bを採らない）、move型の配列を初版で禁止すること、参照を返せないこと。

## 未確認

- 「未確認」と付けた他言語の記述は、担当agentが一次資料で確かめていない。Zigの`break`・`continue`でのdefer、Rust・Swiftの部分消費の現行の範囲、Australの参照の格納の可否を含む
- 第二級参照で、外部Cの関数が受け取ったpointerを保存する場合の安全性。Cytlusの規則の外で、外部Cの責任になる
- `#[export]`関数の仮引数に参照を使う場合のC ABI（`T*`の受け渡し）と、Cからnullが渡された場合の扱い
- deferの複製によるコードの大きさと、`break`・`continue`の導入後の変換
- 排他性の判定が、配列の添字や入れ子のfieldでどこまで保守的になるか（正当な呼び出しを拒否しすぎないか）。実装specでfixtureを書いて確かめる
