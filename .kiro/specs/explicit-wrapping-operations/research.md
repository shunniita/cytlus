# Research & Design Decisions: explicit-wrapping-operations

## Summary

- **Feature**: `explicit-wrapping-operations`
- **Discovery Scope**: Extension（light discovery）。既存の関数呼び出し構文、整数型推論の保留グループ、演算計画表、評価順序の候補、命名レジストリ、helper出力、検証runnerを拡張する。新しい外部依存はない。
- **基準版**: `ewo/design` の `14fb397`。`src/` と `tests/` は `main` の `b40c1ff` と同一で、以下の行番号はこの版を指す。承認済み要件は `requirements.md`（SHA-256 `ba9828260d075028fe8efa6a5e804b6ea5871836e8cdab2fad22400af170a68f`）。
- **Key Findings**:
  1. 構文の変更は要らない。`ident(args)` は既に `Expression::Call` になる。呼び出し先の解決順（局所束縛→拒否済み宣言→未定義）のうち、拒否済み宣言と未定義の間に6演算名の分岐を置けば、要件1.11・1.12と予約名テストの診断件数が今のまま保たれる。
  2. 型付けは `~` と二項bitwiseの前例に乗る。保留整数グループは式の種類を見ないため、呼び出しを根とするグループも外側の文脈や兄弟オペランドから型を受け取れる。演算の種別を `PendingIntOp` に足し、確定時に計画表へ振り分ければよい。
  3. C側は既存のhelperの形を流用できる。u64で計算し、同幅の符号なし型へ縮約し、範囲内の変換だけで符号を戻す。ただし加算と乗算は、`int` が64bitを超える処理系でu64が符号付き `int` へ拡張されると桁あふれしうる。既存のbitwiseの証明はこの2演算を覆わないため、符号なし演算を強制する形にする。

## Research Log

### 呼び出し先の解決と診断

- **Context**: 6演算名を呼び出しとして認識する位置と、既存の診断件数を変えない条件を調べた。
- **Sources Consulted**: `src/parser.rs:668-677`、`src/semantic/typing.rs:1261-1265, 1770-1889`、`src/semantic.rs:122-158, 526-556, 671-679`、`src/semantic/scopes.rs:112-150, 201-204`、`tests/reserved_overflow_names.rs:87-110`。
- **Findings**:
  - `type_call` は `resolve_callee` の結果（`Option<FunctionSignature>`）を使い、仮引数の型を実引数の期待型として渡す。解決順は、局所束縛（初期化中・不正・初期化済み）、`lookup_function` の `Rejected`（予約名などで拒否済みの宣言、診断なし）、`Missing`（``undefined function `{name}` ``）、`Found`（引数個数の検査）の順。
  - 予約接頭辞の宣言は関数・構造体・仮引数・ローカル・フィールドのいずれでも宣言位置で診断され、関数は索引されない。利用者が `wrapping_add` を定義して置き換える経路は存在しない。
  - `tests/reserved_overflow_names.rs:87-110` は、`fn wrapping_add(value: i32)` の宣言と `wrapping_add()` の呼び出しで診断がちょうど1件であることを固定している。組み込み名の判定を `Rejected` より先に置くと引数個数の診断が加わり2件になる。
  - `Diagnostic` は `{message, span}` だけを持ち、診断は文面と位置で識別される（`src/diagnostic.rs:36-44`）。
  - `type_call` は期待型を受け取っていない（`typing.rs:1261-1265`）。前置演算と配列リテラルは受け取っている。
  - 関数名を値として使う式（`let f = foo;`）には専用の診断がなく、``undefined variable `foo` `` になる。`let f = wrapping_add;` も同じ文面になる（新規ビルドで実測）。
- **Implications**: 組み込み名の分岐は `Rejected` の後、`Missing` の前に置き、6つの名前との完全一致で判定する。要件1.10は既存の診断で満たされるため、新しい文面は足さない。要件1.5の「文脈」を渡すため、`type_call` に期待型を加える。

### 整数リテラルの型付けと保留グループ

