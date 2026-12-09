# Requirements Document

## Project Description (Input)
Cyanコンパイラに型の内部表現と意味解析フェーズを導入する。

**誰が困っているか**

- **Cyanを書く開発者**: 誤りがCコンパイラまで届いてから、生成されたCコードの行番号で
  エラーを受け取る。未定義変数や引数個数の誤りがCyanの段階で検出されない。
  さらに、一部の誤りはCコンパイラも検出できず、意図と異なる動作になる。
- **コンパイラ実装者**: 配列引数・Option/Result・境界チェック・ジェネリクスはいずれも
  型情報を前提とするが、現在のASTは型を文字列で持つため積み上げられない。

**現状（すべて実測で確認済み）**

型の内部表現が存在しない:

- ASTの型はすべて `String`（`FunctionDef.return_type`, `Parameter.param_type`,
  `Statement::Let.value_type`, `StructField.field_type`）。
- `codegen.rs` が `"[i32; 3]"` という文字列を再パースして要素型とサイズに分解している。
- steering `tech.md` は Lexer → Parser → **Semantic Analyzer** → CodeGen の4段構成を
  宣言しているが、意味解析パスは存在しない。

意味解析の不在に起因する誤り（いずれもCyanは診断を出さない）:

- 未定義変数が素通りする。`return undefined_var;` がそのままCに出る。
- 引数個数の不一致が素通りする。2引数関数に `add(1, 2, 3)` と書いてもCに出る。
- 型注釈のない配列 `let arr = [1, 2, 3];` が `i32 arr = { 1, 2, 3 };` という
  不正なCになる。型注釈がない場合に一律 `i32` へフォールバックしているため。
- if を値として使うと `i32 x = /* if ((1 > 0)) ... */;` という不正なCになる。
- Cの予約語をCyanの識別子に使うと不正なCになる。`fn double(...)` は
  `i32 double(i32 n);` を出力し、gcc 15 で `two or more data types in declaration specifiers`。
- `f32` 文脈の浮動小数リテラルに `f` サフィックスが付かず、double から float への
  暗黙変換になる。

構文として書けない:

- 配列型の引数 `fn sum(arr: [i32; 3], n: i32)` がパースできない。
  パラメータの型をトークン1個の字面として読んでいるため。
- `let mut z = 30;` がパースできない。`mut` トークンは予約済みだがパーサが未対応。

**何を変えるか**

- 型の内部表現（整数幅・浮動小数・bool・unit・配列・構造体名）を導入し、
  Cの宣言子の非対称性（配列は名前の後ろに添字が付く）を1箇所に閉じ込める。
- 型注釈を読む入口を1つにまとめ、let の注釈・パラメータ・構造体フィールド・戻り値の
  4箇所すべてがそれを使う。これにより配列型の引数が書けるようになる。
- 意味解析フェーズを新設し、未定義変数・未定義関数・引数個数の不一致・
  未知の構造体やフィールド・型の不一致を、位置付きの診断として報告する。
- 型注釈のない `let` の型を初期化式から推論する（一律 `i32` のフォールバックを廃止）。
- 値としてのif式を、不正なCを出力する代わりに明示的な診断で拒否する
  （if式の値としてのサポート自体は本仕様の対象外）。
- `let mut` を受け付けて可変性を記録し、非 mut 変数への代入を診断として拒否する。
  非 mut な変数の宣言にはCの `const` を付与する。これに伴い、非 mut 変数へ代入している
  既存のE2Eケースと examples を `let mut` へ移行する。
- Cの予約語と衝突する識別子を診断として拒否する。

**前提**

診断の値表現・位置情報・表示・回復処理は `structured-error-reporting` が提供済みであり、
本仕様はその診断機構に載る。診断の書式や `Span` の形は本仕様では変更しない。

## Introduction

