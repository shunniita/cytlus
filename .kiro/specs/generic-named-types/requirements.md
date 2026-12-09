# Requirements Document

## Introduction

型引数を持つstructとenumを宣言し、payloadやfieldの型が異なる値を同じ宣言から作れるようにする。`enum Maybe<T> { None, Some(T) }`と`struct Pair<A, B> { first: A, second: B }`が代表例である。型の位置には`Maybe<i32>`、構築には`Maybe::<i32>::Some(1)`と`Pair::<i32, bool> { first: 1, second: true }`と書く。

本書は工程進行の委任に基づくagentの仮決定であり、正式human承認は保留する。「template」は型仮引数を持つstruct/enum宣言、「具体化」はtemplateのすべての型仮引数へ具体的な型を指定して得る型を指す。型引数を省略した推論は提供しない。

## Boundary Context

- In scope: struct/enumの型仮引数、明示的な型引数、module、具体化の型同一性、既存の構築・match・copy/move・参照・defer・標準C出力との統合。
- Out of scope: 汎用関数、trait/bounds、const generics、既定型引数、特殊化、型alias、組込Option/Result、`?`、generic型のC ABI公開、参照保存、heapと自動解放。
- Adjacent expectations: 既存の値渡し・配列・可変性・包含循環・公開型可視性・評価順序を維持する。型引数のないprogramの生成Cと診断を維持する。構築とmatchの一般的な規則はtagged-unions、所有規則はmove-typesとsecond-class-referencesに従う。
- 明示変換`as`は既存の整数型間に限る。このfeatureでは名前付き型への変換や、変換先の型引数表記を追加しない。変換先は参照・配列の内側も既存の型文法で読み、変換後に続く比較と既存の拒否診断を維持する。

## Requirements

### Requirement 1: 型仮引数を持つ宣言

Objective: 型だけが異なるstruct/enumを一度の宣言で記述したい。

#### Acceptance Criteria

1. When トップレベルに`struct Name<T, U> { ... }`または`enum Name<T, U> { ... }`を宣言する, the Cytlus compiler shall 1個以上の名前付き型仮引数を宣言順に受理し、field/payloadの型に使えるようにする。既存の`pub`とenum/structの`#[move]`を同じ位置に使える。
2. When template内の型を記述する, the Cytlus compiler shall 型仮引数をその宣言のfield/payload型と入れ子の型引数・固定長配列要素型で解決する。型仮引数は宣言の外や値の位置では型や値を宣言しない。
3. If 型仮引数名が重複する、空の`<>`を使う、または型名として既存規則で禁止された名前を使う, the Cytlus compiler shall 該当位置を診断し、Cを出力しない。型仮引数の末尾commaは受理しない。
4. When 型仮引数名が宣言moduleの型名と同じである, the Cytlus compiler shall templateの型式内では型仮引数を優先して解決する。型仮引数に自己templateと同名の名前を指定した場合は宣言を診断する。
5. If template名が同じmoduleの既存宣言と衝突する, the Cytlus compiler shall 型仮引数の個数にかかわらず既存のトップレベル名衝突規則で拒否する。型引数の個数によるoverloadは提供しない。

### Requirement 2: 明示的な型引数と型同一性

Objective: 型引数の違いを取り違えず、複数の具体化を同じprogramで使いたい。

#### Acceptance Criteria

1. When 型の位置に`Name<A, B>`を記述する, the Cytlus compiler shall templateと宣言順の型引数を解決する。型引数には既存の具体的な値型、別の具体化、template内の型仮引数を使える。この型引数構文を既存の`as`変換先には追加しない。
2. When 同じtemplate宣言へ同じ具体型引数列を指定する, the Cytlus compiler shall 使用位置やimport経路にかかわらず同じ型として扱う。別のtemplate宣言または異なる型引数列の具体化は別の型とし、暗黙変換しない。
3. When `Pair<i32, bool>`と`Pair<bool, i32>`を使用する, the Cytlus compiler shall 型引数の順序を区別し、宣言順にfield/payloadの型を置換する。使われない型仮引数も型同一性の一部とする。
4. When `Holder<Holder<i32>>`や`Pair<[i32; 2], Maybe<bool>>`のような有限の入れ子を記述する, the Cytlus compiler shall 内側の型を含めて解決する。型引数の閉じとして連続する`>>`を空白なしで受理し、既存の式の右shiftの意味を変更しない。
5. If templateに型引数を省略する、型引数の個数が違う、非generic型へ型引数を付ける、未定義型を指定する、または型引数の末尾commaを使う, the Cytlus compiler shall 該当位置を診断し、Cを出力しない。期待型やpayloadから型引数を推論しない。
6. When 具体化をlocal・通常関数の値仮引数/戻り値・struct field・enum payload・固定長配列の要素に使う, the Cytlus compiler shall 具体化後の型に既存の位置制約と型検査を適用する。

