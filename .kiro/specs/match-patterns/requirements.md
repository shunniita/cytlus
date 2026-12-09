# Requirements Document

## Project Description (Input)
Cytlusで `match` を書く利用者は、いまは各armでenumのvariantを1段だけ列挙し、payloadを名前か `_` で受けることしかできない。入れ子のpattern、タプルのpattern、整数・boolのliteral条件を書けないため、`Option<Result<T, E>>` やタプルの組み合わせで分岐するには `match` を重ねるか、受け取った値を `if` で調べ直す必要がある。

`match` のpatternを一般化し、enumのvariant pattern・タプルpattern・整数とboolのliteral pattern・`_`・名前束縛を入れ子で組み合わせられるようにする。対象は既存の単相enum、型引数付きenum、同梱の標準Option/Result、タプルとする。網羅性の検査と、到達しないarmの扱いは要件で定める。

## Introduction

次のprogramの終了値は42である。1つの `match` で外側の `Option` と内側の `Result` を同時に見分け、`|` で2つの形を1つのarmにまとめる。

```cytlus
import std;

fn score(r: std.Option<std.Result<i32, bool>>) -> i32 {
    return match (r) {
        std.Option::Some(std.Result::Ok(0)) => 1,
        std.Option::Some(std.Result::Ok(n)) => n,
        std.Option::Some(std.Result::Err(_)) | std.Option::None() => 0,
    };
}

fn ok(n: i32) -> std.Option<std.Result<i32, bool>> {
    return std.Option::<std.Result<i32, bool>>::Some(std.Result::<i32, bool>::Ok(n));
}

fn main() -> i32 {
    return score(ok(41)) + score(ok(0));
}
```

### 既存の仕様との関係

本仕様は次の基準のうち、patternの形・対象の型・網羅性と重複の判定・観察matchでの取り出しを制限する部分を置き換える。それ以外の部分（arm本体、束縛のscopeとshadowing、`defer`との衝突、式matchと文matchの構文、armの区切り）は元の基準のまま適用し、本仕様はそれを入れ子の各位置へ広げる。

| 置き換える基準 | 置き換え後 |
|---|---|
| [tagged-unions](../tagged-unions/requirements.md) Requirement 3 の基準1（対象はenumに限る） | Requirement 1 |
| 同 Requirement 3 の基準2・5（payload位置は名前と `_` だけ、入れ子・literal・複数候補を拒否） | Requirement 2・3 |
| 同 Requirement 3 の基準3・4（全variantを一度ずつ列挙、同じvariantの重複を拒否） | Requirement 5 |
| 同 Requirement 4 の基準1・3のうち、payloadを名前と `_` だけで受ける部分と同名の重複の判定（束縛を本体の評価前に作る不変のlocal値とする規則は保持） | Requirement 3 |
| 同 Requirement 7 の基準3のうち、観察でmove payloadを `_` に限る部分（copy payloadだけを取得する部分は保持） | Requirement 6 |
| 同 Requirement 10 の基準3のうち、一般のpatternが未提供と明記する部分（他の対象外項目の明記と検証への対応付けは保持） | Requirement 8 |
| [generic-named-types](../generic-named-types/requirements.md) Requirement 3 の基準4のうち、既存の `_`・網羅性・重複の規則を適用する部分（template宣言との照合と式/文armの規則は保持） | Requirement 5 |
| 同 Requirement 5 の基準3のうち、観察matchでcopy payloadだけを束縛しmove payloadを `_` に限る部分（場所・権限・重複・moveとの競合検査は保持） | Requirement 6 |

[generic-functions](../generic-functions/requirements.md) Requirement 3の基準3（境界制約のない型仮引数を `match` の対象にしない）と Requirement 4の基準5（観察matchでcopyと保証できない値を束縛しない）は、入れ子の各位置にもそのまま適用する。

## Boundary Context

