# std-core-functions の統合検証

2026-12-02、Windows x64。開始版は `7f1b651`、実装版（先行検証版）は `b922609`、最終検証対象版は `0b62ae60`（`690a7f64` の到達不能コード整理および `0b62ae60` のロードマップ・`trait-bounds` 記録反映後）。技術判定は **GO**。全タスクが完了した。正式な人間承認は保留。関数の範囲は Claude が推奨案として置いたもので、利用者には個別に確認していない（[委任の記録](workflow-delegation.md)）。

`b922609` での先行検証（標準検証 `20261201T211757192Z-c5b2c375e34742c1a538d5550e85155f` 15段 + 単独 `float-release` 55件）に続き、`0b62ae60` のクリーンビルド成果物に対して標準検証・単独再実行5段・専用4ゲート・整形/静的検査をすべて追試した。

## 環境と成果物

- Rust 1.100.0、GCC 16.2.0（MSYS2 ucrt64）、Clang 23.1.6（MSYS2 clang64）、PowerShell 7.6.9、CPython 3.14.7。
- 開始版の成果物（`target/std-core-functions/start-build/artifacts.json`）: CLI `44f872c8e2b4c389…`、観測器 `92319c7315c4800a…`、rlib `5842520777c2df2a…`（SHA-256 の先頭16桁）。
- 先行実装版の成果物（`b922609`、未コミット差分なし）: CLI `b533a31bd34b909a…`、観測器 `696d81b7f94f02d8…`、rlib `e84623da170ae10c…`。
- 最終検証版の成果物（`target/std-core-functions/current-build/artifacts.json`、`0b62ae60aad6c2f3…`、未コミット差分なし・未追跡ファイル 0 件）: CLI `7091b236a7abceba…`、観測器 `0dec9b24cf379db9…`、rlib `808e85b7b4c22233…`。

## 検査と結果（最終検証版 `0b62ae60`）

- 標準検証一括実行 `pwsh -NoProfile -File tests/run_compact.ps1`（ログ `target/test-logs/20261201T224755762Z-7ae9aa11f5334c1486e50d6eb1012e08`）では、11/16段が終了コード `0` で通過した。内訳は `rust` (2,863/2,863)、`snapshot` (126/126)、`arith` (9,564/9,564)、`gcc-e2e` (126/126)、`gcc-e2e-o2` (126/126)、`clang-e2e-o2` (126/126)、`gcc-e2e-c23` (1/1)、`clang-e2e-c23` (1/1)、`contract` (1/1)、`order-contract` (142/142)、`compile-time-functions` (32/32)。
- 一括実行でホスト環境のタイムアウト制約により未完となった残り5段は、環境を切り分けた上で個別に単独実行してすべて終了コード `0` を確認した（一括完走とは区別して記録する）。
  - `clang-e2e`（一括時は `75_bitwise_left_trap_precedes_right_spin` 1件が5秒で時間切れ・125/126）: `tests/e2e/run_e2e.ps1 -Compiler clang` 単独実行で **126/126 PASS**（終了コード `0`）。
  - `order`（一括時は O2 の2段が `trace/trap-first` 10秒で時間切れ）: `tests/evaluation_order/run_matrix.ps1 -Standards c11` の初回再実行では O2 2段が通過した一方、O0 の2段で `read-trap` が一過性10秒タイムアウト（生成済みバイナリ単体実行は `exit=-1073740791`・約 2.4 秒）。再試行で **4/4 PASS**（終了コード `0`、ログ `target/test-logs/evaluation-order/matrix-20261201T235814637Z-1004`）。
  - `hosted-entry`: 既定 `-Compact`（待機 0.5 秒）の単独再実行では Windows 上の `abort()` 終了遅延により `nonreturn/stop/{gcc/c99/O0, clang/c23/O2}` 2件が時間切れ（56/58、ログ `target/hosted-entry-task6/20261202T000544704752Z`）。`-Compact -NonreturnTimeout 5.0` 指定で **58/58 PASS**（終了コード `0`、ログ `target/hosted-entry-task6/20261202T000623948271Z`）。
  - `float`: `tests/float/run_float.ps1`（標準入力クローズ＋`-EncodedCommand` 経由）で **18/18 PASS**（`qualified`, `cells=16 calibrations=2`、終了コード `0`、ログ `target/test-logs/float/candidate-20261202T000747689Z-5812`、標準出力保存 `target/test-logs/std-core-functions/float-0b62ae60.stdout.log`）。
  - `float-release`: `tests/float/test_release.ps1 -CandidateLog target/test-logs/std-core-functions/float-0b62ae60.stdout.log`（標準入力クローズ付きラッパー経由）で **55/55 PASS**（終了コード `0`、ログ `target/test-logs/float/release-tests-20261202T005531492Z-36144`）。
