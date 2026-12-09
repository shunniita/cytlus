# Requirements Document

## Project Description (Input)

Cytlusの利用者は、`while` ループ、C形式の `for (init; cond; update)` ループ、範囲（`lo..hi`、`lo..=hi`）や固定長配列の `for-each` ループを使って反復処理を記述できる。しかし現行の仕様とコンパイラでは `break` および `continue` 文が未対応であり（`docs/LANGUAGE_SPEC.md`「break/continue、`++`、複合代入は未対応です」）、早期脱出や反復のスキップを行うには、フラグ変数を導入して条件式や各文をネストした `if` で囲む必要があり、コードが複雑化し誤りを生みやすい。

これを変え、ループを途中で終了するラベルなしの `break;` 文と、現在の反復をスキップして次の反復へ進むラベルなしの `continue;` 文を導入する。`defer` 文と組み合わせた際には脱出するブロックの登録処理をLIFO順（内側優先）で確実に実行し、C形式 `for` の更新式や範囲 `for-each` の刻み幅加算は `defer` 実行後に評価する。`move` 型の値の追跡や戻り値解析の既存挙動と整合させ、既存のプログラムの受理・診断および生成Cコードはバイト単位で維持する。

## Introduction

条件に応じたループの早期脱出や特定反復のスキップを簡潔・安全に書けるよう、ラベルなしの `break;` 文および `continue;` 文を導入する。次の例の期待する終了値は42である。

```cytlus
fn main() -> i32 {
    let mut sum: i32 = 0;

    // while with continue and break
    let mut i: i32 = 0;
    while (true) {
        i = i + 1;
        if (i == 2) {
            continue;
        }
        if (i > 4) {
            break;
        }
        sum = sum + i; // 1 + 3 + 4 = 8
    }

    // C-style for with continue (update runs on continue)
    for (let mut j: i32 = 0; j < 5; j = j + 1) {
        if (j % 2 == 1) {
            continue;
        }
        sum = sum + j; // 0 + 2 + 4 = 6 -> sum = 14
    }

    // for-each range with break
    for k in 0..10 {
        if (k == 4) {
            break;
        }
        sum = sum + k; // 0 + 1 + 2 + 3 = 6 -> sum = 20
    }

    // for-each array with continue
    let arr: [i32; 3] = [10, 99, 12];
    for x in arr {
        if (x == 99) {
            continue;
        }
        sum = sum + x; // 10 + 12 = 22 -> sum = 42
    }

    return sum; // 42
}
```

ループ文の構文・反復制御規則は既存の [for-statements](../for-statements/requirements.md) や `docs/LANGUAGE_SPEC.md` の規定を踏襲し、`defer` の実行規則は [defer-statements](../defer-statements/requirements.md) および `.kiro/steering/ownership-review.md`（OWN-DEFER）に基づく。本仕様が定めるのは、`break;` と `continue;` の構文、各ループにおける制御移行と更新式の実行タイミング、`defer` の実行順序、move型のデータフロー追跡、不適切な文脈の診断、および既存プログラムとの互換性である。

## Boundary Context

- **In scope**: `while` ループ、C形式 `for (init; cond; update)` ループ、整数範囲（`lo..hi`、`lo..=hi`、`step` 付きを含む）の `for-each` ループ、固定長配列の `for-each` ループの本体およびその内側のブロックにおけるラベルなし `break;` および `continue;`。ループ内の `match` 文のarm内における `break;` および `continue;`（直近の内包ループを対象とする）。脱出時の `defer` 処理のLIFO実行。C形式 `for` の `continue;` における `defer` 実行後の更新式評価。範囲 `for-each` の `continue;` における `defer` 実行後のステップ加算・終端検査。move型の脱出後状態およびループ戻り辺におけるデータフロー追跡。ループ外および `defer` 内での `break;` / `continue;` の診断。
- **Out of scope**: `match` 式のarm（armは式であり文を書けない）、ラベル付き `break` および `continue`（`break 'label;`、`continue 'label;`）、値を返す `break` / ループ式（`break value;`、`let x = loop { break 42; };`）、`loop` キーワード構文（`loop { ... }`）、`goto` 文、ループ以外の `switch` ライク構文における `break`、エラー時のみ実行する `errdefer`、非ループブロックに対する `break`。いずれも従来どおり構文エラーまたは未対応として診断する。
- **Adjacent expectations**: 戻り値解析（`returns.rs`）は `while (true)` 等のループを非発散（常に値を返すとはみなさない）とする既存の保守的意味論を維持する。`defer` 文の本体内での脱出禁止規則（`return` や `defer` の禁止）を `break` および `continue` にも適用する。`break` および `continue` を使わない既存のプログラムについて、受理・拒否判定、診断メッセージ、生成Cコードをバイト単位で変更しない。

