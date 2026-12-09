# Requirements Document

## Introduction

名前を持つタグ付きunionを`enum`で宣言し、現在のvariantに合うpayloadを網羅的な`match`で取り出す。成功/失敗や値の有無を整数の特別値で表さず、値を構築して分岐し、選んだ値を次の処理へ渡せることを目的とする。

本書の構文・範囲は[工程進行の委任](workflow-delegation.md)によるagentの仮決定であり、正式な利用者承認は保留する。初版では具体的な型だけを扱う。宣言の例は`enum Read { End, Item(i32, bool) }`、構築は`Read::End()`と`Read::Item(42, true)`である。引数なしの構築とpatternにも`()`を付け、括弧なしの同義表記は設けない。

`match (対象) { pattern => 本体, ... }`には、全armの本体が式である「式match」と、全armの本体が文blockである「文match」がある。式matchは値を返し、文matchは各blockで副作用や`return`を実行する。既存のblockやif全体を値式にはしない。対象の括弧は必須で、armはblock armの後もcommaで区切り、最後のarmの後のcommaだけ省略できる。patternは`Read::Item(value, _)`のようなvariantと位置ごとの束縛、またはvariant全体に合う`_`である。既存のif/while条件などに書く通常の`match(...)`関数呼び出しとの区別は要件9.5に従う。

「所有match」はenum値全体を受け取り、copy型ならコピーし、move型なら消費する。「観察match」は`match (&place)`、またはenumへの参照仮引数を直接対象にする`match (parameter)`である。観察では所有を移さず、copy可能なpayloadだけを独立した値として取り出す。観察後まで生きる参照やpayloadへのaliasは作らない。

## Boundary Context

- **In scope**: 単相enum、引数なし/複数の位置付きpayloadを持つvariant、構築、式matchと文match、網羅性、arm scope、所有matchと観察match、module、標準C出力、診断と利用例。
- **Out of scope**: generics、組込Option/Result、trait、`?`、errdefer、名前付きpayload、入れ子pattern、guard、複数patternの選択、payloadの借用束縛、一般の参照保存/返却、tuple型、block値式、C ABIへのenum公開、自動解放、move型の配列、break/continue。
- **Adjacent expectations**: 既存のcopy/move分類、評価順、参照の場所と権限、defer保護、loop、module可視性と未使用宣言除外を適用する。move属性の対象にenumを加え、enum全体を消費した後のpayload取得だけを既存の部分move禁止の例外とする。参照式を許す位置には観察matchの対象を加えるが、参照値の保存やarm内でのpayload借用は追加しない。

## Requirements

### Requirement 1: enumの宣言と型
**Objective:** As a 状態を表す型の作成者, I want 有効なvariantとpayloadの型を列挙したい, so that 状態と無関係なpayloadを組み合わせられない。

#### Acceptance Criteria
1. When トップレベルに`enum Name { Empty, Value(T), Pair(T, U) }`を書く, the Cytlus compiler shall 1個以上のvariantを持つ名前付きの型を受理する。payloadなしの宣言には括弧を付けず、payloadありの宣言には1個以上の型を順番に書く。variant間はcommaで区切り、末尾commaは省略できる。
2. When payloadに整数・浮動小数・bool・str・struct・固定長配列・別のenumの具体的な値型を使う, the Cytlus compiler shall 既存の型の妥当性と要件6のmove制限を満たす宣言を、宣言順によらず受理する。Unitと参照型はpayloadとして拒否する。
3. If enumにvariantがない、variant名が重複する、payload型が未定義である、または値としての包含が直接・間接に循環する, the Cytlus compiler shall 該当宣言を診断し、Cを出力しない。struct・enum・配列をまたぐ循環と、payloadなしvariantも併せ持つ循環型を含む。
4. When enumと同じ綴りの型を宣言する、または異なるenumに同名のvariantを宣言する, the Cytlus compiler shall 前者に既存のトップレベル名衝突規則を適用し、後者は別のvariantとして受理する。型とvariantの名前には既存の識別子・C予約名の制約を適用する。
5. When enum値をlocal・値仮引数・戻り値・structのfield・別enumのpayload・copy型の固定長配列で使う, the Cytlus compiler shall 同じ宣言に由来するenumだけを同じ型として扱い、既存の値渡し・代入・可変性の規則を適用する。同じvariant構成でも別の宣言間では暗黙変換しない。
6. If enumのtagを整数として指定・取得・castする、直接payloadのfieldにアクセスする、またはenum全体へ数値演算・等値比較・bool条件を適用する, the Cytlus compiler shall 未対応の操作として拒否する。payloadの取得は要件3〜7のmatchに限る。

