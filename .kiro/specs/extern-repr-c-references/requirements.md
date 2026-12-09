# 外部C関数に `#[repr(C)]` 構造体の参照を渡す

## 目的

Cytlus から既存の C 関数を呼び出す際、`const struct S *` や `struct S *` を受け取る関数へ `#[repr(C)]` 構造体の共有参照 `&S` と可変参照 `&mut S` を直接渡せるようにする。大きな `#[repr(C)]` 構造体の不要な値コピーや、整数参照だけを使った迂回を避け、C の構造体ポインター API と安全に接続する。

本機能の仕様・対象範囲は継続実施の委任のもとで仮策定する仮案であり、正式な人間承認・マージ・公開は保留とする。

## 対象範囲

- 対象は Cytlus から同期的に呼ぶ `extern "C" fn` の仮引数における `&S` および `&mut S` とする。ここで `S` は有効な非ジェネリックかつ非 `#[move]` の `#[repr(C)]` 構造体（同一モジュール内の定義、および `import` 先モジュールが `pub #[repr(C)] struct` として公開する構造体を含み、入れ子の有効な `#[repr(C)]` 構造体をフィールドに持つ場合を含む）とする。
- 既存の 8 整数型への参照（`extern-scalar-references`）はそのまま維持する。
- 次の対象は引き続き対象外とする:
  - `#[repr(C)]` を持たない通常構造体（`#[move]` 構造体を含む）、`bool`、浮動小数（`f32` / `f64`）、`str`、`Unit`、`enum`、固定長配列、タプル、関数型、スライス型（`&[T]` / `&mut [T]`）への参照
  - 二重参照（`&&S` 等）、型引数付きの参照先（`&Box<i32>`・`&S<i32>` 等）、未定義モジュール・未定義型名への参照
  - `extern "C" fn` の参照戻り値、および `#[export]` 関数の参照仮引数・参照戻り値
  - `pub extern "C" fn` 構文（従来どおり構文エラーとする）
  - 生ポインター、`NULL`、未初期化の出力先、C ヘッダーの自動取り込み、`#[repr(C)]` への他属性（`packed` / `align` 等）追加
- `extern "C" fn` の仮引数に「解決可能な `#[repr(C)]` 構造体への参照（有効・無効・インポート先の非公開を含む）」を持たない既存入力については、開始版 `1d2ed3b0` から受理・拒否・生成 C・診断位置・診断文言を変更しない。

## 要件一覧

### Requirement 1: `extern "C" fn` 宣言での `#[repr(C)]` 構造体参照の受理・拒否・統合

**Objective:** C ライブラリの利用者が、`#[repr(C)]` 構造体ポインターを受け取る外部 C 関数の宣言を Cytlus で安全に記述できるようにする。

