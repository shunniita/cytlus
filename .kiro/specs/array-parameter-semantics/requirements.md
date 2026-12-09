# Requirements Document

## Project Description (Input)

**誰が困っているか**: Cyanで固定長配列を関数へ渡したい、または関数から返したい利用者。

**現状**: Cの配列parameterはpointerへ調整され、型に含まれる長さが失われる。Cの関数は配列型を返せない。誤った意味で通さないため、意味解析は配列parameter（`array parameter is unsupported`）と配列return（`array return type is unsupported`）を一律に拒否している。配列を返す関数の呼び出し結果への添字（`make()[0]`）も、同じ診断で拒否される。

**何を変えるか**: 配列parameterと配列returnを、`array-value-semantics`が定めた配列値のコピーの意味で受理する。実引数と戻り値は独立したコピーとして渡り、要素型と全次元の長さを関数境界でも失わない。2つの暫定拒否を撤去する。

**決定事項**（2026-09-29、利用者承認）:
- 配列parameterは値コピーとする。読み取り専用viewは採らない。parameterは不変であり、global変数と参照も存在しない。そのため、現時点では2案の実行結果に観測できる差がない。値コピーの意味で公開しておけば、観測結果を変えずにC表現だけを後から最適化できる。viewの意味で公開した場合、値コピーへ戻す移行は後方互換にならない。
- 参照渡しが必要になった場合は、将来の参照specで明示的な構文として導入する。本specは既定の渡し方を値コピーに固定するだけで、その構文を先取りしない。
- 配列returnは本specに含める。

## Introduction

固定長配列を、structと同じく関数の引数と戻り値に使えるようにする。実引数は呼び出しごとにcalleeへコピーされ、戻り値は呼び出し側へコピーされる。どちらも元の値から独立する。関数境界の型検査は、要素型と全次元の長さを既存の型の一致規則で判定する。生成Cは標準C99以降としてコンパイルでき、Cのpointer調整で長さを失わない。

## Boundary Context

- **In scope**: 配列型（入れ子の配列を含む）のparameterと戻り値型の受理。配列型の実引数と`return`値の型検査。実引数と戻り値のコピーの意味。配列を返す関数の呼び出し結果を、`array-value-semantics`が配列型の値を書ける位置（`let`の初期値、代入値、配列リテラルの要素、structリテラルのfield）と実引数に書く形。その呼び出し結果への添字とfieldアクセス。これらを含む生成Cの妥当性
- **Out of scope**: 参照渡し・読み取り専用view・alias・所有権・slice（将来の参照spec）。mutable parameter。bounds check。配列長の上限と、大きな配列を値渡しするときのstack使用量（`target-array-length-limits`）。実引数どうしの評価順序（`expression-evaluation-order`）。C ABIへの公開。値としての`if`と配列同士の比較。関数`main`の戻り値型の規則（配列型に限らず本specでは変更しない）
- **Adjacent expectations**:
  - 配列値のコピーの意味とC表現は`array-value-semantics`に従う。同specの要件6.3（配列parameterと配列returnの既存の診断を変更しない）は、本specの完了をもって読み替える。承認済み文書の原文は書き換えず、読み替えをroadmapのSuperseded Ownershipへ記録する
  - `type-system-and-semantic-analysis`が置いた配列parameterと配列returnの期限付きguardは、本specの完了をもって撤去する
  - parameterへの代入の拒否は`binding-mutability-and-assignment`と`array-value-semantics`要件3.3の規則に従い、本specは変更しない
  - 生成Cへ新しい識別子を導入する場合、名前の安全性と決定性は`c-target-name-safety`のテスト群で再確認する
- **既に成立している形**: 配列型fieldを含むstructのparameterと戻り値は、現在も受理されて値として渡る。本specはこの挙動を変えない

## Requirements

### Requirement 1: 配列parameterの受理と型検査

**Objective:** As a Cyanを書く開発者, I want 固定長配列を関数の引数に取ること, so that 要素を1つずつ渡さずに配列を関数へ渡せる

#### Acceptance Criteria

1. When 関数のparameterに配列型（入れ子の配列を含む）を宣言した, the Cyan Compiler shall その宣言を受理する
2. The Cyan Compiler shall 配列parameterが未対応であることを示す診断を報告しない
3. When 要素型と全次元の長さがparameterの型と一致する配列型の式を実引数に書いた, the Cyan Compiler shall その呼び出しを受理する。実引数は配列リテラル、local binding、parameter、配列型field、多次元配列の行、配列を返す関数の呼び出し結果のいずれでもよい
4. If 実引数の要素型または長さのいずれかの次元がparameterの型と一致しない, the Cyan Compiler shall 配列型でない実引数と同じ型不一致診断を実引数へ報告し、C sourceを出力しない
5. When 配列parameterをcallee内で読んだ, the Cyan Compiler shall 添字、多次元の添字、要素のfieldアクセス、配列型の値を書ける位置へのコピーを、同じ型のlocal bindingと同じ規則で受理する
6. If 配列parameter自身、その要素、またはその行へ代入した, the Cyan Compiler shall 配列型でないparameterと同じparameter不変の診断を代入先へ報告する

