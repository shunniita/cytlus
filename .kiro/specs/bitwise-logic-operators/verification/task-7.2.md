# タスク7.2: 規格版・処理系・最適化の検証証拠

最終レビューでの修正（`98d1d16`、`b448467`）の後の版で取り直した証拠。
`b448467` と `cf038e6` の間に `src/` と `tests/` の差分はなく、`cf038e6` での変更はroadmapの記述だけ。

## ブランチCI（必須証拠）

対象は `cf038e68cb31c56eff8cc511fc4150b4e57c440d`。
[ブランチCI 36019847710](https://github.com/shunniita/newlang_to_C/actions/runs/36019847710) は成功した。
jobログで確認した環境は、runner image ubuntu-24.04、GCC 14.2.0（Ubuntu 14.2.0-4ubuntu2~24.04.1）、Ubuntu Clang 18.1.3、rustc 1.98.1。

| C処理系 | 規格 | 最適化 | 算術harness | 全E2E（うちbitwise） |
|---|---|---|---:|---:|
| GCC 14 | C11 | O0 | 854/854 | 77/77（4） |
| GCC 14 | C11 | O2 | 854/854 | 77/77（4） |
| GCC 14 | C23 | O0 | 854/854 | 77/77（4） |
| GCC 14 | C23 | O2 | 854/854 | 77/77（4） |
| Clang 18 | C11 | O0 | 854/854 | 77/77（4） |
| Clang 18 | C11 | O2 | 854/854 | 77/77（4） |
| Clang 18 | C23 | O0 | 854/854 | 77/77（4） |
| Clang 18 | C23 | O2 | 854/854 | 77/77（4） |

算術harnessは8構成の合計で6,832/6,832。854行には92 helperの直接行と、i8/u8の全入力を検査する集約行8本を含む。
8構成に失敗・SKIPはない。Rust 695件、snapshot 77件、出力契約、C標準名の安全性行列、build／fmt／clippy（`-D warnings`）、C23必須プローブもすべて成功した。
E2Eは全fixtureに `-Werror=parentheses` を付けて実行している。bitwiseの4件のうち74は終了コード0、75〜77は期待どおり停止した。

## 手元でのC99・C17の追加確認

対象は `cf038e68cb31c56eff8cc511fc4150b4e57c440d`（上のCIと同じ版）。
処理系は gcc 16.2.0（MSYS2）と clang 22.1.8（MSYS2）。

- bitwiseの4 fixture（74〜77）: C99／C11／C17／C23 × gcc／clang × O0／O2 の16構成すべてで4/4、runnerの終了コード0。CIのC11／C23と合わせて、設計の16構成を満たす。
- 算術harness: C99とC17でそれぞれ854行×4構成＝3,416/3,416、終了コード0。

実行したコマンド（`cargo build` の後、1つずつ直列に実行）:

```sh
for c in gcc clang; do for s in c99 c11 c17 c23; do for o in O0 O2; do
  pwsh -NoProfile -File tests/e2e/run_e2e.ps1 -Compiler $c -Std $s -Opt $o -Filter '*_bitwise_*'
done; done; done
pwsh -NoProfile -File tests/arith/run_arith.ps1 -Std c99
pwsh -NoProfile -File tests/arith/run_arith.ps1 -Std c17
```

保存した完全ログ（このディレクトリ）:

- `local-e2e-{gcc,clang}-{c99,c11,c17,c23}-{O0,O2}.log`: 16構成のE2E出力。
- `local-arith-c99.log`、`local-arith-c17.log`: 算術harnessの出力。
- `local-summary.txt`: 各コマンドのrunner終了コードと集計行。
- `local-revision.txt`、`local-toolchain.txt`: 対象版と処理系のバージョン。

## 表現非依存の根拠

値テストはどれも2の補数の実機で行っているため、C処理系の符号表現に依存しないことの根拠にはしない。根拠は次の2つ。

- 設計の範囲証明（design.md BitwiseHelper の不変条件1〜5）。符号付き値を直接ビット演算せず、64bit符号なしへ変換してから演算し、同幅へ縮約し、範囲内の変換だけで符号を戻す。Notは `UINT64_MAX ^` で表し、Cの `~` を使わない。
- 32本体の完全一致テストと構造テスト（`src/codegen/tests.rs`）。期待文字列は生成器とは独立に設計の固定形から作った。Cの `~` への置き換えと、64bit変換を外した本文の2つの負の対照を拒否する。これらはCIのRust 695件に含まれて成功した。

## 保存した証拠

- [CI完全jobログ](ci-36019847710.txt)（SHA-256 `fd156f0f355c5a88fc75c6b8a3f6b486123422179cf907f01c56874264fd9028`）: 実行コマンド、ツールチェーンのバージョン、全テスト結果。
- 各runnerの終了コード0は、失敗時に非0を返すrunnerの実装と、CI stepの成功から確かめた。
