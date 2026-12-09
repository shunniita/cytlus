# Design Document

## Overview

`import`を含むprogramでだけ、codegenの前に「保持する集合」を求め、codegenはその集合に入る宣言・定義・helperだけを出力する。意味解析・診断・`CNames`の名前の割当ては全宣言のまま変えない（要件4.1–4.4）。出力の各列は従来の全体の列をfilterして作るので、内容と相対順序も変わらない（4.5–4.6）。`import`を含まない入力は保持の計算をせず、従来の経路をそのまま通る（4.8）。

### Goals

- 非rootの到達できない関数・使わないstruct・呼ばれない外部関数を出力しない。
- helper・停止の入口・配列wrapper・`str`の型定義を、保持する関数と型が使う分だけ出力する。
- 受理・診断・C名・出力の内容と順序を比較基準（`9077957`）と同じに保つ。

### Non-Goals

rootの宣言の除外、分割compile、関数pointer、保持を指定する属性、使わない宣言への警告、header・基本型の選択。

## Boundary Commitments

### This Spec Owns

- 保持する集合の計算（`Reachability`）: 保持する関数、保持する外部関数（canonicalのID）、使用される型、保持する演算site。
- 型検査中の関数ごとの使用型の記録（`UsedTypes`）。
- codegenの出力の選択（宣言・prototype・定義・helper・停止の入口・`str`の型定義・struct・配列wrapper・節の見出し）と、evaluation planの描画済み検査の対象の限定。
- 検証の入口と利用手順。

### Out of Boundary

字句・構文・名前解決・型検査の規則、診断の内容と順序、`CNames`の名前の割当て、helperの本文・停止の入口の本文・式と文の生成、評価順序、extern・export・repr(C)・freestandingの各契約。

### Allowed Dependencies

`ValidatedProgram`の既存の記録（`call_function_at`、`canonical_function`、`resolved_type_at`、`struct_fields`、`type_definitions`、`checked_operation_sites`・`float_operation_sites`・`bitwise_operation_sites`・`wrapping_operation_sites`、castの表、文字列の表）、`CNames`の既存の参照API、`ast`の`function_extent`相当のspan。新crateは追加しない。

### Revalidation Triggers

関数呼び出しの記録、extern統合、`type_definitions`の順序、helperの選択、停止の入口の条件、`CNames`の割当て、関数を値として扱う構文を変える変更は、本specの検証を再実行する。

## Architecture

### Existing Architecture Analysis

- codegenの出力は、header・基本typedef（固定）、停止の入口（`needs_trap`の集約）、helperの各節（`CNames`の全planまたは`checked_operations()`の全plan）、文字列（`CNames::strings()`がSomeならtypedefと比較・添字helper）、struct・配列wrapper（`type_definitions()`の依存順）、prototype、本体の順に出る。
- 演算のsite・呼び出し・let・仮引数の型はすべて`Span`をkeyに記録され、module-importsによりファイル間でspanは重ならない。関数外に実行する式はない（structのfieldは型だけ）。
- `call_function_at`は解決した宣言のIDを返し、canonicalへは寄せない。call siteの一覧APIはない。式ごとの型の表はない。
- 一時名とhelper名は全関数を通して採番されるので、名前の割当て前に関数を除くと番号が変わる。出力だけを除けば変わらない。
- codegenは最後に全evaluation planが描画されたことを検査するので、本体を出さない関数のplanは検査から外す必要がある。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    Typing -->|UsedTypes per function| Validated[ValidatedProgram]
    Validated --> CNames
    Validated --> Reach[Reachability]
    Reach -->|Keep set| CodeGenerator
    CNames --> CodeGenerator