Cyanコンパイラは型注釈をトークン1個の字面として読み、意味解析フェーズを持たない。
そのため型注釈を書ける場所が位置ごとに食い違い、未定義の名前、引数個数の不一致、
構造体リテラルの不整合がいずれも診断されないままCへ流れる。一部は生成されたCが
コンパイルエラーになり、一部は暗黙のゼロ埋めなどで意図と異なる動作になる。

本仕様は型注釈を受理する規則を4つの位置で揃え、名前とシグネチャを解決する
検査を設け、解決できない入力を位置付きの診断として拒否する。
型の整合判定と推論は扱わず、名前が指す先と宣言の一意性、および呼び出しの引数個数に限る。

上の `Project Description (Input)` は着手時点の原案であり、規範ではない。
原案が挙げていた型推論、可変性、配列引数の意味、Cターゲット忠実性は
`.kiro/steering/roadmap.md` の分割に従って後続の4specへ移した。
本仕様の範囲は次の `Boundary Context` と `Requirements` が正本である。

## Boundary Context

- **In scope**: 型注釈を受理する規則の統一、スコープと名前解決、構造体の型と
  フィールドの解決、宣言の一意性、関数呼び出しの引数個数、未対応構文の明示的な拒否
- **Out of scope**:
  - 型の整合判定、型推論、値としてのif式の拒否 → `core-type-checking-and-inference`
  - 非Unit関数のreturn欠落と全経路解析 → `core-type-checking-and-inference`
  - 束縛の可変性、`let mut`、再代入の可否 → `binding-mutability-and-assignment`
  - 固定長配列引数の意味とCでのポインタ変換 → `array-parameter-semantics`
  - Cの予約語との衝突、`f32` リテラルのC表現 → `c-target-fidelity`
  - if式を値として使えるようにすること自体（本仕様と上記4specのいずれも対象外）
  - 値を返さない関数のための引数なし `return;` の構文（現在は構文解析が受理しない。
    本仕様は `Unit` を戻り値型として解釈する規則だけを定める）
  - 参照や間接参照を導入して再帰的な構造体を表現できるようにすること
- **Adjacent expectations**:
  - 診断の値表現、位置情報、表示、回復処理は `structured-error-reporting` が
    提供済みのものに載る。診断の書式と位置の単位は本仕様では変更しない。
  - `numeric-literal-and-terminal-fidelity` が定めた整数リテラルの受理と拒否は
    同じ判定のまま維持する。整数リテラルへ解決済みの型を与える変更は
    `core-type-checking-and-inference` が引き継ぐ。
  - メンバアクセスのフィールド検査は、型注釈または構造体リテラルの初期値から
    構造体型が決まる場合を対象とする。一般の型推論に依存する場合の検査は
    `core-type-checking-and-inference` が広げる。
  - コミット `e35777d` の時点で受理されていたソースの生成Cを変えないことは本仕様の
    一般方針である。ただし任意のソースを網羅して検証することはできないため、
    文字単位互換の検証可能なoracleはリポジトリに含まれるE2Eテスト入力に限る。
  - 本仕様が「拒否しない」と定める入力は、本仕様が扱う理由では拒否されないという
    意味に限る。型の不整合など後続specが扱う理由での拒否は妨げない。
  - 本仕様が「生成する」と定める出力は、本仕様が定める診断が1件も無い場合の
    出力である。診断がある場合はいずれもCコードを出力しない。
  - `examples/array_test.cyan` は配列でない仮引数を添字アクセスしており、
    現時点で生成Cがコンパイルできない。これは名前解決ではなく型の誤りなので
    本仕様では検出せず、`core-type-checking-and-inference` または
    `array-parameter-semantics` が扱う。

## Requirements

### Requirement 1: 型注釈を受理する規則の統一
**Objective:** As a Cyanを書く開発者, I want 型注釈の書ける場所と書き方が位置によって変わらないこと, so that ある位置で書けた型を別の位置でも同じように書ける