### Requirement 3: 構築とmatch

Objective: 具体化した型を既存のstruct/enumと同じように構築して取り出したい。

#### Acceptance Criteria

1. When `Name::<A, B> { field: value, ... }`または`Name::<A, B>::Variant(...)`を記述する, the Cytlus compiler shall 明示した具体化を構築する。非generic型の従来の構築構文も維持する。
2. If 式の構築に`Name<A>::Variant(...)`や`Name<A> { ... }`という型位置と同じ表記を使う, the Cytlus compiler shall 構築として受理しない。型引数を持つ構築には`::<...>`を要求し、既存の比較式や関数呼び出しを再解釈しない。
3. When 具体化したstruct/enumを構築する, the Cytlus compiler shall field名またはvariant名、値の個数と型を具体化後の宣言に照合する。整数literalの文脈による型決定とfield/payloadの左から右への一回評価を維持する。
4. When `match (subject) { Maybe::Some(value) => ..., Maybe::None() => ... }`の対象が`Maybe<i32>`である, the Cytlus compiler shall patternのtemplate宣言を対象の具体化と照合し、`value`を`i32`として扱う。patternには型引数を記述せず、既存の`_`・網羅性・重複・式/文armの規則を適用する。
5. If patternが別のtemplate宣言を指定する、型引数を記述する、または具体化後のpayload型に合わない操作をarmで行う, the Cytlus compiler shall 該当patternまたは操作を診断し、Cを出力しない。
6. When 異なる型引数の具体化を同じprogramで構築・field参照・match・入れ子・関数間の受渡しに使う, the Cytlus compiler shall それぞれの具体型と値を区別し、別の具体化の値やpayloadを参照しない。

### Requirement 4: moduleと公開型

Objective: 宣言側と利用側の名前を混同せず、module間でgeneric型を利用したい。

#### Acceptance Criteria

1. When 公開templateをimportしたmoduleから型位置の`module.Name<A>`または構築の`module.Name::<A>`で使用する, the Cytlus compiler shall 既存のimport・`pub`規則で宣言を解決する。非公開templateの外部使用は拒否する。
2. When template内に型仮引数以外の型名を書く, the Cytlus compiler shall templateの宣言moduleで解決する。使用側で渡した型引数の名前は使用側のmoduleで解決し、同じ綴りの別型を混同しない。
3. When 既存の公開signatureに具体化を使用する, the Cytlus compiler shall 型引数を再帰的に調べ、private型を公開signatureへ漏らす使用を既存の公開型規則に従って拒否する。実際のfield/payloadに使われない型引数も含める。
4. When 公開templateのfield/payload型に別の名前付き型を記述する, the Cytlus compiler shall 既存の公開型可視性の検査を適用する。型仮引数そのものをprivate型と扱わない。
5. When 非root moduleのtemplateまたは具体化が未使用である, the Cytlus compiler shall 既存の到達可能性規則に従って未使用のC定義を除く。保持される関数や型から必要になる具体化・field/payloadの型は出力し、rootの保持規則も維持する。

### Requirement 5: 所有・参照・deferと位置制約

Objective: 型引数を使っても既存の安全性と所有の規則を保ちたい。

#### Acceptance Criteria

1. When templateが`#[move]`を持つ、または具体化したfield/payloadがmove型を含む, the Cytlus compiler shall その具体化をmove型として扱う。明示move指定がなく全field/payloadがcopy型ならcopy型として扱い、同じtemplateのcopy具体化とmove具体化を同時に使用できる。
2. When move型の具体化を値渡し・代入・所有match・returnで消費する, the Cytlus compiler shall 既存の全体moveと再使用拒否を適用する。部分move・暗黙コピー・自動解放は提供しない。
3. When 通常関数の仮引数を`&Name<A>`または`&mut Name<A>`にする, the Cytlus compiler shall 既存の場所・権限・重複・moveとの競合検査を具体型へ適用する。観察matchはcopy payloadだけを束縛し、move payloadは`_`に限る。
4. When 具体化した値をdeferで観察または消費する, the Cytlus compiler shall 登録時の保護・逆順の実行・消費後状態・returnとの競合を既存のdefer/move規則に従って検査する。
5. If 型引数の置換によってUnitや参照がfield/payloadに現れる、またはmove型を含む固定長配列が現れる, the Cytlus compiler shall 型引数経由でも既存の禁止を適用して診断し、Cを出力しない。直接の参照型引数とUnit型引数も初版では拒否する。
6. When copy型の具体化を固定長配列の要素にする, the Cytlus compiler shall 値コピー・独立性・境界検査を既存の配列規則に従って適用する。

