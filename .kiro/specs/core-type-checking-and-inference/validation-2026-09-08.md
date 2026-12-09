# core-type-checking-and-inference 再検証

## 判定

**GO — FEATURE_GO**

対象コードはコミット `da6c1dc`。敵対的レビューで発見した符号反転境界の2系統の不具合を修正し、requirements、design、tasksの承認済み範囲を現在の統合状態と実バイナリで再検証した。Requirementは10/10節、Acceptance Criteriaは101/101件を追跡し、未実装・阻害要因は見つからなかった。

## 実行ゲート

| ゲート | 結果 |
|---|---|
| `pwsh -NoProfile -File tests/run_compact.ps1` | PASS |
| Rust test | 576 passed / 0 failed |
| snapshot | 56/56 |
| arithmetic oracle | 544/544 |
| gcc E2E C11 O0 / O2 | 56/56 / 56/56 |
| clang E2E C11 O0 / O2 | 56/56 / 56/56 |
| C23 reserved-name probe gcc / clang | 1/1 / 1/1 |
| test-output contract | 1/1 |
| `cargo build --locked` | PASS |
| `cargo fmt --all -- --check` | PASS |
| `cargo clippy --all-targets --locked -- -D warnings` | PASS |

compact runnerの完全ログは `target/test-logs/20260907T214115570Z-38905137cb1b441994cac7b1ddc24253/` に保存されている。

## Revalidation Trigger

`numeric-literal-and-terminal-fidelity`の16ケース表を現在の`cyanc.exe`で再実行し、16/16一致を確認した。

### 敵対的レビューの修復

修正前に次のREDを個別に再現した。

- `let value: i64 = -(-(-9223372036854775808));` は `(-(-INT64_MIN))` を生成し、符号付きoverflowを含むCになった。
- `fn value() -> u64 { return --1; }` と `return -0u64;` は、単項マイナスの型検査を迂回して無診断で受理された。

根本原因は、整数定数式の正規化が任意段数の単項マイナスを先に畳み込み、通常のprefix型検査を迂回する一方、Codegenの`INT64_MIN`置換が直下の整数リテラルだけを見ていたことである。

修正後は、符号なし型に解決された負号付き整数定数式を意味解析で拒否し、`i64::MIN`へ解決された純粋な負号列を外側で1個の`INT64_MIN`として生成する。上記3ケースの単体・統合回帰はすべてGREENとなった。fixture 56は直接形と三重負号形を同時に実行し、snapshot、gcc、clangのC11 O0/O2、および両compilerの`-Wall -Wextra -Werror -fsyntax-only`を通過した。

## 仕様・統合監査

- Requirement 10/10節、Acceptance Criteria 101/101件を実装とテストへ追跡した。
- typingから`ValidatedProgram`、Codegenまでの共有契約、診断抑止、型別整数emissionを確認した。
- downstreamのchecked integer arithmeticとC target name safetyは、それぞれ独立specの所有範囲として保たれている。
- `TODO`、`FIXME`、期限切れguard、秘密情報、未完了taskによる阻害要因は見つからなかった。

## 非阻害の文書差分

- designの`integer_cast_pairs() -> &[CastPlan]`表記に対し、実装は`Vec<CastPlan>`を返す。所有権の内部表現差であり、公開意味と検証結果は変わらない。
- `lib.rs`と`codegen.rs`の一部説明には旧validation経路を示す表現が残る。動作・境界・受入条件には影響しない。

これらは将来文書を触る際に整理できる軽微なdriftであり、FEATURE_GOを妨げない。
