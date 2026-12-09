# Research & Design Decisions

---
**Purpose**: `core-type-checking-and-inference` の design を支える調査記録と設計判断の根拠。
design.md は結論だけを持ち、経緯と実測はここに残す。
---

## Summary

- **Feature**: `core-type-checking-and-inference`
- **Discovery Scope**: Extension（既存コンパイラパイプラインへの型検査パス追加）
- **Key Findings**:
  - 型検査が必要とする状態（束縛の型、シグネチャ、構造体スキーマ、カスケード抑止）は
    すべて `semantic.rs` の P4 本体走査の中に既にある。別パスを立てると同じ状態を二重に持つ
  - `if` は式位置で構文的に受理される（parser の prefix 分岐に登録済み）。R7 の拒否は
    型検査の責務にでき、R10.7（構文誤り時に型診断を足さない）とも整合する
  - `emission_for(span)` の消費箇所は codegen の 1 箇所のみ。`numeric_context` の撤去は
    「emission 表の出所を SemanticModel へ差し替える」だけで閉じる
  - 既存 19 fixture の配列使用はすべてローカルの注釈付き配列への添字で、新しい型規則でも
    診断なしに通る。`sum_array(arr: i32)` は `examples/array_test.cyan` のみ

## Research Log

### 型検査の挿入位置

- **Context**: 式に型を与えるパスをどこに置くか。新モジュールか、既存の意味解析の拡張か
- **Sources Consulted**: `src/semantic.rs`（P1–P4 の構造、`ScopeStack`、`BindingState`、
  `ExpressionOutcome`、`DeclarationTypes`）、先行 spec の design.md（依存方向）
- **Findings**:
  - `ScopeStack` は束縛の型を `BindingState::Initialized(ResolvedType)` として既に保持する
  - `analyze_expression` は `ExpressionOutcome { Resolved, Unresolved }` を返すだけで型を返さない。
    先行 spec が意図的にそうした（「この spec は式に型を付けない」）
  - カスケード抑止（`Invalid` 束縛、`Unknown` 型）の判断は P4 の走査に埋まっている
- **Implications**: P4 の走査を型を返す形に拡張する。別パスにすると `ScopeStack` の状態遷移
  （`Initializing` / `Invalid`）を二重に実装することになり、抑止規則がずれる

### `as` の構文統合

- **Context**: R5.1–5.8 の予約語化・優先順位・結合を既存 Pratt パーサへどう入れるか
- **Sources Consulted**: `src/parser.rs`（`Precedence` 列挙、`get_precedence`、
  `has_infix_parse_fn`、prefix 分岐）、`src/token.rs`（`lookup_ident`）
- **Findings**:
  - 優先順位は `Lowest < Assign < LogicalOr < LogicalAnd < Equals < LessGreater < Sum <
    Product < Prefix < Call` の全順序。`Cast` を `Product` と `Prefix` の間に足せば、
    R5.3（二項・代入より強い）、R5.4（単項が cast より強い）、R5.8（後置が cast より強い）が
    Pratt の機構だけで成立する。`-x as u8` は prefix が `Prefix` 優先度でオペランドを読むため
    `as` を取り込まず `(-x) as u8` になる
  - `as` の右は式ではなく型なので、連鎖 `x as i64 as u8` は infix ループの繰り返しで
    自然に左結合になる
  - `lookup_ident` は既に `mut` / `extern` / `import` を予約している。`"as"` の追加は 1 行
- **Implications**: 新 AST ノード `Expression::Cast`、`Precedence::Cast`、
  `parse_cast`（右辺は既存 `parse_type_syntax` を再利用し、型構文の guard を共有）で閉じる

### `numeric_context` 撤去の影響範囲

