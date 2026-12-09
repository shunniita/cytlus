# checked-shifts の統合検証

2026-12-02、Windows x64。開始版は `1d2ed3b`、レビュー後の検証対象は `998ce52` に本レビューのテスト・検証用スクリプト・文書の修正を加えた作業ツリー。正式な人間承認は保留（[委任の記録](workflow-delegation.md)）。

## 環境と成果物

- Rust 1.100.0（Clippy 0.1.100、rustfmt 1.11.0）、GCC 16.2.0（MSYS2 ucrt64）、Clang 23.1.6、PowerShell 7.6.9、CPython 3.14.7、cccc 1.8.0。
- 開始版 CLI は `1d2ed3b` のクリーンな checkout（`target/checked-shifts/start-src`）から構築済みの `target/checked-shifts/st3/debug/cytlusc.exe`。SHA-256 は `7531bcf7be84810e044c59275fdbc976da854b0bf0dd366eb38eac2af9ae3106`。ビルド記録は `target/test-logs/checked-shifts/b3/compiler-builds.json`。
- 候補 CLI は `target/checked-shifts/cand/debug/cytlusc.exe`。SHA-256 は `197ead9fc53975eaf8b55461bd94631205223ba339f0be528cee567ad4570b45`。`cargo build --locked --offline --bin cytlusc --target-dir target/checked-shifts/cand --message-format=json-render-diagnostics` で確認した。

## 実装後レビューの再検証

ログは `target/test-logs/checked-shifts/review/` にある。Python は CPython 3.14 を使用し、C コンパイラを使う各検査では PATH に MSYS2 の `ucrt64/bin` と `clang64/bin` を加えた。

| 検査 | 終了コード | 結果とログ |
|---|---:|---|
| `cargo build --locked --offline`、`cargo clippy --locked --offline --all-targets -- -D warnings`、`cargo fmt --check` | 各0 | 警告なし。`cargo-{build,clippy,fmt}.*` |
| `cargo test --locked --offline` | 0 | 2,794件成功、失敗・無視0件。同じ型引数を持つ利用者定義 `Option<u8>` と同梱 `std.Option<u8>` の拒否テストを含む。`cargo-test-rerun.*` |
| 候補 CLI のビルド（上記コマンド） | 0 | 警告なし。`candidate-build-clean.jsonl`、`candidate-build-clean.stderr.log`、`candidate-build-clean.exit.txt` |
| `run_matrix.py --compiler <候補CLI> --check-negative-controls` | 0 | 事前検査の C23 条件を CI と同じ `__STDC_VERSION__ > 201710L` に統一。GCC/Clang × C99/C11/C17/C23 × `-O0`/`-O2` × hosted/freestanding の32構成が初回・復元とも成功。各構成で掲載例 `guide`、`matrix`、`standalone` の3プログラムをビルドし、計223件を観測した。8ビットの全262,144組合せと内部関数16個の生成C構造も確認した。対照5種（値、停止入口、freestanding の include、掲載例、評価順）はそれぞれ32・32・16・32・32構成で検出。`mk_pfxg5h/summary.json`、`matrix.exit.txt`、`c23-macro-probe.log` |
| `freeze_inventory.py --output <新規パス>` | 0 | 開始版の Rust 埋め込み・組み立て入力53件を追加し、392件に拡張。公開シフト名を使う旧い対照2件の除外を維持。`freeze-final.*` |
| `compat.py`（開始版 vs 開始版、`--check-negative-controls`） | 0 | 784比較が一致。終了コード・生成C・stderr の破損3件を検出し、元の観測も再照合した。`c-7d896dbd/`、`compat-self.exit.txt` |
| `compat.py`（開始版 vs 候補） | 0 | 784比較で終了コード・stdout・stderr がすべてバイト一致。各プロファイルで受理199件、拒否193件。`c-6e54fb73/`、`compat-candidate.exit.txt` |
| `pwsh -NoProfile -File tests/e2e/compare_baseline.ps1 -BaselineExe <開始版CLI> -CurrentExe <候補CLI> -LogDirectory <ログ先>/e2e` | 0 | Task 7.4。GCC C11 `-O0` と Clang C11 `-O2` で各126件の生成Cを両側ともコンパイル・実行し、252件の終了コード・タイムアウトの有無・stdout が一致。個別の終了コードは `e2e/compare.json`、スクリプトの終了コードは `e2e.exit.txt`。 |
| `cccc --no-cache --table` と JSON 出力 | 各0 | 変更した Rust・Python の3ファイルで解析エラー0件。認知的／循環的複雑度は `checked_shifts.rs` が35／42→36／44、`freeze_inventory.py` が252／166→268／177、`run_matrix.py` が205／182。`cccc-before-all.*`、`cccc-after-all.*` |

