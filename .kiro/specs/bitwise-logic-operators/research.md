# Research & Gap Analysis

> 現行の検証方針は末尾の「Independent Review — 2026-09-23」とdesign.mdを参照する。先行記録の専用bitwise lane・生成Cへの追跡処理挿入・fixture名による厳格警告の切替は撤回済み。

## 調査対象と基準版

- 調査日: 2026-09-20。対象: `bitwise-logic-operators` の承認済み要件 R1–R6、計59項目。
- checkout: `spec/bitwise-logic-operators`、HEAD `901dc2e9d8b2b99fe737c0c867feb86096b78999`。
- 要件は未追跡ファイルのため、HEADだけでは対象版を特定できない。以下のSHA-256を基準とする。

```text
requirements.md: F41E2079406280AA036CB960D0EFC78B25B9F3F94CC1C8087D9F9A9557A58395
spec.json:       01F45DF427A7EDC3DDCD4D788FD13B835EB4181C347C80271AF20147417A5333
```

承認の根拠は [spec.json](spec.json) の `requirements.approved: true` と、[requirements-review.md](requirements-review.md) の2026-09-20の全体承認記録。設計・タスクは未生成・未承認である。要件冒頭と roadmap の「未承認」はこの記録と食い違う古い説明として扱う。本調査では要件本文や承認状態を変更しない。

本書は実装差分の調査であり、設計の承認や実装完了の判定ではない。新しい対象C処理系の制限、定数畳み込み、複合代入、boolへのビット演算、言語全体の評価順序改修は追加しない。

## 分析の要約

- 4演算子はすべて現行コンパイラの字句解析で拒否される。既存機能の修復ではなく、字句解析からC生成までの追加が必要。
- Pratt parser、既存の前置・二項AST、整数型検査、未確定リテラルのグループ、命名レジストリ、左辺一時変数による評価順序の仕組みを再利用できる。
- 未確定リテラルを含む `~` は既存の単項 `-` の処理をそのまま複製できない。外側で判明する型を受け取るまで演算計画を保留する経路が必要。
- 現行の演算計画は `CheckedOp` と停止用helperを前提とする。単に列挙値を追加すると、ビット演算だけのプログラムへ不要な停止処理を導入する。
- 実装の規模は **M**、リスクは **Medium**。ハイブリッド案を比較の第一候補とするが、型確定経路とCの整数拡張を含む正当性を設計で確認してから方式を決める。

## 既存資産と不足

### 字句・構文解析

| 資産 | 現状 | 必要な差分 |
|---|---|---|
| [token.rs](../../../src/token.rs) `TokenType` | `&&`、`\|\|`、`!`、shiftは存在。単独の4演算子はない | 4トークンを追加 |
| [lexer.rs](../../../src/lexer.rs) `next_token` | 単独の `&`、`\|` は未知文字。`^`、`~` も未知文字 | 既存の2文字トークンを優先しつつ、単独形を受理 |
| [parser.rs](../../../src/parser.rs) `Precedence`、`get_precedence` | 比較の直上がshift | 比較とshiftの間へ弱い順にビット和・排他的和・ビット積を配置 |
| 同 `parse_prefix`、`parse_infix`、`has_infix_parse_fn` | 前置は `!`、`-`。二項演算子は列挙で判別 | `~` を既存Prefix順位へ追加し、二項3演算子の全判別箇所を更新 |
| [ast.rs](../../../src/ast.rs) `Expression::Prefix/Infix` | 演算子は文字列で保持 | 現行表現で4演算子を保持できる。新ASTや全演算子enumへの移行は必須でない |

根拠箇所: `token.rs:41–180`、`lexer.rs:92–289`、`parser.rs:29–57,506–767`、`ast.rs:154–177`。
`parse_infix` は現在の順位で右辺を解析するため、既存の左結合処理を再利用できる。結合方向は値だけでは検証できないため、既存のshift構文木テスト（`parser.rs:1197–1214`）を参照する。テスト用 `expression_shape`（1688–1704）は現在Infixまでなので、`~` の形を検査するにはPrefix対応が必要。

### 型検査と演算計画

[semantic/typing.rs](../../../src/semantic/typing.rs) の `BinaryKind`（944–1001）は、演算子分類・許容型・結果型をまとめている。整数専用判定、左右同型の診断、期待型の伝播を拡張できる。`type_prefix`（1069–1116）は `!` と `-` のみで、符号なし整数も受理する `~` の経路が不足している。

特に注意する接続は次のとおり。

1. `TypeResult::PendingInt.operations`（174–181）とグループ統合（349–368）は、型未確定の演算を保持する。しかし確定処理（398–479）は全演算を `PendingIntOp::checked()` から `ArithmeticPlan` へ変換する。ビット演算の保留・確定を追加する必要がある。
2. `(~1) & 3u8`、`~(1 | 2) & 3u8` の内側は外側の `u8` を受け取る必要がある。単項 `-` の `operand_type` → `resolve_value` → `finalize_operand` 経路をそのまま使うと、早期に既定の `i32` へ確定する可能性がある。これは追加実装時の制約であり、現行機能の不具合との判定ではない。
3. `eval_integer_const`（28–36）は整数リテラルと単項 `-` に限定される。ビット演算を追加しない。最小負数リテラルを扱う `innermost_numeric_literal`（683–691）にも `~` を混ぜない。
4. [types.rs](../../../src/types.rs) の `CheckedOp`／`ArithmeticPlan`（113–135）、[semantic.rs](../../../src/semantic.rs) の計画保持（295–308）、[validated.rs](../../../src/validated.rs) の公開境界（55–69）を通して、検証済みの型・演算情報をC生成へ渡す必要がある。C生成側で独自に型を再推論する必要はない。