- **Context**: 要件1.5（文脈またはもう一方の引数の型、どちらも無ければ `i32`）と、入れ子・二項演算・比較の中での型の決まり方を調べた。
- **Sources Consulted**: `typing.rs:110-176`（`PendingInt`、`PendingIntOp`、`FinalizedIntOp`）、`typing.rs:372-412`（グループの合流）、`typing.rs:421-517`（`finalize`）、`typing.rs:1381-1601`（`type_infix`）、`typing.rs:1285-1379`（`type_prefix`）、`typing.rs:1700-1764, 1896-1925`。
- **Findings**:
  - 接尾辞なしリテラルは `TypeResult::PendingInt{literals, operations}` として持ち上がり、`finalize` が期待型（無ければ `i32`）で確定させる。確定時に、符号なしへの負リテラル（``unary `-` does not accept `{ty}` ``）、値域、shift量を検査してから、リテラルと演算計画を記録する。
  - `type_infix` は期待型が無く、両側が保留のときだけ持ち上げる。片側が既知なら、保留側を「兄弟の型、無ければ文脈の型」で確定させる。`~` は子が保留で期待型が無ければ演算を積んで持ち上げ、それ以外は確定させてから整数以外を拒否する（`typing.rs:1330-1376`）。
  - グループの合流・持ち上げ・確定はASTを見ない。呼び出しを根とするグループも、`(1 & 2) + 3u64` と同様に外側から型を受け取れる（bitwiseで代替して実測: `(1 & 2) + 3u64` はu64、`x_u8 & (1 & 2)` と `(1 & 2) == x_u8` はu8、`1 & 2` はi32）。
  - 期待型がある場合、`type_infix` は持ち上げずにその場で確定させる。`let z: u64 = (1 + 2) + 3u8;` は ``expected `u64`, found `u8` `` になる。単項 `-` と `as` はオペランドを早期に確定させるため、`-(1 + 2) + 1u8` も不一致になる。
  - `eval_integer_const`（`typing.rs:33-41`）は整数リテラルと単項 `-` の入れ子だけを定数とみなし、呼び出しは定数にならない。
- **Implications**: 即時確定にすると、`wrapping_add(1, 2) + 3u64`、`wrapping_add(wrapping_add(1, 2), x)`（x: u8）、`wrapping_add(1, 2) == x` が型の不一致になり、bareな演算と食い違う。保留方式を採る（後述のDecision）。

### 演算計画の保持と公開

- **Context**: 計画をどの表に置くかと、既存の停止入口・一時変数・テストへの波及を調べた。
- **Sources Consulted**: `src/types.rs:141-189`、`typing.rs:900-990`、`src/semantic.rs:250-300, 412-421`、`src/validated.rs:41-127`、`src/codegen.rs:334-341`、`src/cnames.rs:196-243`、`src/codegen/tests.rs:1977-2002, 2982-3054`。
- **Findings**:
  - `ArithmeticTable` は checked・float・bitwise の3列を持ち、式全体のspanをkeyにする。`bitwise_sites_are_well_formed` が重複と他列との重なりを検査し、`semantic.rs:418-421` の `debug_assert` が呼ぶ。
  - `checked_operations()` は停止入口の要否（`needs_trap`）、二項site用の一時変数、60計画のテスト、arith harnessの件数assertに使われる。`CheckedOp` に変種を足すと、停止しない演算にも停止入口と一時変数が付く。
- **Implications**: `BitwisePlan` と同じく、独立した `WrappingPlan` と専用の列を `ArithmeticTable` に置く。新しい表のownerは作らない。

### 評価順序

- **Context**: 要件4（実引数を記述順に各1回評価し、停止したら後続へ進まない）を、既存の評価順序計画に乗せられるかを調べた。
- **Sources Consulted**: `src/semantic/evaluation.rs:10-40, 100-200, 277-324, 414-445`、`typing.rs:1822-1833`、`src/codegen.rs:703-741, 863-877`、`src/codegen/sequencing.rs:16-39, 355-400`、`src/semantic.rs:412-448`。
- **Findings**:
  - plannerの呼び出しの扱いは呼び出し先を見ない。`type_call` が呼び出しspanに `ValueCandidate::Call{arguments: Vec<TypedOperand>}` を積み、plannerは `unique_at` でそれを引く。候補が無ければpanicし、余ればplannerの件数assertでpanicする。
  - `TypedOperand` は型を要するため、保留中の呼び出しには使えない。`finalize` は評価順序の表に触れない。spanだけを持ち、型を計画表から引き直す前例が `ValueCandidate::FloatArithmetic`（`evaluation.rs:26-32, 170-185`）にある。
  - 評価順序の計画は診断が1件も無い場合だけ作られる（`semantic.rs:412-448`）。保留経路で候補を先に積んでも、確定に失敗したプログラムでは候補が参照されない。
  - `intrinsic_sensitive` は全ての呼び出しを停止しうるものとして扱う。停止しない演算にも一時変数が付くことがあるが、順序は保たれる。
  - codegenは式の種類で分岐する前に `OrderedValues` を消費し、呼び出しの実引数は置換済みの一時変数を参照する。通常の呼び出しは `cyan_temp8 = eo_boom(), eo_three(cyan_temp8, eo_spin(), 0)` の形になる。