#### Acceptance Criteria
1. When 変数宣言の型注釈、関数パラメータの型、構造体フィールドの型、関数の戻り値型のいずれかに整数型（`i8`、`i16`、`i32`、`i64`、`u8`、`u16`、`u32`、`u64`）、浮動小数型（`f32`、`f64`）、`bool`、または定義済み構造体名を書くとき, the Cyan Compiler shall 4つの位置すべてで同じ集合の型名を型として解釈する
2. When 変数宣言の型注釈または構造体フィールドの型に固定長配列型を書き、かつ他に診断が無いとき, the Cyan Compiler shall 要素型と要素数を保ったCの配列宣言を生成する
3. When 固定長配列型の要素型に整数型、浮動小数型、`bool`、定義済み構造体名、または別の固定長配列型を書き、かつ他に診断が無いとき, the Cyan Compiler shall その要素型を保った宣言を生成する
4. When 入れ子の固定長配列型を書き、かつ他に診断が無いとき, the Cyan Compiler shall 外側の要素数から内側の要素数へ向かう順に添字を並べたCの多次元配列宣言を生成する
5. When 関数の戻り値型に `Unit` を書くとき, the Cyan Compiler shall それを値を返さない型として解釈する
6. When 関数定義が戻り値型の指定を省略するとき, the Cyan Compiler shall その関数の戻り値型を `Unit` として解釈する
7. If 変数宣言の型注釈、関数パラメータの型、または構造体フィールドの型に `Unit` を書くとき, then the Cyan Compiler shall 値を持たない型をその位置に置けないことを示す診断を報告し、Cコードを出力しない
8. If 構造体名、関数名、仮引数名、または変数宣言の名前に `Unit` を使うとき, then the Cyan Compiler shall `Unit` が型名として予約されていることを示す診断を報告し、Cコードを出力しない
9. If 型注釈が現れるいずれかの位置に `void` を書くとき, then the Cyan Compiler shall `void` がCyanの型名ではないことを示す診断を報告し、Cコードを出力しない
10. If 型注釈が現れる位置に型として解釈できない字句が現れるとき, then the Cyan Compiler shall その位置を示す診断を報告し、Cコードを出力しない
11. If 固定長配列型の要素数に `0` を書くとき, then the Cyan Compiler shall 要素数が0の配列を宣言できないことを示す診断を報告し、Cコードを出力しない
12. If 固定長配列型の要素型が `Unit` であるとき、または入れ子の固定長配列型のいずれかの段の要素型が `Unit` であるとき, then the Cyan Compiler shall 値を持たない型を配列の要素にできないことを示す診断を報告し、Cコードを出力しない
13. When 戻り値型が `Unit` と解釈される関数のCコードを生成し、かつ他に診断が無いとき, the Cyan Compiler shall 戻り値型を明示したか省略したかによらず、同じCの `void` 戻り値を生成する

### Requirement 2: スコープと名前解決
**Objective:** As a Cyanを書く開発者, I want 名前の誤りをCyanの段階で位置付きで知ること, so that Cコンパイラの行番号から原因を逆算しなくて済む

