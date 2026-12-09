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

### ✅ Done / 完了済み
*   **Phase 1**: Core Language (基本型、変数、関数、制御フロー、構造体、配列、代入)
*   **Snapshot Tests**: 生成Cコードの回帰検証 (2026-10-29実測105ケース)
*   **Structured Error Reporting**: スパン情報付きの構造化診断
*   **Numeric Literal Fidelity**: 整数リテラルの値域保持と診断の端末忠実性
*   **E2E Tests**: gcc/clang コンパイル＆実行検証 (2026-10-29実測105ケース)
*   **Type System & Semantic Analysis**: 型の内部表現、名前解決、型検査と推論、
    束縛の可変性、配列の値・引数、C識別子の安全化、検査付き整数演算、整数shift、
    ビット演算、評価順序、明示的折り返し演算、浮動小数とCターゲットの忠実性、Codegenの分割
*   **for文**: `for (初期化; 条件; 更新) { ... }`、各節の省略、ループ局所スコープ。
    [検証記録](../specs/for-statements/implementation-validation.md)を参照。PR #39でmerge済み。逐語レビューは保留。
*   **文字列リテラル型**: 不変のUTF-8テキスト`str`、`s.len`、範囲検査付きの`s[i]`、等値比較。
    任意のbyte列は`[u8; N]`で扱う。[検証記録](../specs/string-literals/implementation-validation.md)を参照。2026-10-29に利用者承認済み（逐語レビューではない）。