- **Implications**: 組み込み呼び出しには、spanだけを持つ新しい候補 `ValueCandidate::WrappingCall` を積み、型は `WrappingPlan` から引き直す。codegenの呼び出し分岐は関数名の代わりにhelper名を出すだけで、順序の仕組みは変えない。bitwise二項のsite用一時変数（legacyの `temp = lhs, helper(temp, rhs)`）は使わない。

### C helperの技法とC規格

- **Context**: 要件5.1–5.4（符号付きオーバーフローと範囲外変換に依存しない、Cyanの型の幅、C99以降で同じ結果）を満たすC表現を調べた。
- **Sources Consulted**: `src/codegen/arithmetic.rs:19-126, 136-164`、`src/codegen/bitwise.rs:12-64`、`tests/snapshot/expected/74_bitwise_operators.c`、`.kiro/specs/bitwise-logic-operators/design.md:260-280`、`.kiro/specs/integer-shift-semantics/design.md:583-587`、WG14 N1570 6.2.5p9、6.3.1.1p2、6.3.1.3、6.3.1.8、6.5.5p6。
- **Findings**:
  - 符号の復元は既存helperで確立している: `U bits = ...; if (bits <= (U)INTW_MAX) { return (S)bits; } return (S)(bits - (U)INTW_MAX - 1) + INTW_MIN;`。全ての変換が範囲内か剰余変換で、加算も範囲内に収まる。
  - `(uN)(lhs * rhs)` のような素朴な形は、u8・u16が `int` へ拡張されるため `u16 * u16`（65535 × 65535）で32bit `int` の桁あふれ（未定義動作）になる。clangの `-ftrapv` で停止を確認し、gccは黙って縮約するため負の対照に使えない。
  - u64へ変換してから演算する既存の形は、u64が `int` へ拡張されない限り符号なし演算になる。`int` の精度（符号bitを除く値のbit数）が64以上、つまり幅が65bit以上の処理系では、u64が符号付き `int` へ拡張される。そのとき `(u64)a + (u64)b` は精度がちょうど64の場合に、`(u64)a * (u64)b` は精度が128未満の場合に桁あふれしうる。bitwiseの証明は結果が `[0, 2^64-1]` に収まることに依存しており、加算・乗算には使えない。既存の `(u64)lhs << rhs` も同じ前提に立つ（本仕様では変更しない）。
  - `0u + x` と `1u * x` は、xがどの型へ拡張されても符号なし型どうしの演算になる（`int` へ拡張された場合は通常の算術変換で `unsigned int` へ変換される）。最適化後の命令は変わらない。
  - 除算・剰余は、ゼロ除数を停止させ、符号付きの `MIN / -1` を値で返せば、残る組合せは拡張後の型で桁あふれせず、結果は元の型に収まる。C99 6.5.5p6 は0方向への切り捨てを規定する。i8・i16でも `-128 / -1` は `int` では128になり、元の型へ戻す変換が範囲外になるため、`MIN / -1` の分岐が要る。
  - 検証用の試作（scratchpadのみ、リポジトリ外）で、gcc 16.2.0・clang 22.1.8（MSYS2）、`-std=c99|c11|c17|c23` × `-O0|-O2`、`-Wall -Wextra -Werror -pedantic-errors` と `-ftrapv` を使い、i8/u8の全組合せ、境界値、幅ごとの乱数30万組を6演算で確かめ、13,927,537件で不一致0件だった。UBSanはローカルでリンクできない。
- **Implications**: 加算・減算・乗算・符号反転は、u64への変換と符号なし演算の強制（`0u +`、`1u *`）を組み合わせ、同幅の符号なし型へ縮約してから既存の式で符号を戻す。除算・剰余はchecked helperの形を写し、`MIN / -1` の停止を値の返却に置き換える。

### 停止入口とhelperの出力条件

