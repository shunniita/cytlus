# Requirements Document

## Introduction

Cyanのbindingに不変・可変の区別を導入する。`let`を安全な既定値として不変にし、更新が必要な場合だけ`let mut`を要求する。直接代入だけでなく、fieldや配列要素の更新も元のbindingの宣言に従う。違反はCへ流さず、原因位置を示す診断として報告する。

## Boundary Context

- **In scope**: `let mut`、local bindingとparameterの可変性、直接代入、field更新、配列要素更新、不変性を保存する生成C、既存sourceの移行
- **Out of scope**: mutable parameterの構文、参照・alias越しの可変性、所有権、borrow、bounds check、再宣言・shadowing規則の変更、配列値のコピーの意味とC表現
- **Adjacent expectations**: 名前解決と型検査の既存結果を維持する。固定長配列parameterの意味は`array-parameter-semantics`、C出力全般の整理は`c-target-fidelity`が扱う
- **暫定拒否と撤去条件**: Cの配列は値として代入も初期化もできないため、配列型の代入先は3.8で暫定的に拒否する。配列値のコピーの意味とC表現は後続の`array-value-semantics`（未起票）が定める。同specが配列型の代入を生成できるようにした時点で3.8を撤去し、配列型の代入先も2.1、3.1、3.2と同じroot bindingの可変性規則に従わせる
- **既知の未解決**: 配列リテラル以外の配列型の式（変数、配列型field、多次元配列の行）を初期値、配列リテラルの要素、structリテラルのfieldに書く形（`let zs = ys;`、`let v = b.values;`、`let row = m[0];`、`[ys, ys]`、`Box { values: ys }`）は、この機能の完了後も不正なCを生成する。これらは代入ではないので本機能の範囲外で、`array-value-semantics`が扱う

## Requirements

### Requirement 1: binding宣言の可変性

**Objective:** As a Cyanを書く開発者, I want 更新可能なbindingを宣言時に明示すること, so that 意図しない状態変更をコンパイラが防げる

#### Acceptance Criteria

1. When `let name = value`または型注釈付きの同等な宣言を受理した, the Cyan Compiler shall そのlocal bindingを不変として扱う
2. When `let mut name = value`または型注釈付きの同等な宣言を受理した, the Cyan Compiler shall そのlocal bindingを変更可能として扱う
3. When 不変bindingと変更可能bindingが同じscope内で参照された, the Cyan Compiler shall 可変性以外の名前解決と型を同じ規則で扱う
4. When 内側scopeの宣言が外側の同名bindingをshadowする, the Cyan Compiler shall 更新位置から解決されるbinding自身の可変性を使う
5. If `mut`がparameter宣言位置に書かれた, the Cyan Compiler shall parameterの`mut`が未対応であることを示す専用診断を`mut`の位置へ報告する

### Requirement 2: local bindingへの直接代入

**Objective:** As a Cyanを書く開発者, I want 変更可能と宣言したlocalだけへ再代入すること, so that bindingの状態変化をsourceから判別できる

#### Acceptance Criteria

1. When 配列型でない変更可能なlocal bindingを代入先として型の合う値を代入した, the Cyan Compiler shall その代入を受理する
2. If 不変なlocal bindingへ代入した, the Cyan Compiler shall 不変bindingを更新できないことを示す診断を代入先へ報告する
3. If function parameterへ代入した, the Cyan Compiler shall parameterが不変であることを示す診断を代入先へ報告する
4. If 代入値の型が代入先の型と一致しない, the Cyan Compiler shall 既存の型不一致診断を維持する
5. If 代入先の名前を解決できない, the Cyan Compiler shall 未定義名の原因診断に加えて可変性の派生診断を報告しない

### Requirement 3: fieldと配列要素の更新

**Objective:** As a Cyanを書く開発者, I want 複合値の一部を元のbindingの可変性に従って更新すること, so that 直接代入と部分更新で安全性規則が食い違わない

#### Acceptance Criteria

