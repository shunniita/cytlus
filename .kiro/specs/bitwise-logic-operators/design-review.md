# bitwise-logic-operators 設計再レビュー — 2026-09-23

> 本レビュー後の design.md（SHA-256 `20e4b493…1904`）は、2026-09-23 にユーザーが承認した。
> 承認の範囲は `spec.json` の `approvals.design` に記録する。以下はレビュー時点の記録である。

受領時の5件の設計指摘と、要件冒頭の承認説明の不整合を確認した。必要な文書修正を反映し、修正後の設計レビューは通過とする。**ユーザーによる設計承認、タスク生成、実装完了の判定ではない。**

対象はHEAD `901dc2e9d8b2b99fe737c0c867feb86096b78999` を基準にした設計案。要件R1〜R6の59件は2026-09-20承認済み、設計は未承認、タスクは未生成。以前の軽微な修正の許可に基づき、今回の編集は設計・調査記録・要件冒頭の説明・この報告に限定した。コンパイラ・runner・CIは変更していない。

適用したスキルはkiro-review、ponytail-review、mino-design-by-contract、mino-interface-implementation-separation。後二者は契約の検証可能性と責務境界だけを対象にした。

## 必須指摘と修正

| ID | 判定・根拠 | 反映した修正 |
|---|---|---|
| F1 | **Important・確認済み**。値検査だけではR3.9／R3.10の違反を検出できない。既存の本文固定は `src/codegen/tests.rs:1326`。今回、Cの素の反転と直接二項演算の変種が全16構成の値検査を通過した | [design.md](design.md) BitwiseValidationへ4系統×8型の本文完全一致、u64変換・Cの反転演算子不使用・符号復元の構造検査と負の対照を追加 |
| F2 | **Important・経路を確認**。`src/semantic/typing.rs:1337` でBitwiseを除外しなければ、接尾辞なしfloatが持ち上がり、PendingFloatの分岐から `float_op_of:1295` のpanicへ進む。現行bitwise自体は未実装 | BitwiseTypingへ除外箇所・既知float拒否・PendingIntの記録先を明記。`1.0 & 2.0`、混在、`~1.0`、既知floatの失敗保証テストを追加 |
| F3 | **Important・確認済み**。`eval_integer_const:28` の変更は `type_cast:670`、shift量の既知型経路 `:1253` と保留経路 `:1316`、`report_zero_divisor:1377` へ波及する | `~` を含む入力でNoneを固定し、shift・除算／剰余・castの受理と既存の実行時検査を確認。正しい定数畳み込みの追加と、単項マイナスのarmへの誤追加を両方検出する対照を追加 |
| F4 | **Important・確認済み**。`tests/type_diagnostics.rs:815` は4演算子の未知文字拒否を固定している | Modified Filesへ追加し、CLI受理への置換、未対応文字の位置診断、複合代入の拒否を明記 |
| F5 | **Important・実測済み**。既存cyancが出す `u8 a; ... a < 0` は旧案のgccフラグで `-Wtype-limits` により拒否される。これはR6.5の括弧警告契約を超える | 全E2Eの既存引数へ `-Werror=parentheses` のみ追加する案へ変更。ファイル名による分岐と警告用命名規約を削除。arithの既存フラグは維持 |
| F6 | **Important・記録の矛盾**。`requirements.md:5` が `spec.json` と `requirements-review.md` の2026-09-20承認記録に反して未承認と記載 | 冒頭の説明だけを修正。59件の受入基準本文と、設計・タスクの承認状態は維持 |

F2の新演算子によるpanicは実装がないため実行していない。ソース上の分岐を確認し、既存の `1.0 << 2.0` と `1.0 % 2.0` がpanicなしで診断されることを実測した。設計の不備と現在のコンパイラの不具合を混同しない。

F3では「3種類の利用箇所」だけでなく、shift量に既知型と保留型の2経路がある。保留経路の入力は `let x = (1 << ~-9) & 1i8;` とした。型注釈付きの `let x: i8 = ...` では内側へ期待型が渡り、保留経路を通らないためである。

