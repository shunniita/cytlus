# タグ付きunionとmatch

単相の enum と網羅的な match を実装しています。2026-11-16にWindowsでの統合検証を含む技術的GOを記録し、11月22日にmainへ統合しました。仕様の正式承認とrelease認定は保留中です。[統合の記録](../.kiro/steering/roadmap.md)・[58基準の対応表](../.kiro/specs/tagged-unions/acceptance-tests.md)・[検証手順](../tests/tagged_unions/README.md)

## 成功時にデータを渡さない処理

`std.Result<Unit, i32>` の `Ok(())` と `std.Option<Unit>` の `Some(())` は、それぞれ値を1個持ちます。`None()` の引数は0個です。

次の `write` は利用者が定義した関数です。`write(fail)?;` は成功したら中身を捨てて次の行へ進み、失敗したらエラーを返します。`defer` はどちらの経路でも `run` を抜けるときに1回実行されます。最初の呼び出しで `n` は11になり、2回目は後始末だけで12になります。終了値はエラーの7を足した19です。

<!-- tu-example: unit_payload -->
```cytlus
fn write(fail: bool) -> std.Result<Unit, i32> {
    if fail { return std.Result::<Unit, i32>::Err(7); }
    return std.Result::<Unit, i32>::Ok(());
}
fn run(n: &mut i32, fail: bool) -> std.Result<Unit, i32> {
    defer { n += 1; }
    write(fail)?;
    n += 10;
    return write(false);
}
fn main() -> i32 {
    let mut n = 0;
    let first = run(&mut n, false);
    let u = match (first) { std.Result::Ok(x) => x, std.Result::Err(_) => () };
    u;
    let second = run(&mut n, true);
    return match (second) { std.Result::Ok(_) => 0, std.Result::Err(e) => n + e };
}
```

`Ok()` には引数が足りません。成功を表すには `Ok(())` と書きます。

<!-- tu-example: unit_empty -->
```cytlus
fn main() { let r = std.Result::<Unit, i32>::Ok(); }
```

`Ok(x)` で中身を束縛したり、`Ok(_)` で無視したりできます。`Unit` 自体を `match` の対象にすると次の例のように拒否されます。

<!-- tu-example: unit_bare -->
```cytlus
fn main() -> i32 { return match (()) { _ => 1 }; }
```

## 宣言・構築・値の受渡し

引数なしvariantは宣言では End、構築とpatternでは Read::End() と書きます。payloadは具体的な値型を位置順に並べます。式matchの各armは同じ型の式を返します。対象の括弧とarm間commaは必須です。末尾commaは省略できます。

次の完全なprogramの終了値は53です。成功payloadを次の関数へ渡し、失敗と終端も処理します。patternの value は外側の value と別の束縛で、match後は外側の7が使われます。

<!-- tu-example: outcome -->
```cytlus
enum Read { Ok(i32, str), Err(i32), End }
fn next(value: i32) -> i32 { return value + 1; }
fn unwrap(result: Read) -> i32 {
    return match (result) {
        Read::Ok(value, label) => next(value) + (label.len as i32),
        Read::Err(code) => code,
        Read::End() => 0,
    };
}
fn main() -> i32 {
    let value: i32 = 7;
    let success: i32 = match (Read::Ok(40, "ok")) {
        Read::Ok(value, label) => next(value) + (label.len as i32),
        Read::Err(code) => code,
        Read::End() => 0,
    };
    return success + unwrap(Read::Err(3)) + unwrap(Read::End()) + value;
}
```

## 所有を移さない観察

観察matchではenumの場所を`&place`で指定するか、enumへの参照仮引数を直接対象にします。copy型の値はarmの開始時に独立した値として束縛します。次の終了値は12で、元のenumを置換しても first / second は変わりません。

<!-- tu-example: observe -->
```cytlus
enum Pair { Both(i32, i32), Empty }
fn replace(pair: &mut Pair) { pair = Pair::Empty(); }
fn main() -> i32 {
    let mut pair: Pair = Pair::Both(1, 2);
    match (&pair) {
        Pair::Both(first, second) => {
            replace(&mut pair);
            return first * 10 + second;
        },
        Pair::Empty() => { return 0; },
    }
}
```

## move型・文match・defer

