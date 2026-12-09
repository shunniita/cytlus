> 初期草案を保存した履歴資料。草案の表示は現在の実装進捗を表さない。
> 以下の例には現行のlet mut規則を導入する前の表記を含む。
> 現行の構文・意味論は[言語ガイド](../../docs/LANGUAGE_SPEC.md)、[tech steering](../steering/tech.md)、各feature specを参照する。

## 1. Overview
Phase 2 introduces the primary control flow mechanisms, custom data structures (structs), and **comments** support.

---

## 2. Comments
To allow documentation and disabling code, Cyan supports two types of comments:
- **Line Comments**: `//` continues to the end of the line.
- **Block Comments**: `/* ... */` for multiline comments.

---

## 3. Control Flow

### 2.1 `if` / `else`
Conditional execution follows the standard modern syntax. Parentheses around conditions are optional, but braces `{}` for blocks are strictly required.

**Syntax**:
```rust
if condition {
    // some code
} else if other_condition {
    // some code
} else {
    // some code
}
```

**C Translation**:
- Directly maps to C's `if`, `else if`, and `else`.

### 2.2 `while` Loop
Standard while loop for conditional iteration.

**Syntax**:
```rust
while condition {
    // code
}
```

**C Translation**:
- Maps to C's `while`.

---

## 3. Structs

### 3.1 Definition
Structs allow grouping related data. Cyan structs are translated to C structs.

**Syntax**:
```rust
struct Point {
    x: i32,
    y: i32,
}
```

### 3.2 Instance Creation
**Syntax**:
```rust
let p = Point { x: 10, y: 20 };
```

### 3.3 Member Access
**Syntax**:
```rust
p.x = 30;
let val = p.y;
```

**C Translation**:
- Definitions map to `typedef struct { ... } Name;`.
- Instantiation in C requires manual assignment or initializer lists. For Phase 2, we will simplify to basic C struct assignment.

---

## 4. Logical Operators
To support complex control flow, logical operators are added:

| Operator | Cyan | C    |
| :------- | :--- | :--- |
| AND      | `&&` | `&&` |
| OR       | `    |      | ` | ` |  | ` |
| NOT      | `!`  | `!`  |

---

# 仕様書 002: 制御構文と構造体 (草案)

## 1. 概要
フェーズ2では、条件分岐や繰り返しなどの制御構文、およびデータをまとめるための構造体（Struct）を導入します。これにより、実用的なロジックやハードウェア制御が可能になります。

---

## 2. 制御構文 (Control Flow)

### 2.1 `if` / `else`
標準的な条件分岐です。条件式の括弧 `()` は任意ですが、ブロックの波括弧 `{}` は必須です。

**構文**:
```rust
if condition {
    // 処理
} else if other_condition {
    // 処理
} else {
    // 処理
}
```

### 2.2 `while` ループ
条件が満たされている間繰り返します。

**構文**:
```rust
while condition {
    // 処理
}
```

---

## 3. 構造体 (Structs)

### 3.1 定義
関連するデータをグループ化します。Cyanの構造体は、最終的にC言語の `struct` に変換されます。

**構文**:
```rust
struct Point {
    x: i32,
    y: i32,
}
```

### 3.2 インスタンス作成
**構文**:
```rust
let p = Point { x: 10, y: 20 };
```

---

## 4. 論理演算子
制御構文をサポートするため、以下の演算子を追加します： `&&` (AND), `||` (OR), `!` (NOT)。