## 独立検証の証拠

実行コマンドは `python target/bitwise-review/verify.py`、終了コード0。完全なコマンド・出力・終了コードは [summary.json](../../../target/bitwise-review/summary.json) と同ディレクトリの個別ログに保存した。既存helper試作のソースhashと16構成の成功記録を照合して利用し、新しい負の対照は別ファイルへ生成した。

| 検証 | 今回の結果 | この結果が示すこと |
|---|---|---|
| 現行CLIの再ビルド | `cargo build --bin cyanc`、exit 0 | 診断と生成Cの試験対象を現行ソースに一致させた |
| `1.0 << 2.0`、`1.0 % 2.0` | 各exit 1、型診断あり、panicなし | 既存の保留float除外経路の対照 |
| Cの素の `~` へ変更したhelper試作 | 16構成すべて2,480/2,480成功 | 値検査だけでは禁止した生成形を検出できない |
| 二項からu64 castを外したhelper試作 | 同じく16構成すべて2,480/2,480成功 | 符号付き直接演算も同じ値検査を通る |
| 正当なu8比較の実生成C | 旧フラグはgccの8構成で失敗。限定フラグは両処理系の16構成で成功 | 括弧以外の警告を一括エラー化してはいけない |
| `a & b \| c`、`x & 1 == 0` | 限定フラグで各16構成すべて拒否 | 混在した演算子の括弧不足を検出 |
| `if ((x == y))` | 限定フラグでclangの8構成すべて拒否、gccでは受理 | 余分な等値比較括弧はclangも通して検査する |

16構成はgcc／clang×C99／C11／C17／C23×O0／O2。今回の処理系はWindowsのGCC 16.2.0／Clang 22.1.8。CIのUbuntu・GCC14／Clang18では今回実行していない。

ユーザー報告の「既存73 fixture×8構成」「arith 880/880」「全入力対394,264件」は今回の独立実測には数えない。今回の値probeは2,480件の境界値検査であり、8bit全入力対の再検証ではない。非典型符号表現の実機試験も行っていない。

## 任意の改善とponytail所見

- `design.md:L219: shrink:` 計画ごとの `BitwiseHelperNames` と任意のright名。helper名の一覧と、castと同様にレジストリから一度確保する共有局所名3つへ縮められる。直書きへ戻すと命名レジストリの契約を外すため、共有化を候補とする。
- `design.md:L232: shrink:` 演算・符号・幅の独自ソート。既存floatと同じ初出順の重複除去なら順序規則を減らせる。

削減見積りは、掲載されている7行の名前struct／読出し宣言を、helper一覧と共有局所名の2宣言へ置き換えた場合の5行。未実装コードの削減量は見積りに含めない。これらは正しさの必須修正ではなく、今回は適用していない。

net: -5 lines possible.

その他の提案は次のように整理した。

- **期待値表と集約**: 符号なしの値oracleをC内で計算する案は選択肢になる。ただし入力の符号付き値への写像と期待値の独立性を保つ必要がある。現行の表に正しさの欠陥は確認しておらず、今回置き換えていない。広い型の境界値を少数の集約行へ移す案は、表を廃止する判断と独立に採れる。
- **NotをXor helperへ統合**: helperは8個減るが、単項から型付き全1値を渡すloweringと、その構造検査が必要になる。現行32組の案を誤りとはしない。
- **fixture**: 右側の入れ子と添字は、既存の新fixture／生成形テストへ補足した。`1 \| boom()` の非短絡を実行で確認するfixtureは追加候補。現行案でも二項3演算の生成形を検査するため、追加必須とはしない。
- **C99／C17のCI**: 既存の名前安全性laneでbitwiseも呼び出す案は安価な改善。ただし `-Filter` は単一文字列なので、`25_*` と `*_bitwise_*` は別呼出しにする。既存laneはO0で、O2も継続検査するなら明示が要る。符号表現の退行検出を根拠にはしない。今回の必須修正には含めていない。
- **cnamesの行数**: 現在934行だが、未実装の行数予想だけでmodule分割を要求しない。上の共有名化を先に評価できる。