1. When 変更可能bindingをrootとする配列型でないfieldへ型の合う値を代入した, the Cyan Compiler shall そのfield更新を受理する
2. When 変更可能bindingをrootとする配列型でない配列要素へ型の合う値を代入した, the Cyan Compiler shall その配列要素更新を受理する
3. When field accessとindex accessが複数段に連なる代入先を検査した, the Cyan Compiler shall 最初のbindingの可変性を更新可否に使う
4. If 不変bindingをrootとするfieldまたは配列要素を更新した, the Cyan Compiler shall root bindingが不変であることを示す診断を代入先へ報告する
5. If function parameterをrootとするfieldまたは配列要素を更新した, the Cyan Compiler shall parameterが不変であることを示す診断を代入先へ報告する
6. If 代入先がbinding、field、配列要素のいずれにも該当しない, the Cyan Compiler shall 代入可能な場所ではないことを示す診断を代入先へ報告する
7. If fieldまたはindexの解決が既に失敗している, the Cyan Compiler shall その原因診断に加えて可変性の派生診断を報告しない
8. If 代入先の型が配列である, the Cyan Compiler shall 配列全体の代入が未対応であることを示す専用診断を代入先へ報告し、同じ代入先に可変性の診断を報告しない。代入値の型不一致は独立した原因として4.2に従い報告する。直接代入、配列型fieldへの代入、多次元配列の行の置き換えを含む

### Requirement 4: 診断とC生成の抑止

**Objective:** As a Cyanを書く開発者, I want 可変性違反の原因をsource位置とともに確認すること, so that 修正すべき宣言または代入を特定できる

#### Acceptance Criteria

1. When 可変性違反を報告した, the Cyan Compiler shall 更新対象を特定できるsource spanを診断へ付ける
2. When 互いに独立した複数の可変性違反がある, the Cyan Compiler shall 各違反をsource順に報告する
3. If 同じ代入先に名前解決、型、可変性の複数の問題が重なる, the Cyan Compiler shall 根本原因を残し、同じ原因から派生する重複診断を抑止する
4. If 可変性または代入先の診断が1件以上ある, the Cyan Compiler shall C sourceを出力しない
5. When 可変性診断を表示した, the Cyan Compiler shall 既存のファイル名、行、列、source引用、caret形式を維持する

### Requirement 5: 生成Cでの可変性保存

**Objective:** As a 生成Cを読む開発者, I want Cyanの不変性がC宣言にも表れること, so that 生成物だけを読んでも変更可能性を誤解しない

#### Acceptance Criteria

1. When 不変なlocal bindingをCへ生成した, the Cyan Compiler shall そのbindingをC側でも変更不能にする宣言を出力する
2. When 変更可能なlocal bindingをCへ生成した, the Cyan Compiler shall Cyanで許可した更新を妨げるread-only指定を付けない
3. When 不変な構造体または固定長配列のlocal bindingをCへ生成した, the Cyan Compiler shall fieldまたは要素をC側から変更できない宣言を出力する
4. When 受理済みの代入をCへ生成した, the Cyan Compiler shall 代入先と代入値をそれぞれsourceの意味どおりに1回だけ評価する
5. The Cyan Compiler shall 可変性を含む生成Cを標準C99以降として出力する

### Requirement 6: 既存sourceと隣接機能の境界

**Objective:** As a Cyanプロジェクトの保守者, I want 可変性導入による互換性変更を限定すること, so that 必要なsource移行と対象外の変更を分けて扱える

#### Acceptance Criteria

1. When 既存sourceが宣言後にbindingを更新しない, the Cyan Compiler shall `mut`の追加なしでそのsourceを引き続き受理する
2. If 既存sourceが`let`で宣言したbindingを更新する, the Cyan Compiler shall `let mut`へ変更されるまでその更新を拒否する
3. When `let`から`let mut`へ変更したことだけがsource差分である, the Cyan Compiler shall 可変性以外の型、名前解決、実行結果を変更しない
4. The Cyan Compiler shall 同一scopeの再宣言、shadowing、初期化前使用に関する既存規則を変更しない
5. The Cyan Compiler shall 参照、alias、所有権、borrow、bounds checkの新しい規則をこの機能の完了条件に含めない