### Requirement 2: variantの構築と評価
**Objective:** As a enumの利用者, I want variantと必要な値を指定して構築したい, so that 常に有効な状態を関数や変数へ渡せる。

#### Acceptance Criteria
1. When `Type::Variant(...)`を書く, the Cytlus compiler shall 型名とvariant名を解決し、宣言どおりの個数・順序・型のpayloadからそのenum値を構築する。引数なしvariantも`Type::Variant()`と書く。裸のvariant名、括弧なしの構築、constructorの関数値化は受理しない。
2. When importしたmoduleの公開enumを`module.Type::Variant(...)`で構築する, the Cytlus compiler shall 既存の`.`によるmodule修飾を使って解決する。同名localがあっても`Type::Variant`の`Type`を型名として解決し、通常の関数呼び出しと混同しない。
3. If 型またはvariantが未定義・非公開である、payloadの個数・型が合わない、またはpayload型の指定を構築の場所に書く, the Cytlus compiler shall 該当する名前または引数を診断し、Cを出力しない。整数literalなどの文脈依存の型決定は既存の規則を使う。
4. When 構築のpayload式が副作用を持つ, the Cytlus compiler shall 左から右へ一度ずつ評価して各結果を保持し、その後にenum値を完成させる。後のpayload評価による変更で先に取得した値が変わらないようにし、入れ子の構築にも同じ規則を適用する。
5. When enum値を構築する, the Cytlus compiler shall 選んだvariantに対応するpayloadだけを有効な値として扱い、他のvariantの式を評価せず、暗黙のdefault variantや未初期化enumを提供しない。

### Requirement 3: matchの分岐と網羅性
**Objective:** As a enumの利用者, I want 分岐の抜けと誤った取り出しを検査してほしい, so that variantを増やした際も必要な処理を見落とさない。

#### Acceptance Criteria
1. When `match (対象) { pattern => 本体, ... }`を書く, the Cytlus compiler shall enum型の対象と1個以上のarmを受理し、対象を完全に一度だけ評価した結果に合うarmだけを実行する。対象の型がenumでない場合とarmがない場合は拒否する。
2. When `Type::Variant(binding, _, ...)`をpatternに書く, the Cytlus compiler shall 対象と同じenumのvariantを、宣言と同じpayload個数で照合する。引数なしvariantは`Type::Variant()`と書き、module修飾には構築と同じ名前解決を使う。
3. When 全variantを一度ずつ列挙する、または未列挙のvariantを最後の`_`armで受ける, the Cytlus compiler shall 網羅的なmatchとして受理する。`_`armはpayloadを束縛せず、未列挙のすべてのvariantに合う。
4. If variantが不足する、同じvariantを複数回書く、`_`armを複数回書く・末尾以外に置く・全variantの後に置く、または別enumのvariantを使う, the Cytlus compiler shall 不足・重複・到達しないarm・型違いの該当箇所を診断し、Cを出力しない。不足の場合は不足するvariant名を示す。
5. If patternに入れ子pattern、literal条件、guard、複数候補、名前付きpayload、`mut`や参照の束縛を書く, the Cytlus compiler shall 初版では未対応として拒否する。payload位置に使えるものは識別子と`_`だけとする。
6. When 対象が構築直後の値などで特定variantを持つことが明らかな場合でも, the Cytlus compiler shall すべてのarmの名前・型・所有規則と網羅性を検査する。variantの既知値を理由に、他のarmの誤りや網羅性不足を無視しない。

### Requirement 4: payloadの束縛とscope
**Objective:** As a matchの作成者, I want 選ばれたpayloadをarmの中で使いたい, so that 他のvariantの値や他のarmのlocalを誤って参照しない。