- **Context**: R「`numeric_context` の撤去」。何が壊れ、何を置き換える必要があるか
- **Sources Consulted**: `src/numeric_context.rs`、`src/validated.rs`、`src/codegen.rs:330`
- **Findings**:
  - 公開契約は `ValidatedNumericProgram::{program, emission_for}` と
    `validate_numeric_contexts` の 3 つ。消費者は `validated.rs`（合流と委譲）と
    codegen の `emission_for` 1 箇所
  - `IntegerEmission` 列挙は `numeric_context.rs` にあり、撤去すると置き場所を失う
  - `numeric_context` の受理規則「wide 整数は直接の `u64` 注釈付き let 初期値のみ」は、
    型が付けば「値が解決された型に収まるか」（R4）に包含される。ただし**受理範囲は広がる**:
    `fn f() -> u64 { return 18446744073709551615; }` は現在「unsupported wide context」で
    拒否されるが、新規則では return が期待型 u64 を供給し、値が収まるので受理される
  - 既存 E2E fixture（特に 19_numeric_fidelity）の wide リテラルはすべて直接の `u64` 注釈
    付き let なので、受理・出力とも変わらない
- **Implications**: `IntegerEmission` を `types.rs` へ移し、emission 表を `SemanticModel` が
  持つ。受理範囲の拡大は R4.1 の意図した帰結として design の Migration に明記する。
  numeric_context の単体テストはモジュールごと削除し、受理規則のうち生き残る部分
  （R10.2/10.3 の emission 規則）は semantic 側のテストとして引き継ぐ

### 実行時 trap の C 生成と移植性

- **Context**: R5.11–5.13。cast の動的範囲検査を C としてどう出すか、E2E で検証できるか
- **Sources Consulted**: `tests/e2e/run_e2e.ps1`（終了コード比較）、C 標準の `abort()` 挙動、
  設計レビュー（trap の自動実行 oracle が無い、との指摘）
- **Findings**:
  - `abort()` の終了コードはプラットフォーム依存（Linux は 134 = 128+SIGABRT、Windows は 3）。
    **具体値**を期待値と比較する形では移植可能に固定できない
  - しかし R5.11–5.13 が求めるのは実行時の振る舞いであり、C の字面テストだけでは
    oracle にならない。終了コードを「0 以外」で判定すれば、プラットフォームに依存せず
    実行時の trap を検査できる
  - trap fixture を「成功経路が exit 0 になる」形で書けば、非 0 の 1 判定で
    「trap が発火した」と「cast より後の文へ到達していない」の両方が示せる
  - `abort()` は `<stdlib.h>` の宣言が要る。E2E は gcc / clang とも
    `-Werror=implicit-function-declaration` 付きなので、include 漏れはエラーになる
  - corpus に `as` は 0 箇所。prelude へ無条件にヘルパや include を足すと
    19 snapshot 全件が書き換わる
  - オペランドの 1 回評価（R5.15）を実行時に数える手段は現在の Cyan には無い
    （可変な大域状態も出力手段も無い）。ヘルパ関数の引数渡しなら C の意味論が
    「実引数はちょうど 1 回評価」を保証する
- **Implications**: `run_e2e.ps1` へ `// expect: trap`（終了コード 0 以外）を追加し、
  trap fixture 2 件（main 内 / 呼び出し先内）を gcc・clang 両 lane で実行する。
  cast 用のヘルパと `#include <stdlib.h>` は**cast を使う入力に限って**出す
  （未使用なら従来と文字単位で同一）。R5.15 の oracle は「生成 C にオペランド式が
  ちょうど 1 回現れる」ことの単体テストとし、構造的保証（関数引数渡し）を根拠にする

### 浮動小数の数学的な値の判定

- **Context**: R4.22 は「数学的な絶対値」が最大有限値を超えるときの診断を求める。
  字句は直ちに `f64` へ parse するため、丸め後の値で判定できるかが問題になった
