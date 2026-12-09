# Requirements Document

## Project Description (Input)

### 誰の問題か

Cytlusで算術演算、ビット操作、添字アクセス、ループカウンタ更新を簡潔に記述したい利用者。

### 現状

現在Cytlusでは代入文 `x = e;` は利用できるが、複合代入文 `x op= e;`（`+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=`）は未対応である（`docs/LANGUAGE_SPEC.md`「break/continue、`++`、複合代入は未対応です」）。実際に `x += 2;` を入力すると、字句解析・構文解析において `+` の二項演算子の後に `=` が現れるため構文エラー `error: expected an expression, found \`=\`` が発生する。また、`for (let mut i = 0; i < 10; i += 1)` のようなC形式 `for` ループの更新節でも複合代入が使えず、常に `i = i + 1` や `arr[f()] = arr[f()] + 1` のように代入先を冗長に記述する必要がある。さらに配列添字を含む `arr[idx()] += 1` のような更新では、代入先を複製して書くと添字式が二重評価され、副作用の回数が変わってしまう問題が生じる。

### 何を変えるか

10種類の二項演算子に対応する複合代入文 `place op= e;`（`+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=`）を導入する。複合代入は代入先の場所（配列添字式およびその境界検査を含む）をちょうど1回だけ評価し、`place = place op e;` と完全に同一の型検査規則、オーバーフローやゼロ除算の実行時停止（trap）規則、および診断メッセージを提供する。またC形式 `for` ループの更新節でも複合代入を使用可能にする。複合代入を使わない既存プログラムの受理・診断・生成Cコードはバイト単位で完全に維持する。

## Introduction

変数の更新、カウンタの加減算、ビットマスクの蓄積などを簡潔・安全に書けるよう、10種類の複合代入文 `+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=` を導入する。次の例の期待する終了値は42である。

```cytlus
struct Counter {
    value: i32,
    step: i32,
}

fn add_assign(dest: &mut i32, delta: i32) {
    dest += delta;
}

fn main() -> i32 {
    let mut sum: i32 = 0;

    // 単純な可変変数の加算・減算
    sum += 10;       // sum = 10
    sum -= 2;        // sum = 8

    // 乗算・除算・剰余
    sum *= 5;        // sum = 40
    sum /= 2;        // sum = 20
    sum %= 7;        // sum = 6

    // ビットシフトとビット演算
    sum <<= 3;       // sum = 48
    sum >>= 1;       // sum = 24
    sum &= 31;       // sum = 24 (24 & 31 = 24)
    sum |= 7;        // sum = 31 (24 | 7 = 31)
    sum ^= 15;       // sum = 16 (31 ^ 15 = 16)

    // 構造体フィールドと参照引数経由の更新
    let mut c = Counter { value: sum, step: 2 };
    c.value += 4;    // c.value = 20
    add_assign(&mut c.value, 6); // c.value = 26

    // 配列要素の更新（添字の評価は1回のみ）
    let mut arr: [i32; 3] = [10, 20, 30];
    let mut idx: i32 = 1;
    arr[idx] += 5;   // arr[1] = 25
    c.value += arr[1]; // c.value = 26 + 25 = 51

    // C形式 for ループの更新節での複合代入
    for (let mut i: i32 = 0; i < 3; i += 1) {
        c.value -= 3; // 51 - 9 = 42
    }

    return c.value; // 42
}
```

代入先の場所の構文と可変性検査は既存の単一代入（`docs/LANGUAGE_SPEC.md`「可変性」「関数引数の参照」）を踏襲し、演算の評価順序は `.kiro/steering/tech.md` および `.kiro/steering/evaluation-order-review.md`（`EO-POLICY`, `EO-ASSIGN-ORDER`）に基づく。本仕様が定めるのは、複合代入演算子の構文、代入先場所の1回評価と評価順序、型検査と実行時停止の意味論、不正な場所や型の診断、`for` 更新節や `defer`・move型との相互作用、および既存プログラムとの互換性である。

