# 標準Optionの後置 `?`

`Option` を返す関数で `let n = lookup(key)?;` と書き、値があれば使い、欠けていればその場で呼び出し元に返したい。利用者は後置式の初版に標準Resultと標準Optionの両方を指定した。[Resultの要件](../postfix-propagation/requirements.md)の2.1のうち、標準Option同士を拒否する範囲を本仕様で置き換える。

### 1. 値の有無を伝える

1. When 入力が同梱の `std.Option<T>` で現在の関数が同梱の `std.Option<U>` を直接返す, the Cytlus compiler shall 入力に後置した `?` の型を `T` とする。`T` と `U` は異なってよい。
2. When 入力が `Some(x)` のとき, the generated program shall 値 `x` を一度だけ取り出して、その位置から評価を続ける。
3. When 入力が `None` のとき, the generated program shall 現在の関数が宣言した `Option<U>` の `None` を組み立て、呼び出し元へ直ちに返す。まだ評価していない引数、代入先への未実行の書き込み、以降の文は実行しない。
4. When 入力も返却先も同梱のResultである, the Cytlus compiler shall 従来どおり同じエラー型を要求し、成功値を取り出すか、同じエラー値を返す。

### 2. 伝播先を確認する

1. If 入力と返却先がOptionとResultの組み合わせ、その他の型、または標準型に似せた利用者定義型である, then the Cytlus compiler shall 疑問符を指す診断で拒否し、Cを出力しない。ローカルの `std.cyt` にある同名の型も対象に含めない。
2. When 汎用関数や無名関数の本体で `?` を使う, the Cytlus compiler shall その本体自身の入力型と戻り型を照合する。型仮引数を含む標準Optionを認め、未使用の汎用宣言でも不適合は診断する。
3. When `None` で関数を抜ける, the generated program shall 明示的な `return std.Option::<U>::None();` と同じ順序で到達済みの通常の `defer` を実行する。`Some` から値を取り出すだけなら退出しない。`errdefer` を登録できる関数は従来どおり標準Resultを返すものに限る。
4. If 同じ本体の後始末内で `?` を使う, then the Cytlus compiler shall 入力が既知の `Some` でも拒否する。後始末内に定義された無名関数の本体は独立に検査する。

### 3. 値の扱いと既存コード

1. When 入力またはpayloadがmove値である, the Cytlus compiler shall 所有するOptionを明示的にmatchした場合と同じ移動・借用規則を適用する。既移動値、禁止された部分move、後始末が保護する値の移動を拒否する。
2. When 分岐、反復、短絡、他の後置演算、連続した `??` と組み合わせる, the generated program shall 到達したオペランドだけを一度評価する。オペランド自体がtrapや非復帰で停止したときは `None` として退出処理を始めない。
3. Where hostedまたはfreestandingのCを生成する, the Cytlus compiler shall 同じ正常値・早期返却・副作用順を提供する。既存のResultの生成C、後置式のないプログラムの受理・診断・生成Cを維持し、今回の機能のための追加ランタイムやヒープを要求しない。
