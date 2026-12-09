# Spec 001: Basic Types & Literals (Draft)

> 初期草案を保存した履歴資料。Draftは現在の実装進捗を表さない。
> 現行の構文・意味論は[言語ガイド](../../docs/LANGUAGE_SPEC.md)、[tech steering](../steering/tech.md)、各feature specを参照する。

**Status**: Draft
**Owner**: User & AI Pair
**Related Steering**: `product.md` (Portability First), `tech.md` (Precise width integers)

## 🎯 Objective / 目的
Define the fundamental primitive types and their literal representations for Cyan, ensuring unambiguous mapping to standard C types while providing modern convenience.
Cyanの基本的なプリミティブ型とそのリテラル表現を定義する。標準Cの型への明確なマッピングを保証しつつ、現代的な利便性を提供する。

## 📝 Proposed Specification / 仕様案

### 1. Integer Types (整数型)
Explicit width types are preferred for systems programming.
システムプログラミングのため、ビット幅を明示した型を優先する。

| Type    | C Equivalent (stdint.h) | Description                                                                                                |
| :------ | :---------------------- | :--------------------------------------------------------------------------------------------------------- |
| `i8`    | `int8_t`                | 8-bit signed integer (8ビット符号付き整数)                                                                 |
| `i16`   | `int16_t`               | 16-bit signed integer (16ビット符号付き整数)                                                               |
| `i32`   | `int32_t`               | 32-bit signed integer (32ビット符号付き整数) - **Default for integer literals / 整数リテラルのデフォルト** |
| `i64`   | `int64_t`               | 64-bit signed integer (64ビット符号付き整数)                                                               |
| `u8`    | `uint8_t`               | 8-bit unsigned integer (8ビット符号なし整数)                                                               |
| `u16`   | `uint16_t`              | 16-bit unsigned integer (16ビット符号なし整数)                                                             |
| `u32`   | `uint32_t`              | 32-bit unsigned integer (32ビット符号なし整数)                                                             |
| `u64`   | `uint64_t`              | 64-bit unsigned integer (64ビット符号なし整数)                                                             |
| `isize` | `ptrdiff_t`             | Pointer-sized signed integer (ポインタサイズの符号付き整数)                                                |
| `usize` | `size_t`                | Pointer-sized unsigned integer (ポインタサイズの符号なし整数)                                              |

**Decision Points / 決定事項:**
- Should `i32` be the default type for literals like `42`? (Proposed: Yes)
  (`42`のようなリテラルのデフォルト型は`i32`とすべきか？ 提案：Yes)
- Do we need `int`/`uint` as aliases for C `int`? (Proposed: No, use explicit width or platform specific types only for FFI)
  (C言語の`int`のエイリアスとして`int`/`uint`は必要か？ 提案：No。明示的なビット幅を使用し、プラットフォーム依存型はFFIでのみ使用する)

### 2. Floating Point Types (浮動小数点型)

| Type  | C Equivalent | Description                                                                                                    |
| :---- | :----------- | :------------------------------------------------------------------------------------------------------------- |
| `f32` | `float`      | 32-bit floating point (32ビット浮動小数点数)                                                                   |
| `f64` | `double`     | 64-bit floating point (64ビット浮動小数点数) - **Default for float literals / 浮動小数点リテラルのデフォルト** |

### 3. Boolean Type (真偽値)
| Type   | C Equivalent          | Description       |
| :----- | :-------------------- | :---------------- |
| `bool` | `_Bool` / `stdbool.h` | `true` or `false` |

### 4. Character Type (文字型)
| Type   | C Equivalent    | Description                                                      |
| :----- | :-------------- | :--------------------------------------------------------------- |
| `char` | `char`          | 8-bit ASCII/UTF-8 code unit (8ビット ASCII/UTF-8 コードユニット) |
| `u8`   | `unsigned char` | For raw byte data (生のバイトデータ用)                           |

**Note**: Unicode string handling will be discussed in a separate spec.
(注：Unicode文字列の扱いは別の仕様で議論する)

### 5. Void / Unit Type
- `void`: Used for functions that return nothing (C compatibility). (何も返さない関数のために使用。C互換)
- `()`: Unit type (ZST - Zero Sized Type), functionally equivalent to void in return position but can be used in generics.
  (ユニット型（ゼロサイズ型）。戻り値の位置ではvoidと機能的に等価だが、ジェネリクスで使用可能)

### 6. Literals (リテラル表記)

#### Integers (整数)
```cyan
123         // i32 (default)
123_456     // Underscore separator (アンダースコア区切り)
0xFF        // Hex (16進数)
0o77        // Octal (8進数)
0b1010      // Binary (2進数)
10u8        // Suffix for strict typing (型指定サフィックス)
10i64       // Suffix
```

#### Floats (浮動小数点数)
```cyan
3.14        // f64 (default)
3.14f32     // f32 suffix
1.0e-10     // Scientific notation (指数表記)
```

#### Booleans (真偽値)
```cyan
true
false
```

#### Strings/Chars (文字列・文字)
```cyan
'a'         // char literal (single quotes) (文字リテラル：シングルクォート)
"hello"     // string literal (double quotes, C-style null-terminated for now)
            // 文字列リテラル（ダブルクォート、現状はCスタイルのNULL終端文字列）
```

## ❓ Open Questions / 未決事項
1.  **Suffix Syntax**: Is `10u8` readable enough? Or preferred `10_u8`?
    (サフィックスの記法：`10u8`で十分可読性が高いか？ `10_u8`の方が良いか？)
2.  **Platform Types**: How to handle `c_int`, `c_long` for C interop clearly?
    (プラットフォーム依存型：C相互運用のための`c_int`, `c_long`をどう明確に扱うか？)

## ✅ Validation Plan / 検証計画
- [ ] Create a parsing test for all defined types. (全定義型のパーステストを作成)
- [ ] Verify CodeGen produces correct C types (`int32_t`, etc.). (CodeGenが正しいC型(`int32_t`等)を出力することを確認)
