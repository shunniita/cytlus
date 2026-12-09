# extern-repr-c-references の統合検証

2026-12-02、Windows x64。開始版は `1d2ed3b`、実装版は `4363b56`（以後のコミットは記録の更新だけ）。全タスクが完了した。正式な人間承認は保留（[委任の記録](workflow-delegation.md)）。

## 環境と成果物

- Rust 1.100.0、GCC 16.2.0（MSYS2 ucrt64）、Clang 23.1.6（MSYS2 clang64）、PowerShell 7.6.9、CPython 3.14.7。`nm` と `llvm-nm` は MSYS2 のもの。
- 開始版 CLI: `target/extern-repr-c-references/start-build/debug/cytlusc.exe`（SHA-256 先頭 `8818909842a47f87`、`target/er/tool/artifacts.json`）。
- 実装版 CLI: `target/extern-repr-c-references/current-build/debug/cytlusc.exe`（SHA-256 先頭 `683d7b9cfc85ce23`、`4363b56` のソース）。
- コンパイラの変更は `src/semantic.rs` と `src/semantic/generic_types/globals.rs` の2ファイルだけ（`bf8bda4`）。

## 検査と結果（最終版、直列実行）

ログは `target/er/g62/` にある。

| 検査 | 終了コード | 結果 |
|---|---:|---|
| `pwsh -NoProfile -File tests/run_compact.ps1` | 0 | 全16段成功。Rust 2,799件、算術 9,564件、GCC/Clang E2E 各126件（O2 も同数）、float 18件、float-release 55件など。ログ `target/test-logs/20261202T052827235Z-5596a3d2013b4c1d87fff64993eb0fd2` |
| `tests/extern_repr_c_references/run_abi.py` | 0 | 同一翻訳単位、GCC/Clang × C99/C11/C17/C23 × `-O0`/`-O2` の16構成。正例16件が受理され、負の対照64件（`const` 欠落・`const` 過剰・別タグ・値渡し）がすべて型の衝突で拒否された。欠落構成なし |
| `tests/extern_repr_c_references/run_effects.py` | 0 | 別翻訳単位、上の16構成 × hosted/freestanding の32構成。実行6ケース（192実行）、レイアウト照合32、未定義シンボル比較32、freestanding の include 観測を通過。欠落構成なし |
| `tests/extern_repr_c_references/run_guide.py` | 0 | 言語仕様の掲載例3ファイルを抽出し、GCC/Clang × 両プロファイルの4実行すべてで終了コード12 |
| `tests/extern_repr_c_references/compat.py`（開始版 vs 実装版） | 0 | 4,882入力 × 両プロファイルの9,764比較で、終了コード・stdout・stderr がすべてバイト一致。意図した差分は0件 |

## 要件ごとの確認

