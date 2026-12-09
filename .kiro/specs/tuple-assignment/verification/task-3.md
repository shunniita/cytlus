# タプルの分割代入 Task3 検証記録

2026-11-24、[要件1.1〜2.3](../requirements.md)と[設計の契約1〜4](../design.md)を対象に、[言語仕様](../../../../docs/LANGUAGE_SPEC.md#タプルの分割代入)の公開例とコンパイラの受け入れ検証を確認した。正式な人間の承認は保留したまま、委任されたローカル技術検証の結果を記録する。Task3の独立レビュー判定は、この記録を含む差分に対して別途行う。

## 対象版と証拠

作業開始時のHEADは `0f421cc59e1efd382cca6f932e3cc64faec603a0`。開始時の差分は空で、`target/tuple-assignment-check/task3-base.{patch,json}` に記録されている。本タスクの変更は言語仕様と本記録だけで、Rust・テスト・設定は変更していない。

以下のパスはリポジトリルートからの相対パス。証拠ディレクトリを `target/tuple-assignment-check/` とする。

| 対象 | SHA-256 |
|---|---|
| 最終 `docs/LANGUAGE_SPEC.md` | `24e05529fd5319fbe643b4c974fbf331c99ec81af1c8c116137c988188930c2d` |
| 開始版の同文書 | `96848bcea787ba88d245c4f3846626a1608596c1032ef2b6932ba9c84973bf16` |
| 検証コンパイラ `target/debug/cytlusc.exe` | `b7d83476bd01c7f5d632a55f8b522629aaaf7c6aaf5b4b876937bfceb12214b9` |
| 実装前 `4d3076e` の `baseline-cytlusc.exe` | `b24d3f0c885036b10d55697e3befb5d728dab86a9586b031102080bd98880d92` |
| `standard-sources.json` | `bfe30e6c13238b47b9e6fb857520fce098264177c0da30eaa2b51060ab6ca4f9` |

`source_identity.py after` は標準検証開始時の622ファイルのハッシュ集合との一致を確認する。集合の識別値は `8cbc797c3d87f1cfac0387527a9575bff4ee82d081f8e494fabe2ee96d8550b5`。対象は追跡済みの `src`・`tests`・`Cargo.toml`・`Cargo.lock` と未追跡の `src`・`tests` 内ファイルである。

## 公開文書と実行結果

言語仕様は4か所の限定置換で更新した。分割宣言とタプル値の説明から分割代入へリンクし、交換例・宛先の条件・右辺の評価順・対象外構文を追加した。単一代入の説明も適用範囲を明記した。4置換の逆変換は開始版の文書にバイト単位で一致した。既存のリテラル `\n` を含む4行はそのまま保持している。確認結果は `document-check.json`。

最終文書のコードブロックを抽出し、要件の交換例と同一であることを確認してから、次を実行した。以前の一時的な文書の実行結果は採用していない。

```powershell
python target/tuple-assignment-check/run_gate.py examples python target/tuple-assignment-check/examples.py target/debug/cytlusc.exe docs/LANGUAGE_SPEC.md
```

終了コード0。hosted・freestandingの両方でCを生成し、GCC・Clangに `-std=c99 -pedantic-errors -O2` を渡してビルド・実行した。40コマンド、16実行がすべて成功した。期待値はCytlusの意味と外部C関数の振る舞いから固定し、生成Cから作っていない。

| 入力 | 実行終了値 | stdout | 観測 |
|---|---:|---|---|
| 公開した交換例 | 42 | 空 | `a=4`、`b=2` |
| 右辺が `mark()` を呼ぶタプル戻り値 | 17 | `R` | 右辺の呼び出しは1回 |
| 右辺で `a` を7へ変更して11を返し、次の要素で `a` を読む | 117 | 空 | 副作用の後に要素を読み、完成後に書き戻す |
| 第2要素の外部関数が停止する | 73 | `2` | 元の `a=2` を観測し、後続の出力 `X` はない |

各入力・生成C・shim・ビルドおよび実行のstdout/stderrは `verification/<case>-<profile>/`、コマンドと終了値は `verification/commands.json`、集約は `examples.{command.txt,log,exit}`。`commands.json` のSHA-256は `3e2f611999596c8de738c26ed287e3bf167998c367010cb5a02b1bdcd441da70`。

重複時の診断も次の入力で両プロファイルを実測した。

```cytlus
fn main() {
    let mut a = 0;
    (a, a) = (1, 2);
}
```

```text
error: duplicate tuple assignment destination `a`
 --> target\tuple-assignment-check\duplicate-example.cyt:3:9
  |
3 |     (a, a) = (1, 2);
  |         ^
```

```powershell
target/debug/cytlusc.exe target/tuple-assignment-check/duplicate-example.cyt
target/debug/cytlusc.exe --freestanding target/tuple-assignment-check/duplicate-example.cyt
```

どちらも終了コード1、stdoutは0バイト。2番目の `a` の3行9列を指す。証拠は `duplicate-example.json` と `duplicate-example-{hosted,freestanding}.{stdout,stderr}`。stderrのSHA-256は両方とも `cb8969e20bae165146592f36108d98ac77556c4a05abc4b82fb61bba82c6b1f8`。

## 拒否例・互換性・静的検査

以下は同じコンパイラ・ソースに対応する既存の完全な証拠を再利用した。

```powershell
python target/tuple-assignment-check/run_gate.py rejected python target/tuple-assignment-check/rejections.py target/debug/cytlusc.exe
python target/tuple-assignment-check/run_gate.py baseline python target/tuple-assignment-check/compare.py baseline target/tuple-assignment-check/baseline-cytlusc.exe
python target/tuple-assignment-check/run_gate.py compare-final python target/tuple-assignment-check/compare.py final target/debug/cytlusc.exe
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
python target/tuple-assignment-check/static_summary.py
```

各コマンドの終了コードは0。拒否例は26入力×2プロファイルの52件で、すべて診断あり、C出力なし、CLI終了コード1。重複する2番目・3番目の名前の列を確認し、左辺が不正でも右辺の独立した未定義名の診断が残ることを確認した。証拠は `rejected.{command.txt,log,exit}` と `rejections/{results.json,*.cyt,*.stderr}`。

互換性比較は旧E2E入力122件と既存構文7件の計129入力×2プロファイル。実装前 `4d3076e` と実装後で、生成Cのstdout・診断のstderrのSHA-256、CLI終了値がすべて一致した。`compat-baseline.json` と `compat-final.json` のSHA-256はともに `e5d49b17343f7d13f36757c9ddb70a254c72d5e00baf3845f009df732a4ed13f`。この比較の終了値はコンパイラの終了値である。旧入力の生成プログラムの実行終了値は標準E2Eの固定期待値と照合する。

fmt・clippyの証拠は `task2-{fmt,clippy}.{command.txt,log,exit}`。`cccc 1.8.0` を同じ対象選定・設定で `--no-cache` および `--no-cache --table` により確認した。新規テストファイルは実装前に存在しないため、前後のファイル数は異なる。

| 対象 | ファイル数 | 関数数 | 解析エラー | 認知的複雑度の合計／最大 | 循環的複雑度の合計／最大 |
|---|---:|---:|---:|---:|---:|
| 実装前の変更対象Rust | 10 | 2002 | 0 | 2514／60 | 4335／48 |
| 実装後の変更対象Rust | 11 | 2035 | 0 | 2561／60 | 4404／48 |

詳細は `old-changed-cccc.{json,table}` と `final-cccc.{json,table}`。複雑度の数値は構造の確認材料であり、仕様上の成功判定を代替しない。

## 標準検証

標準検証の全14群について、初回の12群成功と、原因確認後に再検証したfloat・float-releaseの2群成功を確認した。標準セット全体は一度だけ実行した。初回はfloat・float-release群でそれぞれ終了コード1となり、集約の終了値1を `compact.exit` に保持している。

```powershell
pwsh -NoProfile -File tests/run_compact.ps1
```

集約コマンドは `compact.command.txt`、集約ログは `compact.log`。生ログは `target/test-logs/20261124T064051803Z-0aa343cb3d824f4ba24de8b08e712612/` にある。

| 群 | 合計／成功 | 失敗 | ignored／skipped | 終了コード |
|---|---:|---:|---:|---:|
| rust | 1737／1737 | 0 | 0 | 0 |
| snapshot | 122／122 | 0 | 0 | 0 |
| arith | 9564／9564 | 0 | 0 | 0 |
| gcc-e2e | 122／122 | 0 | 0 | 0 |
| clang-e2e | 122／122 | 0 | 0 | 0 |
| gcc-e2e-o2 | 122／122 | 0 | 0 | 0 |
| clang-e2e-o2 | 122／122 | 0 | 0 | 0 |
| gcc-e2e-c23 | 1／1 | 0 | 0 | 0 |
| clang-e2e-c23 | 1／1 | 0 | 0 | 0 |
| contract | 1／1 | 0 | 0 | 0 |
| order-contract | 140／140 | 0 | 0 | 0 |
| order | 4／4 | 0 | 0 | 0 |
| float初回 | 18／11 | 7 | 0 | 1 |
| float-release初回 | 2件のPASS表示後に停止、合計未出力 | 未集計 | 未集計 | 1 |
| float再検証 | 18／18 | 0 | 0 | 0 |
| float-release再検証 | 47／47 | 0 | 0 | 0 |

float初回の表示結果は `合計: 18 PASS: 11 FAIL: 7 SKIP: 0`。GCCのC99・C11・C17のO0/O2とC23のO0の7セルはnonconforming、残る行列9セルはunverified、較正2セルはqualifiedと表示された。詳細は同ディレクトリの `float.stdout.log` と `target/test-logs/float/candidate-20261124T065328913Z-184224/`。float-release初回は `actual isolated release positive` で停止し、同ディレクトリの `float-release.{stdout,stderr}.log` に記録されている。初回の失敗はそのまま保持し、以下の再検証と区別した。

親エージェントによる初回ログの調査では、失敗した7セルの `runner/stop-suite.stderr.log` と `cargo-peer-build.measurement.json` に `cargo build --quiet --release` の `started=true`・`timedOut=true` があり、10,465〜10,986msで停止していた。float-releaseの内部ログ `target/test-logs/float/release-tests-20261124T070214454Z-778672/release-complete.stdout.log` は、参照した候補の全16構成を `old or changed Cytlus source identity` として拒否している。

親エージェントは `cargo build --release` の完了を終了コード0で確認した。証拠は `release-prebuild.{command.txt,log,exit}`。ソースや判定条件を変更せず、同じ標準スクリプトのfloat・float-release群を同じ環境で直列に再検証した。

```powershell
pwsh -NoProfile -File tests/float/run_float.ps1
pwsh -NoProfile -File tests/float/test_release.ps1
```

float再検証は `合計: 18 PASS: 18 FAIL: 0 SKIP: 0`、終了コード0となった。証拠は `float-retry.{command.txt,log,exit}` と `target/test-logs/float/candidate-20261124T070435371Z-268176/`。集約は `qualified float candidate cells=16 calibrations=2` と表示した。

float-release再検証も `合計: 47 PASS: 47 FAIL: 0 SKIP: 0`、終了コード0となった。証拠は `float-release-retry.{command.txt,log,exit}` と `target/test-logs/float/release-tests-20261124T071415134Z-682764/`。現行ソースからのCLI→CとGCC・Clangでの実行を含めて成功した。これらはローカル検証の結果であり、PR・CI・公開Releaseの結果は本記録の対象に含めない。

## 要件・設計と先行タスクの対応

| 要件 | 設計の契約 | 証拠 |
|---|---|---|
| 1.1 既存の可変ローカルへの代入 | 1・2・4 | 公開交換例、3要素循環、シャドーイング、可変 `_`、copy集約値、module・汎用関数のテスト |
| 1.2 右辺の一度評価・完成後の書き戻し | 3・4 | 公開交換例と `once`・`mutation`・`stopped` の16実行、参照・moveと完全式のテスト |
| 1.3 左辺からの期待型 | 3 | 文脈から決まる整数、異種要素、タプル変数・関数戻り値のテスト |
| 2.1 重複位置の診断 | 2 | 公開診断例の3:9、2番目・3番目と複数重複の位置検査 |
| 2.2 不正な宛先の拒否 | 1・2 | 不変・未定義・値／参照仮引数・複合宛先・未宣言 `_`、対象外構文の拒否例 |
| 2.3 右辺の型・個数の診断 | 3 | 非タプル、個数の過不足、明示型不一致、左右独立診断の拒否例 |

先行タスクの判定は `spec.json` の記録を参照し、対応するreview patchのSHA-256が一致することを再確認した。

| タスク | 実装コミット | 独立レビュー | 対象patchのSHA-256 |
|---|---|---|---|
| 1 公開ASTから意味解析・C生成 | `2aa3adb9566114c9c0bf92569732351f92b15e05` | APPROVED | `ab89d5957f6b1faa08606f7d2833e113e3a8927f9b0033532e20ecaf8fec528a` |
| 2 ブロックの構文解析と通常入口 | `0f421cc59e1efd382cca6f932e3cc64faec603a0` | APPROVED | `a241bb00e76a483360fcd925efe662eaff8c56a37968f695f1d009d19667bb5e` |

証拠は `task{1,2}-review.{patch,json}`。Task1の対象テストは19件、Task2はソース入口へ移した23件が成功し、`task1-green.log` と `task2-green.log` に記録されている。Task3の結果を理由に先行タスクのレビュー対象版を拡張しない。Task3とfeature全体の判定、および正式な人間の承認はそれぞれ区別する。
