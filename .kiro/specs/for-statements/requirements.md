# Requirements Document

## Introduction

Cyanを使う開発者が、カウンタの初期化・反復条件・更新を1つのfor文として記述できるようにする。
現在はwhileのみであり、更新の置き忘れや変数のスコープ拡大を避ける手段が必要である。

## Boundary Context

- 対象: `for (初期化; 条件; 更新) { 本体 }`、各節の省略、局所スコープ、既存の型・数値・評価順序・診断契約との統合。
- 対象外: for-each、区間、イテレータ、break/continue、`++`や複合代入、値としてのfor。
- 隣接契約: `let`と`let mut`、bool条件、型推論、整数trap、左から各1回の評価、returnの意味は変更しない。
- 状態: 2026-10-28に利用者が承認（一覧と経緯の説明に基づく。逐語レビューではない）。

## Requirements

### Requirement 1: 構文と省略

**Objective:** As a Cyan開発者, I want 3節を持つfor文, so that 反復処理をまとめて記述できる。

#### Acceptance Criteria
1. When `for (初期化; 条件; 更新) { 本体 }` が入力される, the Cyan compiler shall 文として受理する。
2. The Cyan compiler shall 初期化に1つのlet宣言または式を、更新に1つの式を許し、それぞれの省略も許す。
3. When 条件が省略される, the Cyan compiler shall 条件を常にtrueとして扱う。
4. If 括弧、2つの区切りセミコロン、または本体の波括弧が欠ける, the Cyan compiler shall ソース位置付きの構文診断を出してC出力を拒否する。
5. The Cyan compiler shall `for`をキーワードとし、既存のif式の値位置制限、未対応演算子、returnなどの文をヘッダ内で受理しない規則を維持する。

### Requirement 2: 実行順序

**Objective:** As a Cyan開発者, I want 各節の実行順序が一定であること, so that 副作用を含むループを予測できる。

#### Acceptance Criteria
1. When for文へ到達する, the Cyan compiler shall 初期化を1回実行し、その後に最初の条件を判定する。
2. While 条件がtrueである, the Cyan compiler shall 本体、更新、次の条件判定の順で反復する。
3. When 条件がfalseになる, the Cyan compiler shall 本体と更新を実行せず後続の文へ進む。
4. When 本体からreturnするか、いずれかの節がtrapするまたは終了しない, the Cyan compiler shall 未到達の更新・条件・後続文を実行しない。
5. The Cyan compiler shall 全節で既存の左から各1回の評価、短絡、代入順序を維持し、副作用のない無限ループをCの終了仮定で消失させない。

### Requirement 3: スコープと型

**Objective:** As a Cyan開発者, I want ループ変数を局所化すること, so that 同名変数と反復本体の宣言を安全に使える。

#### Acceptance Criteria
1. When 初期化で変数を宣言する, the Cyan compiler shall その変数を条件・更新・本体から参照可能とし、for文の後では参照不可とする。
2. The Cyan compiler shall 本体を初期化の宣言より内側のスコープとし、本体の宣言を更新から参照不可にする。
3. The Cyan compiler shall 初期化の自己参照・再宣言・shadowingと不変変数への代入を既存のlet規則で検査する。
4. If 条件がboolではない、または他の節に既存の型・名前・数値規則の違反がある, the Cyan compiler shall 該当ソース位置で診断しC出力を拒否する。
5. The Cyan compiler shall for本体だけのreturnを関数の全経路returnと数えず、既存whileと同じ保守的な検査を行う。

### Requirement 4: 既存パイプラインとの統合

**Objective:** As a Cyan開発者, I want for文で既存の型と演算を使うこと, so that 特別な制限なしに既存コードを反復できる。

#### Acceptance Criteria
1. The Cyan compiler shall 入れ子のfor・while・if、配列・構造体・関数呼出し・明示的折り返し演算を各節で既存の規則に従って扱う。
2. The Cyan compiler shall 生成する名前の衝突回避と評価用一時領域を全節へ適用する。
3. The Cyan compiler shall 既存の標準検証と追加のfor実行検証を成功させ、標準C99以降で同じ結果を保つ。
