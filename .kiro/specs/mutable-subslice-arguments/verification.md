# 可変部分スライス引数の検証

実装は `38a5fce`、言語ガイドと回帰テストを含む版は `8408274`。Windows x64で、同じ実装を使う両プロファイルの生成Cを実行した。

| 要件 | 確認した動作 |
|---|---|
| 1.1 | 可変配列と可変スライス引数を基底にできる。共有元からの権限昇格、要素型の不一致、実引数以外での範囲使用はCLIが拒否した。 |
| 1.2 | ガイドの例で中央の2要素だけが更新された。境界テストの再借用では行内の元の20が27になり、前後の3要素を保持した。 |
| 1.3 | 別フィールドと定数添字の別の行は受理。同じ基底の別範囲、異なる変数で選ぶ行、要素参照との競合、同じ完全式内の外側の読み取りは拒否。呼び出しの次の文で元の配列を読み取れた。 |
| 2.1 | 基底、開始、終了、後続引数、本体の順に印を記録した。基底で停止した場合は最初の印のみ、範囲検査で停止した場合は最初の3個のみを観測した。後置 `?` で終了する経路は本体に到達せず、成功経路では再借用先の更新が元配列に反映された。 |
| 2.2 | 定数の負値・逆順・既知の長さ超過はコンパイル時に拒否。実行時には符号付き開始と符号なし終了を組み合わせ、負値・逆順・最大の `u64` で後続引数の評価前に停止した。 |
| 2.3 | 配列末尾の空範囲をさらに空範囲として借りると長さ0を得た。同じ空範囲の要素0を更新しようとすると停止した。 |
| 3.1 | 境界行列はhosted・freestanding、GCC・Clang、C99/C11/C17/C23、O0/O2の32構成。追加の7ケースを含む1,056回で終了コードと出力が期待値に一致した。 |
| 3.2 | 保存・返却、端の省略、閉区間、externおよびexportのスライス署名を拒否した。 |

## 検証手順とログ

- `tests/mutable_array_slices/boundary.py` と `docs.py` に同じ `target/task3-cargo/debug/cytlusc.exe` を渡した。前者は `target/test-logs/mutable-subslice-boundary/run-a75n3v8g/summary.json`、後者は `target/test-logs/mutable-subslice-docs/run-pkzmdocm/summary.json` に結果を保存した。ガイド7例と3つの負の対照で20回変換、20回C実行。どちらも終了0。
- `cargo test --locked --offline --test readonly_subslice_codegen --test readonly_subslice_semantics` は2件と7件が成功。ソース上の期待値から、後置 `?` による早期終了、結果の値、印の順序を照合した。
- 開始版 `dc49435` と実装版で、examplesとE2Eの129入力を両プロファイルで比較した。258件すべてで生成C・終了コード・標準エラーがバイト単位で一致した。別に13種の拒否入力を両プロファイルで検証し、従来規則を比較する14件の診断も旧版と一致した。記録は `target/mutable-subslice-probe/compat.json` と `rejections/summary.json`（同ディレクトリ内）。
- 全配列を可変で貸す掲載例 `sensor` も開始版と比較し、両プロファイルで生成Cが一致した。対象ソースは `target/mutable-subslice-probe/whole-array-sensor.cyt`。

## Windows x64 配布物

`8408274` のクリーンな作業版から `cargo package --locked --offline` を実行し、展開されたソースのVCS情報が一致することを確認した。そこから `cargo install --path . --offline --locked` でrelease版をビルドした。CLI単体のZIPをリポジトリ外の一時ディレクトリに展開し、上記のペイロード更新と同梱 `bytes.find` による範囲検索を実行した。両プロファイル、GCC・ClangのC99・O2で8回すべて終了0。freestandingでは既存の停止ハンドラーをリンクした。

ローカル配布物は `target/windows-cli-8408274/cytlusc-windows-x64-8408274.zip`。SHA-256は `af439c069e93b7c97a73d8bd32f53f7008ab221222bf5aff0b2bef2484d10f0d`。

## 統合判定

`8408274` と同じコンパイラ・テスト・設定で、Windows版Pythonと既定のCargo targetを使い、`RUSTFLAGS=--cfg cytlus_verify_mut_subslice` を指定して `pwsh -NoProfile -File tests/run_compact.ps1` を直列実行した。16段すべて終了0。Rustは2,497件、スナップショットは126件、整数演算は9,564件が成功し、GCC・ClangのE2E、評価順、浮動小数点、コンパイル時関数、hosted起動も通過した。完全ログは `target/test-logs/20261129T170125665Z-71f9f3868b7247c7a2a6ab63fb59b7ff/`。

型検査が確定した基底の権限を評価計画が引き継ぎ、生成側が元の記憶域から部分範囲の記述子を作る。独立レビューで全8要件・4タスクとの対応を照合し、必須修正なし。要件・設計・タスクの仮承認ハッシュを再確認した。可変部分スライス引数のローカル技術判定は FEATURE_GO。正式な利用者承認と公開は保留。
