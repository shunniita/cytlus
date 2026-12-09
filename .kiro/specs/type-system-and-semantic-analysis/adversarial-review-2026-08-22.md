# 現状の steering のまま設計へ進めず、公開契約を先に修正・承認する

## 判定

- **Verdict:** REJECTED
- **Canonical decision:** `revise`
- **対象:** `product.md`、`tech.md`、`roadmap.md` の未コミット差分と、本specの `research.md`
- **基準:** branch `type-system-spec`、HEAD `985ce01`、2026-08-22時点
- **現在のgate:** requirementsの修正と再レビューは進めてよい。designとimplementationは、requirements承認まで進めない。

今回のgap analysisは、既存資産と欠落境界をかなり丁寧に拾えている。一方、新しいsteeringには、数値リテラル、オーバーフロー、移植性、モノモーフィゼーションという公開契約上の未決事項が残る。ここを確定事項として扱うと、requirementsと実装のどちらかが後で破綻するため、現状は差し戻しとする。

このメモの目的は、次のrequirementsレビューまでに決める事項と、実装へ進むための停止条件を固定することにある。個々の仕様案をこの場で採択することや、未承認の `research.md` をdesign決定へ昇格させることは対象外とする。

## 機械検証

| 検証 | 結果 |
|---|---:|
| `cargo fmt --all -- --check` | PASS |
| `cargo clippy --all-targets -- -D warnings` | PASS |
| `cargo test --all-targets` | 106/106 PASS |
| snapshot | 19/19 PASS、SKIP 0 |
| GCC E2E | 19/19 PASS、SKIP 0 |
| Clang E2E | 19/19 PASS、SKIP 0 |
| C99でのGCC・Clang追加確認 | 38/38 PASS |
| `git diff --check` | PASS |
| 新規の `TODO`、`FIXME`、`TBD`、`HACK`、`XXX` | なし |
| 秘密情報らしい追加 | なし |

緑の検証結果が保証するのは、現在の実装と既存oracleの範囲である。今回steeringへ追加された将来の言語契約までは保証しない。とくに恒常的なE2Eは `tests/e2e/run_e2e.ps1:73` で `-std=c11` を使っており、C99はまだ常設gateではない。

## Findings

### F1 — Important: 数値suffixと「型を持たないリテラル」が衝突している

`tech.md:52-58` は、暗黙の数値変換を禁止し、整数リテラルは文脈で型が決まり、文脈がなければ `i32` へfallbackすると定めている。しかし現行parserは `i8`、`u64`、`isize`、`usize` などのsuffixを受理する一方、`src/numeric.rs:52-54,65,79,110` でsuffixの型情報を捨て、radixとmagnitudeだけを残す。`src/parser.rs:532` と `src/codegen.rs:287-288` にも型情報は渡らない。

この状態では `1u64` が `1` と同じ意味なのか、`u64` 型を指定するのか、将来拒否するのかが決まらない。さらに明示castを必須としながら、その構文、範囲外変換、失敗時の責任specがない。

**必須修正:** 「型を持たない」の対象をsuffixなしリテラルに限定するかを明記し、suffixの意味、`isize` / `usize` の扱い、cast構文、範囲外変換の結果、診断責任を同じ契約として決める。既存の受理入力を拒否または意味変更する場合は、影響するrequirementsとoracleを改めて承認する。

### F2 — Important: debug/releaseオーバーフロー契約の入力境界がない

`tech.md:48-51` と `roadmap.md:94` は、debugではtrap、releaseではwrapとし、`wrapping_*`、`checked_*`、`saturating_*` も掲げている。しかし現行CLIはsource fileしか受け取らず、profileの指定元や生成物への記録方法がない。

加算、減算、乗算、単項マイナス、`MIN / -1`、0除算、型幅以上のshift、定数式、cast時の範囲外を同じ規則で扱えるかも未定義である。加えて `checked_*` の戻り値候補になる `Option` / `Result` は、`product.md:90-93` ではPhase 4に置かれている。

**必須修正:** profileの所有者と選択経路を決め、演算ごとのdebug結果、release結果、診断または実行時失敗を表にする。明示的オーバーフロー演算を今回実装しないなら、予約する名前と意味だけを定めるのか、後続specまで文言自体を保留するのかを明記する。