*   **外部C関数の呼び出し**: 単独の`extern "C" fn`宣言、固定幅整数とboolの値渡し、Unit戻り値、固定外部名と別translation unitのlink。[実装・実測・独立統合レビュー](../specs/extern-c-functions/implementation-validation.md)を完了し、ローカルFEATURE_GO。要件は2026-11-03に利用者が承認し（説明に基づく。逐語レビューではない）、PR #41でmerge済み。設計・task・実装結果の人間承認とreleaseは保留。
*   **Cから呼ぶ関数の公開**: トップレベルの`#[export]`、固定symbol、8整数とboolの値渡し、Unit戻り値を実装した。[利用手順](../../docs/LANGUAGE_SPEC.md#cからcytlus関数を呼ぶ)と[全40基準の実装・検証記録](../specs/c-export-functions/implementation-validation.md)を参照。別TUからの全16構成80実行・非復帰の原本/対照32実行と全体回帰を確認し、ローカルFEATURE_GO。要件は2026-11-03に利用者が承認し（説明に基づく。逐語レビューではない）、PR #41でmerge済み。設計・task・実装結果の人間承認とreleaseは保留。
*   **C互換struct**: トップレベルstructへの`#[repr(C)]`、固定幅整数・bool・入れ子`#[repr(C)]` structのfield、固定された名前、`extern "C"`と`#[export]`での値渡しを実装した。[利用手順](../../docs/LANGUAGE_SPEC.md#reprc構造体)と[実装検証](../specs/repr-c-structs/implementation-validation.md)を参照。16構成の往復・layout計測と標準検証を確認し、ローカルFEATURE_GO。正式承認・merge・releaseは保留。仕様は[委任](../specs/repr-c-structs/workflow-delegation.md)の下の仮決定。

### 🔧 Next / 次のステップ
*   各specの進行状況は `.kiro/steering/roadmap.md` と `.kiro/specs/*/spec.json` を参照
*   **v0.1**: C連携を仕上げてから最初のリリースを出す。範囲・順序・対象環境は[v0.1 リリース計画](roadmap.md#v01-リリース計画)を参照
*   **Phase 3**: C Interoperability (C相互運用)
    *   最初のspecは[extern-c-functions](../specs/extern-c-functions/brief.md)。PR #41でmerge済み
    *   `#[export]`は実装済み。`#[repr(C)]`は[repr-c-structs](../specs/repr-c-structs/brief.md)で実装済み（ローカルFEATURE_GO、正式承認は保留）
    *   モジュールシステム (`import`) は[module-imports](../specs/module-imports/brief.md)で実装済み（ローカルFEATURE_GO、正式承認は保留。[実装検証](../specs/module-imports/implementation-validation.md)）。到達可能性解析（reachability / 未使用宣言の除外）は[module-reachability](../specs/module-reachability/brief.md)で実装済み（ローカルFEATURE_GO、正式承認は保留。[実装検証](../specs/module-reachability/implementation-validation.md)）
    *   freestanding出力は[freestanding-profile](../specs/freestanding-profile/brief.md)で実装済み（`--freestanding`、`<stdint.h>`と`<stdbool.h>`だけのinclude、利用者定義の`cytlus_trap_handler`。ローカルFEATURE_GO、正式承認は保留。[利用手順](../../docs/LANGUAGE_SPEC.md#freestanding向けの出力)）。ビルドprofileのフラグは未着手
*   **Phase 4**: Safety & Ownership (安全性と所有権)
    *   move型は[move-types](../specs/move-types/requirements.md)の仮決定に基づき実装済み。`#[move]`と含有型の伝播、移動後使用のコンパイル時検査、借用、deferによる消費を扱う。[feature全体の検証](../specs/move-types/implementation-validation.md)はローカルGO、正式承認は保留。[利用手順](../../docs/LANGUAGE_SPEC.md#move型)。候補の比較は過去の[ownership-review.md](ownership-review.md)に残す
    *   defer / scope(exit) によるリソース管理（`defer`文は[defer-statements](../specs/defer-statements/brief.md)で実装済み。ローカルFEATURE_GO、正式承認は保留）。move値の登録時保護・逆順消費はmove-typesで実装・ローカル検証済み（正式承認は保留）
    *   関数引数の参照は[second-class-references](../specs/second-class-references/requirements.md)で実装済み（ローカルFEATURE_GO、正式承認は保留）。`&T`・`&mut T`を通常の関数間で渡せる。外部C関数の8整数型の参照引数も実装済み。[C側の契約と利用例](../../docs/LANGUAGE_SPEC.md#整数を参照で渡す)を参照。参照の保存・返却とexportの参照引数は対象外。外部Cへの整数参照は[全16要件の独立検証](../specs/extern-scalar-references/verification.md)でローカルFEATURE_GO。[利用手順](../../docs/LANGUAGE_SPEC.md#関数引数の参照)
    *   同梱の[標準OptionとResult](../../docs/LANGUAGE_SPEC.md#標準optionとresult)を`import std;`なしで利用できる（[std-prelude](../specs/std-prelude/requirements.md)）。`std`は予約module名で、ローカルの`std.cyt`は置けない。[仕様](../specs/standard-option-result/requirements.md)。正式承認は保留
    *   浮動小数点の値は`match`の対応表に書かず、ガードで[`std.approx_eq`](../../docs/STD.md#浮動小数点の近似比較)か`==`と比べる。浮動小数点リテラルのパターンは拒否する（[float-pattern-approx](../specs/float-pattern-approx/requirements.md)）。正式承認は保留
    *   配列の境界チェック (ランタイム)。固定長配列は[array-bounds-checks](../specs/array-bounds-checks/brief.md)で実装済み（ローカルFEATURE_GO、正式承認は保留。[実装検証](../specs/array-bounds-checks/implementation-validation.md)）。通常関数で固定長配列全体を借りる[読み取り専用スライス引数](../../docs/LANGUAGE_SPEC.md#読み取り専用スライス引数)も境界検査を含め実装済み。正式承認は保留。release時も検査は無効化しない（2026-12-05決定）
    *   move型は自動解放・解放漏れの検査を行わない。部分move、move型の配列、外部Cへのmove値渡しは未対応
*   **Phase 5**: Modern Syntax (モダン構文)
    *   単相Tagged Unionと限定的な式/文matchは2026-11-22にmainへ統合済み。一般のpatternは実装・ローカル検証済み。正式承認とreleaseは保留中
    *   [呼び出し中に使う無名関数](../../docs/LANGUAGE_SPEC.md#呼び出し中に使う無名関数)は作成時に外側の値をコピーし、通常の関数へ同期的に渡せる。全21要件のローカル検証を完了し、正式承認は保留中。[検証結果](../specs/nonescaping-closures/validation.md)
    *   整数の半開区間と固定長配列の for-each は [PR #84](https://github.com/shunniita/newlang_to_C/pull/84) でmainへ統合済み。[用例](../../docs/LANGUAGE_SPEC.md#範囲と固定長配列のfor-each)。利用者定義のイテレータによるfor-eachも[iterator-for](../specs/iterator-for/requirements.md)で実装済み（[用例](../../docs/LANGUAGE_SPEC.md#イテレータのfor-each)）
    *   整数の閉区間 `l..=r`、2要素以上のタプル値、分割宣言、分割代入は [PR #85](https://github.com/shunniita/newlang_to_C/pull/85)・[PR #86](https://github.com/shunniita/newlang_to_C/pull/86) でmainへ統合済み。各仕様の正式承認は保留。[検証記録](roadmap.md#phase-5-タプルと閉区間)
*   **Phase 6**: Advanced Features (高度な機能)
    *   型引数付きstruct/enumは単相化で実装済み。専用32構成の832観測は成功。[統合検証・審査状態](../specs/generic-named-types/verification/task-9.md)を参照。正式承認は保留。[利用方法と制限](../../docs/GENERIC_TYPES.md)
    *   汎用関数は単相化で実装済み。[利用例](../../docs/GENERIC_FUNCTIONS.md)と[統合検証](../specs/generic-functions/verification/task-9.md)を記録した。専用32構成の224観測は成功。PR #79・#83でmainへ統合済み。正式承認とreleaseは保留。利用者定義のトレイトと汎用関数の境界は[trait-bounds](../specs/trait-bounds/validation.md)で実装済み（ローカル技術検証GO、正式承認は保留）。型の `impl` とメソッド呼び出し、組み込み境界（`Copy`・`Eq`・`Ord`・算術境界・`Float`）は実装済み。[トレイトとメソッドの利用方法](../../docs/TRAITS.md)
    *   コンパイル時関数評価の初版をローカルで検証した。整数・真偽値の `const fn` を名前付き定数と固定長配列の長さに使い、同じ関数を実行時にも呼べる。[利用例](../../docs/LANGUAGE_SPEC.md#名前付き定数とコンパイル時関数)・[17要件の検証結果](../specs/compile-time-functions/verification.md#42-初版の統合検証)。正式承認と公開は保留中。
    *   標準ライブラリ: 同梱の `std`（[利用ガイド](../../docs/STD.md)）と `bytes` は実装済み。用途特化tier（`contest` など）は未着手