- **Context**: 要件3.4（bareな `/` `%` と同じ停止入口）と要件5.5（`wrapping_*` を含まないソースの生成Cを変えない）を調べた。
- **Sources Consulted**: `src/codegen.rs:320-444`、`src/codegen/runtime.rs:7-10`、`src/cnames.rs:122-383, 772`、`tests/bitwise_checks.rs:497-624`。
- **Findings**:
  - 停止入口は `static void cyan_trap(void) { abort(); }` で、`needs_trap` のときだけ出力される。条件はchecked演算、浮動小数の除算、範囲検査付きcastのいずれか。
  - 使われない `static` 関数は gcc・clang の `-Werror=unused-function` で失敗し、clangは使われない `static inline` も拒否する。E2Eはこのフラグでコンパイルする。
  - helperは使われた計画だけから重複を除いて名前を割り当て、出力する。bitwiseは既存の名前を全て割り当てた後に、使用計画の分だけ追加し、空ならレジストリを一度も呼ばない。これが既存snapshotの不変を保証する。
  - helperの仮引数名もコンパイラが導入する識別子としてレジストリから受け取るのがbitwiseの規約（`cnames.rs:315-317`）。checked helperは `lhs`／`rhs` を直書きしている。
- **Implications**: `wrapping_div`／`wrapping_rem` の計画だけを `needs_trap` の条件に加える。加算・減算・乗算・符号反転だけのプログラムには停止入口を出さない。helper名と仮引数名はbitwiseの規約に従い、既存の割り当てを終えた後に使用計画の分だけ割り当てる。

### 検証基盤

- **Context**: 要件の各観点を、新しいrunnerやcompact段を作らずに検証できるかを調べた。
- **Sources Consulted**: `tests/run_compact.ps1:189-255, 391-477`、`tests/test_output_contract.ps1:713`、`tests/e2e/run_e2e.ps1:17-27, 88, 126-226`、`tests/arith/run_arith.ps1:17-19, 84, 105-110`、`tests/snapshot/run_snapshot.ps1:9-123`、`src/codegen/tests.rs:1544-1975, 2146-2682, 2908-2910, 2978-3060, 3252-3442`、`.github/workflows/ci.yml:10-123`。
- **Findings**:
  - arith harnessは92 helper・854行を4構成（gcc/clang × O0/O2、既定C11）で実行し、計3416件になる。helper数と行数はテストと `tech.md` に固定されている。bitwiseは8bitの全入力対を集約行にまとめ、行ごとのプロセス起動を抑えた。
  - E2Eは各ケースの先頭に `// expect: N` か `// expect: trap` を要求し、`-Std c99|c11|c17|c23` と `-Filter` を受け付ける。snapshotはE2Eと同じケースを共有し、期待Cの欠落を失敗として扱う。
  - CIはUbuntu 24.04の1ジョブで、arithはC11/C23、E2EはC11/C23 × O0/O2、C99/C17は `25_*` だけを実行する。Windowsのジョブは無い。
  - ローカルにはgcc 16.2.0とclang 22.1.8があり、4規格とも受理する。MSVCとtccは無い。
- **Implications**: 新しいrunner・compact段・CIの変更を作らない。helper本文の完全一致と構造検査、arith harnessの拡張、E2Eとsnapshotの追加で検証し、C99/C17は既存runnerの `-Std` で実行して `verification/` に記録する。bitwiseの前例と同じ扱いである。

### 利用者向け文書

- **Sources Consulted**: `docs/LANGUAGE_SPEC.md:7-11, 115-178`、`.kiro/steering/tech.md:70-85, 181-206`、`.kiro/specs/integer-shift-semantics/design.md:34`、`requirements.md:92`、`.kiro/steering/roadmap.md:190-203`。
- **Findings**:
  - `LANGUAGE_SPEC.md` には桁あふれ・停止の節が無い。要件7.1の記述は新しい小節になる。要件7.2で書き換える文は11行目。
  - `tech.md` の Reserved Overflow Operations は84-85行目。Integer Overflow（70-71）と Division by Zero（80-81）も `wrapping_*` に触れ、arith harnessの件数（185-190）とE2E・snapshotの件数（199、206）が実装で変わる。
  - `integer-shift-semantics` は `wrapping_shl`／`wrapping_shr` を本仕様へ委譲していた。要件は送り先の変更をもってこの記述を読み替えると定めるが、roadmapの Superseded Ownership 表にはまだ行が無い。