### C生成・命名・評価順序

[codegen.rs](../../../src/codegen.rs) はchecked計画が空でなければ停止入口を出力する（319付近）。helper生成（356–375）も停止入口を要求する。[cnames.rs](../../../src/cnames.rs) は `Neg` 以外のchecked演算へ二項用一時変数を割り当てる（163–199）。したがって `CheckedOp` に4値を足すだけでは、停止の要否と単項・二項の区別が正しくならない。

一方、二項checked演算の `(temp = lhs, helper(temp, rhs))` という形（`codegen.rs:648–654`）は、左辺の完了後に右辺を評価し、各オペランドを一度だけ評価するために再利用できる。前置演算は単一引数のhelper呼出しが候補となる。ビット演算そのものは停止させず、オペランド内の算術やshiftが持つ停止は維持する。

[codegen/arithmetic.rs](../../../src/codegen/arithmetic.rs) のshift実装（155–164付近）は、符号なしのビット列から範囲内の算術で符号付き値へ戻す既存例である。ただし4演算子のhelperは存在せず、特に `~` と整数拡張について別途証明が必要。

`CBinaryOp` とCの順位（`codegen.rs:12–56`）、括弧警告の分類（103–124）にもビット演算はない。すべてhelper呼出しへ下げる案では、既存のPostfix／Comma表現を使える可能性があり、C二項演算子enumの拡張は必須ではない。直接C演算子を出力する案では、Cyanとは異なるCの順位と警告回避の括弧を追加しなければならない。

導入識別子は既存 `NameRegistry`（`cnames.rs:95–139`）で確保する。未使用helperや名前を無条件に登録すると、出力自体がなくても衝突解決や名前の順序を変え得る。既存のsite順序（187付近）と使用時だけのhelper生成を維持することが、R6.2の文字単位の互換性に必要。

### 検証基盤

- [tests/arithmetic_checks.rs](../../../tests/arithmetic_checks.rs) には、shift helperの配置・評価順序の生成形・未使用helperが出ないことのテストがある（113–146）。ビット演算の非停止と未使用時の不変性を検証する型として再利用できる。
- 現在の [E2E入力](../../../tests/e2e/cases) は73件、[C snapshot](../../../tests/snapshot/expected) は73件。4演算子は未導入であり、これらは新機能の受入証拠ではなく既存挙動の回帰基準となる。
- [parentheses runner](../../../tests/parentheses/run_parentheses.ps1) は算術・浮動小数・比較・論理の組合せを扱い、shiftとビット演算の組合せは未収録。gcc／clang、C99／C11／C17／C23、O0／O2で警告と値を確認する仕組みを持つ。
- 同runnerの `IntegerValue`（24–34）はdoubleを使う。全幅 `u64` の期待値計算へそのまま拡張できない。小さい値による構文・警告検査と、整数精度を保った全幅の値検査を分ける必要がある。
- 同runnerは [float runner](../../../tests/float/run_float.ps1) から呼ばれ、検証資産のhash対象でもある。固定の型付きケース数311（parentheses runner:209）を含め、拡張時には件数・証跡の契約も確認する。
- [compact runner](../../../tests/run_compact.ps1) と [CI](../../../.github/workflows/ci.yml) に既存の直列検証経路がある。CIはGCC14／Clang18を設定し、E2EではC11／C23とO0／O2を検査する。新しい専用laneを作るなら呼出し元への接続も必要。
- [Cargo.toml](../../../Cargo.toml) に外部依存はなく、今回の差分のために新規ライブラリを導入する必然性は見つからなかった。

## 今回の実測

`cargo build --bin cyanc --quiet` は終了コード0。現在のソースから生成した `target/debug/cyanc.exe` に、ファイル入力で10ケースを与えた。各入力・標準出力・標準エラー・終了コードはローカルの [summary.json](../../../target/gap-analysis/bitwise-logic-operators/20260920T015201Z/summary.json) と同じディレクトリへ保存した。`target/` の記録は恒久的な仕様資産ではないため、主要結果をここにも残す。

| 入力の中心部分 | 終了コード | 結果 |
|---|---:|---|
| `let x: i32 = 1 & 3;` | 1 | `&` が未知文字、C出力なし |
| `let x: i32 = 1 \| 3;` | 1 | `\|` が未知文字、C出力なし |
| `let x: i32 = 1 ^ 3;` | 1 | `^` が未知文字、C出力なし |
| `let x: i32 = ~1;` | 1 | `~` が未知文字、C出力なし |
| `let x: bool = true && false \|\| !false;` | 0 | Cを出力 |
| `let x: i32 = !1;` | 1 | `!` は `i32` を受理しない、C出力なし |
| `let x: i8 = 1i8 << (4 + 4);` | 0 | Cを出力。定数式扱いでの事前拒否はない |
| `let x: i8 = 1i8 << 8;` | 1 | shift量8は0–7の範囲外、C出力なし |
| `let n: u8 = 1; let x: i8 = 1i8 << n;` | 1 | `expected i8, found u8`、C出力なし |
| `let x: i32 = 1i32 << 2;` | 0 | Cを出力 |