属性 #[move] またはmove payloadを一つでも持つenumは全体がmove型です。所有matchはenum全体を一度消費し、move payloadの束縛を新しい所有値として渡します。観察ではmove型の値を名前で束縛できません。文matchのarmはblockで、末尾semicolonは不要です。

次の終了値は11です。観察後に元の所有値を消費でき、選択armのdeferが2、外側のdeferが9を記録します。return値の11はdeferより先に評価されます。

<!-- tu-example: move_defer -->
```cytlus
#[move] struct Ticket { code: i32 }
enum Delivery { Item(Ticket), Empty }
struct Log { code: i32 }
fn add(log: &mut Log, digit: i32) { log.code = log.code * 10 + digit; }
fn inspect(delivery: &Delivery) -> i32 {
    return match (delivery) { Delivery::Item(_) => 7, Delivery::Empty() => 0 };
}
fn consume(delivery: Delivery, log: &mut Log) -> i32 {
    defer add(&mut log, 9);
    match (delivery) {
        Delivery::Item(ticket) => {
            defer add(&mut log, 2);
            add(&mut log, 1);
            return ticket.code;
        },
        Delivery::Empty() => { return 0; },
    }
}
fn main() -> i32 {
    let delivery: Delivery = Delivery::Item(Ticket { code: 11 });
    let observed: i32 = inspect(&delivery);
    let mut log: Log = Log { code: 0 };
    let value: i32 = consume(delivery, &mut log);
    if (observed == 7 && log.code == 129) { return value; }
    return 0;
}
```

## module

同じdirectoryの answer.cyt に公開enumを置きます。公開enumの全variantを利用できます。

<!-- tu-example: module_library -->
```cytlus
pub enum Answer { Yes(i32), No }
pub fn evaluate(answer: Answer) -> i32 {
    return match (answer) { Answer::Yes(value) => value + 1, Answer::No() => 0 };
}
```

同じdirectoryの main.cyt は次の内容です。終了値は42です。型とpatternも既存の module.Type 修飾を使います。

<!-- tu-example: module -->
```cytlus
import answer;
fn main() -> i32 {
    let first: i32 = answer.evaluate(answer.Answer::Yes(41));
    return match (answer.Answer::No()) {
        answer.Answer::Yes(value) => value,
        answer.Answer::No() => first,
    };
}
```

## matchのpattern

enum、構造体、タプル、固定長配列、固定幅整数、`bool`、`char`、`str`、`f32`、`f64`を所有matchの対象にできます。variant・構造体・タプル・配列のpatternには別のpatternを入れ子にできます。整数・bool・文字列・文字のliteralは同じ値に合い、`_`はどの値にも合います。浮動小数点のliteralはpatternに書けません。名前を書くと、その位置の値を束縛します。

armは上から、`|`で並べた候補は左から調べ、最初に合うものを選びます。同じ`|`に並ぶ候補は、同じ名前を同じ型で束縛する必要があります。式matchも文matchも、すべての値を網羅する必要があります。

### 入れ子のOptionとResult

1つのmatchで`Option`とその中の`Result`を調べます。`Err`と`None`は`|`で同じarmにまとめます。終了値は42です。

<!-- tu-example: pattern_option_result -->
```cytlus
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

### タプルと整数

`(-1 | 0, true)`は、第1要素が`-1`か`0`で、第2要素が`true`のタプルに合います。終了値は42です。

<!-- tu-example: pattern_tuple_integer -->
```cytlus
fn score(pair: (i32, bool)) -> i32 {
    return match (pair) {
        (-1 | 0, true) => 20,
        (n, false) => n,
        (_, true) => 0,
    };
}

fn main() -> i32 {
    return score((-1, true)) + score((22, false));
}
```

### 整数の範囲

`a..b` は `a` 以上 `b` 未満、`a..=b` は両端を含みます。端点は照合位置の整数型に収まるリテラルです。`u8` の最大値 `255` を含めるには `..=255` と書きます。両端が同じ閉区間は1値に一致し、空の半開区間や降順の範囲は診断します。

次の例は `u8` の全域を覆い、終了値は42です。

<!-- tu-example: pattern_integer_range -->
```cytlus
fn classify(value: u8) -> i32 {
    return match (value) {
        0..10 => 1,
        10..=19 => 40,
        20..=255 => 1,
    };
}