Task 7.3の行列では、初回と復元の各32構成について `result.json` が指す `m.c` と `s.c` の計64本ずつを照合した。全てが Task 4.5の同じプロファイルの `matrix.c` と `standalone.c` にバイト一致したため、Task 4.5のC99の値域の根拠を適用できる。[初回の行列結果](../../../target/test-logs/checked-shifts/review/mk_pfxg5h/p/summary.json)、[復元後の行列結果](../../../target/test-logs/checked-shifts/review/mk_pfxg5h/r/summary.json)、[Task 4.5の値域の根拠](../../../target/test-logs/checked-shifts/task4-20261202T114505450Z/ranges.md)

両方の `compat.py` 実行に `--build-record target/test-logs/checked-shifts/b3/compiler-builds.json` を指定した。CLI のパス・SHA-256 と実引数は各実行の `run.json` に保存した。

開始版の Rust ファイル196件を検索し、入れ子のシフトを含むプログラム、Rust テストが展開するシフト式、既存の `checked_add` 予約名検査などを出典とともに追加した。字句解析用の断片、型引数の閉じ括弧、Rust や生成C側の演算は Cytlus の比較入力の範囲外とした。

実装完了時の `pwsh -NoProfile -File tests/run_compact.ps1` は終了コード0、全16段成功。Rust 2,793件、算術9,564件、GCC/Clang E2E 各126件（`-O2` も同数）。当時の完全なログは `target/test-logs/20261202T123242622Z-0f4275e002f0452392afae7847494057/`。

## 要件ごとの確認

| 要件 | 確認内容 | 証拠 |
|---|---|---|
| 1.1〜1.4 | 全8整数型の呼び出し、無修飾の組み込み呼び出しでの直接 `import std;`、同梱 `Option<T>` の型同一性、値参照・修飾名・型引数・定数文脈の拒否 | `tests/checked_shifts.rs`、`cases.json` の拒否48件 × 両プロファイル |
| 2.1〜2.3 | 整数型の推論と `i32` への既定化、診断の優先順位と実引数の検査、値域と符号なし型の単項マイナス | 同上 |
| 3.1、3.2 | 左右のシフト結果（負の左引数を含む。`checked_shl(-7i8, 7)` は `Some(-128i8)`）、範囲外の量で `None()` | `run_matrix.py` の固定値200件と8ビット全組合せ |
| 3.3 | 左から右の評価、各引数での停止と `?` の早期返却、中断までの副作用の保持 | `run_matrix.py` のトレース（例: 第2引数での停止は `1, 2, trap`） |
| 3.4 | C99 で定義された演算と範囲内の符号付き変換、停止入口を要する処理がなければ生成しない | 生成Cの構造検査（32構成）、単独リンク（終了値42） |
| 3.5 | 利用者の同名関数・既存演算との共存、到達可能性 | `tests/checked_shifts.rs` |
| 4.1 | 開始版との互換 | `compat.py`（784比較）、E2E 補助比較（252件） |
| 4.2 | 旧い未実装の対照を `checked_pow` に置き換え | `tests/wrapping_checks.rs`、`src/semantic/typing.rs` の単体テスト |
| 4.3 | 言語仕様の記載と、掲載例そのものの実行 | `docs/LANGUAGE_SPEC.md`、`run_matrix.py`（掲載例32構成） |
| 4.4 | 32構成、負の対照5種、CI への接続 | `run_matrix.py`、`.github/workflows/ci.yml` |