- **対象**: `match` のarmに書くpattern、`match` の対象にできる型、網羅性と到達しない候補の判定、それらの診断。式match・文match・`defer` 内のmatchのすべて。
- **対象外**: guard（`pattern if 条件`）、整数の範囲pattern、文字列・浮動小数のliteral pattern、struct・配列のpattern、`name @ pattern`、`mut`・`ref`・参照の束縛、名前付きpayload、残りを表す `..`、定数名をpatternに使うこと、`let` や関数仮引数でのpattern（分割宣言は従来の平らな名前列のまま）。
- **型の置き方は変えない**: タプルをenumのpayloadや型引数に置くこと、move型の値をタプルに入れることなど、既存の型の置き方の制限は本仕様で広げない。patternで見分けられるのは、既存の規則で作れる値だけである。
- **将来のguard**: guardは本仕様では拒否する。pattern全体と `=>` の間はguardのために空けておき、後からguardを追加しても本仕様で受理したprogramの意味と診断が変わらないようにする。

## Requirements

### Requirement 1: matchの対象にできる型

**Objective:** As a Cytlusの利用者, I want enum以外の値でもmatchで分岐したい, so that タプルや整数の組み合わせを `if` の連鎖で書かずに済む。

#### Acceptance Criteria
1. When `match` の対象の型がenum（単相、型引数付き、同梱のOption/Resultを含む）・タプル・固定幅の整数型・boolのいずれかである, the Cytlus compiler shall その型を `match` の対象として許可する。armの検査は他のRequirementに従う。
2. If 対象の型が `str`・浮動小数・配列・struct・Unit・境界制約のない型仮引数のいずれかである, the Cytlus compiler shall 対象の位置を診断し、Cを出力しない。
3. When 対象の型を決める, the Cytlus compiler shall 対象の式だけから既存の型付けの規則で決め、patternから推論しない。例えば `match (1) { 1u8 => 0, _ => 1 }` の対象は `i32` で、`1u8` は型の不一致として診断する。
4. When 対象を `&place` と書く、または対象がenumへの参照仮引数である, the Cytlus compiler shall 対象の型がenumの場合に限り、従来どおり元の値を消費しない観察として受理する。照合の前に場所を一度だけ評価し、添字の境界検査はその評価の中で行う。
5. If 観察の対象がタプル・整数・boolである、または対象を `&mut place` や一時値への参照で書く, the Cytlus compiler shall 対象の位置を診断し、Cを出力しない。
6. The Cytlus compiler shall 対象を、どのpatternを調べるよりも前に完全に一度だけ評価する。

### Requirement 2: patternの形

**Objective:** As a matchの作成者, I want 値の形をそのまま書いて取り出したい, so that 入れ子のenumやタプルを1つのarmで見分けられる。