fn main() -> i32 {
    return classify(9) + classify(19) + classify(255);
}
```

範囲の間に値が残ると、その値を反例として報告します。次の例では `10` が残ります。

<!-- tu-example: pattern_integer_range_gap -->
```cytlus
fn classify(value: u8) -> i32 {
    return match (value) {
        0..10 => 1,
        11..=255 => 2,
    };
}

fn main() -> i32 {
    return classify(10);
}
```

### 文字列リテラル

照合位置の型が `str` なら、二重引用符の文字列リテラルを使えます。照合は `str` の等値比較と同じく、長さとすべてのバイトを比較します。空文字列と `\0` で表す値0のバイトも比較に含みます。

次の例は `"a\0b"` を選び、42を返します。

<!-- tu-example: pattern_string_literal -->
```cytlus
fn classify(value: str) -> i32 {
    return match (value) {
        "" => 0,
        "a\0b" => 42,
        "a" | "a\0c" => 1,
        _ => 2,
    };
}

fn main() -> i32 { return classify("a\0b"); }
```

次の例では、空文字列などと照合できるarmがないため、コンパイラは非網羅を診断します。

<!-- tu-example: pattern_string_literal_gap -->
```cytlus
fn main() -> i32 {
    return match ("ok") {
        "ok" => 42,
    };
}
```

### 浮動小数点の値

`f32` と `f64` も match の対象にできますが、浮動小数点のリテラルは pattern に書けません。`0.1 + 0.2` が `0.3` と一致しないような計算誤差を、対応表の形が隠すためです。値を名前で受け取り、ガードで比べます。許容誤差を決めて比べるときは [`std.approx_eq`](STD.md#浮動小数点の近似比較)、ぴったり一致を求めるときは `==` を使います。

次の例は `0.1 + 0.2` を `0.3` に近い値として分類し、1を返します。

<!-- tu-example: pattern_float_guard -->
```cytlus
fn classify(x: f64) -> i32 {
    return match (x) {
        v if std.approx_eq::<f64>(v, 0.3, 1e-9) => 1,
        _ => 2,
    };
}

fn main() -> i32 {
    let x: f64 = 0.1 + 0.2;
    return classify(x);
}
```

次の例は pattern に浮動小数点のリテラルを書いたため拒否されます。

<!-- tu-example: pattern_float_literal_rejected -->
```cytlus
fn main() -> i32 {
    let x: f64 = 0.5;
    return match (x) { 0.5 => 1, _ => 2 };
}
```

### 構造体のフィールド

`Type { field: pattern }` の形でフィールドを指定します。宣言と異なる順序や末尾のカンマを使えます。無視するフィールドは `_` で指定するか、最後に `..` を書いて残りをまとめて省略します。`..` を使わない場合は全フィールドが必要です。空の構造体は `Type {}`、import先の公開型は `module.Type { ... }` と書きます。汎用構造体のフィールド型は照合位置から決まります。

次の例は `valid` が真のときだけ `value` を取り出し、42を返します。

<!-- tu-example: pattern_struct_fields -->
```cytlus
struct Reading { value: i32, valid: bool }

fn score(reading: Reading) -> i32 {
    return match (reading) {
        Reading { valid: true, value: n } => n,
        Reading { valid: false, value: _ } => 0,
    };
}

fn main() -> i32 {
    return score(Reading { value: 42, valid: true });
}
```

次の例は `x` を二度指定しているため拒否されます。

<!-- tu-example: pattern_struct_duplicate -->
```cytlus
struct Point { x: i32 }

fn main() -> i32 {
    return match (Point { x: 42 }) { Point { x: n, x: n } => n };
}
```

次の例は `channel` と `valid` を省略し、`value` の42を返します。

<!-- tu-example: pattern_struct_rest -->
```cytlus
struct Reading { value: i32, valid: bool, channel: i32 }

fn main() -> i32 {
    let reading = Reading { value: 42, valid: true, channel: 1 };
    return match (reading) { Reading { value: n, .. } => n };
}
```

`..` の後にはフィールドを書けません。

<!-- tu-example: pattern_struct_rest_followed -->
```cytlus
struct Reading { value: i32, valid: bool }