```

`import`がなければ`Reachability`は「すべて保持」を返し、codegenの分岐は従来と同じ列を出す。

### Technology Stack

| Layer | Choice | Role |
|---|---|---|
| Compiler | 既存Rust 2024と標準library | 保持集合の計算と出力の選択 |
| Target | 標準C99–C23、1つのtranslation unit | 生成Cの形は従来どおり |
| Validation | Rust test、PowerShell runner | 出力の有無・比較基準との差分・実行 |

## File Structure Plan

| Component | Modified / new files | Responsibility |
|---|---|---|
| UsedTypes | `src/semantic/typing.rs`、`src/semantic.rs`、`src/validated.rs` | 型付けした式・束縛・仮引数・戻り値の解決型を、属する関数のspanごとに記録し、`ValidatedProgram::used_types_of(function)`で引けるようにする |
| Reachability | 新規`src/reachability.rs`、`src/lib.rs` | 保持する関数・外部関数・型・site集合の計算 |
| SelectiveCodegen | `src/codegen.rs`、`src/codegen/strings.rs`、`src/codegen/sequencing.rs` | 各出力列のfilter、停止の入口の条件、`str`の型定義と文字列helperの選択、節の見出し、描画済み検査の限定 |
| ContractTests | 新規`tests/reachability.rs` | 出力の有無、比較基準との差分、診断の不変 |
| BaselineFixtures | 新規`tests/reachability/baseline/`（比較基準の生成C） | 4.4–4.7の比較の基準 |
| ReachMatrix | `tests/modules/cases/<case>/`へcaseを追加、`tests/modules/run_matrix.ps1`へ`-Werror`と未定義externの扱いを追加 | 16構成の実行一致とlink |
| UsageAndEvidence | `docs/LANGUAGE_SPEC.md`、README 2本、steering、検証記録 | 利用手順 |

## Components and Interfaces

| Component | Intent | Requirements |
|---|---|---|
| UsedTypes | 式の型を関数ごとに残す | 2.2, 3.6, 3.8 |
| Reachability | 保持する集合を決める | 1.1–1.6, 2.1–2.3, 3.1–3.3, 3.6–3.9 |
| SelectiveCodegen | 集合に従って出力する。順序は「planの選択 → 停止の要否 → 選択したhelperの描画」とし、除くhelperを描画しない | 1.x, 2.x, 3.x, 4.4–4.9, 5.x |
| ContractTests・BaselineFixtures・ReachMatrix | 検証 | 4.x, 5.x, 7.x |
| UsageAndEvidence | 文書 | 6.x, 7.13–7.14 |

### UsedTypes

- `TypingContext`はlet・return・条件式などのたびに作り直されるので、集合は関数単位で`analyze_bodies`側が持ち、`BodyOutputs`と各`TypingContext`へ同じ集合への可変参照を渡す。`type_expression`が`Known(ty)`を返すたびに`ty`を加え、仮引数・戻り値・`let`の確定型も加える。structリテラルは`Struct(id)`、配列リテラルは`Array`型、文字列リテラルは`Str`として結果に現れるので、追加の分岐は要らない。`PendingInt`・`PendingFloat`は拾わないが、structと配列wrapperと`str`の判定には影響しない。
- 関数の型検査の終わりに、集合を関数の名前のspanをkeyに意味モデルへ保存し、次の関数の集合へ持ち越さない。`ValidatedProgram::used_types_of(name_span) -> &[ResolvedType]`を加える（順序は使わないので重複を除いた任意順）。
- `import`のない入力でも記録はするが、使わない（記録の追加は出力に影響しない）。

### Reachability

```rust
pub enum KeepSet {
    All,                                                         // importなし: 既存の列の候補を拒否しない
    Selected { functions: Vec<bool>, extern_canon: Vec<bool>, types: Vec<ResolvedType>, kept_ranges: Vec<Span>, uses_str: bool },
}
impl KeepSet {
    pub fn compute(validated: &ValidatedProgram) -> Self;        // importあり
    pub fn keeps_function(&self, id: FunctionId) -> bool;
    pub fn keeps_extern(&self, canonical: FunctionId) -> bool;
    pub fn keeps_type(&self, ty: &ResolvedType) -> bool;         // StructとArray
    pub fn keeps_site(&self, site: Span) -> bool;                // 保持する関数の範囲内か
    pub fn uses_str(&self) -> bool;
}
```

- `FunctionId`の番号は関数定義が先、externが後（既存の割当て）。
- 起点: rootの全関数定義と全moduleの`#[export]`関数。worklistで、保持する関数の本体のASTを走査し（`if`の両枝・loopの本体・短絡の右辺・引数・aggregateを含む全式）、各`Expression::Call`の`call_function_at(span)`を引く。関数定義なら保持に加えてworklistへ、externなら`canonical_function`を保持する外部関数へ加える。rootの全externも`canonical_function`で加える（1.5）。`wrapping_*`の組み込みは表に載らないので辺にならない。
- 関数の範囲は`function.token.span.start..function.body.close.end`（`cnames.rs`の`function_extent`と同じ）。`keeps_site`は保持する関数の範囲のいずれかに含まれるかで判定する。
- 使用される型: 保持する関数の`used_types_of`、保持する外部関数の仮引数・戻り値の`resolved_type_at`、rootのstructの`Struct(id)`を種にし、配列の要素と`struct_fields(id)`のfieldを閉包までたどる。`types`にはstructと配列の型だけを重複を除いて入れ（`ResolvedType`は`Hash`を実装しないので`Vec`と`contains`で足りる）、`str`は`uses_str`に記録する。保持する関数の本体の文字列リテラルは型付けの結果が`str`なので、UsedTypesで拾える（3.8）。