### Requirement 6: 宣言の検査と再帰的な型

Objective: 使用前の誤りを見つけ、型の展開が終わらないprogramも診断で止めたい。

#### Acceptance Criteria

1. When 未使用のtemplateを含むprogramを検査する, the Cytlus compiler shall 型仮引数の宣言、固定の型名と可視性、型引数の個数、field/variantの重複、型仮引数に依存しない不正な型位置を検査する。未使用だからといってこれらの誤りを無視しない。
2. When templateを具体化する, the Cytlus compiler shall 型仮引数に依存するcopy/move・配列・位置制約を具体型に対して検査する。未具体化のtemplateについて、任意の型引数がすべて合法になる保証は要求しない。
3. If field/payloadの値としての包含が直接・間接に循環する, the Cytlus compiler shall struct・enum・配列・具体化をまたいで診断し、Cを出力しない。payloadなしvariantも併せ持つ循環型を例外にしない。
4. If `struct Grow<T> { value: Grow<[T; 1]> }`のようにfield/payloadの型を得るため型引数が変化し続け、必要な具体型の集合が有限に定まらない, the Cytlus compiler shall 有限の診断で拒否し、panic・stack overflow・無期限の展開へ至らない。使用側に書いた有限の`Holder<Holder<i32>>`や、未使用の型仮引数を持つ型を介して有限の具体型へ収束する定義は、この理由で拒否しない。
5. When 不正な型引数や具体化を診断する, the Cytlus compiler shall 使用位置と不正な型名・個数・禁止位置を識別できる既存形式の診断を出す。同じ誤りから未定義型等の派生診断を不必要に重ねず、独立した後続宣言の検査を継続する。

### Requirement 7: C境界と標準Cへの変換

Objective: 実体化した値を既存の標準C出力で動かし、未定義のABIを公開しないようにしたい。

#### Acceptance Criteria

1. When 合法な具体化を含むprogramをコンパイルする, the Cytlus compiler shall 型引数を具体型へ置換した標準C99以降を出力する。VM・GC・関数pointerによるgeneric dispatch・新しいruntime libraryを要求しない。
2. When 同名のtemplate・型引数・localが複数moduleに存在する、または異なる具体化を同じ関数で使用する, the Cytlus compiler shall 生成Cの型名・field/payload参照・一時値の名前を衝突させず、各値の生存期間と再帰呼び出しごとの独立性を保つ。
3. If templateへ`#[repr(C)]`を指定する、具体化を`#[repr(C)]` structのfieldにする、または`extern "C"`/`#[export]`のsignatureに直接・間接に具体化を含める, the Cytlus compiler shall 初版のC ABI範囲外として拒否する。全型引数が既存のC互換型でも例外にしない。
4. When generic型を追加していない既存programをコンパイルする, the Cytlus compiler shall 既存の構文・型判定・診断・生成C・実行結果を維持する。未使用templateを追加した場合も、既存値の意味と評価順序を変えない。
5. If 関数への型仮引数、推論用の`_`型引数、既定型引数、trait/bounds、const generics、特殊化を使用する, the Cytlus compiler shall 未提供の構文または型使用として診断し、Cを出力しない。既存の通常識別子を新しい予約語へ変更しない。

### Requirement 8: 利用例と検証

Objective: 利用者が使える範囲と失敗条件を、実行可能な例と検証結果で確認したい。

#### Acceptance Criteria

1. When 機能を完了と判定する, the Cytlus compiler shall 複数型引数のstruct、値の有無を表すenum、成功/失敗を表すenum、copy/move具体化、module、観察・deferの受理例と、主要な拒否例を公開文書へ記載する。標準Option/Resultと汎用関数が未提供であることを区別する。
2. When 実生成Cを検証する, the Cytlus compiler shall gcc/clang × C99/C11/C17/C23 × O0/O2 × hosted/freestandingの32構成で、具体化の値・構築の副作用順・所有/観察・配列・module・deferを固定oracleに照合する。開始失敗・timeout・欠落構成を成功として扱わない。
3. When 機能を完了と判定する, the Cytlus compiler shall 標準検証セット、影響する既存機能の回帰、非generic programの生成C・診断・実行比較、fmt・clippy・変更Rustのcccc比較の結果を対象版と完全ログへ結び付ける。
4. When 受入基準の完了を報告する, the Cytlus compiler shall 各基準に実在する検証入口と結果を対応付け、未確認範囲・正式承認・merge・releaseの保留を技術的GOと分けて記録する。