#### Acceptance Criteria
1. When armを選ぶ, the Cytlus compiler shall 本体の評価前に、識別子を置いた各payloadをそのarm専用の不変なlocal値へ束縛する。`_`の位置には名前を作らず、選ばれていないvariantのpayloadを読まない。
2. When payloadを束縛する, the Cytlus compiler shall 宣言にあるpayload型をそのまま使い、copy型はコピーし、所有matchのmove型は要件6に従って移す。束縛値を後から変更したい場合は通常の`let mut`localへ渡せる。
3. If 一つのpatternで同じ束縛名を複数回使う, the Cytlus compiler shall 名前の重複として拒否する。`_`の複数使用は許す。
4. When armの束縛や内側localが外側と同名である, the Cytlus compiler shall 既存のshadowing・defer制限を適用して別の束縛として扱い、対象は内側の束縛が有効になる前に評価する。別armとmatchの後では当該armの束縛を可視範囲外にし、通常の名前解決に戻る。外側に同名の束縛があればそちらを使い、なければ未定義として拒否する。別arm同士では同じ束縛名を使える。
5. When arm本体が元のenumを更新する, the Cytlus compiler shall 既存の可変性と所有規則を満たす更新を許し、すでに取り出したcopy payloadの値を変更しない。束縛は元のpayloadへの参照ではなく独立した値とする。

### Requirement 5: matchの結果と制御フロー
**Objective:** As a 分岐処理の作成者, I want matchの結果を次の式に渡したり各armで処理を終えたりしたい, so that 不要な初期値や補助関数を用意せずに処理を書ける。

#### Acceptance Criteria
1. When 全armの本体が単一の式である, the Cytlus compiler shall 式matchとして、選ばれたarmの結果をmatch全体の値とする。結果の型を使える初期化・引数・return・演算・構築・入れ子の式位置で受理し、式文として使う場合は既存どおり末尾にsemicolonを要求する。Unitの位置は要件5.3に従う。
2. When 式matchに周囲から期待される型がある, the Cytlus compiler shall 各armの結果へその型を適用し、すべてが同じ型になる場合だけ受理する。期待される型がない場合は各armを既存の式の規則で型決定してから一致を要求し、arm間の暗黙数値変換やvariant間の型変換を追加しない。
3. When 式matchの各armが同じ型のscalar・str・struct・配列・enumを返す, the Cytlus compiler shall その型の結果として受理し、選ばれたarmの値を一度だけ引き渡す。move型の結果も含め、選ばれていないarmの副作用を実行しない。全armがUnitを返す式matchは式文、またはUnitを返す外側の式matchのarmとしてだけ受理し、初期値・通常引数・payload・値付きreturnなど既存のUnit禁止位置では拒否する。
4. When 全armの本体が`{ 文... }`である, the Cytlus compiler shall 文matchとして通常の文の位置とdeferの本体で受理し、選ばれたblockだけを実行する。block末尾に暗黙の結果値を設けず、文matchの末尾にはsemicolonを要求しない。
5. If 式armとblock armを混ぜる、文matchを値位置に置く、または式armへ`return`などの文を直接書く, the Cytlus compiler shall 式と文の位置が不正であることを診断し、Cを出力しない。既存のifや一般のblockを値式にはしない。
6. When 文matchのすべてのarmが既存の戻り値充足規則で必要なreturnを持つ, the Cytlus compiler shall その文matchがreturnを充足すると判定する。一つでも満たさないarmがあれば文match全体では充足しない。`while true`などのloopや呼び出し先の非復帰をreturn充足に数える規則は追加しない。所有の合流に含める到達経路は要件6.6で別に判定する。
7. When matchを他の式・短絡・loop・returnと組み合わせる, the Cytlus compiler shall 周囲の既存の評価順と実行条件を保つ。matchを含む式が評価されない経路では対象もarmも実行せず、returnでは結果の評価後にdeferを実行する。

### Requirement 6: enumの所有と分岐の合流
**Objective:** As a 所有値を扱う利用者, I want variantを取り出す際の所有移動を検査してほしい, so that 同じ所有値を二度使わない。

