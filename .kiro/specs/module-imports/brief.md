# Brief: module-imports

## Problem

Cytlusのプログラムを書く開発者は、関数とstructを複数のファイルへ分けて整理し、ファイル間で使う範囲を明示したい。
現行の`cytlusc`は1つのsourceファイルだけを読み、別のファイルの宣言を使う手段がない。product steeringは、用途別のlibrary tierと未使用コードの除外の前提として、Phase 3にモジュールシステムを置いている。

## Current State

開始点は`ca024ea`（PR #43・#44・#46を含む`feat/freestanding-profile`）。`compile`は1つの`CompileInput { source_name, source }`を受け、CLIはsourceのpathを1つだけ受け取る。宣言の名前空間はprogram全体で1つで、関数・struct・externは同名を持てない。生成Cは1つのtranslation unitで、`CNames`が改名と導入名を一括で管理する。

## Desired Outcome

rootのsourceファイルから`import geometry;`と書くと、同じdirectoryの`geometry.cyt`をmoduleとして読み込み、そのmoduleが`pub`を付けた関数とstructを`geometry.area(...)`・`geometry.Point { ... }`の形で使える。生成Cは従来どおり1つのtranslation unitで、module間の同名の宣言も衝突しない。

## Approach

担当agentの仮案（各項目は利用者の正式承認を受けていない）:

- 1ファイル＝1module。module名はファイル名（拡張子`.cyt`を除く）で、`import`はファイルの先頭に並べる。
- 探索はimportするファイルと同じdirectoryだけ。入れ子のdirectory、検索path、外部packageは扱わない。
- 公開は`pub fn`・`pub struct`（structのfieldは常にstructと同じ公開範囲）。`pub`のない宣言はそのmoduleの中だけで使える。
- 参照は`module名.名前`の修飾付きだけとし、名前を取り込む（`use`・glob import）構文は設けない。Goに近い形で、初心者が1週間で理解できることを優先する。
- 循環するimportは診断で拒否する。同じmoduleを複数の経路からimportしても1回だけ読む。
- 生成Cは1つのtranslation unitにまとめ、module間の同名は既存の改名機構でC名を分ける。`#[export]`・`extern "C"`・`#[repr(C)]`の固定名はprogram全体で一意でなければならない。

## Scope

- In: `import`の構文と位置、moduleファイルの探索と読み込み、`pub`、修飾付きの参照、moduleごとの名前空間、循環・欠落・重複の診断、複数ファイルの診断の表示、生成Cの名前の衝突回避、CLI・compile APIの複数ファイル対応、利用手順。
- Out: 未使用の宣言を生成Cから除く到達可能性の規則（後続spec）、分割compile・moduleごとのtranslation unit、入れ子のdirectory・検索path・package、`use`・別名・glob import、moduleの初期化、generic、標準library。

## Boundary Candidates

- 字句・構文（`import`、`pub`、修飾付きの名前）。
- moduleの読み込み（探索・循環・重複）とsourceの管理（診断の位置）。
- 名前解決（moduleごとの名前空間と公開範囲）。
- 生成Cの名前（module間の同名の衝突回避と固定名の一意性）。

## Constraints

2026-11-05、利用者の`/goal`による工程進行の委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮案。新crateは追加しない。単一ファイルの既存入力の受理・診断・C出力は変えない。正式承認・merge・releaseを代行しない。
