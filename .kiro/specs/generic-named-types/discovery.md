# 名前付き型の具体化を最初のgenerics単位にする

2026-11-17 JST。`kiro-discovery`で既存spec一覧とroadmapを確認した。generic型・汎用関数・Option/Resultのspecはまだなく、既存のtagged-unionsは具体型だけを所有する。新しい単一specとして名前付き型の具体化を切り出す。選定は[委任](workflow-delegation.md)に基づく仮決定である。

## 調査と根拠

nativeの別担当`/root/generics_discovery`が`7d01ed0`の実ソースを読み、型先行・関数先行・一括導入を比較した。既存のRust・標準ライブラリだけを使う方針で、新しい依存やライセンス変更はない。

| 根拠 | 確認した境界 |
|---|---|
| `src/types.rs:18`、`:571` | TypeSyntaxに型引数はなく、ResolvedTypeは具体的なStructId/EnumIdを持つ |
| `src/ast.rs:32`、`:85`、`:112`、`:229`、`:274` | 宣言に型仮引数はない。struct literalとenum構築は型名の保持方法が違う |
| `src/modules.rs:360`、`src/semantic.rs:1155`、`:2006` | 宣言moduleと使用moduleを区別した型解決が必要 |
| `src/semantic.rs:746`、`:1346`、`:1600`、`:1774`、`:2095` | 包含循環・可視性・C ABI・Unit/参照の制約へ具体型を接続する |
| `src/semantic/moves.rs:34`、`:58`、`:118` | 具体schema別にmoveを伝播し、move配列禁止を保つ |
| `src/reachability.rs:84`、`src/cnames.rs:197` | Program宣言の添字と型IDの対応を仮定する。schemaへの追加だけでは具体化を保持・命名できない |
| `src/codegen.rs:606`、`src/codegen/tagged_unions.rs:13`、`src/struct_graph.rs:32` | 具象schemaのfield/payloadと型出力順を再利用できる |
| `src/semantic.rs:2351`、`:2388`、`src/semantic/typing.rs:244`、`src/validated.rs:17`、`:245` | 汎用関数は同一source位置に具体化ごとの検証情報が必要。型の具体化とは別に設計する |
| `src/parser/tagged_unions.rs:106`、`src/lexer.rs:230` | 構築の先読みと入れ子型引数の`>>`を拡張し、既存shiftを維持する |

MCPのtool接続は`Transport closed`だった。登録済みCLI経由の`list_projects`で現在のcheckoutを確認し、`index_status`はready、full、generation `2026-11-16T14:06:41Z`だった。`check_index_coverage`で主要7pathは記録されたgapなしだったが、freshnessは`metadata_changed`だったため実ソースを優先した。追加pathも直接読込を根拠とし、グラフの網羅性は主張しない。グラフの`evaluation::analyze`は現ソースではtest helperで、コンパイル入口の根拠には使わない。

## 要件で決める項目

struct/enum双方、明示的な型引数、構築の`::<...>`、対象から型を決めるmatch pattern、宣言moduleと使用moduleの名前解決、未使用templateの検査範囲、無限に型を展開する定義の診断、公開signatureの型引数可視性、generic型のC ABI拒否を明文化する。有限の`Box<Box<i32>>`と再帰的な無限包含を区別する。

## 検証へつなぐ項目

copy/moveが異なる同一templateの具体化を同じprogramで使う。別型引数の取り違え、同名宣言の別module、private型の漏出、型引数経由の禁止迂回、入れ子の`>>`、構築順・match・defer・参照を検査する。実生成Cの32構成、既存の専用回帰と非generic生成C・診断・実行比較へ接続する。調査担当は編集・テスト・ccccを実行しておらず、これは実装の検証結果ではない。