| 要件 | 確認内容 | 証拠 |
|---|---|---|
| 1.1 | 無修飾・公開修飾の `&S`・`&mut S` を受理し、混在宣言で `const S *`・`S *`・値渡し・整数参照が宣言順に並ぶ | `tests/extern_repr_c_references.rs`（2.1）、`run_abi.py` |
| 1.2〜1.5 | 欠陥のある `#[repr(C)]`、非 `#[repr(C)]` 型、型引数、`&m.Secret`、`#[export]`、戻り値、`pub extern` を経路ごとの診断列で拒否し、生成Cは空 | 同ファイル（2.2〜2.5） |
| 1.6、1.7 | 同一モジュール内の重複、モジュール間の統合と署名衝突、root の保持、未到達宣言の除外と未到達でも行う診断 | 同ファイル（3.1） |
| 2.1、2.3〜2.5 | 通常関数と同じ借用・再借用・兄弟 field・配列要素・競合の規則 | 同ファイル（3.2） |
| 2.2 | 通常経路、`import std;`、独自ジェネリック型、ジェネリック関数の具体化の各経路で受理と診断が一致または設計どおりに異なる | 同ファイル（2.3〜2.5、3.3、3.4） |
| 2.6 | 左から右の評価、範囲外の停止（hosted 43、freestanding 42）、後置 `?` の早期返却で後続の評価と外部呼び出しが起きない | `run_effects.py`、同ファイル（3.5） |
| 3.1 | 生成Cの型定義とプロトタイプ | `run_abi.py`、同ファイル |
| 3.2、3.3 | 同じオブジェクトでのポインター同値、全 field の読み取り、入れ子・配列要素への書き戻しと隣接部分の保持 | `run_effects.py` |
| 3.4 | 利用手順と C 実装の契約を `docs/LANGUAGE_SPEC.md` に掲載し、掲載例を実行 | `run_guide.py` |
| 4.1 | 両プロファイルで同じ動作。参照渡しで未定義シンボルが値渡しの対照から増えない。freestanding の include は `<stdint.h>` と `<stdbool.h>` だけ | `run_effects.py` |
| 4.2 | 同一翻訳単位16構成の型照合と負の対照 | `run_abi.py` |
| 4.3 | 別翻訳単位32構成の実行と `sizeof`・`offsetof` のレイアウト照合 | `run_effects.py`（`layout.c`） |
| 4.4 | 開始版との互換比較 | `compat.py` |

## 互換コーパス

4,882入力の内訳は次のとおり。

| 採取元 | 入力数 |
|---|---:|
| 追跡済みの `.cyt` | 583 |
| 文書の掲載例 | 266 |
| Rust テストの文字列リテラル | 1,065 |
| Rust テストのテンプレート展開 | 1,884 |
| Rust テストの複数ファイル入力 | 284 |
| Rust テストから直接起動する CLI 入力 | 84 |
| 既存ハーネスが実行時に作る入力 | 716 |

除外は35件。文書の説明用の断片26件、Rust の字句・構文の断片4件、エントリファイルのない構成3件、独自の `ModuleSource` の読み込み挙動に依存する構成1件、CLI 組み込みの `bytes.cyt` 1件。外部C境界の検索で Rust テストを22ファイル追加し、`tests/readonly_array_slices.rs` のスライス拒否例も含めた。外部関数の仮引数に解決可能な `#[repr(C)]` 構造体参照を含む既存入力は見つからず、意図した差分は0件だった。

## 仕様と実装の食い違い

- 要件 1.1 は公開構造体を `pub #[repr(C)] struct` と書いているが、現行のパーサーが受け付けるのは `#[repr(C)] pub struct` の順で、設計・テスト・掲載例もこの順に従った。要件書は仮承認のハッシュを保つため変更していない。
- 設計の診断表に挙げていないタプル型・関数型の付加診断も、経路ごとにテストで固定した。

## 未確認の範囲

- GitHub Actions（Ubuntu）では未実行。CI に追加した3本の手順は Windows でだけ確かめた。
- Linux・macOS での実行。

## 機能全体の統合監査

全タスクの完了後、要件網羅と、設計整合・境界の2観点で独立に監査した。どちらも **GO** で、Critical は0件だった。

- 要件網羅: 1.1〜4.4 の全基準に、文言どおりに確かめる実装とテストが対応している。`cargo test --test extern_repr_c_references` は19件すべて成功した。
- 設計・境界: コンパイラの変更は設計どおりの2ファイルだけで、通常経路と汎用型経路の判定は同じ構造体の集合を受理する。
- 低リスクの指摘として次を残す。
  - 通常経路の判定はジェネリックな構造体を除外する条件を持たない。ジェネリック宣言を含むプログラムは必ず汎用型経路に進む（`requires_instantiation`）ため現状は食い違わないが、この前提が変わる場合は両経路の判定を再検証する。
  - 要件3.2のアドレス同一性は、同じ場所での `a == b`・別の場所での `a != b` と書き戻しで間接的に確かめている。C 側の受け取ったアドレスを呼び出し元の実アドレスと直接比べてはいない。
- 正式な人間承認は保留。
