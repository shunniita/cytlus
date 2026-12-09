# Design Document

## Overview

Cyanから型検査付きで外部C関数を呼ぶ。単独の外部宣言を既存のsignature・call・名前安全化へ統合し、
未改変の生成Cを利用者のC実装と別translation unitとしてlinkする。

### Goals

固定幅整数とboolの値渡し、Unit戻り値、通常callと同じ型検査・評価順序を提供する。
外部symbolを保持し、C99以降のprototypeと再現可能なlink例を生成・提供する。

### Non-Goals

export、repr(C)、pointer/参照/str/aggregate/floatのABI、variadic、外部変数、module、linker CLI、
外部Cの安全性の証明、unsafe構文の新設は扱わない。

## Boundary Commitments

### This Spec Owns

- 外部C宣言の構文・型・固定symbolの検証と既存callへの統合。
- 固定外部名の占有、通常名との衝突診断、導入名の安全化、extern prototype出力。
- 別TUのC実装を用いるE2Eと利用手順。

### Out of Boundary

通常関数の名前保持規則、型変換・可変性・EO-POLICY、preludeのheader集合は変えない。
C側のABI不一致、未定義動作、FP環境を壊す実装は信頼境界の外であり、Cyanで実行時検出しない。

### Allowed Dependencies

AST/Token/TypeSyntax、既存のglobal索引・FunctionSignature・型検査、creservedの分類、
CNames/NameRegistry、ValidatedProgram、既存のcall評価計画、CapturedCommandを使う。新crateは追加しない。

### Revalidation Triggers

外部型の拡大、alias/link-nameやheaderの新設、外部名の長さ/予約集合変更、callのsensitivity変更、
moduleの到達可能性導入時は、名前安全化・評価順序・C ABIの検証をやり直す。

## Architecture

```mermaid
flowchart LR
    Parser --> Program
    Program --> Semantic
    Semantic --> ValidatedProgram
    ValidatedProgram --> CNames
    CNames --> CodeGenerator
    ValidatedProgram --> CodeGenerator
    CodeGenerator --> GeneratedC
    GeneratedC --> CCompiler
    ExternalC --> CCompiler
```

semanticが外部宣言を検証し、完成したsignatureを既存の索引に載せる。
codegenはValidatedProgramの確定済み情報だけを使う。CNamesからsemanticへの逆参照は増やさない。
stackは既存Rust 2024・標準library、標準C99以降、既存PowerShell runnerのまま。

## File Structure Plan

| Component | 対象ファイル | 責務 |
|---|---|---|
| ExternalSyntax | `src/ast.rs`, `src/parser.rs` | 外部宣言の表現・構文・回復。既存のextern tokenを再利用 |
| ExternalSemantics | `src/semantic.rs`, 必要なら`src/semantic/typing.rs` | 共通signature登録、外部型/名前/衝突の検証 |
| ExternalNames | `src/creserved.rs`, `src/cnames.rs` | 外部名の長さ規則、固定名占有と導入名の割当て |
| ExternalEmission | `src/codegen.rs` | 共通signature描画とextern prototype |
| ContractTests | `tests/extern_c_functions.rs`、既存Rust/snapshot test | 受理・拒否・互換性の観測 |
| LinkExecution | `tests/e2e/run_e2e.ps1`, `tests/e2e/cases/extern_*.cyan`, 同名`.c`, 対応する`tests/snapshot/expected/*.c` | 別TUのcompile/link/runと生成C回帰 |
| UsageAndEvidence | `docs/LANGUAGE_SPEC.md`, `README.md`, `README.ja.md`, steeringと本spec | 境界・利用手順・進捗・実測証拠 |

`extern`のtokenとkeyword登録は既存実装にあるため再利用し、新しい字句scannerは作らない。
Programの構築箇所はparserだけだったため、そこで新しい列を設定する。既存のtestを削除・弱化しない。
evaluation/validatedのbody走査は通常関数だけのまま維持し、外部専用のdummy bodyやplannerを作らない。

## Components and Interfaces

### ExternalSyntax

Service契約。`Program`に`extern_functions: Vec<ExternFunctionDecl>`を追加する。
`ExternFunctionDecl`はextern token、name、params、return_typeを持ち、本体を持たない。
parserは`extern`、値が`C`の文字列token、`fn`、既存の引数・戻り値文法、`;`を要求する。
通常fnと外部fnのheaderの共通処理は重複する範囲だけ再利用し、別の型文法は作らない。
トップレベル同期境界にexternを加え、不正なABI・`;`欠落・本体付きを位置付きで拒否する。

### ExternalSemantics

Service契約。通常関数の後に外部宣言を既存global索引へ登録し、既存入力のFunctionId順を保つ。
登録時は重複・型名との衝突・仮引数名・mutを通常関数と同じ検査へ通す。
型確定後に外部signatureをscalar/Unit-returnに限定する。診断があればValidatedProgramを作らない。
`type_call`・`resolve_callee`・期待型供給は共用し、外部名の別lookupを作らない。