#### Acceptance Criteria
1. If 宣言されていない変数名を式の中で参照するとき, then the Cyan Compiler shall その参照位置を示す診断を報告し、Cコードを出力しない
2. If 定義されていない関数名を呼び出すとき, then the Cyan Compiler shall その呼び出し位置を示す診断を報告し、Cコードを出力しない
3. When 関数をその定義位置より前で呼び出すとき, the Cyan Compiler shall 定義位置と呼び出し位置の前後関係を理由にその呼び出しを拒否しない
4. If 変数宣言の初期値の中でその宣言自身の名前を参照するとき, then the Cyan Compiler shall 外側にある同じ名前の宣言へ解決せず、初期化前の使用であることを示す診断を報告し、Cコードを出力しない
5. If 変数名を参照する位置より前に、その名前の宣言がいずれの有効なスコープにも現れていないとき, then the Cyan Compiler shall 未定義の参照として診断を報告する
6. When 関数本体で仮引数名を参照するとき, the Cyan Compiler shall 未定義の参照としてその参照を拒否しない
7. If 同一スコープで既に宣言されている変数名を再び宣言するとき, then the Cyan Compiler shall 再宣言の位置を示す診断を報告する
8. If 関数直下のブロックで仮引数と同じ名前の変数を宣言するとき, then the Cyan Compiler shall 仮引数と関数直下のブロックを同一スコープとして扱い、再宣言の位置を示す診断を報告する
9. When 関数直下より内側のブロックスコープで外側と同じ変数名を宣言するとき, the Cyan Compiler shall 外側に同じ名前があることを理由にその宣言を拒否せず、参照位置より前にある同名の宣言のうち最も内側のものへその参照を解決する
10. When ブロックスコープを抜けた後の位置からそのスコープ内で宣言された変数名を参照するとき, the Cyan Compiler shall 未定義の参照として診断を報告する
11. If 定義済みの構造体名と同じ名前で関数、仮引数、または変数を宣言するとき, then the Cyan Compiler shall その宣言位置を示す診断を報告し、Cコードを出力しない

### Requirement 3: 構造体の型とフィールドの解決
**Objective:** As a Cyanを書く開発者, I want 構造体リテラルとフィールドアクセスの誤りを診断として受け取ること, so that 暗黙にゼロ埋めされた値や重複したメンバが実行時まで残らない

#### Acceptance Criteria
1. If 定義されていない構造体名で構造体リテラルを書くとき, then the Cyan Compiler shall その位置を示す診断を報告し、Cコードを出力しない
2. If 型注釈に定義されていない構造体名を書くとき, then the Cyan Compiler shall その位置を示す診断を報告し、Cコードを出力しない
3. When 構造体をその定義位置より前で型注釈または構造体リテラルとして参照するとき, the Cyan Compiler shall 定義位置と参照位置の前後関係を理由にその参照を拒否しない
4. If 構造体が自分自身を、直接、他の構造体を経由して、または固定長配列の要素として、値の形で含むとき, then the Cyan Compiler shall 大きさが定まらない構造体であることを示す診断を報告し、Cコードを出力しない
5. If 構造体定義の中で同じフィールド名を複数回宣言するとき, then the Cyan Compiler shall 重複したフィールド宣言の位置を示す診断を報告し、Cコードを出力しない
6. If 構造体リテラルに宣言されていないフィールド名を書くとき, then the Cyan Compiler shall そのフィールドの位置を示す診断を報告する
7. If 構造体リテラルで宣言済みフィールドの一部が指定されていないとき, then the Cyan Compiler shall 欠けているフィールドが分かる診断を報告する
8. If 構造体リテラルで同じフィールド名を複数回指定するとき, then the Cyan Compiler shall 重複した指定の位置を示す診断を報告する
9. If 構造体型が確定している式に対し、その構造体に宣言されていないフィールド名でメンバアクセスするとき, then the Cyan Compiler shall そのアクセス位置を示す診断を報告する
10. If 同じ名前の構造体を複数回定義するとき, then the Cyan Compiler shall 重複定義の位置を示す診断を報告する
11. When 宣言されたすべてのフィールドをちょうど1回ずつ指定した構造体リテラルを書き、かつ他に診断が無いとき, the Cyan Compiler shall フィールドの指定を理由にそれを拒否せず、従来と同じCの複合リテラルを生成する
12. When 構造体が他の構造体を値として含み、かつ他に診断が無いとき, the Cyan Compiler shall 含まれる側の構造体定義が先に現れるCコードを生成し、前後関係が一意に定まらない構造体どうしはソース出現順で出力する

### Requirement 4: 宣言の一意性と呼び出しの引数個数
**Objective:** As a Cyanを書く開発者, I want 引数個数と宣言の重複の誤りをCyanの段階で知ること, so that Cコンパイラの二次エラーを読まずに原因へ到達できる