#### Acceptance Criteria
1. When patternに `_` を書く, the Cytlus compiler shall その位置のどの型のどの値にも合うものとし、名前を作らない。
2. When patternに `::` を含まない名前を1つだけ書く, the Cytlus compiler shall 外側に同名の変数やvariantがあっても常に新しい束縛として扱い、その位置のどの型のどの値にも合うものとする。armの先頭に名前だけを書いた場合は対象全体を束縛する。束縛名には既存の宣言名の規則（予約語、予約接頭辞、C予約名の扱い）を適用する。引数のないvariantは従来どおり `Type::Variant()` と書く。
3. When `Type::Variant(p1, ..., pn)` を書く, the Cytlus compiler shall その位置の型と同じenumのvariantで、宣言と同じ個数のpayloadのそれぞれが対応するpattern `p1`〜`pn` に合う値に合うものとする。`p1`〜`pn` にはこのRequirementのどのpatternも書ける。型引数は書かず、payloadの型はその位置の具体型から決める。module修飾には構築と同じ名前解決を使い、payloadの末尾のcommaは従来どおり許す。
4. When `(p1, ..., pn)`（nは2以上）を書く, the Cytlus compiler shall 要素数nのタプルで、各要素が対応するpatternに合う値に合うものとする。
5. If `()`、`(p)`、`(p,)`、または末尾にcommaのある `(p1, ..., pn,)` を書く, the Cytlus compiler shall そのpatternを診断し、Cを出力しない。これはタプルの構築式で受け付ける形に合わせる。
6. When 整数のliteralを書く, the Cytlus compiler shall その位置の整数型の値として解釈し、等しい値に合うものとする。式で使える10進・16進・2進などの表記、型の接尾辞、負の値を表す先頭の `-` を受け付ける。表記の違う同じ値（`u8` の位置の `1`・`0x1`・`1u8` など）は同じ値として扱う。符号付き整数の最小値（`i64` の `-9223372036854775808` を含む）も書ける。
7. When `true` または `false` を書く, the Cytlus compiler shall bool型の位置で等しい値に合うものとする。
8. When `p1 | p2 | ... | pn` を書く, the Cytlus compiler shall いずれかの候補に合う値に合うものとする。候補はarmの先頭にも、variantのpayloadやタプルの要素の位置にも書ける。候補は左から順に調べる。
9. If 先頭や末尾の `|`、空の候補、`||` を書く, the Cytlus compiler shall その位置を診断し、Cを出力しない。pattern以外の位置（対象の式やarmの本体）の `|` と `||` は、従来どおりビット和と論理和として扱う。
10. If patternの形がその位置の型と合わない（enum以外にvariant pattern、タプル以外にタプルpattern、要素数・payload個数の不一致、別のenumのvariant、整数以外に整数literal、bool以外にbool literal、境界制約のない型仮引数の位置にliteralやvariant pattern）, the Cytlus compiler shall 該当するpatternの位置を診断し、Cを出力しない。型仮引数の位置の診断は、具体化の有無にかかわらず関数の宣言で行う。
11. If 整数literalがその位置の整数型で表せない値である、符号なし整数型の位置に `-` を付ける（`-0` を含む）、または接尾辞の型がその位置の型と異なる, the Cytlus compiler shall そのliteralを診断し、Cを出力しない。値域は `-` を含めた値で判定する。
12. If 未定義・非公開のenumや未定義のvariantを書く、または `=>` やarmの区切りが欠ける, the Cytlus compiler shall 既存の名前解決と構文エラーの診断を、入れ子の位置でも同じく出し、Cを出力しない。
13. If Boundary Contextで対象外としたpatternの形を書く（patternの後に `if` を続けるguardを含む）, the Cytlus compiler shall 該当箇所を未対応として診断し、Cを出力しない。
14. When 本仕様のpattern・型・所有・網羅性に関する違反を診断する, the Cytlus compiler shall tagged-unions Requirement 10 の基準1と同じく、既存の構造化診断とsourceの位置・module pathを使い、違反が1つだけの入力ではその1件だけを報告する。構文の回復では後続の独立した有効な宣言を失わない。

### Requirement 3: 束縛と複数pattern

**Objective:** As a matchの作成者, I want 取り出した値に名前を付けて使いたい, so that 選ばれた形の値だけを安全に使える。

#### Acceptance Criteria
1. If `|` の各候補から1つずつ選んでできるどれかの組み合わせの中で、同じ束縛名が2回以上現れる, the Cytlus compiler shall 2回目の出現位置を診断し、Cを出力しない。例えば `(x, x)` と `(x | x, x)` は拒否し、同じ整数型のタプルに対する `(0, x) | (x, 1)` は受理する。
2. If `|` の各候補が作る束縛名の集合が一致しない、または同じ名前の束縛の型が候補の間で異なる, the Cytlus compiler shall 不一致の候補を診断し、Cを出力しない。同じ名前が候補ごとに別の位置から値を取ることは許す。
3. When armが選ばれる, the Cytlus compiler shall 左から調べて最初に合った候補の束縛だけを、本体の評価前に有効にする。例えば `(0, x, _) | (_, 1, x)` に `(0, 1, 9)` が来た場合、`x` は1である。scope・shadowing・`defer` との衝突は tagged-unions Requirement 4 の規則に従う。
4. When 束縛する値がcopy型である, the Cytlus compiler shall armの開始時点の値を独立した値として束縛し、本体で元の値を更新しても束縛の値は変わらないものとする。

