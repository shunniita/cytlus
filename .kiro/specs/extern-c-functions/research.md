# Research & Design Decisions

## Summary

Feature: extern-c-functions。Discovery Scope: Extension。追加crateなし。
Kiroのrequirements/design/tasksと独立native審査を使い、工程進行の委任と正式承認を分ける。

## Research Log

既存構造はexpertがgraphの検索・trace・snippet・coverageと実ソースで調べた。
索引世代は`2026-10-31T17:55:11Z`、対象pathはmetadata_changedだったため直接読んだ。
run_order/run_matrixのpartial範囲も実ソースで補った。索引の完全性は主張しない。

- `Program`は通常関数とstructの列を持ち、`FunctionDef.body`は必須（`src/ast.rs:8`）。
  別の外部宣言列なら、既存のbody走査へ空blockや例外を持ち込まずに追加できる。
- signatureの登録は`semantic.rs`の`collect_globals`、型確定は`resolve_globals`。
  呼び出しは`typing.rs`の`type_call`→`resolve_callee`→`lookup_function`で、local shadowを先に扱う。
- 全Callが`evaluation.rs:212`の`intrinsic_sensitive`で評価順序の対象になる。
  外部だけpure扱いする経路や、新しい呼び出し専用plannerは不要。
- `cnames.rs:975`は既存の改名集合にある名前を変える。外部symbolに適用するとlink先が変わる。
  固定外部名を予約し、既存のsource名保持・改名の区別を維持する。
- `codegen.rs:444`のprototype列と`format_signature`を外部宣言にも使える。
  本体の生成は通常関数の列だけに保つ。
- `run_e2e.ps1:164`は生成CだけをC compilerへ渡す。別TUのC実装を渡すsidecarが必要。

Task 1.1で実ソースを確認した結果、`extern`のtoken/keyword登録は既存だった。
tokenの追加は不要で、Programを直接構築する既存testもなく、parserの構築箇所だけを変更した。
File Structure Planの候補ファイルと移行記述を実装に合わせた。要件と公開契約の変更はない。

## Architecture Pattern Evaluation

| 選択肢 | 利点 | 判断 |
|---|---|---|
| 単独`extern "C" fn ...;` | 既存fnのheader文法を使え、回復境界が明確 | 採用 |
| extern block | 複数宣言をまとめられる | scope・回復・許可itemが増えるため初版では扱わない |
| `Program.extern_functions` | 本体必須の通常関数と区別できる | 採用 |
| `FunctionDef.body: Option`とflag | 既存のbody走査すべてに分岐が要る | 不正な組み合わせも増えるため使わない |
| 標準名の直接宣言 | libcへ直接届く | header/macroとprototype互換性の契約が増えるためC shimへ送る |

## Design Decisions

型は固定幅整数とbool、Unitは戻り値のみ。C側の同じ幅だけではABI一致にならない。
例えば`int64_t`を常に`long long`と見なさず、C実装も`intN_t`/`uintN_t`/`bool`/`void`を使う。
[WG14 N1570](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1570.pdf)の
6.5.2.2p9（呼び出しの互換型）、7.20.1.1（exact-width型）、5.2.4.1（外部名の有意31文字）を根拠とする。

要件の独立審査で、通常関数名を自動改名して31文字衝突を避ける案は既存の名前保持契約と衝突すると分かった。
字面を保持する通常関数との衝突は外部宣言で拒否する。改名結果と導入名は名前レジストリで避ける。
外部宣言がある場合、レジストリで新たに割り当てる名前の上限を31にすると、
固定外部名との衝突を既存の完全一致検査で避けられ、32文字目以降だけを変える探索も不要になる。
その場合はsource宣言の先頭31文字も予約し、短い導入名と長い通常名の有意prefixの一致も避ける。
外部宣言がない場合は従来の63文字と既存C出力を保つ。既存の正常なsource名を一律に短縮しない。

## Risks & Mitigations

外部定義・Cの未定義動作・FP環境の破壊はCyanだけでは検査できない。宣言を信頼境界とし、
ABIと正常復帰時の前提を利用手順で示す。unsafe構文や所有権の新設は別境界とする。
未使用の通常関数内から外部関数を呼んでも、本体を出力する現在の生成器ではlink依存が生じる。
到達可能性の最適化はmoduleの仕様へ残す。