## Boundary Context

- **In scope**:
  - 10種類の二項複合代入演算子: `+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=`。
  - 代入先として指定可能な場所（LHS Place）:
    - 可変ローカル変数（`let mut`）
    - 可変参照仮引数（`&mut T`。Cytlusでは間接参照構文 `*r` を持たず、参照仮引数名そのものを場所として指定する）
    - 可変場所の構造体フィールドアクセス（`place.field`）
    - 可変場所の固定長配列要素アクセス（`place[index]`）
    - 上記の任意の入れ子（`p.arr[i].field` など）
  - 代入先場所の1回評価:
    - `place op= e;` において、`place` を構成する部分式（添字式 `index` や基底式）および添字の境界検査はちょうど1回だけ評価する。
  - 評価順序（`EO-POLICY` および `EO-ASSIGN-ORDER`）:
    - 1. 左辺の場所を構成する部分式を左から右へ評価し、添字境界検査を行って代入先場所を固定する。
    - 2. 固定された代入先から現在の値（古い値）を読み出す。
    - 3. 右辺式 `e` を評価する。
    - 4. 二項演算 `old_val op e_val` とその停止検査（オーバーフロー、ゼロ除算、シフト量範囲外）を実行する。
    - 5. 演算結果を確定済みの代入先へ書き込む。
  - オペランド型と意味論の `place = place op e;` との完全な同値性:
    - 算術（`+=`, `-=`, `*=`, `/=`）: 左右同型の数値型（8整数型 `i8..i64`, `u8..u64`、浮動小数型 `f32, f64`）。整数オーバーフロー、整数ゼロ除算、浮動小数ゼロ除算で停止。
    - 剰余（`%=`）: 左右同型の整数型（`i8..i64`, `u8..u64`）。ゼロ除算および符号付き `MIN % -1` で停止。
    - シフト（`<<=`, `>>=`）: 左右同型の整数型（`i8..i64`, `u8..u64`）。負のシフト量または型幅以上のシフト量で停止。
    - ビット演算（`&=`, `|=`, `^=`）: 左右同型の整数型（`i8..i64`, `u8..u64`）。停止なし。`bool` 型や `str` 型は不適合として拒否。
  - コンパイル時定数検査:
    - 右辺が整数定数式で 0 の `/=` および `%=` のコンパイル時拒否（`division by zero` / `remainder by zero`）。
    - 右辺が整数定数式で範囲外のシフト量のコンパイル時拒否（`shift count ... is out of range for ...`）。
  - 文脈:
    - 式文（ブロック内の単独の文）としての複合代入文。
    - C形式 `for (init; cond; update)` ループの更新節（`update`）における複合代入。
  - 不正な代入先・型の診断:
    - 不変変数への代入（`cannot assign to immutable variable ...`）
    - 不変変数のフィールド/要素への代入（`cannot assign to a field or element of immutable variable ...`）
    - 値仮引数・不変参照仮引数への代入（`cannot assign to parameter ...; parameters are immutable` 等）
    - 非場所（呼び出し結果、演算結果、タプル添字 `p.0` 等）への代入（`invalid left-hand side of assignment`）
    - `str` のバイトや長さへの代入（`the bytes and length of a str cannot be assigned`）
    - 左右オペランドの型不一致（`expected ... , found ...`）
    - 演算子が受理しない型（`... does not accept ...`）
  - `defer` および move型との相互作用:
    - 複合代入の対象値は数値型（copy型）に限る。
    - 左辺添字式や右辺式における move型のデータフロー追跡（移動後使用の検知）。
    - 複合代入で停止した場合の後続 `defer` 実行抑止。
  - 互換性:
    - 複合代入演算子を含まない既存プログラムについて、受理・拒否判定、診断文、生成Cコードをバイト単位で維持。