## Contract Package — 対象を限定した契約監査

要求catalogは承認済み `requirements.md`。今回の契約抽出の分母は、指摘に直接対応する9基準（1.1、1.2、1.3、1.4、3.9、3.10、4.5、6.3、6.5）。設計全体の59基準の構造的traceabilityとは区別する。

| Contract ID / 基準 | 条件・authority / owner | Given → When → Then / test oracle |
|---|---|---|
| C1 / 3.9, 3.10 | invariant、生成C表現。BitwiseHelperが幅と符号の正規化を所有。環境条件は既存固定幅型の提供 | 全8型の確定計画 → helper生成 → V1: 固定本文・範囲証明・構造assertに一致。値oracleの一致だけで代替しない |
| C2 / 1.3, 1.4 | failure guarantee、型規則。typingが非整数拒否を所有、公開compile境界は診断を返しCを返さない | 接尾辞なし／既知float → 二項／前置の型検査 → V2: panicなし・型診断あり・Cなし |
| C3 / 4.5 | invariant、構文による定数分類。eval_integer_constが分類を所有、各利用箇所が既存の失敗時期を所有 | `~` を含む式 → shift／除算／剰余／castへ渡す → V3: None・コンパイル成功・既存検査計画あり。literalの対照は事前拒否 |
| C4 / 1.1, 1.2, 6.3 | postcondition、字句・構文契約。lexer／parserが受理集合、compileが出力成否を所有 | 4演算子と未対応文字／複合代入 → CLI → V4: 前者は成功・Cあり、後者は位置付き診断。既存snapshotの変更なし |
| C5 / 6.5 | environment/test condition、括弧警告。CExprが生成の責務、E2E runnerが検査入口を所有 | 任意名のfixture → 限定警告付きコンパイル → V5: 括弧警告を拒否し、正当なu8比較を受理 |

C1の事前条件はValidatedProgramの整数計画、C2は非整数という誤入力を許す公開境界の失敗保証であり、callerへ「floatを渡さない」責務を転嫁しない。診断後の部分計画はC生成へ渡さない。禁止遷移は、未確定／失敗した計画からのC出力、bitwiseからfloat／checked計画への混入、runtime検査の事前拒否への変更。

要求→契約の設計coverageは9/9、契約→test planは5/5。新しいコンパイラ実装に対するV1〜V5の実行済みcoverageは0/5。probeは計画の必要性を裏付けるもので、この分子に加えない。全体のtraceabilityは59/59だが、それ自体は実行済みcoverageではない。

retry、duplicate、mutation idempotencyは非該当。コンパイル／helperは外部の永続状態を更新する操作ではなく、再試行・重複配送の仕様を持たない。E2Eのdeadlineは既存runnerが所有する5秒で、今回変更しない。

`subject_verdict: sufficient`（修正後の対象契約・検証計画について）。

## Boundary Package — 責務監査

| Boundary | consumer / purpose | 入力・結果・失敗・副作用 | 所有と変更の局所性 |
|---|---|---|---|
| B1 compile | CLI／Rust API利用者、C生成または診断を得る | Cyan source → CまたはDiagnostic。失敗時にCを返さない。外部永続状態の更新なし | 型失敗の意味はsemanticが所有し、Cの警告フラグを言語の型規則へ持ち込まない。C2〜C4 |
| B2 validated→codegen | C生成器、確定した演算の意味を保存する | 整数計画・site・名前 → helper／CExpr。不変条件違反をraw C fallbackで回復しない | 型はsemantic、名前はCNames、表現と順序はcodegen。C1。汎用演算IRやtrait追加は不要 |
| B3 E2E | 開発者／CI、生成Cの契約を検査する | 生成C・compiler/std/opt → 結果とログ。非zero／timeoutは失敗 | runnerがフラグ・process・5秒timeoutを所有。fixture名を警告方針の選択条件にしない。C5 |