外部名はASCII英字開始の英数字/underscore・31文字以内。
拒否集合は既存`classify_rejected(name, FileScope)`または`is_remapped(name, FileScope)`に一致する集合のみとする。
外部名と、`is_remapped`でない通常関数名の先頭31文字が一致する場合は外部宣言名で診断する。
比較は文字列全体が31文字未満ならその全体を使い、短い名前をprefix一致だけで拒否しない。
これは元から字面を保持する通常関数を、外部宣言の都合で改名しないための拒否である。

### ExternalNames

State契約。長さ31の定数は共有のC規則を持つcreservedへ置き、semanticとCNamesが使う。
source宣言の収集へ外部名と仮引数を加え、名前レジストリへ固定外部名を予約する。
外部関数名は改名entryを作らず、通常関数・仮引数などは既存の改名判定を使う。

外部宣言がある場合だけ、新たな割当て名の長さ上限を31にする。ない場合は従来の63を使う。
通常名を一律に切り詰めず、registryが割り当てる改名結果・helper・tempにだけ適用する。
外部宣言がある場合は、source宣言の完全名に加えて先頭31文字も占有集合へ登録する。
これにより、新しい短い割当て名が、長い通常関数名の有意prefixと一致する経路も避ける。
衝突時は接尾辞を含めて31文字以内で候補を作り、既存の完全一致検査で避ける。
これにより、接尾辞を32文字目以降だけで変え続ける探索を持ち込まない。

### ExternalEmission

Service契約。既存のtyped signature描画を通常fnと外部fnで共用する。
外部は`extern i32 c_sum(i32 x, i32 y);`、ゼロ引数は`extern void c_ping(void);`とする。
型の対応は既存どおりinteger typedef・`bool`・`void`。外部の本体は出力しない。
通常関数のbody列・callの値capture・短絡・loop lowering・trapの規則は変えない。
全Callは既存のsensitive分類を維持する。外部のexit/abort/非終了を独自trapへ変換しない。

### LinkExecution

Batch契約。通常E2E runnerで`<case>.cyan`と同じbasenameの`<case>.c`がある時だけ、
そのCファイルを別のsource引数として既存compile commandへ渡す。ないfixtureの動作は変えない。
生成Cへ外部定義を追記・置換しない。任意のcommandやlinker flagをfixtureから実行する仕組みは作らない。
C sidecarは`stdint.h`と`stdbool.h`により、同じC実装のexact-width型とboolを使う。
CapturedCommandの既存timeout・stdout/stderr・終了コード保持を維持する。

## Requirements Traceability

| Requirement | Components / 契約 |
|---|---|
| 1.1, 1.2, 1.3, 1.4, 1.5 | ExternalSyntax、構文・回復のRust test |
| 2.1, 2.2, 2.3 | ExternalSemantics、共通signatureと外部型検証 |
| 2.4, 2.5, 2.6, 2.7 | ExternalSemantics / ExternalNames、固定symbolと31文字境界 |
| 3.1, 3.2 | ExternalSemantics、既存call型検査と名前解決 |
| 3.3, 3.4, 3.5, 3.6 | ExternalEmission / LinkExecution、既存EOとC側counter/終了の観測 |
| 4.1, 4.2, 4.3 | ExternalEmission、prototypeのみ・未使用宣言のlink不要 |
| 4.4 | UsageAndEvidence、互換prototype・手順・信頼境界と到達可能性の制約 |
| 4.5 | ExternalNames / ExternalEmission、既存corpusのC同一性 |
| 5.1, 5.2, 5.3 | ContractTests / LinkExecution / UsageAndEvidence、全16構成と標準検証 |

## Testing Strategy

Rustではbaselineで失敗する意味のある外部call testを先に実行してREDを保存する。
受理は8整数端値/bool/Unit/省略return/ゼロ引数/前方呼出し、拒否はABI/本体/型/mut/重複/予約名/
非ASCII/長名/local shadow/arity/型不一致を検査する。診断は位置・C出力拒否・回復後の宣言を確認する。
外部名31文字と通常名`同じ31文字_more`の衝突拒否、導入名と外部名の衝突回避を固定する。

E2EではC側counterを使い通常callと混在した引数の順序、短絡、loop条件、先行するchecked trapを観測する。
外部Cの`exit(7)`は期待終了値7として検査し、Cyan trapの非0判定へ紛れ込ませない。
外部宣言だけで未使用ならsidecarなしでもlink成功する例を含める。
同名sidecarの追加後も、sidecarなしの既存全fixtureが動くことを標準E2Eで確認する。

最終検証は標準14段、外部fixtureの全16構成、既存評価順序の全16構成、fmt/clippy/cccc。
重いsuiteは1担当が直列で1回実行し、修正・不足した証拠だけ再実行する。
完全command・入出力・終了コード・compiler version・Cyan/C/sidecar/binary hashを
`target/test-logs/`へ残し、本specの検証記録から対象revisionと結ぶ。