### Requirement 4: 照合の順序と読み取り

**Objective:** As a matchの作成者, I want どのarmが選ばれるかを書いた順で予測したい, so that 重なるpatternを意図どおりに並べられる。

#### Acceptance Criteria
1. When 対象の値が決まる, the Cytlus compiler shall armを上から順に調べ、最初に合ったarmの本体だけを実行する。
2. When patternを調べる, the Cytlus compiler shall 合うかどうかの判定に必要な値だけを読み、その時点で有効でないvariantのpayloadは読まない。束縛は合った候補からだけ取る。
3. The Cytlus compiler shall patternを調べる過程で、利用者の関数や式を実行しない。
4. The Cytlus compiler shall patternを調べる過程で停止しない。対象の評価や観察する場所の評価（添字の境界検査を含む）による停止は、通常の式の規則に従う。

### Requirement 5: 網羅性と到達しない候補

**Objective:** As a matchの作成者, I want 抜けと無駄なarmをコンパイル時に知りたい, so that 型の変更で処理が漏れたまま動くことを防げる。

#### Acceptance Criteria
1. When armのpatternが合わせて対象の型のすべての値を覆う, the Cytlus compiler shall 網羅的なmatchとして受理する。boolは `true` と `false`、enumは全variantとそのpayloadの値、タプルは要素の値の組み合わせのすべてで判定する。同じvariantを、payloadのpatternを変えて複数のarmに書いてよい。整数型はliteralで全値を列挙した場合も網羅とみなす（`u8` なら256個の異なる値）。
2. If どのarmにも合わない値がある, the Cytlus compiler shall matchを診断し、Cを出力しない。診断には合わない値の例を1つ以上、patternの書き方で示す。payloadを見ずに判定できるenumのvariantだけが不足している場合は、従来どおり不足するvariant名をすべて示す。`u8` で255個の値だけを列挙した場合は、残る1つの値を示す。
3. If `|` のある候補を通って選ばれる値が1つもない, the Cytlus compiler shall その候補を到達しないものとして診断し、Cを出力しない。候補を通って選ばれる値とは、そのarmの他の位置のpatternにも合い、それより前のarmに合わず、その候補を囲むどの段の `|` でも前にある候補に合わない値である。armに `|` がない場合はarm全体を1つの候補として同じ規則で判定する。例えば `(0, false)` の後の `(0 | 1, false | true)` は受理し、`(0, _)` の後の `(0 | 1, false)` と、`(0, false) | (0 | 1, false)` の内側の `0` は診断する。
4. When 対象が構築直後の値などで特定の値を持つことが明らかな場合でも, the Cytlus compiler shall すべてのarmの名前・型・所有の規則を検査し、値の既知性を理由に網羅性の不足や到達しない候補の判定を変えない。

### Requirement 6: 所有と観察

**Objective:** As a move型の利用者, I want 入れ子のpatternでも所有の規則が保たれてほしい, so that 移動後の値を誤って使わない。