### SelectiveCodegen

各列は従来の全体の列を作り、`KeepSet`でfilterしてから出力する。列を保持するsiteから作り直さないので、初出順・型順などの既存の順序は変わらない（4.6）。

| 出力 | 選択の規則 |
|---|---|
| checked arithmetic helper | `checked_operations()`の各planを、`checked_operation_sites()`のうち`keeps_site`なsiteが1つでもそのplanを使う場合に残す |
| float・bitwise・wrapping helper | `CNames`の各`(plan, name)`を、対応する`*_operation_sites()`の保持siteがそのplanを使う場合に残す |
| cast helper | castの表を`(span, plan)`で引ける形で公開し、保持siteのplanを使う場合に残す |
| 文字列helper・`str`の型定義 | 比較・長さ・添字のsiteのうち保持するものから、比較・符号付き添字・符号なし添字の要否を求める。`string_support`に要否を渡し、`str`の型定義は`uses_str`のときだけ出す |
| 停止の入口 | 残したhelperのうち停止を呼ぶもの（checked、範囲検査付きcast、float除算、wrappingの除算・剰余、文字列の添字）が1つでもあれば出す。helperの選択と同じ集合から決めるので食い違わない（3.2–3.5） |
| struct・配列wrapper | `type_definitions()`を順に見て、`keeps_type`の定義だけを出す（既存の依存順を保つ） |
| prototype | 関数定義は`keeps_function`、externは従来のcanonicalの規則に加えて`keeps_extern` |
| 本体 | `keeps_function`の関数だけ。一時名の宣言は本体と一緒に出るので、別の選択は要らない |
| 節の見出し | struct節・prototype節は、filter後に1件以上あるときだけ見出しを出す（helper節は既存どおり） |
| evaluation planの描画済み検査 | 「要求されたplanが描画済みか」の最終検査だけを保持する関数の範囲内に限る。二重描画の検査は維持する |

`import`がなければ`KeepSet::All`がすべての候補を通すので、各filterは素通りし、出力は従来と同じ（4.8）。`--freestanding`も同じ`KeepSet`を使う（4.9）。

## Requirements Traceability

