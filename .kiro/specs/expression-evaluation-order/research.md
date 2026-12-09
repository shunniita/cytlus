# Research & Design Decisions

## Summary

- **Feature**: `expression-evaluation-order`
- **Discovery Scope**: Extension。既存のsemantic計画・命名・C生成器への統合を調べた。
- **基準**: `aecc795e92616c6de673e41c07b95f95ce3c6293`、2026-10-02 UTC。
- **Key Findings**:
  - EOの言語方針は既に承認されている。新しい要件承認は残る式への適用範囲であり、基本方針の再選択ではない。
  - 値capture、場所anchor、aggregate backingは既存部品を使える。一方、Spanだけの一時キーとPendingFloatの確定経路は統合時の注意点である。
  - C99を含めるため、commaで作ったaggregate結果の後へ配列accessを付けず、名前付きstorageからの最大access chainをprefix内に保つ。
  - 手書きC形状を16構成で確認した。生成器の実装・feature validationは未実施。

## Research Log

### 承認・範囲・既存状態

- **Sources**: `AGENTS.md`、`.kiro/steering/tech.md` のEvaluation Order、`roadmap.md`、`evaluation-order-review.md`、array-value/array-parameterのrequirements・design、今回の会話承認。
- **Findings**: 2026-09-15に左→右・各1回と場所→値が承認済み。array-value実装で配列型代入は順序化済み。array-parameterでは実引数同士の順序を本specへ委譲した。
- **Implications**: 既存の順序化済み領域を再実装せず合成・回帰として扱う。古い適合状況の記述は実装検証時に整理する。

### Codegenと一時変数の接合点

- **Sources**: `src/codegen.rs` のrender_expression_with、render_array_assignment、render_array_literal_assignments、render_call_result。`src/cnames.rs` のCNames::build、planned_temp_sites、collect_full_expressions。`src/validated.rs`。
- **Findings**: 現行は型付き位置計画→命名→描画の一方向経路。新しいcaptureは旧call-resultと同じspanでも型が異なり得る。配列のslotは完全式ごとに分離し、別完全式間で共有している。
- **Implications**: 新しいrole付きキーを追加し、既存slotの寿命規則を維持する。すべての一時を同じspanだけで登録する案は採らない。

### 型確定と観測可能性

- **Sources**: `src/semantic/typing.rs` のTypeResult::finalize、type_infix、type_call、type_index_access、type_struct_literal、type_array_literal、place_anchors。`src/types.rs`、`src/codegen/casts.rs`。
- **Findings**: 全式型表はないが、必要なoperand型は型付けの各接合点で得られる。PendingFloat/Intは後から型と演算計画が完成する。現在は参照やglobalがなく、関数が呼出し側localを更新しない。代入結果はUnitでoperand不可。
- **Implications**: 必要型だけを記録し、型確定後のplannerで完成させる。感受性は呼出し・停止可能な演算と子から導く。既存の定数式計算範囲を広げない。global/参照/FFI追加時はread安定性の再審議が必要。

### C99の順序とaggregate lifetime

- **Sources**: [WG14 C99 TC3 N1256](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1256.pdf)、[WG14 C11 N1570](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1570.pdf)、[WG14 N1253](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n1253.htm)、既存array-valueの設計・probe。
- **Findings**: Cのcall引数やinitializer listの区切りは、左から右を保証するコンマ演算子ではない。コンマ演算子の左側完了後に右側へ進む規則を使える。C99のcomma結果はlvalueではなく、aggregateの一時結果内配列のaccessには寿命上の注意が必要である。
- **Implications**: `(prefix, stable_storage.projection)` を使い、`(prefix, aggregate_result).array[next_call()]` を生成しない。この注意はcallだけでなく順序付きstruct literalにも適用する。テスト成功のみを標準上の定義済み動作の証明にしない。

### 浮動小数と数値互換

- **Sources**: `src/codegen/floats.rs`、c-target-fidelityの要件・設計、`tests/float/`。
- **Findings**: float helperは型幅ごとのvolatile resultで中間丸めを保持し、除算には既存trapがある。新しい評価順序はhelperの外側で実現できる。
- **Implications**: helper本文やoracleを変えず、f32/f64のtyped captureで値を受ける。再結合・contractionや余分な精度の問題を順序化のついでに再設計しない。

### 検証資産と実測