- **Sources Consulted**: Python `decimal` による厳密計算（scratchpad の float_verify.py）
- **Findings**（すべて実測）:
  - f64 の最大有限値 `(2^53−1)×2^971` は**厳密に整数**で、10進で 309 桁。
    f32 の `(2^24−1)×2^104` は 39 桁で、厳密値は `340282346638528859811704183484516925440`
  - 数学的に `f64::MAX + 1` にあたる10進リテラルは、f64 へ parse すると `f64::MAX` と
    **同じ有限値**へ丸まる。`is_finite()` でも `<= MAX` でも判定できない
  - 無限大へ丸まるのは数学値が `MAX + ulp/2`（ulp = 2^971）以上のときで、そこは既存の
    字句診断 `NumericLiteralOutOfRange` が既に拒否している。隠れ帯は `(MAX, MAX + ulp/2)`
  - **f32 側はさらに強い**: `f32::MAX + 1` にあたるリテラルの f64 parse は
    `f32::MAX` ちょうどへ丸め戻る。f64 payload との比較では +1 すら検出できない
  - 境界の桁列は「初期値 `2^53−1`（`2^24−1`）を10進桁ベクタ上で 971 回（104 回）倍加」で
    生成でき、厳密値と一致することを確認した。任意精度ライブラリは不要
- **Implications**: 権威情報は `Token.literal` の元字面。判定は10進桁列の厳密比較
  （整数部桁数 → 辞書式 → 残余桁）で行う。payload の `f64` は生成用に残す。
  正規化には3つの落とし穴があり、設計で契約として固定した：
  (1) 309 桁の数字列**単体は整数トークン**になり R4.22 の経路を通らない。境界テストは
  `.0` を付すか指数形で書く。(2) 指数を先に整数 parse すると `1e-99999999999999999999` の
  ような任意長指数で overflow する。かといって**生の桁数**で飽和させると、前置ゼロ付きの
  `1e+0000000000000000000000000000000000000001`（数学的には 10。字句が受理し f64 でも
  10.0 に parse されることを実測）を巨大指数と誤認して拒否する。符号と絶対値桁列に
  分けて前置ゼロを除いた後の桁数（18 桁超）で飽和させる。
  (3) ゼロ仮数（`0e999999999`）は指数がどれほど大きくても厳密に 0 なので、
  指数処理より前に判定する

### cast ヘルパ名の C namespace 衝突

- **Context**: 設計レビューの指摘。固定名 `cyan_cast_i32_to_u8` は通常の Cyan 識別子として
  書けるため、生成 C でユーザー名と衝突し得る
- **Sources Consulted**: `src/lexer.rs`（識別子の字句規則。`cyan_` 始まりに制約は無い）、
  現行 codegen（ユーザー識別子は C へ字面のまま通る）
- **Findings**:
  - 同名のユーザー関数 → C で再定義エラー。同名の仮引数・ローカル → C のスコープ規則で
    ヘルパ呼び出しが shadow され、「整数を関数として呼ぶ」型エラーの C になる
  - Cyan 側で接頭辞を予約する手は requirements に無い公開契約の追加になるため取れない。
    既存ユーザー名の mangling は snapshot 全件を書き換えるため取れない
  - 残る手は衝突回避：プログラム中の全識別子字面 + prelude 固定名の集合を避けて
    ヘルパ名を決定的に選ぶ（衝突するあいだ `_` を付加）。入力だけから決まるので再現的
- **Implications**: HelperNamer を codegen に新設。名前表は 1 箇所で作り、ヘルパ定義と
  呼び出し生成が共有する。衝突 fixture（関数名）を snapshot / E2E へ、仮引数・ローカルの
  衝突は単体テストへ置く

### 符号混在比較の C 変換規則

- **Context**: 設計レビューの指摘。「変換先の MIN/MAX と比較」という生成規則は
  C の usual arithmetic conversions を考慮していない
- **Sources Consulted**: C11 §6.3.1.8（usual arithmetic conversions）、実 C での検証
  （gcc -std=c11、scratchpad の uac_check.c）
