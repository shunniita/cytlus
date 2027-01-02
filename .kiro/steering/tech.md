# Technical Steering: Cytlus

更新: 2026-11-13。Compiler Stackの列挙を実装の8段（モジュール読込からコード生成まで）に同期。人間の承認・release認定とは区別する。

## 🔧 Technology Stack / 技術スタック
*   **Source**: Cytlus Language
*   **Target**: Standard C (C99 or later required)
    (標準C: C99以上が必須)
    *   Generated code uses compound literals and designated initializers, so C89 is not a target.
        (生成コードは複合リテラルと指示付き初期化子を使うため、C89は対象外)
*   **Compiler Stack**:
    1.  Module Loading & Integration (`src/modules.rs`; runs stages 2-3 per file, then merges) (モジュールの読込と統合。ファイルごとに2〜3を行ってから統合する)
    2.  Lexer (`src/lexer.rs`) (字句解析)
    3.  Parser (`src/parser.rs`) (構文解析)
    4.  Semantic Analyzer (`src/semantic.rs`, `src/semantic/`: name resolution, typing, reference and move checking, evaluation plans) (意味解析：名前解決、型付け、参照とmoveの検査、評価計画)
    5.  Validated Boundary (`src/validated.rs`) (検証済み境界)
    6.  Reachability (`src/reachability.rs`) (到達可能性)
    7.  C Name Assignment (`src/cnames.rs`) (C名の割当)
    8.  Code Generator (`src/codegen.rs`, `src/codegen/`) (コード生成)

## 🎨 Language Features Summary / 言語機能概要