## Requirements

### Requirement 1: `break` 文によるループの中断
**Objective:** As a Cytlusの利用者, I want ラベルなしの `break;` 文でループを途中で終了すること, so that 条件に応じた早期脱出を簡潔に書ける

#### Acceptance Criteria
1. When ループ（`while`、C形式 `for`、または `for-each`）の本体内でラベルなしの `break;` を実行した場合, the Cytlus compiler shall 当該ループの反復を直ちに終了し、ループ文の直後の文へ制御を移行するコードを出力する。
2. When 入れ子になったループの内側で `break;` を実行した場合, the Cytlus compiler shall `break;` が書かれた最も内側のループのみを終了し、外側のループの実行を継続する。
3. When ループの内側に存在する `match` 文のarm内で `break;` を実行した場合, the Cytlus compiler shall `match` を囲む最も内側のループを対象として脱出する。
4. When `break;` を含むループをCコードへ変換する場合, the Cytlus compiler shall 条件判定や反復制御のために生成される補助ブロックや補助ループと干渉させず、Cytlusコード上の対象ループの外側へ直接脱出するCコードを出力する。
5. The Cytlus compiler shall `break;` を含むループ（`while (true)` を含む）を常に値を返す構文とはみなさず、ループの直後の文への到達可能性を維持して戻り値解析を行う。

### Requirement 2: `continue` 文による反復の継続
**Objective:** As a Cytlusの利用者, I want ラベルなしの `continue;` 文で現在の反復を中断して次の反復へ進むこと, so that 残りの処理をスキップして反復を継続できる

#### Acceptance Criteria
1. When `while` ループの本体内でラベルなしの `continue;` を実行した場合, the Cytlus compiler shall 現在の反復の残りの処理を中断し、ループ条件式の再評価と次の反復判定へ制御を移行する。
2. When C形式の `for (init; cond; update)` ループ本体内で `continue;` を実行した場合, the Cytlus compiler shall 現在の反復の残りの処理を中断し、更新式 `update` を実行した上で条件式の再評価へ制御を移行する。
3. When 範囲の `for-each` ループ本体内で `continue;` を実行した場合, the Cytlus compiler shall 現在の反復の残りの処理を中断し、刻み幅によるカウンタ更新と範囲の境界検査を実行した上で次の反復へ進む。
4. When 固定長配列の `for-each` ループ本体内で `continue;` を実行した場合, the Cytlus compiler shall 現在の反復の残りの処理を中断し、配列要素の添字更新を実行した上で次の要素の反復へ進む。
5. When 入れ子になったループの内側で `continue;` を実行した場合, the Cytlus compiler shall 最も内側のループの次反復へ制御を移行し、外側のループの反復進行には影響を与えない。
6. When ループの内側に存在する `match` 文のarm内で `continue;` を実行した場合, the Cytlus compiler shall `match` を囲む最も内側のループの次反復へ制御を移行する。

### Requirement 3: `defer` によるスコープ脱出時処理
**Objective:** As a Cytlusの利用者, I want `break` または `continue` による脱出時にもスコープ内の `defer` が確実に逆順で実行されること, so that 早期脱出時にも資源の解放漏れが起きない