- **Findings**（実測）:
  - `u64 value = 5` に対し、素朴な生成 `value < (i64)INT64_MIN` は `INT64_MIN` が
    `u64` へ変換されて `2^63` になり、**正常な小さい値 5 を範囲外と誤判定する**
    （wrong_rejects_5=1）。正しい生成 `value > (u64)INT64_MAX` は誤判定しない
    （right_rejects_5=0）
  - 符号と幅の 4 分類 × 幅の関係ごとに必要な比較は決まる。unsigned 変換元には
    下限検査がそもそも不要（値は常に ≥ 0）で、これが誤判定の構造的な排除になる
  - 各分類で必要な境界定数は変換元の型 S で表現可能なことが行ごとに証明できる。
    定数の最大は INT64_MAX なので、UINT64_C や INT64_MIN マクロに頼らず
    10進定数 + `(S)` cast で書ける
- **Implications**: 比較の生成は分類表（design の CastEmitter 節）を正本とし、
  全比較を S 型どうし + `(S)` cast 付き定数に固定する。境界ちょうどの E2E と、
  小さい正常値の `u64 → i64`（回帰ケース）を fixture に含める

### 既存テスト資産への影響

- **Context**: 型検査を入れると、型が不整合な既存テスト fixture が落ちる
- **Sources Consulted**: `src/semantic.rs` のテスト群、`tests/diagnostics.rs`、E2E fixture 19 件
- **Findings**:
  - E2E / snapshot の 19 fixture は全て単一型（i32 / u64 / bool）で書かれ、型検査を通る
  - 一方、先行 spec の**単体テスト**には型不整合な fixture が多数ある
    （例: `fn take(flag: bool) -> Inner { let local: u8 = 0; return 0; }` — `return 0` は
    Inner と不一致）。型が検査されなかった時代の書き方で、そのままでは RED になる
  - `numeric_context` の統合テスト（diagnostics.rs の numeric/semantic 合流テスト）は
    前提のモジュールごと消える
- **Implications**: タスクに「既存単体テストの fixture を型整合な形へ移行する」段を明示的に
  置く。移行は診断の期待値を弱めない（検査対象の性質は保ったまま型だけ揃える）

### 代入式の型

- **Context**: `Statement` に代入は無く、`Expression::Assign` が式として存在する。
  requirements は代入の右辺の型（R2.6）だけを定め、代入式自体の型を定めていない
- **Sources Consulted**: `src/ast.rs:191`、`src/parser.rs:571`、fixture 11/12（`arr[0] = 100;`）
- **Findings**: 代入は常に `Statement::Expression` 直下で使われている。値位置の代入
  （`let a = (b = 1)`）は文法上パースできる
- **Implications**: 代入式の型を `Unit` と定める。値位置に書けば既存の Unit 拒否規則
  （R3.5、注釈との不一致）が自然に働き、新しい診断種別を増やさずに閉じる

## Architecture Pattern Evaluation

| Option | Description | Strengths | Risks / Limitations | Notes |
|--------|-------------|-----------|---------------------|-------|
| 独立した typeck パス | semantic の後に型専用パスを追加 | 関心の分離が明快 | ScopeStack・抑止状態の二重実装。走査が2回になり診断順の統制が複雑化 | 不採用 |
| P4 walk の型化（採用） | `analyze_expression` を「型を返す走査」へ拡張 | 状態・抑止・診断順を1箇所に保つ。先行specの seam を最大限再利用 | semantic.rs が肥大。submodule 分割で緩和 | 採用 |
| AST への型注入 | 走査で AST ノードに型を書き込む | codegen が型を直接読める | AST の不変性が壊れ、span-keyed side table の既存方針と衝突 | 不採用 |

## Design Decisions

### Decision: 型検査は semantic の P4 走査を拡張し、submodule に分割する