- **Out of scope**:
  - 単項インクリメント・デクリメント演算子（`++`, `--`）。
  - 式の値としての複合代入（`let y = (x += 1);`、`f(x += 1)` など。代入は値を生成しない）。
  - 短絡論理演算子の複合代入（`&&=`, `||=`）。
  - タプルの複合代入および分割複合代入（`(a, b) += (1, 2)` や `(a, b) += c`）。
  - オーバーフロー明示関数に対応する複合代入構文（`wrapping_+=`, `checked_+=`, `saturating_+=` など）。
  - ユーザー定義の演算子オーバーロード（operator overloading）。
  - 参照仮引数自体の付け替え（参照先値の更新ではなく、参照が指す先を別の場所に変更すること）。
- **Adjacent expectations**:
  - 単一代入の左辺場所解析（`src/semantic/typing.rs` の `assignment_place`）および可変性検査（`check_place_update`）の既存判定を流用し、場所分類の一貫性を保つ。
  - 二項演算の型付け・計画（`type_infix`, `ArithmeticPlan`, `BitwisePlan`, `FloatPlan`）および停止入口（`cytlus_trap_handler` / `abort`）を既存の二項演算処理系と完全に共有する。
  - `EO-POLICY`（左から右へ各1回）および `EO-ASSIGN-ORDER`（左辺場所→右辺値）の評価順序契約を順守する。
  - 複合代入演算子を使用しない既存のプログラムについて、受理・拒否判定、診断メッセージ、生成Cコードをバイト単位で変更しない。

## Requirements

### Requirement 1: 複合代入文の構文と演算子
**Objective:** As a Cytlusの利用者, I want 10種類の二項演算子に対応する複合代入文を使用できること, so that 変数や配列要素の更新を簡潔に記述できる

#### Acceptance Criteria
1. The Cytlus compiler shall 10種類の二項複合代入演算子（`+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=`）を文（式文）として受理する。
2. When C形式の `for (init; cond; update)` ループの更新節に複合代入文を指定した場合, the Cytlus compiler shall 当該更新節を正当な構文として受理し、各反復の終了時にその更新を実行するコードを出力する。
3. If 複合代入を値の位置（変数束縛の初期値、関数の実引数、関数の戻り値式、二項演算子のオペランド、条件式など）に指定した場合, then the Cytlus compiler shall 同じ位置に通常の代入 `place = e` を書いた場合と同じ診断を1件出し、Cを出力しない（例: 変数束縛の初期値では `expected a value, found \`Unit\``、二項演算子のオペランドでは `` `+` does not accept `Unit` ``）。
4. If 単項のインクリメント・デクリメント演算子（`++`, `--`）または論理短絡演算子の複合代入（`&&=`, `||=`）を指定した場合, then the Cytlus compiler shall 未対応または構文エラーとして診断し、Cを出力しない。
5. The Cytlus compiler shall 不正な複合代入文を診断した後も、後続する独立した文の解析と診断を継続する。

### Requirement 2: 代入先の場所（Place）と可変性の検証
**Objective:** As a Cytlusの利用者, I want 代入先が更新可能な場所であるか厳格に検査されること, so that 不変性やメモリ安全性を破壊する誤りをコンパイル時に検知できる