- **Implications**: 文書の更新は実装の最後に行い、roadmapの読み替え表に `wrapping_shl`／`wrapping_shr` の行を加える。送り先は「未定」と書き、決定はしない。

## Architecture Pattern Evaluation

| Option | Description | Strengths | Risks / Limitations | Notes |
|---|---|---|---|---|
| A: 組み込み呼び出しとbitwise同型の計画表 | 呼び出し先解決に6演算名の分岐を置き、`ArithmeticTable` に `WrappingPlan` の列を足す。評価順序はspanだけの候補で既存plannerに乗せる | 構文・AST・plannerの変更が無い。`~` とbitwiseの前例をそのまま写せる | 呼び出しの型付けに保留経路が加わる | 採用 |
| B: `CheckedOp` に変種を追加 | 既存のchecked計画として記録する | 表と出力経路が1つで済む | 停止入口、二項site一時変数、60計画のテストとharness件数が非停止演算まで巻き込む | 不採用 |
| C: parserで専用AST節点へ変換 | `wrapping_add(a, b)` を構文糖として二項演算節点にする | codegenがInfixの経路を使える | 名前解決より前に名前で意味を決めることになり、局所束縛や拒否済み宣言との順序（要件1.11と予約名テスト）を壊す。要件6.5の「新しい構文要素を導入しない」とも緊張する | 不採用 |
| D: Cyanのpreludeに関数として定義 | 標準ライブラリ風に利用者関数として提供する | 呼び出し経路が通常の関数と同じ | ジェネリクスが無く8型分の名前が要る。予約名の規則と衝突する | 不採用 |

## Design Decisions

### Decision: 呼び出しの結果型を保留する

- **Context**: 両引数が接尾辞なしリテラルだけから成る呼び出しの型をいつ決めるか（要件1.5、4.4）。
- **Alternatives Considered**:
  1. 即時確定 — 呼び出しの位置で文脈の型、無ければ `i32` に決める。
  2. 保留 — 期待型が無く両引数が保留なら、演算を保留グループに積んで持ち上げる。
- **Selected Approach**: 保留。`~` と二項bitwiseと同じ条件で持ち上げ、確定時に `WrappingPlan` を記録する。
- **Rationale**: 即時確定では `wrapping_add(1, 2) + 3u64`、`wrapping_add(wrapping_add(1, 2), x)`、`wrapping_add(1, 2) == x` がbareな演算と違って型の不一致になる。保留グループは式の種類を見ないので、前例の範囲で実装できる。
- **Trade-offs**: 型付けに保留経路と確定時の検査（`wrapping_neg` の符号なし拒否）が加わる。単項 `-` と `as` はオペランドを早期確定させるため、`-wrapping_add(1, 2) + 1u8` はbareな `-(1 + 2) + 1u8` と同じく型の不一致になる。
- **Follow-up**: 入れ子・比較・二項演算・注釈付き `let` で型が決まる位置を単体テストで固定する。

### Decision: 符号なし演算を強制してからCyanの幅へ縮約する

- **Context**: 要件5.1–5.4。既存helperの `(u64)lhs OP (u64)rhs` は、u64が符号付き `int` へ拡張される処理系で加算・乗算が桁あふれしうる。
- **Alternatives Considered**:
  1. 既存と同じ `(u64)lhs OP (u64)rhs` を使い、処理系の前提を文書に書く。
  2. `uintmax_t` で計算する。
  3. `0u +`／`1u *` を先頭に置き、どの拡張でも符号なし演算にする。
- **Selected Approach**: 3。加算 `(U)(0u + (u64)lhs + (u64)rhs)`、減算 `(U)(0u + (u64)lhs - (u64)rhs)`、乗算 `(U)(1u * (u64)lhs * (u64)rhs)`、符号反転 `(U)(0u - (u64)value)`。
- **Rationale**: 1は要件5.4の「規格に適合した処理系」に前提を足すことになる。2は `unsigned int` にパディングビットがある処理系で、`uintmax_t` が拡張される余地が理論上残る。3は通常の算術変換だけで符号なし演算を保証でき、生成される命令も変わらない。
- **Trade-offs**: helper本文が既存helperの形と少し異なる。既存の `(u64)lhs << rhs` の同じ露出は本仕様の範囲外として残す。
- **Follow-up**: 本文の完全一致テストと、`0u +`／`1u *` を外した本文を拒否する負の対照で固定する。