#### Acceptance Criteria
1. When enumに引数なしの`#[move]`を付ける、またはどれか一つのvariantが直接・間接にmove型のpayloadを持つ, the Cytlus compiler shall enum全体をmove型として扱う。実際のvariantや宣言順には依存せず、enumを含むstruct・enumにも伝播させる。どちらにも該当しないenumはcopy型とする。
2. If `#[move]`に引数・値・重複がある、struct/enum以外に付く、または配列の要素型にmove型enumを含む, the Cytlus compiler shall 既存のmove型の禁止と同じ範囲で拒否する。属性なしのcopy型enumの配列は許す。
3. When 所有matchが利用可能なmove型enumのlocal・値仮引数・構築結果・関数戻り値・式match結果を対象にする, the Cytlus compiler shall enum全体を一度消費してから選択armのpayloadを束縛する。元の束縛は当該arm内とmatchの後で利用不可となり、payloadをすべて`_`で捨てる場合や引数なしvariantの場合も同じとする。
4. When enum全体の消費後に選択armのmove payloadを束縛する, the Cytlus compiler shall その束縛を独立した利用可能な所有値として扱い、通常のmove・参照・defer検査を適用する。既存structのfield・配列要素・参照先からの部分moveや、元enumを残したままのpayload取得は許さない。
5. When 構築・式matchの結果・armの式が所有値を使う, the Cytlus compiler shall 既存の左から右の順序で消費と再使用を検査する。一つの呼び出しの参照実引数と、別の実引数内の対象やarmが消費する場所が重なる場合は、引数順や選択されるvariantを理由に許さない。
6. When matchの後へ複数armが合流する, the Cytlus compiler shall そこへ到達する全armで利用可能な外側束縛だけを利用可能とする。returnや後続へ達しないloopの経路は合流に含めず、各arm固有の束縛は外へ持ち越さない。対象のvariantと別条件との相関は推測しない。
7. When matchがloop・短絡・scopeの入れ子に現れる, the Cytlus compiler shall 既存の反復時の再使用・再初期化・未実行経路・shadowingの規則へ各armの状態を反映する。move型enumの可変local全体は通常どおり再初期化でき、捨てたpayloadや上書き前の値の自動解放は追加しない。

### Requirement 7: 所有を移さない観察
**Objective:** As a 所有型を参照する利用者, I want 所有値を消費せずに状態とcopy可能な情報を読めるようにしたい, so that 呼び出し元に所有を残して分岐できる。

#### Acceptance Criteria
1. When `match (&place)`を書く、またはenumへの`&T`/`&mut T`仮引数を括弧の追加を除き直接matchの対象にする, the Cytlus compiler shall 観察matchとして受理し、所有値を消費しない。`place`は既存の読み取り参照で許されるlocal・値仮引数・参照仮引数とそのfield/indexの場所に限る。
2. When 観察matchが対象を評価する, the Cytlus compiler shall 場所の評価・添字の副作用・必要な境界検査を一度ずつ既存の順序で行い、選択armの開始前にtagと束縛するcopy payloadを取得する。arm内で元のenumを置き換えても、選択armと取得済みpayloadを変えない。
3. When 観察matchのpatternがcopy型payloadを識別子で束縛し、move型payloadを`_`で捨てる, the Cytlus compiler shall それを受理し、取得したcopy値だけをarmへ渡す。引数なしvariantと全体の`_`armも許す。
4. If 観察matchでmove型payloadを値として束縛する、利用不可の所有値を観察する、一時値を`&`で借りる、または`match (&mut place)`のように`&mut`式を直接対象に書く, the Cytlus compiler shall 該当する取得または対象を拒否する。payloadへの借用束縛・alias・参照の保存は作らない。
5. When enumを既存の参照引数として関数へ渡す・再借用する、または参照先のcopy型enum全体を置き換える, the Cytlus compiler shall 既存の場所・可変性・重なりの検査に従う。参照先のmove型enum全体の置換や値渡しでの消費は、観察match以外の既存の規則でも引き続き拒否する。

### Requirement 8: deferとscope終了
**Objective:** As a 後始末を記述する利用者, I want matchとdeferを同じ規則で組み合わせたい, so that 状態に応じた後始末と所有の保護を明示できる。

#### Acceptance Criteria
1. When 選択armのblockでdeferを登録する, the Cytlus compiler shall そのarmを抜ける際に登録と逆順に実行し、return時は返す値を先に評価してから内側から外側へ実行する。選ばれていないarmのdeferを登録・実行しない。
2. When deferの本体にmatchを書く, the Cytlus compiler shall 対象とarm本体を登録時ではなくdefer実行時に評価する。登録後に更新されたcopy型または可変所有localの値を使い、所有matchの消費と観察matchの非消費を区別する。
3. When deferのmatchの対象や各armが外側のmove型束縛を読む・参照する・消費する, the Cytlus compiler shall 全armの使用を登録時の保護に含め、その時点での利用可能性を要求する。対象の既知variantを理由に保護を省かず、arm内で新たに作る束縛は登録時の外側保護に含めない。
4. When defer内で所有matchが外側のenumを消費する、またはarmごとに外側の所有値の状態が異なる, the Cytlus compiler shall 実行後の状態を既存の逆順defer検査と後続の合流へ反映する。他の未実行deferが保護する値の消費、deferで保護したarm束縛のreturnによる消費を拒否する。
5. The Cytlus compiler shall defer内のreturn/deferの禁止、停止処理・外部Cの非復帰時のdefer不実行、loop反復ごとのscope終了という既存の契約をmatch内でも維持する。