今回の実測はCyanコンパイラの受理・診断・C出力まで。生成Cのコンパイル・実行や停止の実測、全検証セットの再実行は行っていない。新しいビット演算の受入成功を示す結果ではない。

## 要件と資産の対応

表中の `R番号.項番` は [requirements.md](requirements.md) のAcceptance Criteriaを指す。`Missing` は追加が必要な機能、`Unknown` は設計調査が必要な事項、`Constraint` は維持する既存契約。範囲表記を含め、59項目すべてを以下へ対応付けた。

| 要件 | 既存資産 | 差分・制約 |
|---|---|---|
| R1.1–2 | TokenType、lexer、Prefix/Infix AST、Pratt parser | **Missing**: 4トークンと構文分岐 |
| R1.3–5, R1.9 | BinaryKind、type_prefix、型不一致診断 | **Missing**: 整数専用・左右同型の適用。bool／float等でCを出力しない |
| R1.6–8 | 期待型伝播、PendingInt、整数型情報 | **Missing / Unknown**: 演算結果の型保持と `~` を含む遅延確定 |
| R1.10 | `&&`、`\|\|` の字句解析とbool型検査 | **Constraint**: 2文字トークン、`!` のbool専用を維持 |
| R2.1–4 | Precedence、parse_infix／parse_prefix | **Missing**: 承認済み順位と左結合の登録 |
| R2.5–14 | parserテスト、E2E、parentheses lane | **Missing**: 要件の区別可能な値例を追加 |
| R2.15 | expression_shape、shiftの構文木テスト | **Missing**: 各二項演算子の左結合をASTで検証 |
| R3.1–7 | 整数型情報、shiftのビット列変換 | **Missing / Unknown**: 8整数型×4演算の幅・符号を保存する生成式 |
| R3.8–10 | 複数C処理系・最適化のlane、既存shiftの実装手法 | **Unknown / Constraint**: C規格に基づく正当性。対象処理系への新制限で代替しない |
| R4.1–4 | checked計画と停止helper | **Missing**: ビット演算用の非停止経路。型不正まで受理する意味ではない |
| R4.5–7 | eval_integer_const、shift量診断、左右同型検査 | **Constraint**: 定数式の範囲を広げず、値域と型不一致の診断を区別 |
| R4.8–9 | checked算術・shift helperと回帰テスト | **Constraint**: 既存の検査・停止を維持 |
| R5.1–5, R5.7–8 | site別一時変数、commaとhelperの生成形 | **Missing**: 二項ビット演算と入れ子への接続、非短絡・一回評価の検証 |
| R5.6 | Prefixとhelper呼出し | **Missing**: `~` の一回評価 |
| R5.9 | 既存のC論理演算生成 | **Constraint**: bool短絡を維持 |
| R6.1–3 | E2E73件、snapshot73件、型検査テスト | **Constraint**: 既存受理・診断・終了コード・生成Cを維持 |
| R6.4–6 | CExpr、Cの順位、warning分類、parentheses lane | **Missing / Unknown**: lowering方式に応じた括弧・警告・値の検証 |

## 実装方式の候補

### A: 既存の演算計画へ統合する

`CheckedOp`／`ArithmeticPlan` と既存のhelper生成を拡張し、停止の要否、引数の数、演算の種類を明示的に扱う。parserと型検査は既存箇所を拡張する。

- 利点: 型未確定演算、site、一時変数、名前管理の経路を共用でき、並行した表の追加を抑えられる。
- 費用: checked専用という前提が型検査・validated境界・命名・preludeまで広がっている。単なるenum追加では足りず、名称と責務も再検討する必要がある。
- 適合条件: 非停止と単項・二項を少数の明示的な分類で表し、既存出力を変えずに接続できること。4演算子を理由に汎用IR全体を再設計する規模へ広げない。

### B: ビット演算の計画・生成を独立させる

専用の `BitwiseOp`／計画表／helper生成を新設し、semanticからvalidated境界を通して渡す。これらの名称は候補であり、既存の宣言ではない。

- 利点: 停止しない演算という責務を明確にでき、checked算術の変更を局所化しやすい。
- 費用: 保留中演算の確定、site収集、一時変数割当て、命名を別々に実装すると重複する。入れ子で双方の計画が共存する経路を検証する必要がある。
- 適合条件: 検証済み型情報を一元化し、独立した型推論や独自の命名規則を作らないこと。

### C: 非停止の計画・生成を分け、既存の共通機構を使う

前段は既存Token／AST／parser／整数型推論を拡張する。ビット演算の計画とhelper本体はchecked算術と区別し、未確定整数グループ、命名レジストリ、site別一時変数、CExprの組立てを必要な範囲で共用する。