名前付き定数と固定長配列の長さには、整数8型と `bool` を扱う `const fn` を利用できる。配列長の計算結果は1から `i64::MAX` までの整数とし、要素型を含めたオブジェクトサイズも検査する。定数文脈では全枝を型検査して選んだ枝だけを計算する。通常の式から同じ関数を呼ぶ場合は、既存の実行時算術検査を使う。単一リテラルの配列長には従来の解釈を適用する。[言語ガイド](../../docs/LANGUAGE_SPEC.md#名前付き定数とコンパイル時関数)・[初版の17要件と検証記録](../specs/compile-time-functions/verification.md#42-初版の統合検証)

この節には未実装の設計方針も含む。move型は実装・ローカル検証済みで、正式承認は保留中である。参照は通常の関数の引数と、外部C関数・`#[export]`関数の引数に実装済み。固定長配列全体を借りる引数には、読み取り専用の `&[T]` と要素を更新できる `&mut [T]` がある。どちらも添字の境界を検査する。正式承認は保留中。[読み取り専用の例](../../docs/LANGUAGE_SPEC.md#読み取り専用スライス引数)・[更新する例](../../docs/LANGUAGE_SPEC.md#可変スライス引数)
現在の実装範囲は`product.md`、`roadmap.md`、各feature specの検証記録で確認する。

### Memory Management / メモリ管理
*   **Manual Management Only** (No GC).
    (手動管理のみ、GC無し)
*   **Lightweight Ownership System**: (軽量所有権システム)
    *   Move types: `#[move]` structs and structs containing them are consumed by value. Use-after-move is a compile error. (明示move型と含有型を実装済み。値渡し後の使用をコンパイル時に拒否し、自動解放は行わない。[利用手順](../../docs/LANGUAGE_SPEC.md#move型))
    *   No general lifetime inference or lifetime annotations. Parameter references have overlap and move-consumption checks. (一般の寿命推論・寿命注釈は提供しない。引数の参照には重複とmove消費の競合検査を行う)
    *   References: Parameter-only `&T` and `&mut T`, with explicit matching call arguments and overlap checks. References cannot be stored or returned. Parameters of external C functions and `#[export]` functions support references to fixed-width integers, C integer types, `#[repr(C)]` structs, and opaque handles. (通常の関数の参照引数を実装済み。`&mut T`の仮引数はcopy型の参照先全体とmove型のcopy可能なfieldを更新できる。同じ呼び出しの競合参照と、同じ完全式で可変参照の呼び出しの外にある重なる使用は拒否する。外部C関数にNULLを渡す参照は対象外で、`#[export]`関数はCからNULLの参照を受け取ると停止する。[利用手順](../../docs/LANGUAGE_SPEC.md#関数引数の参照)。second-class-referencesはローカルFEATURE_GO、正式承認は保留。外部Cへの整数参照は[全16要件の独立検証](../specs/extern-scalar-references/verification.md)でローカルFEATURE_GO)
*   **Explicit Allocators**: Zig-style allocator passing.
    (明示的アロケータ、Zig風)

### Safety Features / 安全性
*   **Bounds Checking**: Enabled by default for arrays/slices.
    (境界チェック付き配列・スライス、デフォルトON)
*   **NULL Safety**: Option type for nullable values.
    (NULL安全性：Option型を使用)
*   **Unsafe Blocks**: Escape hatch for raw C operations.
    (unsafeブロック：生のC操作用エスケープハッチ)

### Type System / 型システム
*   **Strong Type Inference**. (強力な型推論)
*   **Generics/Templates**: structs and enums with explicit type arguments are implemented by monomorphization, never by function-pointer dispatch. The dedicated 32-configuration matrix passed 832 observations. Formal approval remains deferred. [Integration and review status](../specs/generic-named-types/verification/task-9.md)・[利用方法と制限](../../docs/GENERIC_TYPES.md)
*   **Generic functions**: a direct call such as `first::<i32>(40, 99)` supplies all type arguments explicitly. The compiler generates a concrete function for each instantiation. Bounds such as `T: Score` name user-defined traits; see [Traits](../../docs/TRAITS.md). [Usage and limitations](../../docs/GENERIC_FUNCTIONS.md)・[Integration and review status](../specs/generic-functions/verification/task-9.md)
*   **Tagged Unions**: Concrete-payload enums and exhaustive expression/statement match are implemented and locally validated, including the 32-configuration generated-C matrix and Windows integration. Technical GO was recorded on 2026-11-16. Formal approval, merge and release remain pending. (単相enum、所有/観察match、module/deferを実装。一般pattern・enumのC ABI公開は未提供。[利用方法](../../docs/TAGGED_UNIONS.md))
*   **Standard Option and Result**: Every file can use `std.Option<T>` and `std.Result<T, E>` from the bundled `std` without `import std;`, which remains an accepted no-op. `std` is a reserved module name: an exact local `std.cyt` is rejected, and so are functions, types, traits, constants, parameters, local bindings and generic function type parameters named `std` (struct fields, variants, method names and struct or enum type parameters may still use it) ([std-prelude](../specs/std-prelude/requirements.md)). Standard values use the rules for generic enums and match. [利用方法](../../docs/LANGUAGE_SPEC.md#標準optionとresult)
*   **Floating-point comparison**: Floating-point literals are rejected as `match` and `let` patterns; compare in a guard with `std.approx_eq::<T>(a, b, tolerance)` or `==`. The built-in bound `Float` admits exactly `f32` and `f64` ([float-pattern-approx](../specs/float-pattern-approx/requirements.md)). [利用方法](../../docs/STD.md#浮動小数点の近似比較)
*   **errdefer**: 同梱Resultを直接返す関数の本体直下で、Errのときだけ後始末を実行する。所有変数を直接Okへ渡す例外を実装し、掲載例を両profile・GCC/Clangで検証した。feature全体の検証と正式承認は別に管理する。[利用方法](../../docs/LANGUAGE_SPEC.md#errdefer文)・[掲載例の検証](../specs/result-errdefer/verification/task-5.1.md)
*   **Traits and methods**: user-defined traits with `impl TRAIT for TYPE`, bounds on generic function type parameters, and `Trait::<T>::f(x)` calls. Non-generic structs and enums support `impl TYPE` in the declaring module. Trait calls and method calls `x.f()` resolve statically, and generic functions are monomorphized. Built-in bounds (`Copy`, `Eq`, `Ord`, arithmetic bounds and `Float`) are implemented. [Usage](../../docs/TRAITS.md)
*   **Primitives**: Precise width integers (i8-i64, u8-u64), f32/f64, bool, and `str` (immutable UTF-8 text from string literals). The bundled `string.String` owns a growable UTF-8 buffer. Use `import string;` and free it explicitly through its allocator.
    (基本型：ビット幅指定整数、浮動小数点、bool、`str`（文字列リテラル由来の不変UTF-8テキスト）。`import string;` で使う同梱の `string.String` は伸長可能なUTF-8領域を所有し、確保元のallocatorを使って明示的に解放する)

### Evaluation Order / 評価順序
*   **Left-to-Right Evaluation**: An expression with several operands evaluates them left to right as written, each exactly once, before applying its operation. This covers binary operators, comparisons, call arguments, array and struct literals, and indexing. `&&` and `||` keep short-circuiting. Approved as `EO-POLICY` on 2026-09-15.
    (左から右の評価：複数のオペランドを持つ式は、書かれた順に左から右へ各オペランドをちょうど1回評価してから演算を行う。対象は二項演算子、比較、実引数、配列・structリテラル、添字。`&&`と`||`の短絡は維持する。2026-09-15に`EO-POLICY`として承認済み)
*   **Assignment Order**: In an assignment, the place on the left, including its index operands, is evaluated before the value on the right. Approved as `EO-ASSIGN-ORDER` on 2026-09-15.
    (代入の順序：代入では、添字を含む左辺の場所を右辺の値より先に評価する。2026-09-15に`EO-ASSIGN-ORDER`として承認済み)
*   **Implemented coverage**: Floating-point `+`/`-`/`*`, comparisons, call arguments, literals, read indexing, and non-array assignments now follow the same rule as the existing numeric and array-assignment paths.
    (実装済み範囲：既存の整数算術・shift・bitwise・浮動小数除算・配列型代入に加え、float加減乗算、比較、実引数、literal、読み出し添字、非配列型代入へ同じ規則を適用する。structのfield値は宣言順ではなくliteral記述順。添字は配列root→添字、代入は場所→RHS完成→store。入れ子と全式位置にも適用する)
*   **Standard-C lowering**: Typed local captures and the comma operator enforce observable order; assignment anchors are typed pointers to the original destination. Aggregate construction and call-result access keep named backing storage, with projections inside the outer comma expression.
    (標準C生成：必要な型付きlocalとコンマ演算子で順序を固定し、代入先は必要な場所だけpointerで保持する。aggregateはprivate storageで完成後コピーし、ユーザーlocalの`const`を維持する。call/literalのmember・indexは名前付きbackingから射影し、comma結果への射影やaddress-ofを避ける。実装は`src/semantic/evaluation.rs`と`src/codegen/sequencing.rs`)
*   **Control flow**: Captures stay in their original full expressions. Short-circuiting, branch selection, repeated loop tests, and per-call recursive storage are preserved. Non-literal `while` conditions use `while (1) { if (!(condition)) { break; } body }` to avoid C11's loop-termination assumption; boolean-literal conditions keep their existing form.
    (制御フロー：設定式は元の完全式に保ち、短絡・分岐・loopの判定回数・再帰の呼出し別storageを維持する。停止・非終了なら後続へ進まない。`src/codegen.rs`はbool literal以外のwhileを恒真loop＋先頭guardへ変換する。forも同じ保護を使い、初期化→条件→本体→更新を保持する。forの本体は更新より内側のscopeとする。境界チェック、数値・型・可変性・診断の規則は変更しない)
*   **Validation status**: The [evaluation-order harness](../../tests/evaluation_order/README.md) records the supported matrix; final feature validation and float qualification remain separate gates. [`evaluation-order-review.md`](evaluation-order-review.md) preserves the 2026-09-15 decision and pre-implementation observations, not current conformance.
    (検証状況：実装済みという記述は標準検証全成功や`FEATURE_GO`を意味しない。floatの検証状況と手順は[float検証](../../tests/float/README.md#現sourceの検証状況)を参照。審議メモの旧生成Cは当時の記録として保持する)

### Numeric Semantics / 数値意味論
Every adopted rule in this section is fully defined in Cytlus. Generated C must never depend on C's undefined behavior.
(この節の採用済み規則はCytlus上で常に定義済みである。生成CがCの未定義動作へ依存してはならない)

*   **Floating-Point Formats**: `f32` and `f64` mean IEEE binary32 and binary64. Hardware floating point is not required. The current C target requires `float`, `double`, compiler options, and the execution environment to satisfy this format contract and each separately adopted arithmetic rule; a future dedicated runtime may support targets that do not.
    (浮動小数形式：`f32`と`f64`はIEEE binary32とbinary64を意味する。浮動小数hardwareは要求しない。現在のC targetは`float`、`double`、コンパイル設定、実行環境がこの形式契約と個別に採用された各演算規則を満たすことを要件とし、満たさないtargetは将来の専用runtimeで対応できる)
*   **Floating-Point Rounding and Edge Values**: The default rounding rule is round to nearest, ties to even. Dynamic rounding-mode changes are out of scope. Negative zero and subnormal values are preserved, and positive and negative zero compare equal. Approved as `FLOAT-EDGE` on 2026-09-10.
    (浮動小数の丸めと境界値：既定は最近接・偶数丸め。動的な丸めモード変更は対象外。負のzeroとsubnormalを保持し、正負のzeroは数値比較で等しい。2026-09-10に`FLOAT-EDGE`として承認済み)
*   **Floating-Point Division and Special Values**: Division evaluates the left and right operands once in that order and stops before division when the denominator is positive or negative zero. Invalid operations produce NaN, and arithmetic with a NaN operand propagates NaN. Comparisons containing NaN return false for `==`, `<`, `<=`, `>`, and `>=`, and true for `!=`. NaN payloads, signs, concrete bit patterns, and floating-point exception state are not public Cytlus contracts. Approved as `FLOAT-DIV` on 2026-09-10.
    (浮動小数除算と特殊値：除算は左辺、右辺を順に各1回評価し、分母が正または負のzeroなら除算前に停止する。無効演算はNaNとし、NaN operandを含む算術はNaNを伝播させる。NaNを含む`==`、`<`、`<=`、`>`、`>=`はfalse、`!=`はtrueとする。NaNのpayload、符号、具体的なビット列と浮動小数例外状態はCytlusの公開契約にしない。2026-09-10に`FLOAT-DIV`として承認済み)
*   **Integer Overflow**: Bare integer arithmetic operations always trap on overflow. Wrapping these operations requires an explicit `wrapping_*` operation. Signed overflow is never undefined. Covers `+`, `-`, `*`, unary `-`, and `MIN / -1` for both `/` and `%`.
    (整数オーバーフロー：bareな整数算術演算は桁あふれ時に常にtrapする。これらの演算のwrapには明示的な`wrapping_*`演算を要する。符号付きオーバーフローが未定義動作になることはない。対象は`+`、`-`、`*`、単項`-`、および`/`と`%`における`MIN / -1`)
*   **Integer Shift Counts**: `<<` and `>>` require operands of the same integer type. A count is valid from zero through one less than that Cytlus type's width. An invalid constant count is a compile-time diagnostic; an invalid runtime count traps through the shared integer-arithmetic trap entry in every build profile. Approved as `SHIFT-COUNT-RANGE`, `SHIFT-COUNT-CONSTANT`, and `SHIFT-TRAP-SHARING` on 2026-09-16; see the [`integer-shift-semantics` approval record](../specs/integer-shift-semantics/requirements-review.md).
    (整数のshift量：`<<`と`>>`は同じ整数型の左右オペランドを要求する。shift量の有効範囲は0以上、そのCytlus型の幅未満。範囲外の定数はコンパイル時診断とし、実行時に判明した範囲外の量は全build profileで既存の整数算術と同じ停止入口からtrapする。2026-09-16に`SHIFT-COUNT-RANGE`、`SHIFT-COUNT-CONSTANT`、`SHIFT-TRAP-SHARING`として承認済み)
*   **Integer Left Shift**: For a valid shift count, `<<` shifts a bit pattern at the width of the left operand's Cytlus type, discards high bits, and fills low bits with zero. Signed inputs and results use two's complement. Bit loss and sign changes do not trap. Approved as `SHIFT-LEFT-MODEL` on 2026-09-16 and implemented by [`integer-shift-semantics`](../specs/integer-shift-semantics/requirements.md).
    (整数の左shift：有効なshift量に対する`<<`は左辺のCytlus型の幅でビット列をずらし、上位ビットを捨て、下位を0で埋める。符号付きの入力と結果は2の補数として扱い、ビットの消失や符号の変化では停止しない。2026-09-16に`SHIFT-LEFT-MODEL`として承認され、`integer-shift-semantics`で実装済み)
*   **Integer Right Shift**: For a valid shift count, `>>` shifts signed values arithmetically and fills unsigned values with zero. Negative signed values round toward negative infinity; the generated C never relies on a C implementation's choice for shifting a negative signed value. Approved as `SHIFT-RIGHT-NEGATIVE` on 2026-09-16; see the [`integer-shift-semantics` approval record](../specs/integer-shift-semantics/requirements-review.md).
    (整数の右shift：有効なshift量に対する`>>`は符号付き値を算術shiftし、符号なし値の上位を0で埋める。負の符号付き値は負の無限大方向へ丸め、生成Cは負の符号付き値を右shiftする際のC処理系の選択に依存しない。2026-09-16に`SHIFT-RIGHT-NEGATIVE`として承認済み)
*   **Bitwise Logic Operators**: `&`, `|`, and `^` are binary; `~` is prefix. `~` takes a Cytlus integer operand, and the two operands of `&`, `|`, and `^` must share the same Cytlus integer type; the result is that type's own width, not C's promoted width. None of the four operators trap on any operand or result value. `&`, `|`, and `^` evaluate both operands left to right exactly once, with no short-circuiting, unlike `&&` and `||`. Precedence relative to shifts and comparisons follows `BITWISE-PRECEDENCE`, approved 2026-09-19; left-associativity and the rest of this semantics were approved with the spec's full requirements on 2026-09-20. See the [`bitwise-logic-operators` approval record](../specs/bitwise-logic-operators/requirements-review.md).
    (ビット論理演算子：`&`、`|`、`^`は二項、`~`は前置。`~`は整数型のオペランドを、`&`、`|`、`^`は同じCytlusの整数型の両オペランドを要求し、結果はCの昇格幅ではなくその型自身の幅になる。4演算子ともオペランドや結果の値を理由にtrapしない。`&`、`|`、`^`は`&&`や`||`と異なり短絡せず、両オペランドを左から右へ各1回評価する。shift・比較との相対的な優先順位は2026-09-19承認の`BITWISE-PRECEDENCE`に従う。左結合とその他の意味論は2026-09-20の要件全体承認に含まれる。[`bitwise-logic-operators`の承認記録](../specs/bitwise-logic-operators/requirements-review.md)を参照)
*   **Division by Zero**: In ordinary expressions, integer `/`, `%`, `/=`, `%=`, `wrapping_div`, and `wrapping_rem` diagnose integer zero literals as divisors, including forms with parentheses or unary `-`. A divisor such as `1 - 1` is checked at runtime. A runtime zero divisor traps in both output profiles. `checked_div` and `checked_rem` return `None()` for zero divisors.
    (整数除算・剰余のゼロ除数：通常の式では、整数の `/`、`%`、`/=`、`%=`、`wrapping_div`、`wrapping_rem` の除数が整数ゼロリテラルなら、括弧や単項 `-` を伴う形も含めて診断する。`1 - 1` のような除数は実行時に検査し、0なら両出力profileで停止する。`checked_div` と `checked_rem` は除数0で `None()` を返す)
*   **Debug and Release Profiles**: Any future debug/release build profiles must preserve the results of bare integer operations.
    (将来debug・releaseのビルドprofileを設ける場合も、通常の整数演算子の結果は同じとする)
*   **Reserved Overflow Operations**: `wrapping_*`, `checked_*` and `saturating_*` are reserved names whose result does not depend on the build profile.
    (予約されたオーバーフロー演算：`wrapping_*`、`checked_*`、`saturating_*` は結果がビルドprofileに依存しない予約名)
*   **Implemented Wrapping Operations**: `wrapping_add`, `wrapping_sub`, `wrapping_mul`, `wrapping_neg`, `wrapping_div` and `wrapping_rem` are implemented. Binary operations accept all eight integer types. `wrapping_neg` accepts the signed types. Div/rem still trap on zero. Signed MIN / -1 returns MIN and MIN % -1 returns zero. Arguments follow EO-POLICY. `wrapping_shl` and `wrapping_shr` remain unimplemented.
    (折り返し演算6種は実装済み。二項は8整数型、negは符号付き4型を受理する。div/remのゼロ除数では停止し、符号付きのMIN / -1はMIN、MIN % -1は0を返す。実引数はEO-POLICYに従う。`wrapping_shl` と `wrapping_shr` は未実装)
*   **Checked Integer Operations**: `checked_add(a, b)`, `checked_sub(a, b)`, `checked_mul(a, b)`, `checked_div(a, b)`, and `checked_rem(a, b)` accept two integers of the same fixed-width type. `checked_neg(a)` accepts a signed integer. Each returns the bundled `std.Option<T>`. A successful result is `Some(value)`. Addition, subtraction, multiplication and negation return `None()` when the result is out of range. Division and remainder use the quotient rounded toward zero. Both return `None()` for a zero divisor or signed `MIN` with `-1`. No `import std;` is needed. Arguments follow EO-POLICY. The remaining `checked_*` are reserved.
    (検査付き整数演算：`checked_add(a, b)`、`checked_sub(a, b)`、`checked_mul(a, b)`、`checked_div(a, b)`、`checked_rem(a, b)` は同じ固定幅の整数型2値、`checked_neg(a)` は符号付き整数1値を受ける。成功時は同梱 `std.Option<T>` の `Some(value)`。加算・減算・乗算・符号反転は結果が範囲外なら `None()`。除算と剰余は0方向に丸めた商を使い、除数0または符号付き最小値÷−1なら `None()` を返す。`import std;` は不要。実引数はEO-POLICYに従う。ほかの `checked_*` は予約名)
*   **Saturating Integer Addition and Subtraction**: `saturating_add(a, b)` and `saturating_sub(a, b)` accept two values of the same fixed-width integer type and return that type, clamped to its minimum and maximum. All eight integer types are implemented without an import. These two calls also work in constant initializers, `const fn` and array lengths; `wrapping_*` and `checked_*` remain unavailable in constant expressions. Arguments follow EO-POLICY, including short-circuiting and early returns. Other `saturating_*` operations remain reserved. [Examples and comparison](../../docs/LANGUAGE_SPEC.md#上下限で止める飽和加減算)
    飽和加減算の2演算は8整数型で実装済み。定数と実行時で同じ上下限を使い、型の混在や範囲外リテラルを許さない。Cの事前比較で安全な和・差だけを計算し、16ビットintを持つ対象でも64ビットを超える整数型に依存しない。生成Cと数学的参照値、引数の効果、16ビットintのクロスコンパイルを[専用行列](../../tests/saturating/README.md)で検証する。
*   **No Implicit Numeric Conversion**: Mixing different integer types is a diagnostic. Widening (`i32` + `i64`) and signed/unsigned mixes are not exempt.
    (暗黙の数値変換なし：異なる整数型の混在は診断とする。拡大変換 (`i32` + `i64`) も符号混在も例外にしない)
*   **Explicit Conversion**: Integer-to-integer conversion uses `expression as Type`. Representable values are preserved; an out-of-range integer constant is a diagnostic, and an out-of-range runtime value traps before conversion. Other type conversions are rejected. See [core type checking requirement 5](../specs/core-type-checking-and-inference/requirements.md#requirement-5-整数どうしの明示変換).
    (明示変換：整数間は`式 as 型`を使う。変換先の値域内なら値を保ち、値域外の整数定数は診断、実行時の値域外は変換前に停止する。他の型との変換は拒否する)
*   **Unsuffixed Literal Typing**: An integer literal *without a suffix* has no type of its own. It takes the type its context requires, and falls back to `i32` when the context requires none.
    (サフィックス無しリテラルの型付け：サフィックスの付かない整数リテラルは型を持たない。文脈が要求する型になり、要求が無ければ `i32` へ落とす)
*   **Suffixed Literal Typing**: A suffix names the literal's type outright. The value must fit that type, and a conflicting context annotation is a diagnostic rather than a silent override.
    (サフィックス付きリテラルの型付け：サフィックスはリテラルの型そのものを指定する。値はその型に収まらねばならず、文脈の型注釈と矛盾する場合は黙って上書きせず診断とする)
*   **No Silent Widening**: A literal that does not fit its resolved type is a diagnostic requesting an annotation. The compiler never selects a wider type on its own, and never alters a literal's value.
    (自動拡大なし：解決された型に収まらないリテラルは型注釈を求める診断とする。コンパイラが独断で広い型を選ぶことも、リテラルの値を変えることもない)
*   **Fixed Widths Only**: No `int`/`uint` aliases, and no flag that changes a default integer width. `isize`/`usize` are not Cytlus types either. The meaning of a source file never depends on a compilation flag.
    (固定幅のみ：`int`/`uint` エイリアスも、既定の整数幅を変えるフラグも設けない。`isize`/`usize` もCytlusの型ではない。ソースの意味がコンパイルフラグに依存することはない)

### Numeric Decisions Approved on 2026-09-12 / 2026-09-12承認の数値判断

*   **FLOAT-EVALUATION-FIDELITY**: Round each floating-point operation to its expression type before an outer operation uses it, prevent contraction or excess precision from skipping that rounding, and define zero-result signs, unary negation, ordinary infinity arithmetic, and infinity comparisons.
    (各浮動小数演算を式の型へ丸めてから外側の演算へ渡し、contractionや余分な精度による丸め省略を防ぐ。演算結果のzero符号、単項マイナス、無限大の通常算術と比較も定義する)
*   **FLOAT-OVERFLOW-REVISION**: Produce infinity only when the correctly rounded result is not finite; preserve the existing literal range diagnostic separately.
    (正しく丸めた結果が有限でない場合に限って無限大とする。既存のリテラル値域外診断は別契約として維持する)
*   **FLOAT-QUALIFICATION**: Add a project release-qualification process that publishes supported target configurations and reproducible evidence in the repository, separately from Cytlus source-to-C success.
    (対応target構成と再現可能な証拠をrepository内へ公開するprojectのrelease認定工程を追加し、CytlusのC出力成功とは分離する。詳細は[`boundary-review.md`](../specs/c-target-fidelity/boundary-review.md)を参照する)

### Error Handling / エラーハンドリング
*   **Result Type**: primary error handling mechanism.
    (Result型：主要なエラーハンドリング機構)
*   **No Exceptions**: To ensure C compatibility.
    (例外機構なし：C互換性のため)
*   **Defer**: Resource cleanup at scope exit.
    (Defer：スコープ脱出時のリソース解放)

### Modern Syntax / モダン構文
*   Pattern Matching. (パターンマッチング)
*   Closures (Struct + Function Pointer). (クロージャ：構造体+関数ポインタ)
*   Iterators / For-each loops. (イテレータ / For-eachループ)
*   Ranges (`0..n` / `l..r` / `l..=r`), tuples, destructuring. (区間、tuple、分割代入)
*   String Interpolation. (文字列補間)
*   Expression-based (if expressions). (式ベース：if式など)

### C Interoperability / C相互運用
*   `extern "C" fn` calls C functions with fixed-width integers, C integer types, `f32`, `f64`, `bool`, and `#[repr(C)]` structs by value. `Unit` is available for returns. The declaration fixes the external symbol. C code supplies an ABI-compatible definition and preserves the floating-point environment. See [usage](../../docs/LANGUAGE_SPEC.md#外部c関数の呼び出し). (実装済み。固定幅整数型、Cの整数型、`#[repr(C)]` structへの共有・可変参照を引数に使える。C実装は型とレイアウトを合わせ、呼び出し中の共有・排他アクセスの契約を守る。構造体の完全定義は別翻訳単位のC実装だけで読み込む。[整数参照](../../docs/LANGUAGE_SPEC.md#整数を参照で渡す)・[構造体参照の契約とビルド手順](../../docs/LANGUAGE_SPEC.md#構造体を参照で渡す)。浮動小数点数への型付きポインターは対象外。[Cコールバックの状態](../../docs/LANGUAGE_SPEC.md#呼び出し中に状態を借りるコールバック)には通常の可変参照を使い、Cに `void *` を渡す。生ポインター・配列・通常structの値渡し・variadic・外部変数は対象外)
*   `#[callback]` passes named, non-generic top-level Cytlus functions to C function-pointer parameters. A synchronous callback can borrow one mutable state through `#[callback_data(name)]`. C forwards the same address unchanged without direct access or concurrent use, completes the callbacks before returning, and stops retaining or using the state address on return. Stored callbacks have value-only signatures and follow the C API registration, replacement, and unregistration contract. See [types, lifetime, and runnable examples](../../docs/LANGUAGE_SPEC.md#cコールバック). (実装済み。呼び出し中に借りる状態と、状態を持たない保存型を区別する。NULLや一般の関数値への変換は対象外。正式承認は保留)
*   `#[export]` defines top-level functions callable from C with fixed symbols and the same scalar and `#[repr(C)]` struct ABI. Parameters can also be slices with a `#[length_of]` length and references, with the same element, length, and referent types as external C functions. Slice elements are fixed-width integers, `c_char`, or `#[repr(C)]` structs. A checked entry stops the program before the body runs for a null reference, a null slice pointer with a nonzero length, or an invalid length. A zero length is an empty slice even with a null pointer. Cytlus callers use the body directly. See [receiving buffers and references](../../docs/LANGUAGE_SPEC.md#cからバッファと参照を受け取る). `cytlusc <source_file> --emit-header <path>` and `cytlusc --freestanding <source_file> --emit-header <path>` emit the normal C source to stdout and write the exported declarations and required public types to the specified header. See [C caller and trust boundary](../../docs/LANGUAGE_SPEC.md#cからcytlus関数を呼ぶ) and [separate translation unit example](../../docs/LANGUAGE_SPEC.md#cヘッダーを生成して別翻訳単位から呼ぶ). (実装済み。`#[export]`のない関数は`static`で出力され、Cから参照できない。DLL visibilityは提供しない。正式承認は保留)
*   `cytlusc --freestanding <source>` always includes `<stdint.h>` and `<stdbool.h>`. It includes `<stddef.h>` and `<limits.h>` for C integer types, `<limits.h>` for fixed-name checks that require it, and `<float.h>` when it emits `f32` or `f64`. When a runtime check fails, the generated C calls the user-defined `void cytlus_trap_handler(void)` once and loops forever if it returns. The handler is defined in C without `[[noreturn]]`/`_Noreturn` and cannot be declared from Cytlus. See [usage and preconditions](../../docs/LANGUAGE_SPEC.md#freestanding向けの出力) and the [C caller example](../../docs/LANGUAGE_SPEC.md#cヘッダーを生成して別翻訳単位から呼ぶ). (実装済み。debug/releaseのビルドprofile、freestanding向けlibrary、handlerのheader生成は対象外。ローカルFEATURE_GO、正式承認は保留)
*   `#[repr(C)]` marks a top-level struct as C-compatible. It uses literal tag and member names, preserves member order, and accepts fixed-width integers, `f32`, `f64`, `bool`, and nested `#[repr(C)]` structs as members. The struct can pass by value through `extern "C"` and `#[export]`. C supplies matching definitions and prototypes for the same target ABI. An export header contains complete definitions for the public structs required by exported signatures, with nested dependencies declared first. See [usage and trust boundary](../../docs/LANGUAGE_SPEC.md#reprc構造体) and [generated header types](../../docs/LANGUAGE_SPEC.md#cヘッダーを生成して別翻訳単位から呼ぶ). (実装済み。Cの整数型・配列・str・pointer・通常structのフィールド、他のrepr指定は対象外。ローカルFEATURE_GO、正式承認は保留)
*   **Modules (`import`)**: Place `import name;` at the top of a file to load a module from the root file's directory. The bundled `std` needs no import, and `std` is reserved. Public functions, structs and enums are accessible through qualified names. Multiple modules compile into a single C translation unit with collision-free internal names. (全タスク1.1–3.4と統合検証を完了し、ローカルFEATURE_GO。正式承認は保留。[実装検証](../specs/module-imports/implementation-validation.md)。到達可能性解析は後続の`module-reachability`で実装済み。分割コンパイル・検索パスは対象外) [利用方法](../../docs/LANGUAGE_SPEC.md#モジュール)
*   **Module Reachability / 到達可能性（保持規則）**: Functions are emitted only when reachable from an `#[export]` function or the public `main`, whether or not they are in the root module; all other functions are `static`, and unreachable ones are dropped. Root structs and enums without type parameters are still emitted. Used types, `extern "C"` declarations, and runtime helpers follow the kept functions. External C functions that kept functions do not call need no C definitions at link time. See [declarations in generated C](../../docs/LANGUAGE_SPEC.md#生成cに含まれる宣言). (ローカルFEATURE_GO。正式承認・merge・releaseは未承認)

### Programming Paradigms / プログラミングパラダイム
*   **Procedural**: Fully adopted. (手続き型：全面的に採用)
*   **Object-Oriented**: Not adopted as a core paradigm. Structs can be associated with "methods" (functions), but no inheritance or complex hierarchies.
    (オブジェクト指向：コアとしては不採用。構造体にメンバー関数を紐付ける程度に留め、継承などは行わない)
*   **Functional**: Adopted with specific features: `map`, `filter`, `fold`, and Tail Call Optimization (TCO). No complex Monads or type puzzles.
    (関数型：`map`, `filter`, たたみ込み、末尾再帰最適化などの便利な機能を採用。モナドや過度な型パズルは不採用)

## 📝 Design Principles / 設計の10原則
1.  **Explicit > Implicit** (明示的 > 暗黙的)
2.  **Zero-cost Abstractions** (ゼロコスト抽象化)
3.  **Errors as Types** (エラーは型で表現)
4.  **Explicit Unsafe** (unsafeは明示的)
5.  **Thin Core, Opt-in Tiers** (coreは薄く、用途特化はopt-in tierへ)
6.  **Readable Generated Code** (生成されるCコードは可読性を維持)
7.  **Explicit Memory Management** (メモリ管理は明示的)
8.  **Compile-time capability** (コンパイル時にできることはコンパイル時に)
9.  **Coexist with C** (既存のCコードと共存する)
10. **Trust the C Compiler** (最適化はCコンパイラに任せる)

## 🧪 Testing Strategy / テスト戦略

### Compact Validation Entry Point (AI・エージェント向け検証入口)
*   **Recommended command**: `pwsh -NoProfile -File tests/run_compact.ps1`
    (AI・エージェントから標準検証セットを実行するときはこのcommandを使う)
*   Runs the standard validation set in a fixed order: Rust tests, snapshot, arithmetic harness,
    gcc/clang E2E at `-O0`, gcc/clang E2E at `-O2`, gcc/clang C23 name-safety lanes, harness output
    contract, evaluation-order matrix contract and C11 matrix, floating-point target candidate,
    floating-point release acceptance, the compile-time functions C matrix, hosted startup,
    C interop acceptance, C scalar types, the C floating-point boundary, C buffers and strings, C callbacks, eight MSVC stages, io-print, io-printf, and io-input (32 stages in total).
    (Rustテスト、snapshot、算術harness、gcc/clang の `-O0` E2E、gcc/clang の `-O2` E2E、
    gcc/clang の C23 名前安全レーン、出力契約、評価順序matrix集約契約とC11の4構成、
    浮動小数target候補検証、浮動小数Release受入検査、コンパイル時関数の生成C検証、hosted起動、
    C連携の合格条件、Cの整数型、Cの浮動小数点境界、Cのバッファと文字列、Cコールバック、MSVCの8段、io-print、io-printf、io-input をこの順で直列実行する。
    全32段のうち、Windows専用のMSVC 8段はWindows以外では対象外と報告する。
    浮動小数の2stepと現sourceの環境制約は[float README](../../tests/float/README.md)を参照する)
*   **On success**: one compact line per step (counts, exit code, duration) plus one line naming the
    log directory. Per-test PASS lines and ordinary build progress are not shown.
    (成功時：ステップごとに1行の要約と、ログ保存先の1行だけを表示する。
    テスト個別のPASS行や通常のビルド進捗は表示しない)
*   **Full logs**: every step's stdout and stderr are saved in full to `target/test-logs/<run-id>/`
    as `<step>.stdout.log` and `<step>.stderr.log`, on success as well as on failure.
    (完全なstdout/stderrログは成功・失敗にかかわらず `target/test-logs/<run-id>/` へステップ別に保存する)
*   **On failure**: the failing step's exit code, both log paths, and the complete stdout and stderr
    are replayed without truncation. A step that exits zero but whose summary cannot be read is a
    failure too. Remaining steps still run, and the overall exit code is nonzero.
    (失敗時：終了コード、両ログのパス、stdoutとstderrの全文を省略せず再表示する。
    終了コードが0でも集計を読み取れない場合は失敗として扱う。
    途中で失敗しても残りのステップは実行し、全体の終了コードは非0になる)
*   For case-by-case detail or for updating snapshots, run the individual runners below directly.
    (ケース単位の詳細確認やsnapshot更新には、下記の個別ランナーを直接実行する)
*   The compact entry point is an addition, not a replacement: the individual commands that CI
    invokes remain available; CI explicitly selects its standard-version matrix.
    (compact入口は追加であって置き換えではない。CIも個別runnerを使う。CIのE2E全件行列はC99/C11/C17/C23の16構成であり、compact成功だけで全構成を検証済みとは扱わない)

### Unit & Integration Tests (ユニット・統合テスト)
*   `cargo test --all-targets` — Lexer, Parser, Codegen, 診断, 数値モデルのロジック検証と、
    ライブラリAPI・CLI・診断契約の統合検証 (2026-11-01実測1013件。[export Task2.1の検証記録](../specs/c-export-functions/verification/task-2.1.md)を参照)

### Arithmetic Harness Tests (算術ハーネステスト)
*   `tests/arith/` — `checked_helper`・bitwise helper・折り返しhelperが生成する136通り（検査付き60: 二項7演算 × 8型
    + 単項マイナス × 符号付き4型／非停止bitwise 32: `&`・`|`・`^`・`~` × 8型／折り返し44: `wrapping_add`・
    `wrapping_sub`・`wrapping_mul`・`wrapping_div`・`wrapping_rem` × 8型 + `wrapping_neg` × 符号付き4型）の
    ヘルパ本体と2391行の値・境界・停止ケースを、生成からコンパイル・実行まで通しで確かめる
*   2391行にはi8/u8の集約検査呼び出し19行（bitwise `&`・`|`・`^`・`~`×2型の8行と、`wrapping_add`・
    `wrapping_sub`・`wrapping_mul`・`wrapping_div`・`wrapping_rem`×2型と`wrapping_neg`×i8の11行）を含む。
    集約検査関数は全入力対（二項は256×256組、`wrapping_div`・`wrapping_rem`は右引数0を除く256×255組、
    単項は256通り）を尽くし、直接埋め込んだ期待値表で代表値・境界値の直接行が覆えない組合せを補う。
    期待値表は、bitwiseは独立オラクルから、折り返しは各幅の原始型のRustの`wrapping_*`から作る
*   折り返しの44組はそれぞれ、0、1、全1（符号付きは-1、符号なしは最大値）、符号bit単独（符号付きは最小値）、
    符号bitを除く全1（符号付きは最大値）、交互bit2種の直接行を持つ。`wrapping_div`・`wrapping_rem`の16組は
    ゼロ除数の停止行（テスト用trap）と、符号付きでは`MIN / -1`を含む非停止行の両方を要求し、
    add・sub・mul・negの28組は非停止行だけを要求する
*   `codegen::tests::emit_arith_harness` テストは[算術ハーネス](../../src/codegen/tests/arith_harness.rs)を呼び出し、行ごとの期待値表を持つCプログラムを組み立てて
    `target/arith_harness.c` へ書き出す。テスト用trapで「本仕様の検査が停止させたか」を区別する
    （生のSIGFPEやabortでの停止と見分ける）
*   既定はC11のgcc / clang × `-O0` / `-O2` の4通り。CIは`-Std c11,c23`で8通りをコンパイルし、行ごとに1プロセスずつ実行する
*   実行: `pwsh tests/arith/run_arith.ps1`。両規格版はPowerShell上で `./tests/arith/run_arith.ps1 -Std c11,c23`

### E2E Tests (エンドツーエンドテスト)
*   `tests/e2e/` — Cytlus→C→コンパイル→実行→終了コードで正誤判定
*   gcc / clang 両対応 (2026-11-01実測117ケース、C11のgcc/clang × O0/O2の4構成)。追加export 5件は全16構成80実行も成功。[export Task2.2](../specs/c-export-functions/verification/task-2.2.md)を参照。同名の`.c`があるfixtureは別source引数でlinkする
*   実行: `pwsh tests/e2e/run_e2e.ps1 [-Compiler gcc|clang] [-Std c99|c11|c17|c23] [-Filter pattern] [-Opt O0|O2]`
*   CI はUbuntu 24.04のGCC 14 / Clang 18を明示して選び、全ケースをC99/C11/C17/C23の `-O0` / `-O2` それぞれで実行する。C23未対応は失敗とし、検証ログを成功・失敗にかかわらずartifactへ保存する。
    `-O2` を通すのは、符号付きオーバーフローの未定義動作が最適化器の「オーバーフローしない」前提でこそ
    表面化するため。C23 lane は標準と同じ `memalignment` 宣言を先行注入し、host libcの実装時期に依存せず未改名を検出する

### Snapshot Tests (スナップショットテスト)
*   `tests/snapshot/` — Cytlus入力に対する期待C出力を `expected/` 配下に保持 (2026-11-01実測117ケース。[export Task2.2](../specs/c-export-functions/verification/task-2.2.md)を参照)
*   目的: コード生成の回帰検証（機能追加で既存の出力が壊れないことを保証）
*   実行: `pwsh tests/snapshot/run_snapshot.ps1 [--update]`
*   期待Cは末尾にLFまたはCRLFをちょうど1個持つ。`tests/snapshot_format.rs`が欠落・重複・CRだけの終端を拒否する。順序化・while保護・必要な命名変更だけを更新し、全文の無用な再生成をしない。

### Evaluation-Order Harness (評価順序)
*   `tests/evaluation_order/`は実生成Cの計測版と未改変版を固定oracleで検証する。標準入口はC11×gcc/clang×O0/O2の4構成とmatrix集約契約、CI/feature検証は`pwsh -NoProfile -File tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23`で全16構成を明示する。
*   全69ケース・57入口marker、構成ごとの完全trace/値/停止と負対照を照合する。2026-10-29に文字列の8ケースを追加し、全16構成で2,208観測・harness契約検査2,856件、集約契約140件を確認した。2026-10-28のforの6ケース追加時は61ケース・1,952観測だった。2026-10-02の旧55ケースでは1,760観測・96負対照だった。fixture・要件対応・証拠形式は[専用README](../../tests/evaluation_order/README.md)を正本とする。
*   ローカルの行列成功、GitHubのexact-head CI成功、float正式認定を区別する。CIの配線だけでは実サービス上の成功を主張しない。

### Array Bounds Matrix (配列の境界検査)
*   `tests/array_bounds/`は、case表（`cases.csv`）の各行をexport関数の仮引数で渡した添字で実行し、hosted・freestanding・戻るhandlerの3種を、gcc/clang × C99/C11/C17/C23 × O0/O2の16構成で確かめる。
*   134 case（2026-11-09実測）で、hosted 2,144・freestanding 2,144・戻るhandler 48の観測。hostedのharnessは`SIGABRT`を印と終了コード43に変え、abortを経た停止をcrashや引数の誤りと区別する。
*   実行: `pwsh -NoProfile -File tests/array_bounds/run_matrix.ps1`
*   証拠は `target/test-logs/array-bounds/<run-id>/` に保存する。

### Reference Matrix (関数引数の参照)
*   `tests/references/`は、参照先の読み書き・コピー・評価順序・境界検査・再帰・module・deferを、gcc/clang × C99/C11/C17/C23 × O0/O2のhostedとfreestandingで確かめる。
*   実行: `pwsh -NoProfile -File tests/references/run_matrix.ps1`。標準検証とは別に直列実行する。
*   証拠は `target/test-logs/references/<run-id>/` に保存する。

### Defer Matrix (defer文)
*   `tests/defer/`は、44 caseのdefer文の振る舞い（逆順実行、returnとの順序、ループ反復、実行時の評価、停止と外部Cの非復帰でのdeferの不実行）を、gcc/clang × C99/C11/C17/C23 × O0/O2のhostedとfreestandingの16構成で確かめる。
*   実行: `pwsh -NoProfile -File tests/defer/run_matrix.ps1`
*   証拠は `target/test-logs/defer/<run-id>/` に保存する。

### Test Output Contract Tests (テスト出力契約テスト)
*   `tests/test_output_contract.ps1` — 模擬プロセスで、成功時の出力圧縮、失敗時の
    stdout/stderr保持、ログ保存、終了コードの伝播を検証する
*   目的: 圧縮が診断を静かに落としたり、冗長出力へ戻ったりする回帰の検出
*   実行: `pwsh -NoProfile -File tests/test_output_contract.ps1 [-AdversarialCase <name>]`
*   `NonexistentDrive` はドライブレターのあるWindowsでのみ実行される

## ⚠️ Open Design Questions / 未解決の設計課題

所有権の候補比較は過去の[`ownership-review.md`](ownership-review.md)に残す。現在のmove型は[move-types](../specs/move-types/requirements.md)の仮決定に基づき実装済みであり、正式承認は保留している。

### 所有権 (Ownership)
move後の使用はコンパイル時に拒否し、分岐とループでは全到達経路の利用可能性を検査する。所有状態の実行時flagと自動破棄は生成しない。メモリの確保は、同梱の `alloc` モジュールを使った場合だけ生成する。参照は通常の関数の引数と、外部C関数・`#[export]`関数の引数に使える。保存・返却や一般の寿命推論は未提供。同梱の `string.String` は明示的な確保・解放と移動・借用の規則を使う。

### defer と所有権の競合
deferが使う外側の所有値は登録時に利用可能でなければならず、そのdeferの実行まで移動を禁止する。return値を先に評価し、内側blockから登録と逆順にdeferを実行する。可変local全体の再代入とcopy fieldの更新は許し、実行時の値を使う。trapと外部Cの非復帰では実行しない。[利用例](../../docs/LANGUAGE_SPEC.md#deferで消費する)と[受入基準対応表](../specs/move-types/acceptance-coverage.md)を参照。[feature全体の回帰と独立統合レビュー](../specs/move-types/implementation-validation.md)を完了し、ローカルGOとした。正式承認は保留する。