fn main() -> i32 {
    let reading = Reading { value: 42, valid: true };
    return match (reading) { Reading { .., value: n } => n };
}
```

### タプルの位置を省略する

`(first, .., last)` のように `..` を一度書くと、前に書いたパターンは先頭から、後ろに書いたパターンは末尾から対応します。`(..)` で全位置を省略できます。末尾のカンマは従来どおり使えません。

次の例は先頭の真偽値を調べ、末尾の42を束縛します。

<!-- tu-example: pattern_tuple_rest -->
```cytlus
fn main() -> i32 {
    return match ((true, 0, 42)) {
        (true, .., value) => value,
        _ => 1,
    };
}
```

同じタプルパターンで二つ目の `..` を書くと、その位置で診断します。

<!-- tu-example: pattern_tuple_rest_duplicate -->
```cytlus
fn main() -> i32 {
    return match ((true, 0)) { (.., ..) => 42 };
}
```

### 固定長配列の要素

`[pattern, ...]` で全要素を位置順に指定します。1要素の配列や多次元配列にも使えます。末尾のカンマを付けられます。空の `[]` は構文エラーです。

次の例は、先頭要素が0なら二番目の値を取り出し、42を返します。

<!-- tu-example: pattern_array_elements -->
```cytlus
fn select(values: [i32; 2]) -> i32 {
    return match (values) {
        [0, value] => value,
        [value, _] => value,
    };
}

fn main() -> i32 {
    return select([0, 42]);
}
```

次の例では配列の要素数とパターンの要素数が違うため、パターンの位置で診断します。

<!-- tu-example: pattern_array_length -->
```cytlus
fn main() -> i32 {
    let values: [i32; 2] = [41, 42];
    return match (values) { [only] => only, _ => 1 };
}
```

配列パターンに `..` を一度書くと、前に書いたパターンは先頭から、後ろに書いたパターンは末尾から対応します。省略できる要素は0個以上です。`[..]` で全位置を省略できます。次の例は先頭が1のとき末尾を束縛し、42を返します。

<!-- tu-example: pattern_array_rest -->
```cytlus
fn select(values: [i32; 3]) -> i32 {
    return match (values) {
        [1, .., last] => last,
        _ => 0,
    };
}

fn main() -> i32 { return select([1, 5, 42]); }
```

同じ配列パターンで二つ目の `..` を書くと、その位置で診断します。

<!-- tu-example: pattern_array_rest_duplicate -->
```cytlus
fn main() -> i32 {
    let values: [i32; 2] = [41, 42];
    return match (values) { [1, .., ..] => 42, _ => 0 };
}
```

### variantのペイロードを省略する

`Packet::Data(1, .., last)` のように `..` を一度書くと、前に書いたパターンはペイロードの先頭から、後ろに書いたパターンは末尾から対応します。省略できる位置は0個以上です。次の例は先頭が1のとき末尾を束縛し、42を返します。

<!-- tu-example: pattern_variant_rest -->
```cytlus
enum Packet { Data(i32, bool, i32), Empty }

fn main() -> i32 {
    let packet = Packet::Data(1, true, 42);
    return match (packet) {
        Packet::Data(1, .., last) => last,
        _ => 0,
    };
}
```

`Packet::Data(..)` はvariantが `Data` ならすべてのペイロード値に一致します。引数なしvariantの `Packet::Empty(..)` は `Packet::Empty()` と同じ意味です。

<!-- tu-example: pattern_variant_rest_all -->
```cytlus
enum Packet { Data(i32, bool), Empty }

fn main() -> i32 {
    let packet = Packet::Data(5, false);
    return match (&packet) {
        Packet::Data(..) => 42,
        Packet::Empty(..) => 0,
    };
}
```

同じvariantパターンで二つ目の `..` を書くと、その位置で診断します。

<!-- tu-example: pattern_variant_rest_duplicate -->
```cytlus
enum Packet { Data(i32, bool) }

fn main() -> i32 {
    let packet = Packet::Data(5, false);
    return match (packet) { Packet::Data(.., ..) => 42 };
}
```

### 観察でmove payloadの中を調べる

観察matchでは、move型のpayloadでもvariantやliteralで中を調べられます。束縛できるのはcopy型の値です。次の例では`n`を束縛し、観察の後で`message`を所有matchで消費します。終了値は42です。

<!-- tu-example: pattern_observe_move -->
```cytlus
#[move] enum Payload { Reading(i32, bool), Missing }
enum Message { Data(Payload), Empty }