#### Acceptance Criteria
1. When 複合代入の左辺に可変ローカル変数（`let mut` で宣言された識別子）を指定した場合, the Cytlus compiler shall 正当な代入先として受理する。
2. When 複合代入の左辺に可変参照仮引数（`&mut T` 型の仮引数識別子）を指定した場合, the Cytlus compiler shall 間接参照構文 `*` を必要とせず、参照先の更新として受理する。
3. When 複合代入の左辺に可変場所の構造体フィールド（`place.field`）、可変場所の配列要素（`place[index]`）、またはその任意の入れ子の場所を指定した場合, the Cytlus compiler shall 正当な代入先として受理する。
4. If 複合代入の左辺に不変ローカル変数（`let` で宣言された識別子）を指定した場合, then the Cytlus compiler shall ``cannot assign to immutable variable `...` `` として診断し、Cを出力しない。
5. If 複合代入の左辺に不変ローカル変数のフィールドまたは配列要素を指定した場合, then the Cytlus compiler shall ``cannot assign to a field or element of immutable variable `...` `` として診断し、Cを出力しない。
6. If 複合代入の左辺に値仮引数または不変参照仮引数（`&T` 型の仮引数）を指定した場合, then the Cytlus compiler shall ``cannot assign to parameter `...`; parameters are immutable`` として診断し、Cを出力しない。
7. If 複合代入の左辺に値仮引数または不変参照仮引数のフィールドまたは配列要素を指定した場合, then the Cytlus compiler shall ``cannot assign to a field or element of parameter `...`; parameters are immutable`` として診断し、Cを出力しない。
8. If 複合代入の左辺に場所ではない式（関数呼び出し結果、リテラル、二項演算結果、括弧で囲まれた非場所の値等。括弧で囲まれた場所 `(x) += 1` は、通常の代入 `(x) = v` と同じく場所として受理する）またはタプルの要素アクセス（`p.0` 等）を指定した場合, then the Cytlus compiler shall ``invalid left-hand side of assignment`` として診断し、Cを出力しない。
9. If 複合代入の左辺に `str` 型のバイト添字アクセスまたは長さアクセスを指定した場合, then the Cytlus compiler shall ``the bytes and length of a `str` cannot be assigned`` として診断し、Cを出力しない。

### Requirement 3: オペランド型規則と意味論の同値性（x = x op e）
**Objective:** As a Cytlusの利用者, I want 複合代入が `x = x op e;` と完全に同一の型検査規則・停止規則・演算結果を持つこと, so that 簡潔な記法でも一貫した言語意味論を信頼できる

#### Acceptance Criteria
1. The Cytlus compiler shall 複合代入 `place op= e;` の型検査、暗黙変換の不在、演算意味論、および実行時停止を、`place = place op e;` と完全に同一の規則に従って処理する。
2. When `+=`, `-=`, `*=`, `/=` を評価するとき, the Cytlus compiler shall 左右両オペランドが同一の数値型（8種類の整数型 `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`、または浮動小数型 `f32`, `f64`）である場合のみ受理する。
3. When `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=` を評価するとき, the Cytlus compiler shall 左右両オペランドが同一の整数型（`i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`）である場合のみ受理する。
4. If 複合代入の両オペランドの型が一致しない場合, then the Cytlus compiler shall ``expected `...`, found `...` `` として診断し、Cを出力しない。
5. If 演算子が受け入れない型（浮動小数型に対する `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=`、あるいは `bool` 型や `str` 型に対する複合代入）を指定した場合, then the Cytlus compiler shall `` `...` does not accept `...` `` として診断し、Cを出力しない。
6. If `/=` または `%=` の右辺式が整数定数式の 0 である場合, then the Cytlus compiler shall それぞれ ``division by zero`` または ``remainder by zero`` として診断し、Cを出力しない。
7. If `<<=` または `>>=` の右辺式が整数定数式で、左辺の型のビット幅に対して負または幅以上である場合, then the Cytlus compiler shall ``shift count `...` is out of range for `...`: expected 0 to ...`` として診断し、Cを出力しない。
8. If 複合代入の左辺または右辺にタプル型（`tuple`）を指定した場合, then the Cytlus compiler shall 未対応または型不一致として診断し、Cを出力しない。

### Requirement 4: 評価順序と左辺場所の1回評価（EO-POLICY）
**Objective:** As a Cytlusの利用者, I want 複合代入の左辺場所がちょうど1回だけ評価され、評価順序がソースの記述順に従うこと, so that 副作用を持つ添字アクセスでも安全に複合代入を使用できる