#### Acceptance Criteria
1. If 関数呼び出しの実引数の個数が定義された仮引数の個数と異なるとき, then the Cyan Compiler shall その呼び出し位置を示す診断を報告し、Cコードを出力しない
2. When 実引数の個数が仮引数の個数と一致するとき, the Cyan Compiler shall 引数の個数を理由にその呼び出しを拒否しない
3. If 同じ名前の関数を複数回定義するとき, then the Cyan Compiler shall 重複定義の位置を示す診断を報告し、Cコードを出力しない
4. If 同じ関数の仮引数に同じ名前を複数回使うとき, then the Cyan Compiler shall 重複した仮引数の位置を示す診断を報告し、Cコードを出力しない

### Requirement 5: 未対応構文の明示的な拒否
**Objective:** As a Cyanを書く開発者, I want 未実装の機能が不正なCではなく明示的な診断で拒否されること, so that 生成されたCのエラーから未対応であることを推測しなくて済む

#### Acceptance Criteria
1. If 関数パラメータの型が要素型と要素数をそろえた固定長配列型として解釈できるとき, then the Cyan Compiler shall その型を構文の誤りとして扱わず、配列パラメータが未対応であることを示す診断を報告し、Cコードを出力しない
2. If 関数の戻り値型が要素型と要素数をそろえた固定長配列型として解釈できるとき, then the Cyan Compiler shall その型を構文の誤りとして扱わず、配列の戻り値が未対応であることを示す診断を報告し、Cコードを出力しない
3. If 型注釈のない変数宣言の初期値が配列リテラルであるとき, then the Cyan Compiler shall 配列には型注釈が必要であることを示す診断を報告し、Cコードを出力しない
4. When 型注釈のない変数宣言の初期値が配列リテラル以外であり、かつ他に診断が無いとき, the Cyan Compiler shall 型注釈が無いことを理由にその宣言を拒否せず、従来と同じ推定結果でCコードを生成する
5. When 未対応の機能を理由に拒否するとき, the Cyan Compiler shall 対象の機能を指す語と、それが未対応である旨の両方を診断の文面に含める

### Requirement 6: 既存の受理・拒否・診断契約の維持
**Objective:** As a Cyanコンパイラを利用する開発者, I want 型注釈の統一と名前解決の追加が既存の結果を変えないこと, so that 対象外のソースを同じ結果でコンパイルできる

#### Acceptance Criteria
1. When リポジトリに含まれる既存のE2Eテスト入力のCyanソースをコンパイルするとき, the Cyan Compiler shall それらすべてを診断なしに受理し、コミット `e35777d` 時点と文字単位で一致するCコードを生成する
2. When 整数リテラルを含むソースをコンパイルするとき, the Cyan Compiler shall `numeric-literal-and-terminal-fidelity` が定めた受理と拒否を変えない
3. If 本仕様が定める検査が診断を1件以上報告するとき, then the Cyan Compiler shall 標準出力を空に保ち、標準エラー出力へ位置付き診断を表示し、0以外の終了コードで終了する
4. When 本仕様が定める検査が診断を報告するとき, the Cyan Compiler shall 既存の5行構成とソース出現順を維持する
5. When 構造体リテラルに宣言されていないフィールドと宣言済みフィールドの欠落が同時にあるとき, the Cyan Compiler shall 未知のフィールドと欠落のそれぞれに対して診断を報告する
6. If ある名前を解決できなかったとき, then the Cyan Compiler shall その名前の位置に診断を1件だけ報告し、その名前が解決できたとしても残る誤りを除いて、その名前を含む上位の式や文への診断を追加しない
7. If ソースに構文の誤りがあるとき, then the Cyan Compiler shall 名前やシグネチャの解決に由来する診断を追加しない
8. When 構文の誤りが無く、本仕様が定める検査と `numeric-literal-and-terminal-fidelity` が定める検査がそれぞれ独立した診断を報告するとき, the Cyan Compiler shall 一方の診断があることを理由に他方の検査を省略せず、両方の診断を報告する