1. When `extern "C" fn` の仮引数に `&S` または `&mut S`（修飾名 `module.S` を含む）を記述し、`S` が同じまたはインポート済みの有効な非ジェネリックかつ非 `#[move]` の `#[repr(C)]` 構造体である場合、the Cytlus compiler shall 当該仮引数を受理し、複数の `#[repr(C)]` 構造体参照・整数値渡し・構造体値渡し・整数参照と 1 つの宣言内で混在させる。
2. If `extern "C" fn` の仮引数に、`S` 自体の `#[repr(C)]` 構造体定義または ABI 条件に欠陥がある `#[repr(C)]` 構造体（空構造体、不正フィールド型、循環する入れ子、31 文字超・C マクロ名・`main` 等の禁止名、または直接/入れ子フィールド経由の `#[move]` 含有）を `&S` / `&mut S` で指定した場合、the Cytlus compiler shall 既存の `#[repr(C)]` 構造体検証・名前解決・循環検証および外部 ABI 型検証に従って診断し生成 C を出力しない。
3. If `extern "C" fn` の仮引数に、`#[repr(C)]` を持たない構造体（`#[move]` 構造体およびインポート先の非公開・非 `#[repr(C)]` 構造体 `&module.Hidden` を含む）、`bool`・浮動小数・`str`・`Unit`、`enum`、固定長配列、タプル、関数型、スライス、二重参照、型引数付きの型（`&S<i32>`・`&Box<i32>` 等）、または未定義モジュール・未定義名への参照を指定した場合、the Cytlus compiler shall `&` の位置で外部 C 境界の診断（スライスは `"slice parameters cannot be used at the external C boundary"`、それ以外は `"references cannot be used at the external C boundary"`。型引数付き等の既存の付加的診断がある場合はそれも維持）を出力し生成 C を出力しない。
4. If インポート先モジュールの非公開 `#[repr(C)]` 構造体を `&module.Secret` で参照した場合、the Cytlus compiler shall 値渡し `module.Secret` と同じく非公開型参照の診断を型位置に出力し生成 C を出力しない。また `#[repr(C)]` 構造体へ型引数を付けた宣言は既存のジェネリック禁止規則で診断する。
5. If `extern "C" fn` の戻り値型に参照を指定した場合、`#[export]` 関数の仮引数・戻り値型に参照を指定した場合（`#[repr(C)]` 構造体への参照を含む）、または `pub extern "C" fn` と記述した場合、the Cytlus compiler shall 従来どおり宣言または構文で診断し、生成 C を出力しない。
6. When 外部 C 関数の固定名重複・署名統合・可視性・到達可能性を検証する場合、the Cytlus compiler shall 同じモジュール内の重複 `extern "C" fn` を拒否し、異なるモジュールにある同一固定名の `extern "C" fn` 宣言同士で、`#[repr(C)]` 構造体参照を含む全パラメータの具体型・アクセス権限（`&` と `&mut`）・渡し方（参照と値渡し）・戻り値型が完全一致するときだけ 1 つの prototype へ統合し、異なる場合は署名衝突として診断する。
7. When 到達可能性解析を行って生成 C を構成する場合、the Cytlus compiler shall root モジュール（`ModuleId(0)`）の宣言保持規則を維持したうえで、インポート先など非 root モジュールの未到達な `extern "C" fn` とその関数のみが使う `#[repr(C)]` 構造体を生成 C から除外し、到達可能な `extern "C" fn` が `&S` / `&mut S` で参照する `#[repr(C)]` 構造体（入れ子構造体を含む）は必ず生成 C に出力する。なお、到達可能か否かに関わらず宣言の型・署名衝突・可視性違反はコンパイル時に診断する。

### Requirement 2: 呼び出し元での借用検査・重なり規則・評価順序

**Objective:** 開発者が通常関数と同じ借用・可変性・重なり検査のもとで、`#[repr(C)]` 構造体の場所を `extern "C" fn` へ渡せるようにする。

1. When 呼び出し元で `&place` または `&mut place` を `extern "C" fn` の `&S` / `&mut S` 仮引数へ渡す場合、the Cytlus compiler shall 通常関数の参照仮引数と同じ借用規則で型・場所性・可変性を検査し、ローカル変数・入れ子 `#[repr(C)]` 構造体フィールド（`&seg.start`, `&mut seg.end`）・固定長配列要素（`&mut points[i]`）・既存参照仮引数からの再借用を受理する。
2. When `import std;`、ジェネリック型/関数、または後置 `?` の有無によって汎用型コンパイル経路が有効になるプログラムで `&S` / `&mut S` を含む `extern "C" fn` を宣言または呼び出す場合、the Cytlus compiler shall 通常経路と同一の受理・拒否・借用検査・署名統合を行う。
3. If 実引数の `&` / `&mut` の有無・権限が仮引数と一致しない、構造体型が異なる、場所でない式を渡した、または不変の変数・フィールド・共有参照から `&mut` を作ろうとした場合、the Cytlus compiler shall 同じ仮引数を持つ通常関数への不正な呼び出しと同じ診断位置・理由で診断し、生成 C を出力しない。
4. When 同一の `#[repr(C)]` 構造体やフィールドを複数の共有 `&S` 引数へ渡す場合、異なる構造体変数や重ならない兄弟フィールド（例: `&mut seg.start` と `&mut seg.end`）へ同時に可変借用を渡す場合、または値渡し引数と同一構造体への可変参照を併用する場合（例: `c_step(pt, &mut pt)`）、the Cytlus compiler shall 通常関数と同じ条件でこれらを受理する。
5. If 同一の `#[repr(C)]` 構造体または包含関係にある場所（例: `&seg` と `&mut seg.start`、あるいは 2 つの `&mut p`）の可変借用が他の引数または同じ完全式内の使用と競合する場合、the Cytlus compiler shall 通常関数と同じ競合・移動検査で診断し、生成 C を出力しない。
6. When 値引数・他引数・借用先配列添字の計算に副作用がある場合、the generated program shall すべての引数を左から右へ 1 回ずつ評価してから外部 C 関数を呼び出し、配列添字の境界検査による停止または後置 `?` による早期返却が起きた場合はそれ以降の引数・添字の評価および外部 C 関数の呼び出しを実行しない。

