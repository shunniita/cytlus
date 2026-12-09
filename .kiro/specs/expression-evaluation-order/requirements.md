# Requirements Document

## Introduction

Cyanを書く開発者が、C処理系や最適化設定によって式の評価順序が変わることなく、停止する式や関数呼び出しを組み合わせられるようにする。

2026-09-15に承認された `EO-POLICY`（書かれた順に左から右へ各1回）と `EO-ASSIGN-ORDER`（左辺の場所→右辺の値）を、残る式の形へ適用する。整数算術・shift・bitwise・浮動小数除算と配列型代入の既存保証を維持する。2026-10-02の会話で、下記の範囲を要件として設計へ進む承認を得た。承認対象と本書への対応は [requirements-approval.md](requirements-approval.md) に記録する。

## Boundary Context

- **In scope**: 浮動小数の加減乗算、比較、関数の実引数、配列・structリテラル、読み出しを含む添字、代入の評価順序と回数。入れ子、短絡、分岐、ループとの合成。
- **Out of scope**: 新構文、新演算子、境界チェック、参照・alias・所有権、FFI、値としての `if`、配列比較、停止理由の追加、数値演算規則・型規則の変更。
- **Adjacent expectations**: 型・算術・浮動小数・値コピー・可変性の既存契約を維持する。配列型代入は既に順序保証があり、本機能では非配列型への適用と合成時の回帰防止を担う。配列returnアクセスと値位置の配列リテラルにも一部順序化済みの経路があり、それを未実装扱いしない。標準C99以降という既存target制約に従う。
- **Compatibility**: 未規定だった順序の具体化による停止・非終了の結果の変化は意図した変更である。生成Cの文字単位互換は要求しない。新しいユーザー選択肢やprofile flagは追加しない。

## Requirements

### Requirement 1: 値を作る式の評価順序

**Objective:** As a Cyanを書く開発者, I want 式をソースに書いた順に評価すること, so that 呼び出しや停止の順序を予測できる

#### Acceptance Criteria

1. When 浮動小数の `+`・`-`・`*` または受理される比較式を評価するとき, the Cyan Compiler shall 左オペランドの評価が正常に完了してから右オペランドを評価し、両方の評価後に演算する
2. When 関数呼び出しを評価するとき, the Cyan Compiler shall 実引数をソースに書いた順に評価し、すべてが正常に完了してから呼び出し先の本体へ進む
3. When 配列リテラルまたはstructリテラルを評価するとき, the Cyan Compiler shall 要素またはfield値をリテラルに書いた順に評価する。structの型宣言におけるfield順には依存しない
4. When 添字アクセスを評価するとき, the Cyan Compiler shall 配列を表す式を先に評価し、その後で添字を評価する。多次元アクセスではソース上の左から順に適用する
5. When 1.1〜1.4の式が入れ子または初期値・実引数・戻り値・条件式・式文の中に現れるとき, the Cyan Compiler shall 各段に同じ順序規則を適用する

### Requirement 2: 代入の評価順序

**Objective:** As a Cyanを書く開発者, I want 代入先を確定してから値を作ること, so that 添字を含む代入も同じ左から右の規則で読める

#### Acceptance Criteria

1. When 受理される代入を評価するとき, the Cyan Compiler shall 添字を含む左辺の場所を先に確定し、その後で右辺を評価する。非配列型と配列型のいずれにも適用する
2. When 代入の右辺が正常に評価し終わったとき, the Cyan Compiler shall 得られた値を確定済みの代入先へ書き込む。既存の配列自己代入・要素入れ替えの意味を維持する

### Requirement 3: 評価回数・停止・制御フロー

**Objective:** As a Cyanを書く開発者, I want 順序の保証によって式の実行回数や条件付き実行が変わらないこと, so that 短絡やループを安全に組み合わせられる

#### Acceptance Criteria

1. When ある式の評価へ到達したとき, the Cyan Compiler shall その段で必要な各部分式を順序に従って各1回だけ評価する。短絡または先行する部分式の停止・非終了によって到達しない部分式は評価しない
2. If 部分式の評価中に実行時の検査が失敗したとき, then the Cyan Compiler shall 後続の部分式と外側の演算・呼び出し・書き込みへ進まず、既存の停止規則を適用する
3. While 先行する部分式の評価が完了していない, the Cyan Compiler shall 後続の部分式の評価へ進まない
4. When `&&` または `||` を評価するとき, the Cyan Compiler shall 左辺を先に評価し、既存の短絡条件で必要となる場合だけ右辺を評価する
5. When 式が分岐またはループ内にあるとき, the Cyan Compiler shall 既存の条件付き実行と反復を維持し、選ばれない分岐の式を評価せず、ループ条件を各判定時に評価する

### Requirement 4: 既存契約との互換性

**Objective:** As a Cyanプロジェクトの保守者, I want 順序保証を既存の契約と両立させること, so that 新機能の範囲を限定して検証できる

#### Acceptance Criteria

1. When 同じ受理済みsourceを対応するC処理系と最適化設定で実行するとき, the Cyan Compiler shall 本書の評価順序と評価回数を同一に保つ
2. The Cyan Compiler shall 整数算術・shift・bitwise・浮動小数除算の既存の順序と検査、数値結果、型検査、値コピー、可変性、短絡の規則を維持する
3. The Cyan Compiler shall 本書の順序保証を新構文や境界チェックの追加に依存させず、既存の診断と受理範囲を変更しない

## Observable Examples

`boom()` は実行時に停止し、`spin()` は正常に戻らない関数とする。各式に合う戻り値型を使う。

- `f(boom(), spin())`、`[boom(), spin()]` は `boom()` で停止し、`spin()` と `f` の本体へ進まない。
- 型宣言が `a`・`b` の順でも、`P { b: boom(), a: spin() }` は `b` の評価で停止する。
- `m[boom()][spin()]` は読み出し・代入先のいずれでも最初の添字で停止する。
- `a[boom()] = spin()` は代入先の評価で停止し、右辺へ進まない。
- `false && boom_bool()`、`true || boom_bool()` は停止関数を呼ばない。
- `f(spin(), boom())` は後ろの `boom()` に進まない。

これらは要求する結果の例であり、この文書を生成した時点で実装・実測済みであることを示さない。