- 利点: 停止の違いを保ちつつ、Bの重複を抑えられる。R4の非停止とR6の出力互換性の境界を説明しやすい。
- 費用: 未確定整数の演算一覧をどこまで共用し、どこで具体的な計画へ分けるかの設計が必要。小さな一用途wrapperの増設だけでは責務分離にならない。
- 推奨度: **設計で比較する第一候補**。採用決定ではない。Aで必要な分類が十分小さい場合はAの方が単純になり得る。

どの案でも、helper主体か直接C演算主体かは別に比較する。前者は一回評価と符号変換をまとめやすい。後者はCの順位・整数拡張・符号変換・評価順序を各生成式で満たす必要がある。既存機能の移行期間やfeature flagを新設する必要は現時点では見つからない。

## 設計へ持ち越す調査事項

| ID | Research Needed | 設計で残す証拠 |
|---|---|---|
| D1 | `~` と二項ビット演算の保留・型確定 | `(~1) & 3u8`、`~(1 \| 2) & 3u8`、期待型付き代入、文脈なしの既定型、型不一致がそれぞれ通る経路 |
| D2 | 全8整数型でのC整数拡張・反転・幅への縮約・符号付き値への復元 | 中間値の型と範囲、各変換のC規格上の根拠。符号表現や負のゼロの扱いへ依存しないこと |
| D3 | checked計画と非停止計画の接続 | 停止入口の要否、単項・二項、一時変数の所有、validated境界と名前の割当て順序 |
| D4 | helper主体／直接C演算主体と括弧の配置 | Cyan ASTの解釈、C側の解釈、警告なし、オペランド一回評価を同時に説明できる生成例 |
| D5 | parentheses lane拡張／専用lane新設 | 正確な整数oracle、float検証記録への影響、runner・CI接続、ケース数の管理 |

