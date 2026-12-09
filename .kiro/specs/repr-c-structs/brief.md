# Brief: repr-c-structs

## Problem

既存Cプロジェクトの保守者は、座標や範囲のような小さなstructをCとCytlusの間で値として受け渡したい。
現行の`extern "C"`と`#[export]`は固定幅整数・bool・Unitだけを受理し、structを書くと診断で拒否される。
通常のstructも生成Cでは`typedef struct`になるが、C側から見える名前・field名・layoutを保証する契約がない。

## Current State

開始点は`0796f251d5f5eaf497f1e576a072fbcc78f70e08`（PR #41 merge後のmain）。
通常のstructは宣言順のfieldで`typedef struct <名前> { ... } <名前>;`として生成される。
ただしstruct名とfield名は`c-target-name-safety`のNameRegistryが予約名や衝突を避けて改名することがあり、
C側の利用者が依存できる固定名ではない。`#[export]`以外の属性は`unsupported attribute`で拒否される。
`validate_abi_type`（`src/semantic.rs`）はextern/exportの引数と戻り値を整数・bool・（戻り値の）Unitに限る。

## Desired Outcome

structの定義に`#[repr(C)]`を付けると、Cytlusで書いた名前のままのstruct tag・typedef名・field名と、
宣言順のfieldを持つC互換layoutで生成される。そのstructを`extern "C"`と`#[export]`の引数・戻り値に値渡しで使える。
C側の利用者は、同じ定義のstructを書けば、別translation unitからCytlus関数を呼び、またはCytlusから呼ばれるC関数を実装できる。

## Approach

担当agentの仮案:

- 属性は`#[repr(C)]`だけを新たに受理し、top-levelのstruct定義の直前に限る。引数を取る他の形は受理しない。
- fieldの型は、8固定幅整数・bool・他の`#[repr(C)]` structに限る。配列・`str`・float・通常structのfieldは診断で拒否する。
- 名前は`#[export]`の固定symbolと同じ規則（ASCII・長さ・予約名・衝突）で検査し、改名せずにそのまま出力する。
  規則を満たさない名前は改名せずに診断で拒否する。
- extern/exportのABI型に`#[repr(C)]` structを加える。通常structは引き続き拒否する。
- `#[repr(C)]` structはCytlus内では通常のstructと同じ値の意味（コピー、field参照・代入、比較の可否）を持つ。

## Scope

- In: `#[repr(C)]`属性の構文と位置の診断、field型の制限、固定名の検査と出力、extern/exportの引数・戻り値での値渡し、
  別TUのCとの往復実行、利用手順。
- Out: float・配列・pointer・`str`・通常structのC ABI、`packed`・`align`・`transparent`等の他のrepr指定、
  union・enum、header自動生成、ビットfield、structの前方宣言のC側への公開、module/import、可視性規則。

## Boundary Candidates

- 属性の構文（`#[export]`との共通化を含む）。
- repr(C) structの意味検査（field型、固定名、ABI型の判定）。
- 固定名の割当てと生成C。
- 別TUのCとの往復実行の検証。

## Out of Boundary

C側の利用者が同じfield型・順序のstruct定義を使うこと、同じtarget ABIでコンパイルすることは利用前提。
layoutの同一性はCの規則（同じ型の同じ順序のmemberは同じlayout）と同じtarget ABIに依存し、Cytlusが独自のpaddingを決めない。

## Upstream / Downstream

- Upstream: extern-c-functions、c-export-functions、c-target-name-safety、array-value-semantics、expression-evaluation-order。
- Downstream: header出力、floatのC ABI、pointer/参照の安全境界、module/reachability。

## Existing Spec Touchpoints

- Extends: extern-c-functionsとc-export-functionsのABI型の範囲。両specの要件本文は変更しない。
- Adjacent: c-target-name-safetyの改名規則（repr(C)の名前だけ改名しない例外になる）。

## Constraints

2026-11-05、利用者の`/goal`「やるべきことを確認した後、完成に向けて前に進めてください。承認が必要なら仮で承認したことにして、承認自体は後回しにしてください」
と「朝までよろしくね」に基づく担当agentの仮案。次の機能の選定・構文・型範囲は利用者が個別に承認したものではない。
工程ごとの成果物とレビューを残し、human_reviewed=falseを保つ。新crateは追加しない。正式承認・merge・releaseを代行しない。