#### Acceptance Criteria
1. When 所有matchの対象がmove型である, the Cytlus compiler shall どのarmが選ばれても、またpatternが名前・`_`・copy値の取り出しのどれであっても、対象全体を一度だけ消費したものとして扱う。対象が変数なら、armの中とmatchの後では再初期化までその変数を使えない。
2. When 所有matchのpatternがmove型の値を束縛する, the Cytlus compiler shall その値を新しい所有値として渡す。move型の値を `_` で受けた場合は、新しい所有値も自動解放も生じない。
3. When 観察のmatchを書く, the Cytlus compiler shall move型の値を含む位置でもvariant patternやliteralで中を調べることを許し、copy型の値を束縛できるものとする。観察は元の値を消費しない。
4. If 観察のmatchで、move型の値、またはcopyと保証できない型（型仮引数そのものや、型仮引数を含みcopyと保証できない型）の値を名前で束縛する, the Cytlus compiler shall その束縛の位置を診断し、Cを出力しない。armの先頭の名前で対象全体を束縛する場合も同じく判定する。汎用関数の中では、具体化の有無にかかわらず関数の宣言で判定する。
5. When `|` の候補がmove型の値を束縛する, the Cytlus compiler shall どの候補が合っても同じ名前の束縛に同じ所有の結果を与え、合わなかった候補からは値を取り出さない。
6. The Cytlus compiler shall 部分moveを導入せず、armの後の合流と `defer` 内のmatchにも move-types の既存の規則を適用する。

### Requirement 7: matchの構文と既存のprogram

**Objective:** As a 既存のCytlus利用者, I want 今のprogramがそのまま動いてほしい, so that 機能追加で既存のコードを直さずに済む。

#### Acceptance Criteria
1. When 直後に本体のblockが続く位置（`if`・`while` の条件と、for-eachの見出しの式）以外に `match (式) {` を書く, the Cytlus compiler shall 従来どおりそれを常に `match` として読む。C形式の `for` の条件もこちらに含む。armが1つもない場合、armの構文が誤っている場合、guardを書いた場合は、`match` の誤りとして診断し、Cを出力しない。例えば `match (b) { x => {} }` を受理し、`let x = match (b) { true if b => 1 };` はguardを未対応として診断する。
2. When `if`・`while` の条件、またはfor-eachの見出しの式に `match (式) {` を書く, the Cytlus compiler shall `{` から最初のarmの終わり（括弧の外にある最初の `,` または対応する `}`）までの間に、括弧の外の `=>` がある場合に限り（ここでの括弧は `()`・`[]`・`{}` と、明示的な型引数の `::<...>` を指す。例えばguardの中の `pred::<i32, bool>(1)` の `,` はarmの終わりとしない） `match` として読み、それ以外は従来どおり `match` という名前の関数の呼び出しとして扱う。`match` として読んだ後は、対象外のpatternやguardを7.1と同じく診断する。例えば `if match (b) { true => true, false => false } { ... }` は `match` を条件にした `if`、`if match (1) { 0..=1 => true, _ => false } { ... }` は範囲patternを未対応として診断する `match`、`if match(1) { ... }` と `for i in 0..match(1) { ... }` は関数呼び出しである。
3. When 本仕様の前に受理されていたprogramをコンパイルする, the Cytlus compiler shall 同じ終了値・同じ出力・同じ停止の振る舞いを持つCを生成する。
4. When patternを含む有効なprogramをコンパイルする, the Cytlus compiler shall 既存の機能と同じく、hostedとfreestandingの両方で標準CとしてコンパイルできるCを出力する。

### Requirement 8: 利用者向けの文書

**Objective:** As a Cytlusの利用者, I want 書けるpatternと書けないpatternを文書で知りたい, so that 試行錯誤せずにmatchを書ける。

#### Acceptance Criteria
1. The Cytlus project shall 利用者向けの文書から、入れ子pattern・複数pattern・literal条件を未提供とする記述を取り除き、本仕様で書けるpatternの例を、終了値つきの完全なprogramで示す。
2. The Cytlus project shall Boundary Contextで対象外としたpatternの形が未提供であることを文書に明記する。
3. The Cytlus project shall 文書に載せた例を、既存の文書例の検証と同じ方法で確かめる。受理例はコンパイルと実行で終了値を、拒否例は診断の内容とCを出力しないことを確かめる。
