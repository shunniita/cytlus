# 調査と設計判断

## Summary
- **対象:** MSVC を e2e の検証対象に加える（要件 1〜3）。既存の検証基盤への拡張で、軽量の調査を行った。
- **主な発見:**
  1. 修正 #122 の後、MSVC（VS 2022 17.x、`/std:c11 /W3`）で e2e 127件はすべて期待どおりに終了する。残る警告は C4244 と C4101 の2種類で、計4ケース。
  2. C4244 は、境界検査付きの添字を退避する一時変数（`TempRole::AccessIndex`）を添字式の型（例 `i32`）で宣言し、`cytlus_index_i64` の戻り値（`uint64_t`）を代入していることが原因。値は常に配列長未満なので結果は正しいが、型が合っていない。
  3. C4101 は、使われないローカル変数（利用者の未使用束縛 `empty_structs` と、`false && (...)` の右辺だけで使う一時変数 `63_expression_parentheses`）から出る。gcc・clang の e2e でも未使用変数の警告は有効にしていない。

## Research Log

### MSVC の警告の出どころ
- **調べた方法:** 修正 #122 適用後の生成 C を `cl /nologo /std:c11 /W3 /utf-8` でコンパイルし、警告行を生成 C と照合した（2026-12-04）。
- **結果:**
  - `eo_read_order`・`eo_place_order`: `cytlus_tempN = cytlus_index_i64(...)` の代入で C4244（`uint64_t` → `i32`）。
  - `63_expression_parentheses`: `if (!(false && (cytlus_temp16 = left(), ...)))` で、定数の `false` の右辺にしか現れない一時変数に C4101。
  - `empty_structs`: 利用者が書いた未使用の `let` に C4101。
- **影響:** C4244 は型の不一致なので生成側で直す。C4101 は Cytlus が未使用束縛を許す以上、生成 C から根絶するには束縛の使用解析が要り、e2e の目的（実行結果の検証）から外れる。

### e2e ランナーと標準検証の構造
- `tests/e2e/run_e2e.ps1` は `-Compiler gcc|clang` を `ValidateSet` で受け、`tests/test_support/compiler_family.c.in` を前処理して処理系の系統を確かめてからコンパイルする。コンパイル引数は gcc 形式（`-o`、`-std=`、`-pedantic-errors`、`-Werror=...`）。
- `tests/run_compact.ps1` は段を `[pscustomobject]@{ Name; FilePath; ArgumentList; SummaryKind }` の配列で定義し、直列に実行する。
- CI（`.github/workflows/ci.yml`）の `test` ジョブは `ubuntu-24.04` だけで、Windows は `evidence-contract` ジョブにしかない。
- MSVC は `cl` が PATH にあるだけでは動かず、Visual Studio の開発者環境（`INCLUDE`・`LIB` など）が要る。`vswhere.exe` は VS インストーラと GitHub の `windows-latest` に同梱されている。
- 手元での検証で、生成 C と同名の補助 C（`tests/e2e/cases/<name>.c`）を同じディレクトリでコンパイルすると、両方の `.obj` が同じ名前になり上書きされた。

## Design Decisions

### Decision: C4101 はランナーが MSVC に渡す引数で外す（2026-12-04 改訂）
- **改訂の理由:** 当初は下の 2（生成 C の `#pragma`）を選んだ。実装すると生成 C 全体が変わり、モジュール可用性の基準ファイルと標準ライブラリの凍結した観測（生成 C とそのハッシュ）が一致しなくなった。利用者の判断で、生成 C を変えずに e2e ランナーが `/wd4101` を渡す方式に改め、要件 2 から C4101 を外した。

### Decision（当初案・不採用）: C4101 は MSVC の該当警告だけを生成 C で無効にする
- **Context:** 要件 2.1・2.2 は警告レベル3で警告0件を求める。
- **Alternatives:**
  1. 未使用ローカルを生成しないよう束縛と一時変数の使用解析を加える
  2. MSVC のときだけ C4101 を `#pragma warning(disable: 4101)` で無効にする
- **Selected:** 2
- **Rationale:** 未使用のローカルは C の意味を変えない。gcc・clang でも `-Wunused-variable` を検証に入れていない。1 は意味解析への大きな変更になり、この spec の範囲を超える。
- **Trade-offs:** MSVC で生成 C を読む人は C4101 を見なくなる。gcc・clang の出力は `#ifdef _MSC_VER` で囲むので変わらない。

### Decision: 添字の退避は境界検査の戻り値の型で宣言する
- **Selected:** 境界検査付きの `AccessIndex` 退避は `u64` で宣言する。境界検査なしの退避は従来どおり添字式の型。
- **Rationale:** 退避した値は境界検査の戻り値そのものなので、その型で持つのが正しい。キャストで隠すより原因を直す。

### Decision: MSVC の開発者環境はランナーが自分で取り込む
- **Selected:** `run_e2e.ps1 -Compiler msvc` は、`cl` が使えなければ `vswhere.exe` で最新の VS を探し、`vcvars64.bat` の環境変数を取り込む。CI でも同じ経路を通す。
- **Rationale:** 手元と CI で同じ手順になり、外部の Action に依存しない。

## Risks & Mitigations
- **MSVC のバージョン差で警告が増える:** CI の `windows-latest` が新しい MSVC に上がると、新しい警告で落ちうる。失敗時の出力に警告番号を出し、原因をすぐ特定できるようにする（要件 3.4）。
- **`#pragma` で無効にした C4101 の陰に実害のある未使用が隠れる:** 未使用変数は意味を変えないので許容する。

## References
- Microsoft Learn: Compiler Warning (level 3) C4101、Compiler Warning (levels 3 and 4) C4244
- Microsoft Learn: `/std` (Specify Language Standard Version)、`vswhere`