### Requirement 3: C 側の型互換・ポインター同値性・書き戻し効果・文書化

**Objective:** C 側の既存宣言・別翻訳単位の実装と型安全に連携し、読み取り・書き戻しと契約を明確に確認できるようにする。

1. When 到達可能な `extern "C" fn` と参照先 `#[repr(C)]` 構造体を生成 C へ出力する場合、the Cytlus compiler shall `typedef struct S { ... } S;`（入れ子の依存 `#[repr(C)]` 構造体を含む）を外部関数の prototype 宣言より前に出力し、prototype では `&S` を `const S *`、`&mut S` を `S *` として出力して元の固定外部シンボル名・引数順・タグ/typedef 名 `S` を維持する。
2. When C 実装が `&S` を受け取って構造体や入れ子フィールドを読む場合、the generated program shall 呼び出し元で指定したオブジェクト（ローカル・フィールド・配列要素）自身のアドレスを C 側へ渡し、同一の生存中構造体を 2 つの共有引数へ渡したときは C 側で両ポインターが同値（`a == b`）、異なる生存中構造体を渡したときは非同値（`a != b`）であること、および全フィールド値を正しく読み取れることを実行で確認できるようにする。
3. When C 実装が `&mut S` を通じて構造体のフィールド（入れ子フィールド・配列要素のフィールドを含む）を変更し、呼び出しが正常に戻った場合、the generated program shall 呼び出し元の同じ場所に書き換え結果を反映し、変更されていない隣接フィールドおよび配列内の隣接要素の元の値を保持する。
4. The project documentation shall `docs/LANGUAGE_SPEC.md` および `.kiro/steering/{tech.md,roadmap.md}` において外部 C 関数で `&S` / `&mut S`（`#[repr(C)]` 構造体）を使用できる旨・別翻訳単位とのビルド/リンク手順（構造体定義の重複を避ける形）・C 側の同期借用契約（有効生存期間・非 NULL・レイアウト一致責任・`bool` の 0/1 値域・`const` と排他性遵守・解放/越境アクセス/保存禁止・C 実装の遵守は未検査）を明記し、既存の「対象外」記述を更新するとともに、既存の掲載例自動抽出マーカー（`tests/extern_scalar_references/run_guide.py` 等）を壊さない節構成を保つ。

### Requirement 4: 両プロファイル検証と後方互換

**Objective:** hosted と `--freestanding` の双方で同じ C 相互運用性を提供し、既存プログラムの振る舞いを壊さないことを証明する。

1. When 同一の適合する C 実装を hosted および `--freestanding` の生成物へそれぞれリンクして実行する場合、the generated program shall 両プロファイルで同一の読取結果・書込結果・評価順・停止時副作用を示し、参照渡しに伴う動的メモリ確保や追加のランタイム外部依存（参照渡し用シンボル）を増やさず、`--freestanding` の `#include` を `<stdint.h>` と `<stdbool.h>` のみに保つ。
2. The project tests shall 独立に記述した不完全型前方宣言ヘッダー（`struct S;` と `const struct S *` / `struct S *` の互換 prototype）を生成 C と同じ翻訳単位で `-std=c99/c11/c17/c23` × `-O0/-O2` × `-pedantic-errors -Wall -Wextra -Werror` のもとコンパイル照合し、`const` 過不足・別構造体タグ・値渡し取り違えを検出する負の対照をコンパイル失敗として確認する。
3. The project tests shall 同一タグ名・メンバー名・メンバー順の `typedef struct S { ... } S;` と実装を持つ別翻訳単位の C コード（必要に応じた `sizeof` / `offsetof` 等のレイアウト照合と C99〜C23 互換確認を含む）を生成 C とリンクし、GCC と Clang × C99/C11/C17/C23 × `-O0`/`-O2` × hosted/freestanding の 32 構成で実行検証する。
4. When `extern "C" fn` の仮引数に解決可能な `#[repr(C)]` 構造体参照を持たない既存入力を開始版 `1d2ed3b0` と比較する場合、the Cytlus compiler shall 終了コード・標準出力（生成 C）・標準エラー出力（診断）を完全一致させ、本仕様で挙動が変わる入力については差分理由を個別検証で固定する。