- **Sources**: `tests/arithmetic_checks.rs`、`tests/bitwise_checks.rs`、`tests/float/run_stop.ps1`、`tests/test_support/CapturedCommand.psm1`、`tests/run_compact.ps1`、`.github/workflows/ci.yml`。
- **Findings**: 既存E2Eは改変しない生成Cの値とtrapを確認できる。正常な関数の回数・順序にはC側のtraceが必要。float専用harnessの固定38ケースへ異分野の契約を混ぜるより、同じCapturedCommandを使う小さいEO専用fixtureが明確である。
- **実測**: `design-probes/sequencing.c` の手書きモデルはgcc 14.2.0 / clang 21.1.8、C99/C11/C17/C23、O0/O2の16構成で成功。詳細と限界は `design-probes/validation.md`。
- **Implications**: 実装時は実生成Cの構造とtrace、改変なしE2E、既存数値oracleを組み合わせる。手書きprobeを完成条件へ流用しない。

### 調査手順と制約

- `AGENTS.md` と `kiro-spec-init`、`kiro-spec-requirements`、`kiro-spec-design` の該当手順・EARS・review gate・light discovery・synthesisを参照した。
- codebase-memoryツールは公開されず、`codex mcp list` は設定なしだったため、repositoryの復旧手順に従い実ソースを直接確認した。索引による網羅性は主張しない。
- コード接合点は別のread-only調査でも確認した。設計本文は調査結果を統合した案であり、調査報告だけで採用済み仕様としない。

### 独立レビューで確認したwhileの非終了

- **Sources**: `src/codegen.rs` のStatement::While、[WG14 DR 436](https://www.open-std.org/jtc1/sc22/wg14/www/docs/dr_436.htm)（C11 6.8.5p6）。
- **Findings**: 非定数条件でI/O・volatile等のないloopは終了すると仮定され得る。`while true` だけのtrap/spin対照はこの問題を検出しない。
- **Decision**: 要件3.3・3.5で承認された非終了とloop挙動を実現するため、bool literal以外のwhileを `while (1) { if (!(condition)) break; body }` へ写す。言語機能や新しい意味論の追加ではなく、承認済み意味の保持に必要な生成措置として本specが担う。
- **Validation**: 動的bool引数でfalse終了とtrue非終了を検証し、保護形の構造assertを置く。特定optimizerで元の形がloopを保持しても標準の保証とは扱わない。

## Architecture Pattern Evaluation

| Option | Strengths | Risks / Limitations | Decision |
|---|---|---|---|
| Cに順序を任せる | 出力が短い | 承認済み意味論を満たさない | 不採用 |
| 全operandを常に退避 | 説明が単純 | 不要な値コピーとsnapshot/stack増加 | 不採用 |
| 文へのhoistまたは汎用IR | 別の最適化に発展できる | 短絡・loop・scopeの再設計と範囲拡大 | 不採用 |
| 型付き局所計画＋コンマ＋既存slot | 現行の境界とC99へ適合 | key・Pending・access合成に注意 | 採用案 |
| GCC statement expressions / typeof | 複雑な式を短く書ける | 標準Cというtarget契約に違反 | 不採用 |

## Design Decisions

### 共通化する対象

- **Generalization**: 演算子・比較・実引数を「順序のない兄弟群」として共通化する。場所とaggregate構築は意味が異なるので別の契約にする。
- **Build vs Adopt**: 標準Cのコンマ、既存のtyped plan、NameRegistry、wrapper、CapturedCommandを再利用する。新crate、別runtime、汎用IRはこの要件に不要。
- **Simplification**: 全式型表、同一完全式内liveness最適化、将来の参照/FFI向けの抽象化を追加しない。access helperのprefix/tailだけを導入する。

### 既存計画との合成

配列型代入・値位置配列literal・call-resultの既存計画を正本として再利用し、同じ役割のstorageを二重登録しない。typed value captureとcall backingは別役割なので、同じspanでも異なるkeyを持つ。親の置換は描画中の子部分木だけに限定する。

## Risks & Mitigations

- Pendingの見落とし — 型確定後のplannerと保留数値式のcompile API試験。
- comma結果の非lvalue/lifetime — 最大chainのprefix/tailとC99の禁止形検査。
- slot上書き — 同一完全式内非共有、role-key、nested/再帰trace。
- 短絡・loopのhoist — 設定は元位置のみ、固定traceと負の対照。
- 大きなaggregateコピー — 観測可能性のある箇所だけcapture、完全式間slot共有。stack上限の新契約は追加しない。
- 将来の副作用で安定readの前提が崩れる — 明示的Revalidation Triggersと網羅的分類。

## References

- `.kiro/steering/evaluation-order-review.md` — 方針承認の経緯。
- `.kiro/specs/array-value-semantics/design.md` — wrapper・place・backing・slot。
- `.kiro/specs/array-parameter-semantics/design.md` — 値位置配列literalとcall-result拡張。
- `.kiro/specs/c-target-fidelity/design.md` — float・C expression context・target適合。