### Requirement 2: 配列returnの受理と型検査

**Objective:** As a Cyanを書く開発者, I want 固定長配列を関数から返すこと, so that 配列を組み立てる処理を関数へ切り出せる

#### Acceptance Criteria

1. When 関数の戻り値型に配列型（入れ子の配列を含む）を宣言した, the Cyan Compiler shall その宣言を受理する
2. The Cyan Compiler shall 配列returnが未対応であることを示す診断を報告しない
3. When 要素型と全次元の長さが戻り値型と一致する配列型の式を`return`に書いた, the Cyan Compiler shall その`return`を受理する。式の種類は要件1.3の実引数と同じ範囲とする
4. If `return`の式の要素型または長さのいずれかの次元が戻り値型と一致しない, the Cyan Compiler shall 配列型でない戻り値と同じ型不一致診断を報告し、C sourceを出力しない
5. When 配列を返す関数の呼び出し結果を、`let`の初期値、代入値、配列リテラルの要素、structリテラルのfield、実引数、`return`のいずれかに書き、その位置が期待する型と戻り値型が一致し、代入の場合は代入先が既存の可変性規則を満たす, the Cyan Compiler shall それを受理する。型が一致しない場合は要件1.4、2.4、または既存の型不一致診断に、代入先が可変性規則を満たさない場合は既存の可変性診断に従う
6. When 配列を返す関数の呼び出し結果に添字またはfieldアクセスを続けた（`make()[0]`、`grid()[1][0]`、`points()[0].x`）, the Cyan Compiler shall 同じ型のlocal bindingへの同じアクセスと同じ規則で受理し、その値を読む
7. When 型注釈のない`let`の初期値が配列を返す関数の呼び出しである, the Cyan Compiler shall bindingの型を関数の戻り値型とする

### Requirement 3: 関数境界でのコピーの意味

**Objective:** As a Cyanを書く開発者, I want 関数へ渡した配列と関数から受け取った配列が元の値から独立していること, so that structと同じ感覚で配列を関数境界の両側で扱える

#### Acceptance Criteria

1. When 配列型の実引数で関数を呼び出した, the Cyan Compiler shall calleeのparameterが呼び出し時点の実引数と同じ長さの全要素を、入れ子の全次元を含めて同じ値で持つ実行結果を生成する
2. When 配列を返す関数が`return`した, the Cyan Compiler shall 呼び出し結果が`return`時点の値と同じ長さの全要素を、入れ子の全次元を含めて同じ値で持つ実行結果を生成する
3. When calleeがlocal bindingまたはparameterの配列を返した, the Cyan Compiler shall calleeの終了後も呼び出し側が受け取った値を保つ実行結果を生成する
4. When 呼び出しから戻った後で、実引数に渡した変更可能な配列を呼び出し側が更新した, the Cyan Compiler shall 以前の呼び出しが返した値を変えない実行結果を生成する。calleeがparameterをそのまま返した場合も含む
5. When 同じ配列を同じ呼び出しの複数の実引数に渡した, the Cyan Compiler shall 各parameterを互いに独立したコピーとして生成する
6. When 配列型の実引数を含む呼び出し、または配列を返す関数の呼び出しを実行した, the Cyan Compiler shall 各実引数の式と呼び出し自体をそれぞれちょうど1回評価する
7. When 配列を返す関数の呼び出し結果へ添字またはfieldアクセスを続けた, the Cyan Compiler shall 呼び出しをちょうど1回評価し、添字の式を呼び出しより後に評価する

### Requirement 4: 生成Cの妥当性

**Objective:** As a 生成Cをコンパイルする開発者, I want 配列parameterと配列returnを含むsourceから標準Cとして通るCが出ること, so that Cコンパイラのエラーや長さの欠落に気づかないまま進む事態を避けられる

#### Acceptance Criteria

1. When 配列parameterまたは配列returnを含むsourceを診断なしで受理した, the Cyan Compiler shall 標準C99以降としてコンパイルできるC sourceを出力する
2. The Cyan Compiler shall 配列parameterを、Cの配列parameterのpointer調整によって要素型または長さが失われる形で出力しない

### Requirement 5: 既存sourceと隣接機能の境界

**Objective:** As a Cyanプロジェクトの保守者, I want 配列parameterと配列returnの導入による変更範囲を限定すること, so that 既存の受理結果と後続specの責任範囲を区別できる

#### Acceptance Criteria

1. When 既存sourceが配列parameterと配列returnを含まない, the Cyan Compiler shall その受理結果、診断、実行結果を変えない
2. When 既存sourceが配列型fieldを含むstructをparameterまたは戻り値に使う, the Cyan Compiler shall その受理結果と実行結果を変えない。同じsource内で本specが受理・診断を変える箇所（配列parameter、配列return、配列を返す関数の呼び出し結果）は除く
3. The Cyan Compiler shall mutable parameter、値としての`if`、配列同士の比較に対する既存の診断を変更しない
4. The Cyan Compiler shall 参照渡し、読み取り専用view、alias、slice、bounds check、配列長の上限、実引数どうしの評価順序を、この機能の完了条件に含めない