| Requirement | Components |
|---|---|
| 1.1–1.6 | Reachability, SelectiveCodegen |
| 2.1–2.3 | UsedTypes, Reachability, SelectiveCodegen |
| 3.1–3.10 | Reachability, SelectiveCodegen |
| 4.1–4.3 | 意味解析・診断を変えない（変更なし）、ContractTests |
| 4.4–4.9 | SelectiveCodegen（filterのみ）、BaselineFixtures |
| 5.1–5.6 | SelectiveCodegen, ReachMatrix |
| 6.1–6.9 | UsageAndEvidence（6.9は対象外の機能を提供すると書いていないことを確認する） |
| 7.1–7.14 | ContractTests, BaselineFixtures, ReachMatrix, UsageAndEvidence |

## Data Models

`KeepSet`と、意味モデルの関数ごとの使用型（名前のspan → `Vec<ResolvedType>`）。ほかのモデルは変えない。

## Error Handling

新しい診断はない。保持の計算は検証済みのprogramだけに行う。`Expression::Call`のうち`wrapping_plan_at`がSomeのものは組み込みの演算なので辺にしない。それ以外のcallは解決したIDを必須とし、欠落は内部の不変条件の違反としてrelease buildでもpanicする（既存のcodegenの`expect`と同じ扱い）。保持する側へ倒す汎用のfallbackは置かない。

## Testing Strategy

- **出力の選択（1.x–3.x、7.1）**: in-memoryの`ModuleSource`で、到達できない自己・相互再帰、呼ばれない非rootの`#[export]`、後の宣言だけが呼ばれる統合extern、rootのexternのsignatureだけが使うstruct、型注釈のない束縛の型・入れ子の配列・`str`のfield、宣言のないmoduleのimport、到達できない関数にだけある各helperと停止。生成Cに残る名前・残らない名前を確かめる。
- **比較基準（4.4–4.7、7.4–7.6）**: `9077957`の`cytlusc`で既存の全module case（`tests/modules/cases/*/main.cyt`）とtestの入力のCをhostedとfreestandingで生成し、入力・profile・基準revisionと組にして`tests/reachability/baseline/`に置く。期待値の作成に本機能の`KeepSet`を使わない。基準と本機能の出力から、宣言・定義・helperを完全な単位で独立に切り出し、本機能の各単位が基準の同じ単位とbyte単位で一致すること、単位の相対順序が基準と同じこと、空の節の見出しがないことを確かめる。行の部分列の比較だけには頼らない。
- **受理と診断（4.1–4.3、7.2–7.3）**: 既存の受理・拒否の入力（`tests/modules.rs`・`tests/modules_cli.rs`・E2E・snapshotの入力）を列挙したmanifestを作り、基準の受理結果・診断の列・拒否時のC不出力と照合する。保持しない宣言の型の誤り、使わないmoduleの読み込みの誤り、保持しない宣言どうしの固定名の衝突の入力を加える。
- **基準との実行比較（5.1–5.2）**: 基準の生成Cと本機能の生成Cを、同じ入力・profile・C構成・外部実装（必要な実装はすべて与える）でbuild・実行し、終了コードと標準出力が一致することを16構成で確かめる。
- **実行（5.3–5.6、7.7–7.11）**: module matrixへ、使わない関数・struct・未実装のextern・helperを持つcaseと、moduleの`#[export]`を別TUのCから呼ぶcaseを加え、16構成で`-Werror`を付けてbuild・実行し、flat版と比べる。未実装のexternの定義はlinkに渡さない。freestandingでは、到達できない関数にだけ検査があるcaseがhandlerなしでlinkでき、保持する関数の検査が失敗するcaseがhandlerを呼ぶことを確かめる。
- **単一ファイル（4.8、7.12）**: snapshot 120件の不変。
- **回帰（7.13–7.14）**: 標準検証14段、module・freestanding・repr(C)のmatrix、fmt・clippy・cccc。証拠（command・revision・compiler version・入力hash・stdout/stderr・終了コード）は、各runnerの既存の記録（`run_matrix.ps1`の`CapturedCommand`）を使い、検証の入口ごとに`target/test-logs/<runner>/<run-id>/`へ残す。

## Security Considerations

なし（入力の読み込みと出力先は変えない）。
