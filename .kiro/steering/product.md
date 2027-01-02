# Product Steering: Cytlus

**Status**: C interoperability, modules, fixed-length array bounds checks, defer, parameter references and move types are implemented, locally verified and merged into main as of 2026-11-14 JST. Tagged unions, generic named types, the bundled standard Option/Result, checked add/sub/neg/mul/div/rem and the object size limit (target-array-length-limits) are merged into main as of 2026-11-22 (PRs #67, #76, #77); formal approval and release remain pending. See each spec for approval and release status.
**Concept**: "Safe C for the Real World" - A modern, safe programming language that transpiles to standard C. (C言語へトランスパイルする、現代的で安全なプログラミング言語)

## 🎯 Vision & Philosophy / ビジョンと哲学

### Core Mission / コアミッション
"To create a future where programmers can write code with confidence in every place where C is required."
「C言語が必要とされる全ての場所で、プログラマーが安心してコードを書ける未来を作る」

### Three Pillars of Design / 設計の三本柱

1.  **Portability First (移植性第一)**
    *   Generates standard C code compilable by any C compiler.
        (どんなCコンパイラでもコンパイルできる標準的なCコードを生成)
    *   Minimizes platform dependencies.
        (プラットフォーム依存を最小限に)
    *   Generated C code must be human-readable and maintainable.
        (生成されるCコードは人間が読める・修正できるものであること)
    *   *Criterion*: "Can this feature be converted into C code that compiles on any C compiler?"
        (*判断基準*: 「この機能は、どんなCコンパイラでもコンパイルできるCコードに変換できるか？」)

2.  **Safety by Default, Flexibility When Needed (デフォルトで安全、必要なら柔軟に)**
    *   Bounds checking and NULL safety on by default.
        (境界チェック、NULL安全性はデフォルトでON)
    *   `unsafe` blocks available as an escape hatch.
        (`unsafe`ブロックで回避可能)
    *   Dangerous code is explicitly marked.
        (「危険なコード」が明示的にわかる)
    *   *Criterion*: "Does the default behavior prevent bugs? Can experts bypass it if needed?"
        (*判断基準*: 「デフォルト動作はバグを防げるか？上級者が必要なら回避できるか？」)

3.  **Pragmatic Simplicity (実用的なシンプルさ)**
    *   Lower learning curve than Rust.
        (Rustより学習コストが低い)
    *   "80% safety easily" over "100% safety with difficulty".
        (「完全な安全性」より「80%の安全性を簡単に」)
    *   Clear error messages.
        (エラーメッセージは分かりやすく)
    *   *Criterion*: "Can a beginner understand this in one week?"
        (*判断基準*: 「初心者が1週間で理解できるか？」)

## 📋 Project Scope / プロジェクト範囲

### In Scope / 必須要件
*   **Transpile to C**: The primary goal. No other targets.
    (Cへのトランスパイルが主目的。他言語へは対応しない)
*   **Embedded First**: Freestanding environment support is priority.
    (組み込み最優先。freestanding環境対応)
*   **Standard C Library**: Optional via compilation flags.
    (標準Cライブラリはコンパイルオプションで切り替え)
*   **Layered Library Tiers**: `core` stays freestanding-first and thin. Domain-specific tiers such as `contest` are opt-in, and unused library code never reaches the generated C. The reachability rule that makes this true is owned by the module system work in Phase 3.
    (ライブラリは階層化する。`core`はfreestanding最優先かつ薄く保ち、`contest`のような用途特化tierはopt-in。未使用のライブラリは生成Cへ含めない。これを成立させる到達可能性の規則はPhase 3のモジュールシステムが担当する)
*   **C Interoperability**: Seamless call/called-by C.
    (既存のC資産との相互運用：C関数の呼び出し、Cからの呼び出し可能)
*   **Any C Compiler**: gcc, clang, proprietary embedded compilers.
    (どんなCコンパイラでもOK：gcc, clang, 組み込み専用コンパイラ)

### Out of Scope / 非目標（あえてやらないこと）
*   ❌ Full memory safety (Rust level strictness) - 完全なメモリ安全性（Rustレベル）
*   ❌ Garbage Collection (GC) - ガベージコレクション
*   ❌ Web/GUI specific development features - Web/GUI開発への対応
*   ❌ Cutting-edge type level programming - 最先端の型レベルプログラミング
*   ❌ Domain-specific syntax in the language core - 言語coreへの用途特化構文（`min=`、`in`、連鎖比較、`input { }`）。用途特化の便利さはライブラリtierで提供する

## 👥 Target Audience / ターゲット層
*   Embedded systems developers. (組み込みシステム開発者)
*   Legacy C project maintainers seeking modernization. (レガシーCプロジェクトのモダナイズを検討している保守者)
*   Systems programmers who find Rust too steep or heavy. (Rustは学習コストが高い・重すぎると感じるシステムプログラマー)
*   Competitive programmers who want an opt-in contest tier that keeps boilerplate out of the way. (定型処理を減らすcontest tierを求める競技プログラマー)

## 🔄 Roadmap Overview / ロードマップ概要

### ✅ v0.1.0（2026-12-09 公開）
*   型検査と推論、検査付き整数演算・明示的な折り返し・飽和演算、整数shiftとビット演算、評価順序の固定
*   所有: move型、defer・errdefer、関数引数の参照、読み取り専用・可変のスライス引数、配列の境界検査
*   tagged union と一般のpattern、generics（単相化）と trait、同梱の `std`（Option/Result と後置 `?`）と `bytes`
*   for文・for-each・イテレータ、タプル、値を返す `if`、呼び出し中に使う無名関数、`const fn`
*   C連携: 外部C関数、`#[export]`、`#[repr(C)]`、Cの整数型・浮動小数点、opaque handle、バッファと文字列、コールバック、ヘッダー生成、freestanding出力
*   保証する環境は Windows x64（gcc、clang、MSVC）と Linux x64（gcc、clang）。各仕様の承認記録は `.kiro/specs/*/spec.json`

### 🔧 Next / 次のステップ
*   v0.2〜v0.4（標準入出力、文字と所有文字列、所有配列と汎用関数のスライス）は公開済み。範囲は[ロードマップ](roadmap.md)を参照
*   **v0.5**: 配列の繰り返しリテラル、列挙型の構築子での型引数の省略、`#[export]` 関数のスライスと参照を v0.5.0 で公開済み。試作での効果は[v0.5](roadmap.md#v05-試作で見つかった不便の解消)を参照
*   **[v0.6](roadmap.md#v06-構造体スライスのc連携と生成cの警告修正)**: Cとの間で `#[repr(C)]` 構造体のスライスを渡す機能と、生成Cの警告2件の修正を `main` へ統合済み
*   その後の候補（静的な変数と `volatile`、C連携の拡張、macOS、パッケージ管理）は[Deferred Decisions](roadmap.md#deferred-decisions)を参照