#### Acceptance Criteria
1. When 複合代入 `place op= e;` を実行する場合, the Cytlus compiler shall `EO-POLICY` および `EO-ASSIGN-ORDER` に従い、左辺の場所を構成する部分式（添字式を含む）を左から右へ各1回評価して代入先の場所を固定した後に、右辺式 `e` を評価するコードを出力する。
2. When 左辺の場所が固定されたとき, the Cytlus compiler shall 代入先から現在の値（古い値）を読み出し、右辺式 `e` の評価結果との間で演算を実行する。
3. When 左辺が配列添字アクセス（`arr[idx]` や `p.arr[idx].field`）を含む場合, the Cytlus compiler shall 添字式の評価および添字の境界検査をちょうど1回だけ実行し、右辺の評価時や演算結果の書き込み時に添字式を再評価したり重複した境界検査を実行したりしないコードを出力する。
4. When 複合代入の演算が正常に完了したとき, the Cytlus compiler shall 得られた演算結果を確定済みの代入先へ書き込む。
5. If 左辺の添字式または右辺式 `e` の評価中に実行時検査（配列境界外、整数オーバーフロー、ゼロ除算等）が失敗した場合, then the Cytlus compiler shall 後続の式の評価、演算、および代入先への書き込みを行わずに直ちに停止（trap）する。
6. If 複合代入の二項演算（整数オーバーフロー、ゼロ除数、範囲外シフト量等）の実行時検査が失敗した場合, then the Cytlus compiler shall 代入先への書き込みを行わずに直ちに停止（trap）する。
7. While 先行する部分式の評価または演算が完了していない, the Cytlus compiler shall 後続の部分式の評価や代入先への書き込みへ進まない。

### Requirement 5: move型とdeferの振る舞い
**Objective:** As a Cytlusの利用者, I want 複合代入がmove型の追跡規則およびdefer実行順序と完全に整合すること, so that 制御フローや資源解放の正確性が損なわれない

#### Acceptance Criteria
1. The Cytlus compiler shall 複合代入演算子の対象型を数値型（copy型）に限定し、代入先の値自体がmove型である複合代入を型検査で拒否する。
2. When 複合代入の左辺添字式または右辺式 `e` の内部でmove型の値を移動する式が含まれる場合, the Cytlus compiler shall 左から右への評価順序に従って変数の移動済み状態をデータフロー解析に反映し、移動済みの変数を後続で読み出した場合に「移動後使用（use of moved value）」として診断する。
3. When 複合代入文を含むブロックを正常に脱出する場合, the Cytlus compiler shall 当該ブロックに登録された `defer` 処理を登録の逆順（LIFO）で確実に実行する。
4. If 複合代入の式評価中または演算中に実行時検査に失敗して停止（trap）した場合, then the Cytlus compiler shall 後続の処理および停止時点以降に実行されるはずであった `defer` 処理を実行しない。

### Requirement 6: 既存プログラム・C生成との互換性と利用者文書
**Objective:** As a Cytlusの保守者, I want 複合代入の導入が既存のプログラムとC生成結果に影響を与えないこと, so that 変更の安全性を検証できる

#### Acceptance Criteria
1. The Cytlus compiler shall 複合代入演算子（`+=`, `-=`, `*=`, `/=`, `%=`, `<<=`, `>>=`, `&=`, `|=`, `^=`）を使わない既存のプログラムについて、受理・拒否の判定、診断文、生成Cコードをバイト単位で変更しない。ただし、現行では構文エラー（`expected an expression, found =`）となっていた `x += 2;` などのプログラムは、本機能により正当な文として受理されるか、場所・型の意味論エラーとして診断されるようになる。
2. When 複合代入を含むCytlusプログラムをコンパイルする場合, the Cytlus compiler shall 既存のE2E検証と同じ警告をエラーにする設定のC処理系で警告なくコンパイルできるC11コードを出力する。
3. The 利用者文書 shall 10種類の複合代入演算子の使い方、指定可能な場所の制約、評価順序と添字式の1回評価保証、オーバーフロー・ゼロ除算・シフト量範囲外での停止規則、および C形式 `for` ループの更新節での使用方法を、検査済みの例を添えて記述する。
