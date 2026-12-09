# Task 3: deferと所有状態の統合

## 対象と結果

開始版はcleanな`5475d1f0b853e162896d91c612731749df4078fb`。[タスク3](../tasks.md)のMoveDefer・MoveFlow、要件5.1〜5.7を対象とした。正式承認は保留している。

deferを含む関数の除外を解除した。登録時は、本体が読む・借りる・消費する外側のmove値の利用可能性を確かめ、実行まで保護する。copy fieldやindexを通じた使用もrootを保護する。内部localは宣言spanで区別し、古い値を読まない全体代入の左辺は保護対象から除く。代入右辺の使用は通常どおり保護する。

blockごとに登録順のframeを持ち、通常終了ではlocalを除く前に逆順実行する。実行するdefer自身の保護だけを外し、残るdeferの保護を維持する。外側の値の消費は後続にも反映する。returnは値を先に評価してから全frameを内側から実行する。片方の分岐のreturnで他方のframeを失わず、loopの反復でも登録や保護を累積させない。for本体のdeferは更新より先に実行する。

保護違反で拒否した移動は所有状態を失効させず、後のdeferに派生診断を増やさない。合法な全体再代入とcopy field更新は受理する。登録時に利用不可の値は、後で再初期化しても登録時の使用を診断する。

literal trueや条件なしのloopによる到達不能では未実行deferを動かさない。defer本体が同様の無限loopになる場合も、残るdeferと後続へ到達しない。通常のcallが停止・非復帰するかは推論しない。既存のdefer内return/defer禁止、shadowing制限、参照仮引数の制限は維持した。codegenやruntimeの停止処理は変更していない。

| file | 検証時の実bytesのSHA-256 |
|---|---|
| `src/semantic/moves/flow.rs` | `cbf903a4a2f4bd0764ddf1b9d45f07920adf7ba21c2a96c63e8d31647d287d40` |
| `tests/move_types.rs` | `90cf15c3be32dbaef2ddcaead296bc95955982d127a7b2ff31d1823ca0e762df` |

`target/move-types/task-3/task-only.patch`のSHA-256は`fa4890e9716a81779f9b0102485d01552bd0a906686f6e611bce25e52ef909cd`。最終10チェックと一致する517入力manifestは`4044b372cc78a626861accc339af77fd2857fdce05d4bc3666b12360e75030ed`。

## 実行証拠

完全ログ・command・入力hash・終了コードは`target/move-types/task-3/`に保存した。既存のRust/Cargo 1.99.1、cccc 1.8.0環境を使用し、検証プロセスだけでPATH先頭に`C:/msys64/ucrt64/bin`を置いた。

| check | 結果 | 記録 |
|---|---|---|
| production編集前RED: `cargo test --test move_types` | exit 101、57成功/10失敗。baseline flowとhash一致 | `red/` |
| 最終契約: 同上 | exit 0、68成功 | `targeted-final/` |
| `cargo test --all-targets` | exit 0、27群・1,360成功、失敗/無視0。flow unit 4件を含む | `all-targets-final/` |
| `cargo fmt --check` | exit 0 | `fmt-final/` |
| `cargo clippy --all-targets -- -D warnings` | exit 0 | `clippy-final/` |
| `git diff --check` | exit 0 | `diff-check-final/` |
| cccc `--no-cache --table`とJSON | 前後ともexit 0、2file、解析エラー0 | `cccc-before-*`, `cccc-final-*` |
| `cargo build --bin cytlusc` | exit 0 | `current-build-final/` |
| 通常C出力の比較 | 122例×両profileの244比較、終了コード・stdout・stderr不一致0 | `c-generation-final/`, `generation-comparison.json`, `generation/` |
| 既存deferのC出力比較 | `tests/defer/defer.cyt`×両profileの別2比較、不一致0 | `defer-c-generation-final/`, `defer-generation-comparison.json`, `defer-generation/` |
| 親agentの証拠照合 | exit 0、517入力の不一致0、patch逆適用検査成功 | `parent-evidence-audit.json` |
| 独立reviewerのCLI確認 | runner exit 0、33/33一致、受理15・拒否18 | `reviewer/probe.py`, `reviewer/probes.json` |
| 独立reviewerのcccc | table/JSONともexit 0、2file・134関数・解析エラー0 | `reviewer/cccc-*`, `reviewer/evidence.json` |

初回REDの10失敗はdeferを含む関数の所有検査が未実装だったためで、fixtureの構文誤りはなかった。実装後に追加したshadowing回帰テストで診断文に`shadow`という語を想定したassertが一度失敗したため、既存の正確な診断文との完全一致へ校正した。拒否・診断件数・spanの期待は変更していない。初回clippyの`collapsible_if`は条件の統合だけで修正した。中間ログも保持し、修正後の同じ入力に最終10チェックを揃えた。

ccccは同じ2file・版・設定で116→134関数、解析エラー0。新規`expression_uses`の認知的/循環的複雑度は20/16、`register_defer`は8/10、`unwind`は10/7。使用列を共用した`consumed_roots`は25/18→7/6。`check_block`は本体0/1とclosure4/6を別に計測するため、本体だけを取り出して改善とは評価していない。数値だけのための分割は行っていない。

開始binaryのhashは`d4f414c32cb5cf6eaf796a126732fab61f85a30ff4dcd179e0ca91d3ef199b62`、今回のbinaryは`02bb5889420888f8a926b273ff1469a317db788ac8ac2629a2ca2b635604555f`。親は最終10チェックのmanifest、現在の517入力、両binary、通常244比較とdefer2比較の全入力・全生成出力の実データを照合した。これらは静的受理・生成Cの比較であり、新しいmove runtime matrixの実行とは区別する。

文書更新後は`final-doc-only-audit.json`でコード・テスト・binaryの不変、独立CLI33件の入力・出力・診断の実データとhashを照合した。仕様hash・リンク17項目も`target/move-types/check_spec_docs.py`で成功した。対象内で新しい文書とコードの不一致は確認されなかった。

## 独立レビュー

fresh native reviewerが固定差分・要件・設計・対象ログを読み、CLI33件でcaptureの内外、index/RHSの消費、全体代入、登録時の失効、LIFO、return値先行、分岐のframe、loop更新順、無限defer、参照仮引数を確認した。期待補正やharness失敗は0件。原記録は`target/move-types/task-3/reviewer/review.md`。重い全テストは同一入力の完全ログを再利用した。

## Review Verdict
- VERDICT: APPROVED
- TASK: 3
- MECHANICAL_RESULTS:
  - Tests: PASS（最終ログを再利用、独立CLI33件すべて一致）
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED
- FINDINGS: 必須修正なし。
- REMEDIATION: なし。
- SUMMARY: task 3のdefer登録・保護・逆順実行の範囲で独立レビューに合格した。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: move-types task 3のみ。
- EVIDENCE: 上表の実行結果、517入力と生成C比較の実データ照合、2ファイルのhash、task差分、fresh native独立レビュー。
- GAPS: discard出力と全回復/module統合はtask 4。move実行matrix、標準14段、feature統合レビューは後続。
- NOTES: FEATURE_GOではない。正式承認・公開・merge・releaseは保留。次はtask 4。