- **Context**: 上記「型検査の挿入位置」
- **Alternatives Considered**: 独立パス / AST 注入（上表）
- **Selected Approach**: `analyze_expression` の戻り値を `ExpressionOutcome` から
  `TypeResult` へ置き換える。式の型付け・演算子規則・リテラル確定は
  `src/semantic/typing.rs`、全経路 return 解析は `src/semantic/returns.rs` へ分離
- **Rationale**: 型検査は名前解決と同じ走査・同じスコープ状態・同じ抑止規則を要する。
  走査を分けると仕様の「診断の選択と抑止」（共通規則）を2箇所で守ることになる
- **Trade-offs**: semantic 配下の規模は増えるが、モジュール境界（typing は ScopeStack を
  借用で受ける純粋な規則集）で読みやすさを保つ
- **Follow-up**: `ExpressionOutcome` の完全な置き換え（残すと2系統になる）

### Decision: 保留リテラル（Pending）方式で期待型伝播を実装可能にする

- **Context**: requirements 共通規則 1–5（期待型の供給と伝播、走査順非依存）
- **Alternatives Considered**:
  1. 完全な双方向型推論（Hindley-Milner 的単一化）— 仕様が求める範囲を大きく超える
  2. 2 パス走査（1回目で型収集、2回目で確定）— 走査順非依存は得られるが診断の重複管理が複雑
- **Selected Approach**: `TypeResult = Known(ResolvedType) | PendingInt | PendingFloat | Poisoned`。
  Pending は「確定待ちの接尾辞なしリテラルの Span 集合」を運び、期待型が届いた時点または
  既定型適用の時点でまとめて確定・値域検査・emission 記録を行う
- **Rationale**: 共通規則の実例（`1 + (2 + 3u64)` 全体が u64 等）がこの機構でちょうど再現でき、
  左右を独立に解決してから合流するため走査順非依存が構造的に保証される
- **Trade-offs**: TypeResult が型そのものより情報を持つが、確定を遅らせる場所が1箇所に集まる
- **Follow-up**: Pending が二項演算・単項マイナス・括弧を跨いで正しく合成されることの単体テスト

### Decision: `IntegerEmission` を types.rs へ移し、emission 表を SemanticModel が持つ

- **Context**: 上記「numeric_context 撤去の影響範囲」
- **Selected Approach**: リテラル確定時に「u64 型かつ値 > i64::MAX → Uint64Constant、
  それ以外 → LegacyDecimal」を記録（R10.2/10.3）。`ValidatedProgram::emission_for` の
  シグネチャは不変のまま、出所だけを差し替える
- **Rationale**: codegen 側の変更を最小化し、gate の accessor 契約を保つ
- **Trade-offs**: 受理範囲が広がる（return/引数/フィールドの u64 文脈で wide リテラルが通る）。
  これは R4.1 の意図した帰結で、既存 corpus には影響しない
- **Follow-up**: `numeric-literal-and-terminal-fidelity` の validation 16 ケース表を再実行して
  受理・拒否の不変を確認（Revalidation Trigger）

### Decision: cast の変換元型は SemanticModel の side table（CastPlan）で codegen へ渡す

- **Context**: `Expression::Cast` は変換先しか持たない。codegen は `f() as u8` や
  `(a + b) as u8` の変換元型を知る手段が無く、放置すると型検査の再実装になる
  （設計レビューの指摘）
- **Alternatives Considered**:
  1. AST の Cast ノードへ解決済みの変換元型を書き込む — AST 不変の方針と衝突
  2. codegen が式を再型付けする — 型規則が2箇所に分かれ、必ずずれる
  3. span-keyed side table（採用）— 先行仕様の `resolved_type_at` / `emission_for` と同じ形
- **Selected Approach**: 型検査が cast を受理した時点で、cast 式全体の Span を鍵に
  `CastPlan { source, target }` を記録する。gate に passthrough accessor
  （`cast_plan_at` / `integer_cast_pairs`）を追加し、ヘルパ集合は決定的順序で公開する