### Requirement 9: module・C境界・既存構文
**Objective:** As a 既存programの保守者, I want enumをmodule間で使いながら既存コードとの接続を保ちたい, so that 機能の追加で無関係な呼び出しやC出力を壊さない。

#### Acceptance Criteria
1. When `pub enum`を別moduleから使う, the Cytlus compiler shall 公開型のすべてのvariantを構築・matchに使えるようにし、非公開enumは既存の可視性規則で拒否する。variant単位の可視性指定や暗黙のvariant importは導入しない。
2. When 到達可能な関数・型がenumの構築・match・payload型を使う, the Cytlus compiler shall 必要な型と関数のC宣言を保持し、型が値として完結する順で出力する。既存どおり未使用の宣言は除外し、未使用関数の不正なenum使用の検査を省略しない。
3. If enumに`#[repr(C)]`を付ける、C互換structのfieldに直接・間接にenumを含める、または`extern "C"`/`#[export]`の引数・戻り値にenumを含める, the Cytlus compiler shall 外部C境界で未対応として拒否する。copy型・引数なしvariantだけのenum・enumを包むstruct/配列も同じ対象とする。
4. When 有効なenum/match programを変換する, the Cytlus compiler shall hostedとfreestandingの標準C99以降で同じ値・副作用・停止順を実現し、選択していないpayloadの読み出しや初期化前の値の使用を生じさせない。この機能のためのheap確保・自動破棄・所有状態の実行時flag・標準libraryへの追加依存は設けない。
5. When `match`という綴りを既存の関数名・local名・field名・型名・module名として使う, the Cytlus compiler shall 通常の名前としての使い方を維持する。boolを返す関数`match`に対する`if match(1) {}`、`while match(1) {}`、`for (; match(1); ) {}`を空blockでも受理し、`match(1)`、`value.match`、`match { field: value }`というstruct literal、`import match;`も維持する。一方、variant/`_`と`=>`によるarmを持つ新しい式matchもif/while/forのbool条件として受理する。単独の`match (e) {}`や`let x = match (e) {};`をarmなしのmatchとして受理してはならない。
6. When `enum`を宣言の入口に使う、または`::`を型とvariantの間に書く, the Cytlus compiler shall それぞれ宣言keywordと連続した修飾記号として扱う。空白やcommentで分けた`: :`を`::`と同じものにはせず、既存の単独`:`の用途とC予約名としての`enum`の拒否を維持する。
7. When enum/matchの新構文を使わない既存programを変換する, the Cytlus compiler shall 受理・診断・生成Cと実行結果を維持する。既存のmodule修飾、if・for・参照・move属性の有効な使い方を変更しない。

### Requirement 10: 診断・利用例・検証
**Objective:** As a 利用者と保守者, I want 使い方と保証の範囲を再現可能な検証で確認したい, so that 未実装の機能や曖昧な診断へ頼らず使える。

#### Acceptance Criteria
1. When enum/matchに関する不正な構文・型・所有の使用を診断する, the Cytlus compiler shall 既存の構造化診断とsource位置・module pathを使い、単独の違反fixtureでは当該違反一件を報告してCを出力しない。構文回復では後続の独立した有効な宣言を失わない。
2. The Cytlus project shall 宣言・引数なし/複数payload構築・式match・文match・網羅性・shadowing・move・観察・module・deferの受理例と拒否例を利用文書へ示し、受理例を実行する。具体的な成功/失敗型から値を取り出して後続処理へ渡す例を含める。
3. The Cytlus project shall 組込Option/Resultや一般のpattern、payloadの借用、C ABI公開、自動解放が未提供であることを明記し、要件1〜9の各基準を受理・拒否・実行の必要な検証へ対応付ける。
4. The Cytlus project shall 実生成Cの値・副作用の順序・停止をgcc/clang × C99/C11/C17/C23 × O0/O2とhosted/freestandingで検証する。構築の順序、対象の単一評価、非選択armの非実行、配列payloadの値渡し、観察後の更新、所有/defer/loopの組合せを含め、command・入力hash・stdout/stderr・終了コードを残す。
5. The Cytlus project shall 標準検証セット、影響する参照・move・defer・評価順・配列・moduleの回帰、非enum programの変更前との生成C/診断/実行比較、fmt・clippy・変更Rustの複雑度確認と独立レビューを完了してから技術的GOを判定し、仕様の正式承認・merge・releaseと区別する。