fn main() -> i32 {
    let message = Message::Data(Payload::Reading(41, true));
    let observed = match (&message) {
        Message::Data(Payload::Reading(n, true)) => n,
        _ => 0,
    };
    let consumed = match (message) { Message::Data(_) => 1, Message::Empty() => 0 };
    return observed + consumed;
}
```

### 網羅性不足の反例

`(false, false)`に合うarmがありません。

<!-- tu-example: pattern_missing_witness -->
```cytlus
fn main() -> i32 {
    return match ((false, false)) {
        (true, _) => 1,
        (false, true) => 2,
    };
}
```

```text
error: non-exhaustive `match`: `(false, false)` is not covered
```

### 到達しない候補

`0x0`は先に書いた`0`と同じ値なので、2番目の候補には到達しません。

<!-- tu-example: pattern_unreachable_alternative -->
```cytlus
fn main() -> i32 {
    return match (0) { 0 | 0x0 => 1, _ => 0 };
}
```

```text
error: unreachable pattern
```

### 候補間の束縛名の不一致

`x`は最初の候補だけで束縛されています。

<!-- tu-example: pattern_alternative_bindings -->
```cytlus
fn main() -> i32 {
    return match ((0, 1)) { (0, x) | (y, 1) => x, _ => 0 };
}
```

```text
error: `x` must be bound in every alternative
```

### ガードで arm を選ぶ

pattern の後に `if` と `bool` 型の条件を書くと、pattern が合ったときだけ条件を一度評価します。条件が真ならその arm の本体を実行し、偽なら同じ `match` の次の arm に進みます。`|` では最初に合った候補の束縛を使います。ガードが偽でも、その arm の別候補は試しません。

<!-- tu-example: pattern_guard -->
```cytlus
fn main() -> i32 {
    return match ((0, 1, 9)) {
        (0, x, _) | (_, 1, x) if x == 9 => 42,
        _ => 0,
    };
}
```

最初の候補で `x` は `1` になるので、ガードが偽になり `0` を返します。ガードを評価したときの副作用は残ります。

### ガードだけでは網羅にならない

ガードの条件が `true` と書いてあっても、網羅性はガードなしの arm で判定します。

<!-- tu-example: pattern_guard_not_exhaustive -->
```cytlus
fn main() -> i32 {
    return match (true) { true if true => 1, false => 0 };
}
```

```text
error: non-exhaustive `match`: `true` is not covered
```

### move 束縛をガードに渡すと拒否される

ガードから使えるパターン束縛は copy 型に限られます。move 型は arm の本体で受け取れます。観察 `match` のガードでは、観察先と重なる場所の変更や消費、可変参照での引き渡しも拒否します。

<!-- tu-example: pattern_guard_move_binding -->
```cytlus
#[move] struct Ticket { number: i32 }
enum Parcel { Ready(Ticket), Empty }

fn eligible(ticket: &Ticket) -> bool { return ticket.number > 0; }