### F3 — Important: portability、freestanding、library tierの約束に所有者がいない

`product.md:49-57` はEmbedded First、freestanding優先、任意の標準ライブラリtier、未使用コードを生成Cへ含めないことを約束している。一方、`tech.md:5-8` は対象をC99以上とし、現行Codegenは `src/codegen.rs:71-73` で `<stdint.h>`、`<stdio.h>`、`<stdbool.h>` を常に出力する。現在のC99確認はhosted環境で成功しているが、freestanding経路の証明にはならない。

また「未使用library codeを生成しない」には、到達可能性のroot、export、関数pointer、module初期化、副作用、分割コンパイル、tier選択の規則が要る。現roadmapはtierの中身をPhase 6へ置く一方、この基盤契約の担当を示していない。

**必須修正:** 対象表現を「任意の準拠C99+ compiler」へ揃え、hostedとfreestandingのprofile、利用可能headerとruntime、恒常的なC99検証laneを定める。到達可能性とtier選択の責任をPhase 3またはPhase 6のspecへ割り当てる。

### F4 — Important: モノモーフィゼーション限定とcontest tierが未承認の高影響判断になっている

`tech.md:37-38` はgenericをモノモーフィゼーション限定とし、function pointerによるdispatchを使わないと断定する。`roadmap.md:40,158` もその制約を前提にし、`product.md:71` は競技プログラマーを新しい対象利用者へ加えている。

これはコードサイズ、compile時間、重複instantiation、動的dispatch、Embedded Firstとの両立に影響する。gap analysisから自動的に確定できる種類の判断ではない。

**必須修正:** 人間の承認まではproposalと表示する。少なくともコードサイズ、compile時間、実装複雑度、将来の動的dispatch、判断の可逆性で比較し、contest tierを主要対象へ加えるかも別途承認する。

### F5 — Important: product steeringの進捗表示が実態より古い

`product.md` は現在もPhase 1相当の表示を残し、Nextにsnapshotとstructured error reportingを含めている。しかし両者はすでに完了・検証済みで、現在の次候補はtype systemとsemantic analysisである。

この不一致は、後続agentが完了済み作業を再計画したり、現在の承認gateを誤認したりする原因になる。

**必須修正:** 現在地をPhase 2へ更新し、snapshot、structured error reporting、numeric fidelityをDoneへ移す。type system and semantic analysisは、requirements未承認であることが分かる形でNextに置く。

### F6 — Suggestion: acceptance criteriaの件数が古い

`research.md:276` は43件と記すが、現行requirementsのacceptance criteriaは47件ある。coverage計画の分母がずれるため、43を47へ直す。

## 維持すべき点

`research.md` はrequirementsが未承認であることを明記し、`Unit`の名前空間とC表記、配列長、名前空間、semanticとnumericの診断集約、member receiver型の追跡範囲を未解決事項として残している。この扱いは妥当である。既存の `numeric_context`、19 snapshot、GCC / Clang oracleを再利用する方針も維持する。

ただし `research.md` は現時点でuntrackedであり、承認済み仕様や完了証跡ではない。`spec.json` も `requirements_approved: false`、`design_approved: false`、`tasks_approved: false`、`ready_for_implementation: false` のままである。

## 再レビュー条件

- F1からF5までの公開契約をsteeringまたはrequirementsで解消する。
- F6の件数を現行requirementsへ合わせる。
- モノモーフィゼーションと対象利用者の変更について、人間の承認記録を残す。
- requirementsの未解決事項を確定するか、責任を持つ後続specへ明示的に移す。
- requirements承認後にdesignへ進み、implementationはdesignとtasksの承認後に限る。
- C99を製品契約に残すなら、既存C11 E2Eとは別にC99の常設gateを用意する。

現時点の暫定スタンスは、数値suffixとオーバーフローをtype-system specの前提契約として先に固め、freestandingとlibrary reachabilityにはroadmap上の所有者を付ける、というものになる。この2点を曖昧なままdesignへ進むより、requirementsレビューでいったん止めたほうが手戻りは小さい。
