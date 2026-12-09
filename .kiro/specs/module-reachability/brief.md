# Brief: module-reachability

## Problem

Cytlusでlibraryのmoduleを書く開発者は、importしたmoduleのうち使った関数とstructだけを生成Cに含めたい。
現行の`cytlusc`は、importした全moduleの全宣言を1つのtranslation unitへ出力する。使わない関数が呼ぶ`extern "C"`のprototype、検査用のhelper、停止の入口もそのまま残る。product steeringは「未使用のライブラリは生成Cへ含めない」を掲げ、その到達可能性の規則をPhase 3のモジュールシステムに割り当てている。

## Current State

開始点は`9077957`（`feat/module-imports`、PR #50）。`load_program`が全moduleを1つの`Program`へまとめ、意味解析は全宣言を検査する。`CNames`は全宣言へC名を割り当て、`CodeGenerator::generate`は全structと全関数、全`extern "C"`のprototypeを出力する。helper（整数の検査・cast・浮動小数・wrapping・`str`）と停止の入口は、program全体の演算から選ばれる。言語には関数pointerがなく、関数を値として渡す経路はない。

## Desired Outcome

rootのmoduleの宣言と全moduleの`#[export]`関数を起点に、呼び出しと型の参照でたどれる宣言だけを、root以外のmoduleから出力する。使わない関数の本体が消えるので、その本体だけが呼んでいた外部関数の実装はlinkに要らなくなる。helperと停止の入口は、出力する関数が使うものに限る。`import`を含まない単一ファイルの出力は変わらない。

## Approach

担当agentの仮案（各項目は利用者の正式承認を受けていない）:

- rootのmoduleの宣言は使われていなくてもすべて出力する。単一ファイルの出力（snapshot）を変えず、rootをlibraryとしてbuildする使い方（`main`なしで`#[export]`を並べる）も保つ。
- 起点はrootの全宣言と、全moduleの`#[export]`関数（Cから呼ばれうる）。辺は関数の呼び出し（型検査が記録した`FunctionId`）と、関数のsignature・本体・structのfieldに現れるstructの型。
- 意味解析と診断は従来どおり全moduleの全宣言に行う。使わない宣言の誤りも報告し、受理・拒否は到達可能性に依存させない。
- C名の割当ては従来どおり全宣言に行い、出力するかどうかだけを変える。同じ入力に対して、出力の選択が名前を変えることはない。
- 分割compile、関数pointer、`#[used]`のような明示的な保持の指定は扱わない。関数pointerを導入するspecは、値として使った関数を辺に加える必要がある。

## Scope

- In: root以外のmoduleの関数・struct・`extern "C"`・`#[repr(C)]` structの到達可能性、出力の除外、helperと停止の入口の選択、hostedとfreestandingの両方の出力、検証と文書。
- Out: rootのmoduleの宣言の除外、分割compile、関数pointer、明示的な保持の属性、使わない宣言への警告、使わないimportの診断、最適化（inline化など）。

## Boundary Candidates

- 到達可能性の計算（起点と辺、`ValidatedProgram`の記録から求める）。
- codegenの出力の選択（宣言・prototype・struct定義・helper・停止の入口）。
- 検証（生成Cに使わない宣言とhelperが残らないこと、未定義の外部関数があってもlinkできること）。

## Constraints

2026-11-07、利用者の`/goal`による工程進行の委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮案。新crateは追加しない。`import`を含まない単一ファイルの受理・診断・C出力は変えない。module-importsの受理・診断は変えない。正式承認・merge・releaseを代行しない。