#### Acceptance Criteria
1. When ループ本体またはその内側のブロックから `break;` により脱出する場合, the Cytlus compiler shall `break;` の位置から脱出先ループの境界までに存在する各ブロックに登録された `defer` 処理を、内側のブロックから順に、かつ同一ブロック内では登録の逆順（LIFO）で実行した後にループを脱出する。
2. When ループ本体またはその内側のブロックから `continue;` により次反復へ進む場合, the Cytlus compiler shall `continue;` の位置からループ本体ブロックまでに存在する各ブロックに登録された `defer` 処理を登録の逆順（LIFO）で実行した後に、更新式または次反復の処理を実行する。
3. When C形式 `for` ループまたは範囲 `for-each` ループ内で `continue;` を実行する場合, the Cytlus compiler shall ループ本体スコープの `defer` 処理をすべて完了させた後に、更新式または刻み幅加算を評価する。
4. If `break;` または `continue;` を `defer` の処理（式文、`if`、ブロック）の中に書いた場合, then the Cytlus compiler shall それぞれ `` `break` is not allowed inside `defer` `` または `` `continue` is not allowed inside `defer` `` として診断し、Cを出力しない。

### Requirement 4: move型のデータフロー追跡
**Objective:** As a Cytlusの利用者, I want `break` や `continue` による制御フローの分岐でもmove型の値の使用可能性が一貫して検査されること, so that 脱出後の無効な値の使用やループ内での再使用の誤りをコンパイル時に検知できる

#### Acceptance Criteria
1. When ループ内でmove型の値が移動された後に `break;` で脱出する経路が存在する場合, the Cytlus compiler shall `break;` による脱出時点の変数利用可能状態をループ直後の合流点の計算に反映し、いずれかの脱出経路で移動済みの値をループ後で使用した場合に「移動後使用（use of moved value）」として診断する。
2. When ループ本体内でmove型の値を移動した後に `continue;` でループ先頭へ戻る場合, the Cytlus compiler shall 当該変数の移動済み状態をループの戻り辺（back-edge）の入力状態へ反映し、後続の反復でその値を使用した場合に「移動後使用（use of moved value）」として診断し、Cを出力しない。
3. When `break;` または `continue;` による脱出経路上の `defer` が参照または移動する変数が、脱出以前に移動されている場合, the Cytlus compiler shall 既存の移動値保護規則に従って診断し、Cを出力しない。

### Requirement 5: 不正な文脈の診断
**Objective:** As a Cytlusの利用者, I want ループ外や不適切な文脈での `break`/`continue` の使用を明確なエラーとして知ること, so that 意図しない制御フローの混乱を防ぐ

#### Acceptance Criteria
1. If `break;` をいかなるループ（`while`、C形式 `for`、`for-each`）の構文的スコープにも含まれない位置に書いた場合, then the Cytlus compiler shall `` `break` outside of a loop `` として診断し、Cを出力しない。
2. If `continue;` をいかなるループの構文的スコープにも含まれない位置に書いた場合, then the Cytlus compiler shall `` `continue` outside of a loop `` として診断し、Cを出力しない。
3. If `break` または `continue` にラベル、戻り値（式）、またはセミコロン `;` 以外の不正な後続トークンを伴う構文を書いた場合, then the Cytlus compiler shall 構文エラーとして診断し、Cを出力しない。
4. The Cytlus compiler shall 不正な文脈の `break` または `continue` を診断した後も、後続する独立した文の解析と診断を継続する。

### Requirement 6: 既存の挙動・C生成の互換性と利用者文書
**Objective:** As a Cytlusの保守者, I want 既存のプログラムの意味と出力を保つこと, so that 変更が既存のコードベースと利用者に影響しない

#### Acceptance Criteria
1. The Cytlus compiler shall `break` および `continue` を使わない既存のプログラムについて、受理・拒否の判定、診断文、生成Cをバイト単位で変更しない。ただし、`break` と `continue` を変数名・関数名などの名前の位置に書いたプログラムは、現行ではCのキーワードとして拒否されている。これらは本仕様の後も診断1件で拒否するが、診断文は変わってよい。
2. The Cytlus compiler shall `returns.rs` の既存の戻り値解析規則を維持し、`break` を含まない `while (true) { ... }` などのループに対しても非発散（終端へ到達しうる）として扱い、戻り値の欠落を診断する挙動を変更しない。
3. When `break` または `continue` を含むCytlusプログラムをコンパイルする場合, the Cytlus compiler shall 既存のE2E検証と同じ警告をエラーにする設定のC処理系で警告なくコンパイルできるC11コードを出力する。
4. The 利用者文書 shall `while`、C形式 `for`、`for-each` における `break` および `continue` の使い方、`defer` との評価順序、move型との相互作用、および禁止される文脈（ループ外、`defer` 内）を、検査済みの例を添えて記述する。