- 互換比較 `compat.py --negative-controls`（開始版と `0b62ae60` の成果物、ログ `target/test-logs/std-core-functions/compat-0b62ae60`）は 750/750件一致した（終了コード `0`）。内訳は自前の入力と、iterator-for・method_syntax・associated_functions・match_patterns から取り込んだ入力を、両プロファイルで比べたもの。
  - 負の対照は5種すべて検出した。生成Cの1バイト変更と、診断の件数・順序・文面・範囲の変更。
  - 版別の対照も両プロファイルで3/3検出した。拒否から受理への変化、開始版側と実装版側の期待値の破損、混在入力から `missing()` の診断を削ったもの。
  - 明示呼び出し `std.min::<i32>(1, 2)` は、GCC・Clang の両プロファイルで終了値1だった。
- `import std;` スイープ `sweep_import_std.py`（開始版と `0b62ae60`、ログ `target/test-logs/std-core-functions/sweep-0b62ae60`）は `1866 accepted inputs + 6 fixed inputs, 3744 comparisons, 0 differences` で通過した（終了コード `0`）。
- 実行行列 `tests/std_core_functions/matrix.ps1`（`0b62ae60` 成果物、ログ `target/test-logs/std-core-functions/m-20261201T234339997Z-8760`）は、GCC/Clang × C99/C11/C17/C23 × `-O0`/`-O2` × hosted/freestanding で、警告とタイムアウトなしに通った（終了コード `0`）。
  - 評価順は32構成（PASS）。左から右へ1回ずつ評価し、`Some` でも `fallback`・`error` を1回評価する。`?` の早期返却では後続の引数と呼び出しが現れない。
  - 浮動小数点の選択は32構成（PASS）。`min(-0.0, +0.0)` は負のゼロ、`clamp(NaN, 7.0, 2.0)` は `7.0`。
  - freestanding の添字の停止は16構成（PASS）で、終了値43、`lo()`・`hi()` の記録はなかった。
  - 掲載の導入例は32構成（PASS）で、終了値42だった。
  - 停止へ書き換えた導入例の対照は、16構成で期待どおり失敗した（EXPECTED FAIL）。
- 掲載例の検査 `tests/traits/docs.py --document docs/STD.md`（`0b62ae60` 成果物、ログ `target/test-logs/std-docs/20261201T234813787926Z`）は、導入例（1受理・4実行）と拒否4例（型引数の省略、`Ord` 違反、move 型の `swap`、重複借用）が両プロファイルで通った。CLI 表示と UTF-8 の局所範囲が一致した。`docs/TRAITS.md` も同様に、受理16例・64実行、拒否19例が両プロファイルで通った（ログ `target/test-logs/traits-docs/20261201T234815220751Z`）。
- 到達可能性（`tests/std_core_functions.rs`）は `rust` 2,863件の中で両プロファイルにつき次を確かめた。
  - 2箇所の `min::<i32>` は1つの定義を共有する。
  - 到達しない import 先の `min::<i64>` は出力されず、root から呼ぶ対照では1件ずつ出力される。
  - freestanding の include は `<stdint.h>` と `<stdbool.h>` だけだった。
