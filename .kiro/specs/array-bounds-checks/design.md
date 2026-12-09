# Design Document

## Overview

型検査が配列アクセスごとに、添字が範囲内の整数定数式か（`Constant`）、実行時の検査が要るか（`Runtime`、添字の符号と配列の長さ）を記録する。整数定数式で範囲外なら診断し、範囲内なら何も出さない。整数定数式でない添字は「範囲の検査site」として記録し、codegenは`str`の添字と同じ形の検査helperを通して添字を使う。入れ子のアクセスで外側の段の検査を内側の段の添字より先に完了させるため、範囲の検査siteを評価計画の「停止しうる演算」に加える。module-reachabilityは既存の`keeps_site`でsiteを選ぶ。

### Goals

- 整数定数式の範囲外の添字をcompile時に拒否する。
- 実行時に範囲外になる添字で、要素へ触れる前に共通の停止の入口を呼ぶ。
- 範囲内の整数定数式だけの入力の生成Cを変えない。

### Non-Goals

slice、`str`の添字の変更、release時の無効化、整数定数式以外の静的な範囲の証明。

## Boundary Commitments

### This Spec Owns

- 配列アクセスの範囲の記録（`BoundsSite`）と、整数定数式の範囲外の診断。
- 検査helper（`cytlus_index_i64`・`cytlus_index_u64`）の名前の割当て・本文・選択。
- 範囲の検査siteを停止しうる演算として評価計画へ加えること。
- 検証の入口（定数の診断、16構成の境界値、評価順序、freestanding）と文書。

### Out of Boundary

型検査の規則、既存の定数の診断、評価順序の規則そのもの、停止の入口の本文、配列の値の表現、module-reachabilityの起点と辺。

### Allowed Dependencies

`typing::type_index_access`、`eval_integer_const`、評価計画（`semantic/evaluation.rs`）と`codegen/sequencing.rs`の段の捕捉、`CNames`のhelper割当て、`str`の添字の実装（形の手本）、`KeepSet::keeps_site`。新crateは追加しない。

### Revalidation Triggers

評価計画の段の捕捉、代入のanchor、helperの選択、停止の入口の条件、`str`の添字の実装を変える変更は、本specの検証を再実行する。

## Architecture

### Existing Architecture Analysis

- 添字の型付けは`type_index_access`に集まる。代入先も同じ入口を通る。配列の長さは`ResolvedType::Array { length: u64 }`にある。
- `eval_integer_const`は整数リテラルと単項`-`だけを`i128`へ評価する（括弧はASTに残らない）。
- 生成Cの添字は、通常の読み出し（`codegen.rs`）と、場所・入れ子の投影（`render_rooted_projection`）の2か所で`.cytlus_items[index]`になる。代入はanchorごとに要素のアドレスをpointer tempへ保存する。
- `str`の添字は`StringIndexPlan { signed }`を記録し、`cytlus_str_at_i64`・`cytlus_str_at_u64`が範囲を検査して停止の入口を呼ぶ。評価計画は`str`の添字を停止しうる演算として扱うが、chainの末尾だけを前提にしている。
- 評価計画はchainの停止しうる添字のうち最後以外を捕捉する。検査helperを添字の位置に置くだけでは、`m[f()][g()]`で`f()`の値の検査を`g()`の評価より先にできない。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    Typing -->|BoundsSite / 定数の診断| Semantic
    Semantic -->|停止しうる演算としての計画| Evaluation
    Validated --> CNames -->|helper名| CodeGenerator
    Evaluation --> CodeGenerator
    KeepSet -->|keeps_site| CodeGenerator
