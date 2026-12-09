# opaque-handles の設計調査

## 概要

外部C関数、move型、第二級参照、標準Optionの既存実装への拡張として調査した。新しい依存を追加する必要はない。基準となるソースは、PR #133 を含む `7fb2f468`。固定ヘッダーと二つの保留シナリオを利用できる。

## 調査結果

### 宣言、型の解決と外部境界

- `Parser::parse_extern_function` は ABI 文字列を読んでから `fn` を要求する。この位置で `type` を区別すれば、既存の識別子まで予約語にする必要がない。モジュール結合は定義と外部関数を宣言元付きでまとめている。[parser.rs](../../../src/parser.rs) · [modules.rs](../../../src/modules.rs)
- 通常の `resolve_globals` と汎用型側の `check_globals` の両方が `validate_abi_type` を使う。固定名と型の検査を両方に通したうえで、標準Optionの限定された例外を加える。[semantic.rs](../../../src/semantic.rs) · [globals.rs](../../../src/semantic/generic_types/globals.rs)

### 所有、借用と格納

- `MoveKinds` は具体化済みのフィールドと列挙型ペイロードを使い、move性を伝える。汎用型の具体化には `contains_forbidden_aggregate` などの格納検査がある。構造体の所有値は一般に許されるため、不透明型に固有の格納禁止はここで区別する。[moves.rs](../../../src/semantic/moves.rs) · [validation.rs](../../../src/semantic/generic_types/instances/validation.rs)
- 参照は呼び出し時に束縛の場所を渡す。Cytlusの内部参照にこの規則を保てば、外部呼び出しに限って所有スロットに入ったポインターを値として渡せる。[typing.rs](../../../src/semantic/typing.rs) · [sequencing.rs](../../../src/codegen/sequencing.rs)

### C出力と受け入れ検証

- `format_signature` は既存の定義とプロトタイプに共通。型閉包は外部のシグネチャも入力として受け取る。外部ABIの参照・戻り値を生成側で区別し、Cytlusの意味型を型閉包に残す。[codegen.rs](../../../src/codegen.rs) · [reachability.rs](../../../src/reachability.rs)
- 固定ヘッダーでは前方宣言された `cia_counter` のために同名のタグが与えられている。既存のランナーはCytlus出力とライブラリを別々にコンパイルしてリンクする。別途、同じ翻訳単位に固定ヘッダーを取り込んで、Cコンパイラによる型の照合を追加する。[cia.h](../../../tests/c_interop/library/cia.h) · [run_acceptance.ps1](../../../tests/c_interop/run_acceptance.ps1)

## 設計判断

- 宣言の型とC ABIに違いがある箇所を明示する方式を採る。構文や通常の式型にCポインター型を露出させず、既存の型と所有検査で判定できる範囲を広く保つ。
- 外部戻り値はCポインターとして受け、既存の列挙型表現でOptionを作る。外部引数と借用の変換、nullableな戻り値の変換に共通の境界情報を使う。
- 格納制約は型引数の名前に依存せず、具体化後に値を保持する位置で判定する。標準Optionの列挙型ペイロードと、Optionをフィールドに持つCytlus構造体を区別する。

## リスクと検証

- 名前衝突とCのポインター深さの誤りは型照合用のCコンパイルで検出する。評価順の変更や外部Cの二重実行は、実行時の副作用と生成Cの両方から確認する。
- 部分索引とメタデータ差分が報告されたため、設計に使うRustの宣言・型・生成の箇所と、PowerShellランナーを対象作業ツリーのソースでも照合した。