## 仕様と実装の食い違い

- レビュー前の要件と設計は、未 import の修飾呼び出しに未解決モジュールの診断を記載していた。両文書を既存の `` undefined variable `std` `` に合わせた。同梱 `std` の直接 import がない `const fn` で、未定義の定数関数の診断に続いて直接 import を求める診断が同じ識別子に出ることも記載した。開始版の `checked_rem` と候補の両演算で、演算名を置き換えると診断の文言・位置・順序が両プロファイルで一致した。18観測がそれぞれ終了コード1で、生成Cは空だった（`diagnostic-parity.log`、照合の終了コード0は `diagnostic-parity.exit.txt`）。
- レビュー前の設計にある互換比較コマンドには必須の `--build-record` が欠けていた。設計の2箇所を修正した。`tasks.md` の7.4にある引数の例は設計の PowerShell 手順を参照している。
- 設計では、比較スクリプトが実行のたびに開始版の worktree を作る。実装では `build_start.ps1` に `-StartCheckout` を追加し、作成済みのクリーンな checkout も渡せるようにした（省略時は設計どおり作成する）。
- 既存の整数シフトの設計書（`integer-shift-semantics/design.md`）は、`u64` は整数拡張を受けないと書いているが、現行の `(u64)lhs` だけではその保証は得られない。新しい演算では左シフトに `0u + (u64)a` を使った。既存の裸のシフトは変更していない。

## 未確認の範囲

- GitHub Actions（Ubuntu）では未実行。
- Linux・macOS での実行。

## 機能全体の統合監査

実装完了時は要件網羅と設計整合・境界の独立監査でともに **GO** だった。実装後レビューで診断の記述、型同一性を確かめるテスト、互換比較と C23 の検証に補足が必要と分かり、上記の修正と再検証を行った。

- 要件1.3の型同一性は、利用者定義の `Option<u8>` への代入が `` expected `Option<u8>`, found `std.Option<u8>` `` で拒否されることを両演算・両プロファイルで確かめた。要件1.4の修飾呼び出しと定数文脈は、開始版から引き継いだ診断規則を修正後の要件・設計に明記し、専用の拒否テストで文言と位置を確かめた。
- 設計・境界: 本番の変更は設計の範囲に収まっている。生成Cは、範囲検査がシフトより前にあり、変換もすべて範囲内で定義されている。
- 名前の衝突: ヘルパーの C 名（例: `shl_i8`）は、`extern "C" fn shl_i8` や `#[export] fn shr_u64` と同居すると `cytlus_shl_i8` などに改名され、衝突しないことを実測した。extern・export との衝突を固定する回帰テストはまだない。
- 正式な人間承認は保留。

## レビュー対応後の最終検証（`af187c8`）

ログは `target/test-logs/checked-shifts/f2/` にある。

- 最終候補 CLI を空の target（`target/checked-shifts/cand2`）から `cargo build --locked --bin cytlusc` で構築した（Cargo の `fresh:true` は0件、SHA-256 `28393a142aba51e69163e56db2b89fb99983fdfc0d0ddb2f8becd6d91e3f114b`）。
- `pwsh -NoProfile -File tests/run_compact.ps1` は終了0、全16段成功（Rust 段 2,794件）。ログ `target/test-logs/20261202T140053091Z-1d1adb37b0e94437ab0ca3cbb4218c57`。
- `tests/checked_shifts/run_matrix.py --check-negative-controls`（上の CLI）は終了0、32構成すべて成功し、負の対照5種を検出した。
- `tests/checked_shifts/compat.py`（開始版 vs 上の CLI）は終了0、392入力 × 両プロファイルの784比較がすべて一致した。
- 上の CLI（SHA-256 `28393a14…`）で `tests/checked_shifts/matrix.cyt` と `standalone.cyt` から両プロファイルで生成した C は、Task 4.5 の値域の根拠（`target/test-logs/checked-shifts/task4-20261202T114505450Z/ranges.md`）で照合した生成 C とバイト一致した（3回目の実装後レビューで確認）。値域の根拠はこの最終候補にもそのまま当てはまる。
