# Requirements Document

## Project Description (Input)

組み込みやCの保守を行うCyan開発者は、識別子や固定のメッセージのような不変のテキストを扱いたい。
現在の字句解析は文字列リテラルを生成せず、文字列の型も演算もないため、テキストを値として書けない。
不変の文字列型`str`と文字列リテラルを導入し、長さ・byteの読み出し・等値比較を提供する。

## Introduction

Cyanを使う開発者が、固定のテキストを値として受け渡し、その長さ・byte・一致を調べられるようにする。
所有権とallocatorはPhase 4まで存在しないため、値はすべてリテラルに由来する不変のテキストとする。

## Boundary Context

- 対象: 文字列リテラル、型`str`、`str`値の受け渡し（変数・代入・実引数・戻り値・field・配列要素）、長さ、byteの読み出し、等値比較。
- 対象外: 連結・部分文字列・byteや長さの変更・ヒープ確保・所有する文字列型、Unicodeの文字単位の操作、出力、文字リテラル、順序比較、`str`と他の型の変換、文字列補間。
- byte列との境界: `str`はUTF-8であることを保証する不変のテキストとする。任意のbyte列は既存の`[u8; N]`で扱い、`str`との変換は提供しない。
- 隣接契約: 型検査、数値、可変性、評価順序、名前安全化の既存規則を変更しない。配列の境界チェックはPhase 4に残す。対象C処理系が受理する文字列リテラル長の上限は、配列長と同じく将来の`target-array-length-limits`で扱う。
- 状態: 2026-10-29の利用者回答で範囲を仮決定。承認は後回し（`workflow-delegation.md`）。

## Requirements

### Requirement 1: 文字列リテラル

**Objective:** As a Cyan開発者, I want 文字列リテラルを書くこと, so that 固定のテキストを値として扱える。

#### Acceptance Criteria
1. When 二重引用符で囲まれた文字列リテラルが式の位置に書かれる, the Cyan compiler shall その式を`str`型の値として受理する。
2. The Cyan compiler shall リテラルの値を、引用符の間に書かれた文字のUTF-8表現を順に並べたbyte列とする。
3. The Cyan compiler shall エスケープ`\n`、`\r`、`\t`、`\\`、`\"`、`\0`を、それぞれ改行、復帰、水平タブ、逆斜線、二重引用符、値0のbyteとして受理する。
4. If リテラルに上の6種以外のエスケープが書かれる, the Cyan compiler shall そのエスケープの位置に診断を出し、C出力を拒否する。
5. If リテラルが閉じの二重引用符より前に改行または入力の終端に達する, the Cyan compiler shall リテラルの開始位置に「閉じられていない文字列リテラル」の診断を出し、C出力を拒否する。
6. The Cyan compiler shall 空のリテラルと値0のbyteを含むリテラルを受理し、値0のbyteも長さに数える。

### Requirement 2: 型`str`と値の受け渡し

**Objective:** As a Cyan開発者, I want テキストを変数・関数・struct・配列で受け渡すこと, so that 既存の型と同じ書き方でテキストを扱える。

#### Acceptance Criteria
1. The Cyan compiler shall `let`、仮引数、戻り値、structのfieldの型注釈と配列の要素型に`str`を受理する。
2. When 型注釈のない`let`の初期値が`str`型である, the Cyan compiler shall その変数を`str`型とする。
3. When `str`値を変数の初期値・代入・実引数・戻り値・field・配列要素に使う, the Cyan compiler shall 渡した値と同じbyte列を持つ値として扱う。
4. When `let mut`で宣言した`str`型の変数へ別の`str`値を代入する, the Cyan compiler shall 以後その変数の値を代入した値とし、不変の束縛への代入は既存の可変性規則で拒否する。
5. If 関数・struct・仮引数・局所変数の宣言名に`str`が書かれる, the Cyan compiler shall 予約された型名として宣言位置に診断を出す。fieldの名前は`Unit`と同じく予約しない。
6. If `str`値が他の型を要求する位置に書かれる、または他の型の値が`str`を要求する位置に書かれる, the Cyan compiler shall 既存の型不一致の診断で拒否し、暗黙変換も`as`による変換も行わない。

### Requirement 3: 長さとbyteの読み出し

**Objective:** As a Cyan開発者, I want テキストの長さと各byteを読むこと, so that テキストの内容を検査できる。

#### Acceptance Criteria
1. When `str`型の式`s`に対して`s.len`を書く, the Cyan compiler shall `s`のbyte数を`i64`型の値として返す。
2. When `str`型の式`s`と整数型の式`i`に対して`s[i]`を書く, the Cyan compiler shall 先頭を0番目として`i`番目のbyteを`u8`型の値として返す。
3. If 実行時に`s[i]`の添字が0未満または`s.len`以上である, the Cyan compiler shall 生成プログラムを既存の整数trapと同じ停止経路で停止させ、byteを読まない。
4. If `str`へ`len`以外のmemberアクセスを書くか、整数型でない添字を書く, the Cyan compiler shall その位置に診断を出す。
5. If `str`のbyteまたは長さを代入先に書く, the Cyan compiler shall 代入先の位置に診断を出し、C出力を拒否する。
6. The Cyan compiler shall `s[i]`を、`s`を表す式、添字、範囲の検査、読み出しの順に評価し、各部分式を既存の規則どおり左から各1回評価する。

### Requirement 4: 等値比較

**Objective:** As a Cyan開発者, I want 2つのテキストの一致を調べること, so that 期待するテキストかを判定できる。

#### Acceptance Criteria
1. When `str`型の2つの値を`==`で比較する, the Cyan compiler shall 長さとすべてのbyteが等しい場合にtrue、それ以外の場合にfalseを返す。
2. When `str`型の2つの値を`!=`で比較する, the Cyan compiler shall `==`の結果の否定を返す。
3. If `str`が`<`、`<=`、`>`、`>=`、算術・shift・bit・論理演算子、単項演算子のオペランドに書かれる, the Cyan compiler shall 既存の「演算子がその型を受け付けない」診断で拒否する。
4. The Cyan compiler shall 比較の左右のオペランドを既存の規則どおり左から各1回評価する。

### Requirement 5: 生成Cと検証

**Objective:** As a Cyan開発者, I want 文字列を使うプログラムを任意の標準Cコンパイラで同じ結果にすること, so that 移植性を保ったままテキストを扱える。

#### Acceptance Criteria
1. The Cyan compiler shall `str`を使うプログラムのC出力を、C99以降の標準Cとして、処理系の`char`の符号の有無や規格版の違いで値が変わらない形で生成する。
2. The Cyan compiler shall `str`を使わないプログラムのC出力を変更しない。
3. The Cyan compiler shall 文字列のためにコンパイラが導入する識別子を、既存の名前安全化の規則に従ってユーザーの名前やCの予約名と衝突させない。
4. The Cyan compiler shall 既存の標準検証と、文字列の値・停止・評価順序の実行検証をgcc/clangの両方、C99/C11/C17/C23、`-O0`/`-O2`で成功させる。