- **Rationale**: 既存の side table パターンの延長で、依存方向（codegen は gate 経由のみ）を
  保ったまま必要十分な情報だけが渡る
- **Trade-offs**: gate の accessor が 2 つ増える（「既存 accessor 不変」は保つ）
- **Follow-up**: ヘルパ出力順が入力の書き方に依存しないことのテスト

### Decision: cast の trap は使用時のみ prelude ヘルパを出す

- **Context**: 上記「実行時 trap の C 生成と移植性」、R10.1（19 fixture 文字単位不変）
- **Selected Approach**: `as` を含まない入力の生成 C は従来と完全に同一。cast を含む場合のみ、
  (変換元, 変換先) の組ごとの検査付きヘルパを prelude 直後に出し、変換式は
  ヘルパ呼び出しとして生成する。ヘルパは範囲検査に失敗すると `abort()` する
- **Rationale**: オペランドの1回評価（R5.15）は関数引数渡しで構造的に保証される。
  インライン展開（三項演算子）だと一時変数の導入が必要になり、文の形が崩れる
- **Trade-offs**: 生成 C に関数が増えるが、使用時のみなので既存出力に影響しない
- **Follow-up**: trap の E2E は終了コードの具体値でなく「0 以外」で判定する
  （`// expect: trap`。runner 拡張とあわせて設計本文に記載）

### Decision: `examples/array_test.cyan` はローカル配列だけの形へ書き換える

- **Context**: R6.2 で `sum_array(arr: i32)` の `arr[i]` が診断対象になる。
  配列引数は array-parameter-semantics まで書けないため、関数へ渡す形は修正不能
- **Selected Approach**: 合計ループを `main` 内へ移し、ローカルの `[i32; 5]` を直接添字する
  例として書き換える（削除ではなく、配列の例を残す）
- **Rationale**: roadmap の Known Broken Artifacts が本 spec での解消を予定している

### Decision: 代入式の型は `Unit`

- 上記 Research Log「代入式の型」のとおり。新しい診断種別を導入せず既存規則で閉じる

## Risks & Mitigations

- **既存単体テストの大量 RED** — 型不整合な fixture の移行タスクを独立させ、
  「診断の期待値を弱めない」を移行の受入条件にする
- **診断文言の変更が既存 diagnostics.rs テストを壊す** — numeric_context 由来の文言
  （unsupported wide context 等）は前提ごと消えるため、対応テストはモジュール削除と同時に
  semantic 側の等価テストへ置き換える
- **期待型伝播の実装が走査順に依存してしまう** — 左右独立解決→合流の構造を typing.rs の
  関数分割で強制し、対称性の単体テスト（左右を入れ替えた入力で同じ診断）を置く
- **prelude 変更の取りこぼしで snapshot が割れる** — cast ヘルパは「使用された組」の集合から
  生成し、空集合なら 1 バイトも出さないことをテストで固定する
- **ヘルパ名の衝突回避が非決定的になる** — 名前の選択は入力ソースの識別子集合だけから
  決め、乱数・HashMap の走査順・コンパイル順に依存させない。同一入力の再コンパイルで
  生成 C が変わらないことは snapshot が検出する
- **比較生成の分類漏れ** — 8 行の分類表を正本とし、分類ごとの生成形を単体テストで
  1 行ずつ固定する。表に無い比較（特に unsigned 変換元の下限）が現れたら即 RED になる

## References

- 先行 spec: `.kiro/specs/type-system-and-semantic-analysis/design.md`（依存方向・gate 契約）
- steering: `.kiro/steering/tech.md` Numeric Semantics（数値意味論の正本）
- `numeric-literal-and-terminal-fidelity/validation-2026-08-20.md`（受理・拒否の再検証手順）
- C11 §6.3.1.3（整数変換）、§7.22.4.1（abort の異常終了）
