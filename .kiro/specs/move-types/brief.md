# move型と使用後の検査

2026-11-11 JST。開始版は`79d745aaa28a4c5be7611d128a0b569d44f4ace5`、作業branchは`feat/move-types`。

## 問題と目的

現在のCytlusは、通常のstructを初期化・代入・引数・戻り値でコピーする。整数のhandleを包んだ資源の型もコピーできるため、同じ所有値を二度消費する誤りを表現上防げない。

既存のコピーの意味を維持し、明示したstructとそのstructをfieldに含む型だけをmove型にする。値を渡した後の再使用をコンパイル時に拒否する。資源の解放は明示的な呼び出しと既存の`defer`で書き、自動解放や解放漏れの検査は加えない。

## 範囲の仮決定

`.kiro/steering/ownership-review.md`の実装順序3番目を採り、`OWN-KINDS`・`OWN-MOVE-CHECK`・`OWN-PARTIAL`・`OWN-DEFER-MOVE`を具体化する。これはagentの仮決定であり、利用者が各条項を承認した記録ではない。

- `#[move] struct`と、move型fieldを持つ通常のstructを対象にする。
- move型の配列、部分move、参照越しのmoveとmove型の置き換えを初版では拒否する。
- `#[repr(C)]`との併用、外部Cへのmove型の値渡し・返却は拒否する。参照の外部C境界とNULLの扱いも従来どおり未決定とする。
- 分岐・短絡・ループ・戻りと`defer`の順序に沿って、利用可能かどうかを検査する。
- allocator、所有する文字列、slice、Option/Result、errdefer、unsafe pointer、destructor、一般の未初期化宣言は含めない。

## Boundary Candidates

| 境界候補 | 担当する振る舞い |
|---|---|
| MoveDeclarations | 属性、型への伝播、配列とC境界の制限 |
| MoveFlow | 値の移動、再初期化、分岐・短絡・ループの状態 |
| MoveReferences | 借用元の利用可能性、部分move・参照越しの移動・同一呼び出しの競合 |
| MoveDefer | 有効なdeferの保護、脱出時の逆順消費 |
| MoveValidation | 診断、既存コピーの互換性、実生成Cの実行、文書 |

依存は`second-class-references`、`defer-statements`、`binding-mutability-and-assignment`、`expression-evaluation-order`、`module-imports`、`module-reachability`。既存の型付け・名前解決・評価計画・C生成を利用し、moveのための実行時flagや追加crateは入れない。
