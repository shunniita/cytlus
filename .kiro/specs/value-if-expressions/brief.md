# 値を返す if

条件で値を選び、その値を後続処理へ渡せるようにする。各枝には1つの式を書く。利用者の訂正「let-inのような感じで複数の式からの1つの値は許容したいけど、文はちょっとな…」に従い、複数の計算を不変の名前の束縛でつなぐ案を要件草稿にする。

```cytlus
let fee: i32 = if rush {
    let base = price() in
    let tax = rate(base) in
    base + tax
} else { 80 };
charge(fee);
```

`let 名前 = 初期値 in 本体式` は具体記法の仮案である。利用者がこの綴りを指定・承認した記録はない。束縛は式の一部であり、通常の `let` 文を並べたものではない。`price()`、`rate(base)`、`base + tax` を順に一度ずつ評価する。新しい名前は対応する `in` 以降だけで使え、その枝の外には出ない。対象は枝での値の組み立てであり、枝の外の一般の値位置へ `let-in` を広げる要件は加えない。

## 書けるものと書けないもの

次は構文と意味を比較するための断片であり、未実装の新構文についてCLIで成功を実測した例ではない。

| 枝に書く断片 | 草稿での扱い |
|---|---|
| `120` | 1つの値式 |
| `price() + rate(10)` | 値を返す呼び出しと演算の合成。呼び出しに従来許される副作用は使える |
| `let base = price() in let tax = rate(base) in base + tax` | 不変の局所束縛を組み合わせた1つの式。記法は仮案 |
| `read_price()?` | ResultまたはOptionに対する既存の後置伝播の型規則が成立する場合に使える |
| `apply(fn(x: i32) -> i32 { return x + 1; }, 10)` | 既存の無名関数を受け取る関数の呼び出し。無名関数の本体は別の本体 |
| `log(); 120` | 拒否。式文を順に実行する列 |
| `let base = price(); base + 1` | 拒否。通常のlet文と末尾式 |
| `fee = 120; fee` | 拒否。代入文と末尾式 |
| `return 120;`、`break;`、`continue;`、`defer close();` | 拒否。枝の式の代わりに制御文や後始末の登録を置く |
| `{ 120 }`、空の枝、`120;` | 拒否。任意のブロック式、結果の欠落、値の破棄 |

枝に一般の文を置かないという範囲は、副作用のない式だけに制限する意味ではない。許された借用を引数に渡す値返却呼び出しも使える。`Unit` を捨てる新しい束縛・sequence・discard構文は作らず、既存のUnit制限を維持する。単一の式としての無名関数の中身は独立した本体であり、そこで従来許される文まで禁止するものではない。

## 既存実装との照合

対象checkoutは `5f4d187f473c7181b95a70758c9d63c9809d9c68`。グラフの索引世代は `2026-11-28T12:46:02Z`。対象ソースのcoverageは `metadata_changed` だったため、以下は実ソースでも照合した。

- `src/parser.rs:1424`・`1868` と `src/semantic/typing.rs:1784`：従来の文ifはブロック内の文を扱うが、値位置のifは未対応と診断する。本草稿は値位置だけを拡張し、文ifを維持する。
- `src/semantic/tagged_unions.rs:760`：式matchは周囲の期待型を各armへ渡し、期待型がなければ各armの結果を照合する。新しいifもこれに合わせる。
- `src/semantic/typing.rs:96` と `src/semantic.rs:7632`：Unitを許す式文と値が必要な位置を区別している。Unitの局所束縛による捨て方は追加しない。
- `src/semantic.rs:3832`：通常のlet文は初期値より先に名前を登録し、初期値からの同名参照を外側の名前へ解決しない。新しいlet-inの束縛は `in` 以降だけ有効とするため、同名の外側の束縛がある場合の初期値の解決は通常のlet文と異なる。従来のlet文の規則は変更しない。
- `src/semantic/moves/flow.rs:1170`：既存のmatchは排他的な経路から所有権の状態を合流する。新しい分岐にも移動後使用・借用・後始末の保護の制限を維持する。
- `src/token.rs:245` と `src/parser.rs:1358`：`in` は通常の識別子で、for-eachの区切りでは文脈で認識する。新しい区切りの仮案でも全域予約語化せず、既存の名前とfor-eachを保つ。

新構文の実装・実行検証は行っていない。評価順は[式評価](../expression-evaluation-order/requirements.md)、型・参照・move・無名関数の制限は各既存機能に従う。hostedとfreestandingの値と順序を一致させ、標準C99以降へ変換し、追加のヒープやランタイムを要求しない。

## 引き継ぐ仕様と依存文書の差

[型検査 要件7](../core-type-checking-and-inference/requirements.md)、[配列値 要件6.3](../array-value-semantics/requirements.md)、[式match 要件5.5](../tagged-unions/requirements.md) のうち、値位置のifを拒否する部分を本仕様の対象範囲で置き換える。一般のブロック式、文matchの値化、通常の関数本体の暗黙返却は導入しない。固定済みの既存仕様本文は書き換えない。

後置 `?` の初版は利用者の現在の範囲に従い標準Resultと標準Optionを含む。照合時の[後置伝播の要件](../postfix-propagation/requirements.md)と `docs/LANGUAGE_SPEC.md` はResult限定で、Optionを拒否すると記載している。要件改訂時は作業ツリーにResult版だけがあった。その後、ローカルコミット `743e9a3` で[Optionの後置伝播](../postfix-option-propagation/requirements.md)を比較基準へ統合した。本仕様でOption伝播を独自に設計せず、依存仕様の改訂・実装との統合確認を後続工程に残す。`in` の区切りは所属判定演算子を導入するものではなく、productの用途特化の `in` 演算を対象外とする方針も変更しない。

旧版はコミット `5f4d187` と [承認履歴](workflow-delegation.md)から追跡できる。「通常の文＋末尾式」版の仮承認を、本草稿の承認として扱わない。