- `cargo clippy --all-targets --offline -- -D warnings` と `cargo fmt --check` はともに終了コード `0` だった。

## 実装中に直した互換性の問題

- 同梱 std に汎用関数を入れると、`import std;` だけの入力も汎用関数の解析経路に切り替わった。これにより次の2つが開始版から変わったので、どちらも「同梱 std の宣言を除けば開始版は通常経路だったか」で判定して開始版の振る舞いに戻した（`0d92aeb`、`f910950`）。
  - 整数変換ヘルパーの並び順（`checked_mul` 系の2入力で差が出た）
  - 他のエラーと併発したときの集約サイズ診断の有無
- 開始版から汎用関数を使っていた入力の出力は変えていない。
- 通常経路の解析器を直接呼んでいた内部の単体テスト6件は、本番と同じ振り分けを通すよう直した。期待値は変えていない（`ac8774c`）。
- feature 検証で、もう1種類の差が見つかった。宣言のエラー（構造体のフィールド型・引数型・定数・構造体の循環）と本体のエラーが同時にある `import std;` だけのプログラムで、開始版は宣言の診断だけを出すが、実装版は本体の診断も出していた。そこで、関数本体から同梱関数への修飾参照がないプログラムでは、同梱関数の宣言をコンパイル対象から外し、開始版と同じ経路で解析するよう直した。
- 再発を防ぐため `tests/std_core_functions/sweep_import_std.py` を追加した。リポジトリ内で開始版が単独で受理する入力1,866件と固定6件の先頭に `import std;` を足し、両プロファイルで開始版と比べる。修正前は12件の差があり、修正後は3,744比較で差が0件だった。6件は互換目録にも凍結した（750件）。

## 既知の残差

- 宣言のエラー、型引数を省いた同梱関数の呼び出し（`std.min(1, 2)`）、無関係な本体のエラーの3つが同じプログラムにあると、開始版より本体の診断が1件多く出る。開始版は宣言のエラーがあると本体の診断を出さないが、同梱関数を参照した入力は汎用関数の経路で解析され、その打ち切り条件を持たないためである。要件7.3に照らすと差になるが、すでに失敗するプログラムで診断が1件増えるだけなので、利用者の判断を待って記録に残している。

## 設計と実装の食い違い

- 設計（design.md の「汎用関数の具体化・到達可能性・C名」）は、同梱 `std` を読み込むだけで汎用関数の解析経路に切り替わる前提で書かれている。実装では、関数本体から同梱関数への修飾参照がない限り同梱関数の宣言を外すので、経路は切り替わらない。
- 設計はライブラリのテストを `tests/std_core_functions.rs` に置くとしているが、同梱ソースを直接使う単体テストは `src/stdlib_tests.rs` にある。

- 設計では観測器の置き場所を `tests/std_core_functions/compat/diagnostics.rs` としており、実装もそのとおり。
- 設計は iterator-for の期待値ファイル `tests/iterator_for/matrix/expected.json` を手本に挙げている。実際には、その期待値は `tests/iterator_for/matrix.ps1` の中に定義されている。
- 言語仕様の「該当ファイルが無ければ同梱版」は、`std.cyt` という名前のディレクトリがある場合の扱いが曖昧だった。要件1.4に合わせ、「探索が正常に終わって該当する名前が無い場合だけ同梱版を使う」と明記した。

## 未確認の範囲

- `0b62ae60` の追試における `run_compact.ps1` 一括実行では 11/16 段が通過し、残り 5 段（`clang-e2e`・`order`・`hosted-entry`・`float`・`float-release`）は単独実行での確認である（`hosted-entry` は Windows 上の `abort()` 遅延により `-NonreturnTimeout 5.0` を指定）。
- Linux・macOS では実行していない。
- 正式な人間承認（関数の最終範囲確認を含む）は保留。