```

## File Structure Plan

| Component | Modified / new files | Responsibility |
|---|---|---|
| BoundsTyping | `src/semantic/typing.rs`、`src/semantic.rs`、`src/validated.rs` | `BoundsSite`の記録、定数の範囲外の診断、`ValidatedProgram`からの参照 |
| BoundsPlanning | `src/semantic/evaluation.rs` | 範囲の検査siteを停止しうる演算に加え、読み出しの段の捕捉と代入のanchorを広げる |
| BoundsCodegen | `src/cnames.rs`、`src/codegen.rs`、`src/codegen/sequencing.rs`、新規`src/codegen/bounds.rs` | helperの名前・本文・選択、添字の描画、停止の入口の要否 |
| ContractTests | 新規`tests/array_bounds.rs` | 診断・生成Cの形・互換性 |
| BoundsMatrix | 新規`tests/array_bounds/`（case・runner） | 16構成の境界値・評価順序・freestanding |
| UsageAndEvidence | `docs/LANGUAGE_SPEC.md`、README 2本、steering、検証記録 | 利用手順 |

## Components and Interfaces

### BoundsTyping

```rust
pub enum BoundsSite { Constant, Runtime { signed: bool, length: u64 } }
impl ValidatedProgram { pub fn bounds_site_at(&self, access: Span) -> Option<&BoundsSite>; pub fn bounds_sites(&self) -> &[(Span, BoundsSite)]; }
```

- `type_index_access`の入口で`before = diagnostics.len()`を取り、配列と添字を型付けして既存の受理条件を検査する。配列型と整数型として成功し、件数が`before`と同じ場合だけ、定数の範囲の判定とsiteの記録をする。差はそのaccessの型付けの間だけで測るので、同じ関数の先行する無関係な診断は1.1・1.2を抑えない（要件1.4）。
- `eval_integer_const(index)`が値を返す（整数定数式）なら、値が`0 <= v < length`なら`Constant`、外なら範囲外の診断（長さを含む）を添字の位置に出す。返さないなら`Runtime { signed, length }`。
- 記録はaccessのspan（`IndexAccess`のspan）をkeyにする。代入先・入れ子・呼び出し結果も同じ入口を通るので、追加の経路は要らない。

### BoundsCodegen

- helperは2つ。`str`と同じく符号で分け、添字の型の幅によらず広い型で受けるので、`-Wtype-limits`などの比較の警告が出ない。

```c
static uint64_t cytlus_index_i64(int64_t index, uint64_t length) { if (index < 0 || (uint64_t)index >= length) { cytlus_trap(); } return (uint64_t)index; }
static uint64_t cytlus_index_u64(uint64_t index, uint64_t length) { if (index >= length) { cytlus_trap(); } return index; }
```

  名前は`CNames`が全siteから割り当て（到達性で変えない）、本文の停止の名前は既存の`trap`を使う。
- 添字の描画は、`Runtime` siteなら`.cytlus_items[cytlus_index_i64(idx, 3u)]`（符号なしは`u64`版）、`Constant`なら従来どおり。呼び出しの位置でcastを書かない（`int64_t`という名前の仮引数・localは受理されており、castが成り立たない）。各幅の符号付き・符号なしの値はhelperの仮引数の型へ値を保って暗黙に広がる。2か所の描画点（通常の読み出しと`render_rooted_projection`）で同じhelperを呼ぶ。
- 評価計画で検査済みとして捕捉した添字（`t = cytlus_index_…(idx, n)`）は、投影では`t`をそのまま使い、もう一度包まない。捕捉には「検査済み」の印を持たせ、未検査の捕捉と区別する。
- helperの選択は、保持するsiteの`Runtime`の符号から要否を決め、`needs_trap`に加える（module-reachabilityの既存の選択の順序「planの選択 → 停止の要否 → 描画」に従う）。

### BoundsPlanning

生成上の不変条件を次のとおりに定める。読み出しは「rootの完成 → 第1段の添字の評価と検査 → 第2段 → … → 要素」。代入は「各`Runtime`段の場所の評価と検査 → 右辺の完成 → store」。

- 読み出しの段の選択（`evaluation.rs`の`self.expression(index)`を基準にする箇所）に、access自身の`Runtime`の検査を停止しうる演算として加える。後の段があるとき、`Runtime`段の添字を`t = cytlus_index_…(添字, 長さ)`として捕捉する（`str`の添字の「chainの末尾だけ」の前提を配列の各段へ広げる）。
- 代入は、非配列の代入先の`AssignmentPlace`と、配列型の要素への代入の`ArrayAssignPlan.anchors`の両方で、すべての`Runtime`段をanchorにし、`p = &a.cytlus_items[cytlus_index_…(i, n)]`で右辺（配列型の代入では右辺の構築のprefix）より先に場所の評価と検査を完了させる。添字が識別子でも省かない。
- 評価計画の完全性の検査（期待する捕捉とanchorを`sensitive(index.span())`から再計算する箇所）も、同じく`Runtime`の検査を停止しうる演算として数える。
- `Runtime`のaccessを含む式は、親の`OrderedValues`・`OrderedAggregate`へ停止しうることを伝える。aggregateをrootにする読み出し（`Box { items: [mark()] }.items[i]`）は、rootをbackingへ構築してから検査する。
- 計画を作らず描画点でhelperを呼ぶだけにしてよいのは、読み出しで、段が1つで、rootが安定した場所（束縛またはその投影）か既にbackingへ構築済みで、添字に停止しうる演算がない場合に限る。代入には適用しない。
- 短絡・分岐の中のprefixは既存どおりアクセス式の内側に置き、未到達なら実行しない。
- 範囲内の`Constant`の添字は、既存の捕捉とanchorの選び方を変えない（生成Cの互換性）。

## Requirements Traceability

| Requirement | Components |
|---|---|
| 1.1–1.9 | BoundsTyping |
| 2.1–2.6、2.15–2.19 | BoundsCodegen |
| 2.7–2.14 | BoundsPlanning, BoundsCodegen |
| 3.1–3.8 | BoundsTyping（`Constant`は描画を変えない）, ContractTests |
| 4.1–4.4 | UsageAndEvidence |
| 5.1–5.17 | ContractTests, BoundsMatrix, UsageAndEvidence |

## Error Handling

範囲外の診断は1件で、既存の型の診断と重ねない。`Runtime` siteの検査の失敗は既存の停止の入口を呼ぶ（hostedは`abort`、freestandingはhandlerを1回呼んで戻らない）。

## Testing Strategy

- **定数（1.x、5.1–5.3）**: `a[(5)]`・`a[-(1)]`・`a[2]`・`a[1 + 2]`・`a[1 / 0]`・`a[256u8]`、代入先、出力されない関数の中、先行する無関係な誤りの後に置いた範囲外の添字2件（両方を診断する）、診断の位置・件数・C不出力。
- **名前（2.x）**: `int64_t`・`uint64_t`という名前の仮引数・localを持つ関数の中の`Runtime`の添字。
- **生成Cの形（2.x、3.1）**: `Constant`は従来どおり、`Runtime`は符号に応じたhelperを通る、helperと停止の入口は保持するsiteがあるときだけ出る。
- **実行（5.4–5.12）**: 符号付き・符号なしの各幅の境界値、長さ300に`i8`（0と127は正常、-1は停止）と`u8`（最大値が長さ未満なので停止しない）、小さい配列に`u64`の2^63と最大値、アクセスの形（`a[i] = b`、`a[i][j]`、`a[i].f`、`s.items[i]`、`make()[i]`、`make().items[i]`、for文の各節）、副作用のある式の評価の回数と順序、停止の経路での後段・右辺の未評価、freestandingのhandlerの1回の呼び出しと非復帰。16構成で`-Wall -Wextra -Werror`。
- **互換性（5.13–5.15）**: 非定数の添字を含む11件のsnapshot（`12_loop_array`、`63_expression_parentheses`、`74_bitwise_operators`、`79`・`81`・`82`・`83`・`86`、`eo_aggregate_order`・`eo_place_order`・`eo_read_order`）は意図した更新として差分を確かめる。それ以外のsnapshotの不変と、全E2Eの結果の不変。旧い生成Cや計画の形を直接assertしているRustのtest（`tests/evaluation_order.rs`の添字の捕捉・3段のアクセス・識別子の添字の代入など）も更新し、順序と単回評価のassertは弱めない。評価順序のmatrixは`tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23`で16構成を明示して実行する（標準検証の中の既定はC11の4構成）。新しい`tests/array_bounds/`のrunnerとは入口を分ける。
- **回帰（5.16–5.17）**: 標準検証14段、module・freestanding・repr(C)・reachabilityのlane、fmt・clippy・cccc。証拠（revision・compiler version・command・stdout/stderr・終了コード・構成ごとの結果）は、新しいrunnerが`run_matrix.ps1`と同じ`CapturedCommand`の記録で`target/test-logs/array-bounds/<run-id>/`へ残し、統合taskの検証記録から参照する。

## Security Considerations

範囲外の読み書きをCの未定義動作から停止へ変える。release時の無効化は提供しない。