C規格の調査入口は [WG14 N1570](https://www.open-std.org/JTC1/SC22/WG14/www/docs/n1570.pdf) の6.3.1.1（整数拡張）、6.3.1.3（整数変換）、6.5.3.3（単項演算）、7.20.1.1（固定幅整数型）。今回、7.20.1.1で `intN_t` 自体はpaddingなし・2の補数であり、型の提供は任意であることを照合した。Cyanが既に使う固定幅typedefの性質と、演算時に拡張されるnative `int` の性質は区別する。この確認だけでD2の証明を完了とはしない。

## 実装後の検証計画候補

1. **字句・構文**: 単独4トークンと `&&`／`||` の共存、R2.5–14の式、二項3演算子の左結合AST、`~` と既存Prefix・cast・呼出しの境界を確認する。
2. **型**: 8整数型、非整数・左右異型の拒否とC出力なし、期待型・サフィックス・未確定リテラルの入れ子を確認する。既存論理演算の整数拒否も保つ。
3. **値と非停止**: ゼロ、全ビット1、最小値、最大値、符号ビットを含むマスクと反転を整数精度のあるoracleで確認する。`~(-128i8)` は127、ビット演算だけなら停止入口を生成しない。
4. **shiftとの境界**: `1i8 << (8 & 15)` はC生成後の実行時検査へ進み、`1i8 << (1u8 & 1u8)` は型不一致でCを出力しない。従来のliteral shift量診断とchecked算術の停止も回帰確認する。
5. **評価順序**: 左右に観測可能な処理を置き、順序・一回評価・非短絡、左側の停止時には右側を実行しないこと、入れ子、`~` の一回評価を確認する。比較や関数引数全般の評価順序改修へ範囲を広げない。
6. **生成Cと回帰（初期案）**: 既存73 snapshotを更新なしで照合し、E2Eの終了コードを維持する。新しい組合せには `-Wall -Wextra -Wparentheses -Werror` とclangの `-Wparentheses-equality` を適用する案だった。E2Eのフラグは後段の独立レビューで全fixtureへの `-Werror=parentheses` に限定した。helper単体の既存arithフラグは維持する。

実装時の標準検証入口は `pwsh -NoProfile -File tests/run_compact.ps1`。重い検証の担当を一つにし、同じ対象版・設定・環境に対応する完全なログは再利用する。C99+という既存ターゲット契約と、手元またはCIで実測する処理系・Cモードの集合を区別し、実測だけで他の表現形式への正当性を主張しない。

## 規模・リスクと次工程

- **Effort: M（目安3–7日）**。4演算子自体は小さいが、型未確定のPrefixからC生成・回帰検証まで複数の接続が必要。新規依存や全体アーキテクチャ変更は不要と見込む。日数はスキルの分類目安であり納期の約束ではない。
- **Risk: Medium**。既存shiftとchecked算術が有力な手本になる一方、`~` の型確定とC整数拡張、停止入口の混入、既存出力の変更が主要な失敗点となる。
- 次工程は `$kiro-spec-design bitwise-logic-operators`。D1–D5を設計で解決し、要件への対応を示す。本調査では設計・タスク・実装の作成や承認状態の更新を行わない。

## 証拠の鮮度と限界

codebase-memory-mcp の `index_status` で上記checkoutとHEADを確認した。索引生成時刻は `2026-09-19T14:31:00Z`、記録時刻は `2026-09-20T01:33:58Z`。対象のgraph検索はページ終端まで確認し、parserの呼出し関係と型検査の計画生成経路を調べた。

根拠としたソース・検証script・CI・Cargoの各pathへ `check_index_coverage` を実行したところ、`metadata_changed` があったため実ファイルを直接読んで補完した。`tests/parentheses/run_parentheses.ps1` の131–132、155–156、168–169行と、`tests/snapshot/expected/63_expression_parentheses.c` の129行の `parse_partial` も実ファイルで確認した。索引のgapなしを完全性の証明としてはいない。

今回の調査範囲は当該4演算子の導入経路と関連テスト。全リポジトリの不具合不存在、全C処理系での実行成功、feature全体の完了を主張しない。ソース・テスト・CI設定は変更せず、本書とローカルの調査用記録のみを追加した。

---

## Design Discovery — 2026-09-20

### Summary

- **Feature**: `bitwise-logic-operators`
- **Discovery Scope**: Extension / light discovery。既存コンパイラの接続調査に加え、Cの表現非依存性だけを一次資料と試作で検証した。
- **基準版**: HEAD `901dc2e9d8b2b99fe737c0c867feb86096b78999`、要件SHA-256は先行gap分析と同じ `F41E2079406280AA036CB960D0EFC78B25B9F3F94CC1C8087D9F9A9557A58395`。
- **Key Findings**: 既存ArithmeticTableは既にcheckedとfloatを分離して保持している。bitwise列の追加で非停止契約を分けられる。`~` はPendingIntのliteral情報を変更せず演算siteだけを追加する。Cの `~` を使わずu64上のXorで反転すれば、広いnative intへの整数拡張も扱える。
- **状態の補足**: design調査開始時のroadmapは「requirements承認済み・design未着手」へ更新されていた。先行gap分析のroadmap未承認という記載は当時の観測であり、現在の状態を示さない。要件冒頭の未承認という説明は残っているが、spec.jsonと全体承認記録が現行の根拠である。

### Research Log

#### 未確定整数と前置反転

- **Context**: gap分析D1・D3。既存単項マイナスの経路をコピーすると型を早く確定してしまう。
- **Sources Consulted**: `src/semantic/typing.rs:132–181,398–479,869–929,944–1001,1069–1343`、`src/types.rs:113–135`、`src/semantic.rs:252–308`、`src/validated.rs:55–69`。
- **Findings**: PendingIntにはliteral一覧と演算一覧があり、現状の確定は全演算をchecked計画へ変換する。literalのspanとtokenの相違は単項マイナス由来の判定に使われるため、Notを表すためのspan上書きは不適切。
- **Implications**: `PendingIntOp::Bitwise(BitwiseOp)` を追加し、確定時に記録先を分ける。Notは子の保留グループを保持し、演算位置だけを追加する。整数期待型のある保留は既存確定処理、Knownは上書きなし、Unitは値要求診断、PendingFloatは拒否、Poisonedは派生診断なしとする。
- **契約例**: `(~1) & 3u8` はu8で2、`~(1 | 2) & 3u8` はu8で0、期待型なしの `~1` はi32で−2。`let x: u8 = ~1i8` は型不一致、`let x: u8 = ~256` はliteral値域違反。`~(-128i8)` はNotだけを追加し、反転自身の停止はない。

#### Cの幅・符号表現と整数拡張

- **Context**: gap分析D2・D4。負のsigned値を直接bitwise演算せず、native intの表現制限も追加しない方式が必要。
- **Sources Consulted**: [WG14 N1256](https://www.open-std.org/JTC1/SC22/WG14/www/docs/n1256.pdf)、[WG14 N1570](https://www.open-std.org/JTC1/SC22/WG14/www/docs/n1570.pdf)、`src/codegen/arithmetic.rs:137–164`。
- **Findings**: C99/C11の6.3.1.3はunsigned変換の法を定める。6.3.1.1の整数拡張でu64が広いsigned intへ載る場合も、u64値同士の二項bitwiseは非負範囲に留まる。Notは `UINT64_MAX ^ (u64)value` に置き換え、符号bit反転を回避できる。縮約後のsigned復元は既存shiftと同じ範囲内castと加算で成立する。
- **正当性**: C99/C11の6.2.5p8による同符号・rank間の範囲包含により、signed固定幅型が拡張される場合もsigned intに収まり、復元加算がunsignedへ転じない。各変換と演算の値域はdesignのBitwiseHelper契約へ記載した。
- **Implications**: 32組の型付きhelperを必要な組だけ生成する。新しいtrap、新しいheader、signed表現への追加制限、raw Cの反転演算子を必要としない。

#### 試作式のコンパイル・実行

- 実行環境: Windows、gcc `16.2.0`（MSYS2）、clang `22.1.8`（MSYS2）。これは現行CIのGCC14／Clang18とは別の実測である。
- 行列: gcc／clang × C99／C11／C17／C23 × O0／O2、計16構成。
- フラグ: `-Wall -Wextra -Wparentheses -Werror`、clangには `-Wparentheses-equality` を追加。
- 全8整数型・4演算、最小最大・符号境界・全bit・交互maskで、各構成2,480検査。Pythonの任意精度整数から期待値を計算し、16構成すべてcompile／run終了コード0。
- 記録: [summary.json](../../../target/bitwise-design/summary.json)、[probe.py](../../../target/bitwise-design/probe.py)、[helpers.c](../../../target/bitwise-design/helpers.c)。試作CのSHA-256は `1396603763e5f1e0b02c81a5c4bac523b2d72c3653ecfb9635f73c472f5b7a7c`。
- 限界: helper式の試作検証であり、Cyanのfeature実装、型推論、評価順序の接続は未実装。非典型のsigned表現を実測したわけではなく、その範囲はC規格に基づく論証で支える。target配下のログは恒久保存を保証しない。

#### 専用の検証経路（2026-09-23撤回済み）

この節は初回設計時の調査記録。専用runnerの追加という結論は撤回し、既存arith／E2Eの再利用へ変更した。

- **Context**: gap分析D5。parentheses laneはfloat検証の資産hash・件数契約へ結び付いている。
- **Sources Consulted**: `tests/arith/run_arith.ps1`、`tests/run_compact.ps1:385–467`、`tests/test_output_contract.ps1:709–729`、`.github/workflows/ci.yml`。
- **Findings**: compactはstepの全順序を出力契約テストで固定している。既存のCase集計形式とCapturedCommandは専用runnerでも使える。8bit全入力対を既存arithの1行1プロセスへ単純移植すると実行回数が過大になる。
- **旧Implications（撤回済み）**: 専用runner、compact step、CI接続、run別artifactとmanifestを追加する案だった。
- **現行の結論**: 全入力対を既存arithの少数の集約行内で検査し、生成Cの警告・順序は既存E2Eと生成形アサーションで検証する。専用runner・manifest・新しいstepは作らない。詳細は末尾の「Design Revision — 2026-09-23」とdesign.mdを参照する。

### Architecture Pattern Evaluation

| Option | Description | Strengths | Risks / Limitations | 判断 |
|---|---|---|---|---|
| A | CheckedOpを非停止演算まで一般化 | 計画の一本化 | trap要否・引数数・名前・APIの意味を広く変更 | 不採用 |
| B | 独立の表ownerと推論経路を新設 | checkedとの分離 | グループ確定・site・名前管理の重複 | 不採用 |
| C | 同じArithmeticTableにbitwise列、専用helper、既存共通機構 | 既存floatと同じ分離で変更を限定 | 保留演算の振分けを明示する必要 | 採用 |

### Design Decisions

#### Decision: 非停止計画を独立した値として保持する

- **Selected Approach**: `BitwisePlan { op, width, signed }` とsite一覧を追加する。非整数型を格納できず、CheckedOpの意味を維持できる。
- **Rationale / Generalization**: 演算の保留と型確定はchecked・bitwiseに共通だが、停止の有無は別の契約。共通グループを使い、確定した計画を分ける。
- **Simplification**: 新しい汎用IR、trait、独立推論器、第三の計画一覧APIは作らない。helperの重複除去・整列はCNamesのsite readerへ集約する。

#### Decision: helper主体のC生成とXorによる反転

- **Selected Approach**: 二項は既存のcomma＋site一時変数、前置は単一引数呼出し。helper内部はu64への変換、bitwise、幅への縮約、signedのみ範囲内復元。
- **Alternatives**: raw C演算子の直接出力、Cの `~` による反転。
- **Rationale**: 一回評価と幅の保存を同時に満たし、Cyanの順位をCBinaryOpへ混ぜずに済む。Cの `~` を避けることで広いnative intへの拡張も安全に扱える。
- **Build vs Adopt**: AST、整数推論、NameRegistry、CExpr、stdintは既存資産を採用。Cyan固有の幅と非停止契約を持つ32組の生成式は小さい専用moduleで表す。外部ライブラリは不要。
- **Trade-offs**: 新しいhelperと二項一時変数が増える。static inlineを使い最適化はC処理系に委ね、性能値の新しい保証は設けない。既存shiftの生成文字列を変える共通化は行わない。

#### Decision: ビット演算専用の警告・実行lane（2026-09-23撤回済み）

- **旧案（撤回済み）**: helperのoracleとcompile API経由の検証を専用runnerで実行する。
- **撤回理由**: float検証との分離は既存arith／E2Eでも達成できる。専用runner、compact step、CI接続の追加は不要だった。
- **Selected Approach（置換後）**: 既存arith harnessを92 helperへ拡張し、生成Cの順序は生成形アサーションとCyanのspin／非短絡fixture、括弧警告は既存E2Eで検証する。
- **Follow-up**: 実装時にarithの件数検査とtech steeringの説明を同期する。compactのstep順序・CI配線は維持する。

### Risks & Mitigations

- Notでliteralのspanを上書きするとunsigned推論を破る — literal情報を保持し、演算位置だけを記録する契約と型検査を置く。
- bitwise追加が既存trap／名前／空行を変える — 空計画で追加処理なし、既存73 snapshot更新なしを統合条件とする。
- helper単体成功で評価順序まで保証したと思い込む — 生成形アサーションとCyanのspin／非短絡fixtureを併用する。追跡処理挿入・停止入口置換という初回案は撤回済み。
- 実測と規格証明の混同 — GCC／Clang行列の対象を明記し、非典型表現について中間値の範囲証明をdesignへ残す。

### Design Review Gate

- 機械検査: 要件本文から59個の数値IDを抽出し、designのtraceability表と一致。境界4節、具体的なfile plan、全componentの配置、参照先、表構造、placeholder不在を確認した。
- 内容検査: 型・計画担当による独立確認と主担当の統合確認を行った。要件の追加判断を要する欠落は見つからなかった。
- 修復1回: Notの整数期待型・Unit・PendingFloat・Poisoned処理を明記し、8bit全入力対をC内ループでまとめる契約を追加した。不要な `bitwise_operations` APIを削除しCNamesの責務へ統合した。
- 再検査: 59項目の対応、責務境界、型と名前の不変条件、検証経路の実行可能性を確認し **PASS**。これは設計生成時の内部ゲート通過であり、ユーザーの設計承認ではない。

### Evidence Freshness

今回のcodebase-memory索引世代は `2026-09-20T01:59:22Z`。checkoutとHEADを再確認し、対象symbol検索のページ終端を確認した。根拠pathはcoverageで `metadata_changed` だったため、今回と先行gap調査の実ソース読込みで補完した。ソース変更はなく、全テストの重複実行はしていない。

### References

- [WG14 N1256](https://www.open-std.org/JTC1/SC22/WG14/www/docs/n1256.pdf) — C99の整数変換・表現・固定幅型。
- [WG14 N1570](https://www.open-std.org/JTC1/SC22/WG14/www/docs/n1570.pdf) — C11の同じ契約。
- [design.md](design.md) — 採用した責務境界・型契約・Cの範囲証明・検証計画。

---

## Design Revision — 2026-09-23

### Summary

ユーザーから提示された外部レビュー3件を受け、検証基盤を既存arith／E2Eへ統合し、利用者向け仕様書の同期をfile planへ追加した。helperの生成式、型推論、命名、要件59項目は変更しない。設計は引き続き未承認であり、tasks生成・実装へは進めない。

### Research Log

- 基準HEADは `901dc2e9d8b2b99fe737c0c867feb86096b78999`。graphの対象3関数を確認し、coverageが `metadata_changed`／`not_tracked` だったため実ソースで補った。
- `src/codegen/tests.rs:1654–2138`: 既存arith harnessは60 helperとHarnessRowを持つ。現在は各helperに停止・非停止両方の行を要求している。bitwise32組の追加では92という件数への変更に加え、新32組には非停止行だけを要求する区別が必要。
- `tests/arith/run_arith.ps1:163–177`: 現在のrunnerは**行ごとに別プロセス**を起動する。外部レビューの「既にC内ループ」という説明とは異なるが、全入力対を少数の集約行内でループすれば、専用runnerなしで目的を達成できる。
- `tests/e2e/cases/55_left_trap_precedes_right_spin.cyan`、62・71・72の同種fixture、`tests/e2e/run_e2e.ps1:190–223`: 左停止と右無限ループをCyanのまま記述でき、timeoutはtrap成功とは区別して失敗する。
- `tests/arithmetic_checks.rs` のshift生成形アサーションは、実際の出力本文でcomma・左右各1回・入れ子別tempを検証している。実行による停止順序の確認と組み合わせて採用する。
- `docs/LANGUAGE_SPEC.md:259` の順位表にはshiftとcastも未掲載だった。今回の新演算子と併せ、実装時に承認済みの14段階へ同期する対象として明記した。

### Design Decisions — 先行の検証方針を置き換える

1. **arith再利用**: `build_arith_harness` に32組を追加し、直接の境界値行と全入力対の集約行を置く。集約関数を92のproduction helperと混同しない。`--count`、生成物、ログ、既存Case集計を維持する。専用runner、test子module、環境変数、TSV manifest、compact step、CI配線の新設を撤回する。
2. **出力を改変しない順序検証**: compile APIの生成形アサーションとCyanのspin／非短絡fixtureを使う。`fputs` 挿入と終了コード77への置換を撤回する。既存arith単体harnessのテスト用trapと、コンパイラの出力Cの書換えは別物として扱う。
3. **警告検証を維持（適用条件は後段で置換）**: 当時は新しい `*_bitwise_*` fixtureだけへ厳格フラグを追加する案を記載した。後段の独立レビューで、全fixtureへの `-Werror=parentheses` に置き換えた。arithのhelper検証には既存フラグを使う。新CI jobは不要。C99／C17を含む16構成は既存runnerの引数で実装時に確認する。
4. **利用者向け仕様**: `docs/LANGUAGE_SPEC.md` をModified Filesへ追加。現時点では未実装機能を現行機能と誤記しないよう、本文の編集は実装時の作業とする。

### Validation and Review

外部レビューは各構成394,264件と7種の生成式の検証成功を報告している。この数値はユーザー提示のレビュー結果であり、今回の再実測ではない。今回の作業は既存コードの照合と設計文書の更新に限定し、コンパイラ・runner・利用者向け仕様書の本文は変更しない。

設計の59項目のtraceability、責務とfile plan、参照先、撤回した仕組みへの参照残存を再検査し、通過した。要件本文のSHA-256も不変である。レビューの「技術的中核は正しい」は設計の承認記録へ置き換えず、`design.approved: false` を維持する。

### 再レビューへの対応

旧「専用の検証経路」と旧Decisionの見出し・本文に撤回状態を明記し、それぞれの場所で現行方針が分かるようにした。追跡処理挿入を示していたリスク対策も現行の生成形アサーションとspin fixtureへ同期した。

E2Eの実行例は `-Compiler` を明示する16構成のループへ修正した。この時点ではファイル名による警告切替と命名規約を明記したが、後段の独立レビューで撤回した。新しいfixtureメタデータの解析は追加しない。

この修正は記録の整合と実行手順の明確化に限る。外部レビューの「承認可能」はユーザーによる設計承認として記録しない。

## Independent Review — 2026-09-23

### Scope and Evidence

4件の外部レビューを統合した報告について、現行HEAD `901dc2e9d8b2b99fe737c0c867feb86096b78999` のソースを照合し、負の対照を独立に実行した。対象は設計・検証計画であり、bitwiseのコンパイラ実装や実装タスクは作成していない。レビュー詳細は [design-review.md](design-review.md)。

- 構造調査はcodebase-memoryの現行checkoutを確認して開始した。根拠pathのcoverageは `metadata_changed` だったため、`typing.rs`、codegenのshiftテスト、CLI診断テスト、命名、runner、CIを実ソースで補った。
- `python target/bitwise-review/verify.py` は終了コード0。コマンド、出力、終了コード、処理系版は `target/bitwise-review/summary.json` と個別ログへ保存した。
- 既存helper試作の2,480件の値oracleを保ち、NotをCの `~` へ置換する変種と、二項からu64 castを外す変種を作った。どちらもgcc／clang×C99／C11／C17／C23×O0／O2の全16構成で全値検査に通った。これは値テストの検出漏れを示す証拠であり、変種の可搬性を認める結果ではない。
- 現行cyancを `cargo build --bin cyanc` でビルドし、`a: u8` に対する `a < 0u8` の実生成Cを検査した。gccの8構成で旧案の厳格フラグは `-Wtype-limits` をエラーにし、`-Werror=parentheses` と既存E2E引数では両処理系の16構成すべて通った。
- `a & b | c` と `x & 1 == 0` は両処理系の全16構成、余分な括弧を持つ `if ((x == y))` はclangの8構成で、`-Werror=parentheses` により拒否された。gccは最後の対照を拒否しないため、括弧過多の検出はclangも実行する。
- `1.0 << 2.0` と `1.0 % 2.0` は現行cyancで終了コード1・型診断・panicなし。未実装のbitwiseを同じ入力で動かしたわけではない。新しい種別を除外し忘れた場合のpanic経路は `lift_pending` → `type_infix` のPendingFloat分岐 → `float_op_of` のソース追跡による。

ユーザー報告の既存73 fixture×8構成、arith 880/880、および全入力対394,264件は今回再実行していない。今回のprobeはWindows上で実行したもので、他OSや非典型符号表現での実行証拠ではない。

### Required Corrections

1. **3.9／3.10**: 4系統×8型のhelper本文完全一致、Cの `~` 不使用、演算前のu64変換、範囲内符号復元を検査計画へ追加した。範囲証明・構造検査・値検査の役割を分けた。
2. **floatの失敗保証**: `BinaryKind::Bitwise` を `lift_pending` の整数専用除外と、`type_infix` のfloat拒否分岐へ加えると明記した。接尾辞なしfloatどうし・整数との混在・前置・既知floatの診断を計画した。
3. **4.5**: `~` を含むshift量・ゼロ除算／剰余・castの受理例と、literalなら事前拒否する対照を追加した。shiftの保留経路は内側に期待型を渡さず、外側の右辺 `1i8` で確定する入力を使う。`~` を正しく定数計算する変更と、単項 `-` と誤認する変更の両方を検出する。
4. **旧字句テスト**: `tests/type_diagnostics.rs` をfile planへ追加した。未知文字固定を受理へ置換し、未対応文字と複合代入の診断は残す。
5. **警告の範囲**: 全E2Eへ `-Werror=parentheses` を加える。ファイル名による分岐と命名規約を削除した。arithの既存厳格フラグは変更しない。
6. **承認記録**: `requirements.md` の冒頭だけを2026-09-20の全体承認記録へ同期した。受入基準59件の本文は変更しない。設計・タスクの承認へは流用しない。

右側の入れ子と添字文脈は既存の新fixture／生成形テストの範囲へ補足した。helperの共有名化、期待値表の置換、NotのXor helperへの統合、CI拡張は任意の簡素化・検証改善として別記し、この修正では採用していない。

### Review Status

受領時の設計には5件の必須修正と承認説明の不整合を確認した。上記修正後は、対象の設計レビューに残る必須修正はない。これは設計レビューの判定であり、ユーザー承認ではない。`design.approved: false`、tasks未生成、`ready_for_implementation: false` を維持する。