想定した変更scenarioはfloat誤入力（B1）、helper式の誤簡略化（B2）、fixtureの改名・正当な比較の追加（B3）。いずれも公開interfaceやOS別domain規則を増やさず、ownerの既存処理へ検査を置ける。移行対象は旧字句テストで、4演算子導入時に置換し、旧拒否を併存させない。データ移行、duplicate対策、曖昧な外部更新結果からの回復は対象に存在しない。

`subject_verdict: separated`（設計上）。共有名化の余地はあるが、公開契約の漏出や境界変更の必須指摘は残らない。

## Decision

```yaml
decision:
  status: pass
  artifact_readiness: ready
  engineering_status: planned
  release_status: not_applicable
  decision_maturity:
    status: proposed
    owner: user
    scope: [bitwise-logic-operators design]
    evidence_status: confirmed
    approval_evidence: []
    baseline_version: 901dc2e9d8b2b99fe737c0c867feb86096b78999
    change_control: Kiro phase approval
  next_phase:
    name: tasks
    status: awaiting_approval
    reasons: [design.approved is false]
    human_approvals_required: [design]
  evidence: [target/bitwise-review/summary.json, target/bitwise-review/document-audit.json]
  assumptions: []
  unknowns: []
  contradictions: []
  failed_gates: []
  unexecuted_validation:
    - id: UV1
      reason: bitwise compiler implementation is not started
      required_runner: repository Rust and PowerShell test environment
      planned_commands: [cargo test, pwsh -NoProfile -File tests/run_compact.ps1]
      owner: implementation assignee
      evidence: [spec.json]
    - id: UV2
      reason: independent probes ran only on Windows GCC16 and Clang22
      required_runner: existing Ubuntu CI GCC14 and Clang18
      planned_commands: [existing CI E2E matrix after implementation]
      owner: implementation assignee
      evidence: [.github/workflows/ci.yml, target/bitwise-review/summary.json]
```

platform間の実行同等性は未検証。今回のWindows probeからLinux／macOSでの成功を推定しない。非典型符号表現の実機不在は、設計の範囲証明と構造検査で扱う既知の検証制約である。

## Review Verdict

- VERDICT: APPROVED
- TASK: bitwise-logic-operators design.md 修正後の設計レビュー（実装タスクなし）
- MECHANICAL_RESULTS:
  - Tests: PASS（新規review probe: `python target/bitwise-review/verify.py`、exit 0、`target/bitwise-review/summary.json`。既存helper試作のhash・成功ログを照合して値oracleを再利用。新機能テストと標準スイートはNOT_RUN）
  - TBD/TODO grep: CLEAN（今回の文書差分）
  - Secrets grep: CLEAN（今回の文書差分、credential候補なし）
  - Static checks: PASS（受入基準本文不変、traceability 59/59、文書参照、差分と承認状態。`target/bitwise-review/document-audit.json`）
  - Boundary: WITHIN（設計・記録・要件冒頭の説明のみ。src/tests/CIの変更なし）
  - Boundary audit: CLEAN（旧未知文字テストのfile plan漏れを解消。任意改善は未採用として分離）
  - RED phase: N/A（文書の設計レビュー。負の対照の実測は上記probe）
- FINDINGS:
  1. Important F1〜F5: 受領時に確認した設計上の不足は修正済み。
  2. Important F6: 要件の承認説明を既存の全体承認記録へ同期済み。
  3. Suggestion: 名前の共有化・出力順・oracle／集約・Not統合・追加fixture／CIは上記の任意改善。
- REMEDIATION: 必須の追加修正なし。実装時に追加した検証計画を実行する。
- SUMMARY: 対象の修正後設計レビューは通過。ユーザー承認と実装検証は未実施のまま維持する。