### Decision: 除算・剰余のゼロ除数は既存の停止入口と診断を共有する

- **Context**: 要件3.4、3.5、4.3。
- **Selected Approach**: helperの先頭で `if (rhs == 0) { cyan_trap(); }` を実行し、符号付きは `MIN / -1` で `MIN`（剰余は0）を返す。除数が整数定数式で0なら、bareな `/` `%` と同じ `division by zero`／`remainder by zero` を除数の位置に1件だけ報告する。保留経路でも持ち上げる前に検査する。
- **Rationale**: 停止入口と診断を新設しない。持ち上げた後に検査すると、期待型の無い `wrapping_div(1, 0)` が診断を逃れる。
- **Trade-offs**: `wrapping_div`／`wrapping_rem` の計画が `needs_trap` の条件に加わる。

### Decision: 評価順序はspanだけの候補で既存plannerに乗せる

- **Context**: 要件4。保留中の呼び出しは実引数の型を持たない。
- **Selected Approach**: `ValueCandidate::WrappingCall{arguments: Vec<Span>}` を、型付けが成功する全ての経路で呼び出し1件につき1回積む。plannerは `WrappingPlan` の型から `TypedOperand` を組み立てる。
- **Rationale**: `FloatArithmetic` と同じ前例。plannerのCall分岐とcodegenの順序化をそのまま使える。
- **Trade-offs**: `intrinsic_sensitive` は変えず、停止しない演算の呼び出しにも一時変数が付きうる。出力は冗長になるが順序は正しい。

### Decision: 診断の文面

- **Context**: 要件は診断の有無だけを定め、文面はdesignとテストで固定する（requirements-review.md）。
- **Selected Approach**: 既存の文面の型に揃える。
  - 整数でない引数（要件1.6）: ``wrapping_add` does not accept `f64` ``（その引数の位置）。`~` の ``` `~` does not accept `f64` ``` に倣う。
  - 異なる整数型（要件1.7）: ``expected `i32`, found `u8` ``（2番目の引数の位置）。期待型は1番目の引数の型。
  - 引数個数（要件1.8）: ``wrapping_add` takes 2 argument(s) but 1 were supplied``（呼び出し名の位置）。利用者関数と同じ。
  - 符号なしの `wrapping_neg`（要件1.9）: ``wrapping_neg` does not accept `u8` ``（引数の位置）。
  - 値としての参照（要件1.10）: 既存の ``undefined variable `wrapping_add` ``。
  - ゼロ除数（要件3.5）: 既存の `division by zero`／`remainder by zero`（除数の位置）。
- **Rationale**: 既存の診断の読み方と位置の規則を変えない。

## Risks & Mitigations

- 候補の過不足でplannerがpanicする — 型付けが成功する経路ごとに1件積むことを単体テストで確かめ、保留経路と即時経路の両方を通すE2Eを置く。
- 保留経路で計画を二重に記録する — 持ち上げる経路は演算を積むだけにし、記録は `finalize` だけが行う。整合性検査（`debug_assert`）を `WrappingPlan` の列へ広げる。
- `wrapping_neg` の符号なし拒否が即時経路と保留経路で食い違う — 保留経路では、同じグループの全ての `WrappingNeg` を調べ、この確定で既に出た診断を引数の内側に含むものだけを飛ばす。並んだ呼び出しはそれぞれ診断され、入れ子と値域違反の内側には重ならない。即時経路と同じ件数・位置・文面になることをテストで固定する（PR #34のCodexレビューの指摘で、最初の1件だけを報告する初版の規則から改めた）。
- 組み込み名の判定順が予約名テストを壊す — `Rejected` の後に置き、`tests/reserved_overflow_names.rs:87-110` を変更せずに通す。
- helper追加で既存の生成Cが変わる — 名前の割り当てを既存の割り当ての後に限り、既存の91 snapshotをバイト単位で比較する。

## References

- [requirements.md](requirements.md) — 承認済み要件（Requirement 1〜7、受入基準43件）
- [requirements-review.md](requirements-review.md) — 承認範囲と、文面をdesignで固定する判断
- [bitwise-logic-operators/design.md](../bitwise-logic-operators/design.md) — 符号復元の範囲証明、helper本文の固定、arith harnessの集約行
- [WG14 N1570](https://www.open-std.org/JTC1/SC22/WG14/www/docs/n1570.pdf) — 整数の拡張・通常の算術変換・変換・乗除の一次資料