fn main() -> i32 {
    return match (Parcel::Ready(Ticket { number: 42 })) {
        Parcel::Ready(ticket) if eligible(&ticket) => ticket.number,
        _ => 0,
    };
}
```

```text
error: `match` guard cannot use a non-copy pattern binding
```

## 拒否される例

以下はそれぞれ単独の違反を持つ完全な入力で、診断一件とC非出力を検証します。未使用の関数や静的に選ばれないarmも検査対象です。

### payloadの個数違い

<!-- tu-example: arity -->
```cytlus
enum Answer { Value(i32), End }
fn main() -> i32 { let answer: Answer = Answer::Value(); return 0; }
```

### 網羅性不足

Bを処理するarmが必要です。全variant列挙後の余分な _ や、重複・末尾以外の _ も拒否します。

<!-- tu-example: nonexhaustive -->
```cytlus
enum Choice { A, B }
fn main() -> i32 { return match (Choice::A()) { Choice::A() => 1 }; }
```

### 式armと文blockの混在

<!-- tu-example: mixed -->
```cytlus
enum Choice { A, B }
fn main() -> i32 {
    return match (Choice::A()) { Choice::A() => 1, Choice::B() => { return 2; } };
}
```

### 同じpattern内の束縛名重複

_ は複数使えます。名前付きbinderは不変で、別armやmatch後へ漏れません。

<!-- tu-example: duplicate_binding -->
```cytlus
enum Pair { Both(i32, i32), Empty }
fn main() -> i32 {
    return match (Pair::Both(1, 2)) { Pair::Both(x, x) => x, Pair::Empty() => 0 };
}
```

### 消費したenumの再使用

<!-- tu-example: move_reuse -->
```cytlus
#[move] enum Handle { Open, Closed }
fn main() -> i32 {
    let handle: Handle = Handle::Open();
    match (handle) { _ => 0 };
    match (handle) { _ => 0 };
    return 0;
}
```

### 観察によるmove payloadの取得

ticketを _ にすれば観察できます。payloadへの借用束縛は提供していません。

<!-- tu-example: observe_move -->
```cytlus
#[move] struct Ticket { code: i32 }
enum Delivery { Item(Ticket), Empty }
fn main() -> i32 {
    let delivery: Delivery = Delivery::Item(Ticket { code: 1 });
    return match (&delivery) { Delivery::Item(ticket) => ticket.code, Delivery::Empty() => 0 };
}
```

### 非公開module型

hidden.cyt は次の内容です。

<!-- tu-example: private_library -->
```cytlus
enum Hidden { Value(i32) }
```

この main.cyt は非公開型を使用するため拒否します。

<!-- tu-example: private_module -->
```cytlus
import hidden;
fn main() -> i32 { let value = hidden.Hidden::Value(1); return 0; }
```

### defer内のreturn

defer内のdeferも禁止です。trapや外部Cの非復帰では後続のdeferを実行しません。

<!-- tu-example: defer_return -->
```cytlus
enum Choice { A, B }
fn main() -> i32 {
    defer match (Choice::A()) { Choice::A() => { return 1; }, Choice::B() => {} }
    return 0;
}
```

### enumのC ABI公開

<!-- tu-example: enum_abi -->
```cytlus
enum Choice { A }
#[export] fn invalid(value: Choice) {}
```

## 提供範囲と検証

型引数付きstruct/enumは[generic型ガイド](GENERIC_TYPES.md)、汎用関数は[汎用関数ガイド](GENERIC_FUNCTIONS.md)、タプルは[タプル値](LANGUAGE_SPEC.md#タプル値)、標準の2つのenumは[標準OptionとResult](LANGUAGE_SPEC.md#標準optionとresult)を参照してください。

次のpatternは提供していません。

- 端点の省略・非リテラルによる整数の範囲、浮動小数点のリテラル・範囲
- フィールド名だけの束縛省略、enumの名前付きpayload
- `name @ pattern`、`mut`・`ref`・参照の束縛、定数名による照合
- `else` のない `let` や関数仮引数での反駁可能な pattern。照合に失敗したときに分岐する書き方は [let-else](LANGUAGE_SPEC.md#let-else) を参照してください。

ループ内の文 `match` では、腕から `break;` でループを抜けたり、`continue;` で次の反復へ進んだりできます。

同梱の標準Resultを直接返す関数では、関数本体直下の `errdefer` を使えます。失敗時だけのcloseと、成功時に直接 `Ok(h)` で所有権を渡す例は[errdefer文](LANGUAGE_SPEC.md#errdefer文)を参照してください。内側の登録と、helperなどの動的式を通す保護対象のmoveは拒否されます。

trait、?、一般の参照保存/返却、block/if値式、enumのC ABI公開、自動解放、move型の配列は提供していません。参照先のmove enum全体の置換や、field/indexからの部分moveも対象外です。

既存の match という関数名・型名・field名・module名は維持します。`if`・`while`の条件やfor-eachの見出しでは、最初のarmに括弧の外の`=>`があればmatchとして読みます。数値tagの公開やpayloadへの直接fieldアクセス、enum全体の比較・数値演算・bool条件はありません。

文書テストはこの文書からコードブロックを抽出します。受理例はgccとclangでC11・O2の実行ファイルを作り、終了値を検査します。拒否例は、Cを出力せず、期待する文言とソース位置を含む診断を1件出すことを確かめます。

```powershell
cargo build --locked
python tests/tagged_unions/docs.py
```

専用matrixの全32構成と、標準・関連回帰、開始版比較、最終独立レビューを完了しました。[Task 8の記録](../.kiro/specs/tagged-unions/verification/task-8.md)にはLinuxで不足した検証と、その後のWindowsでの成功を分けて保存しています。
