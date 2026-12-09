# test-output-compaction 実装検証

検証対象コミット `ecec1de`。feature 境界の 5 file (`tests/run_compact.ps1`、
`tests/test_output_contract.ps1`、`tests/test_support/CapturedCommand.psm1`、
`tests/snapshot/run_snapshot.ps1`、`tests/e2e/run_e2e.ps1`) と
`.kiro/steering/tech.md` は feature 最終コミット `761ac6b` から 1 バイトも動いていない
(`git diff 761ac6b..HEAD` が空)。

## ゲート

すべて終了コードで判定した。表示文字列は根拠にしていない。

| ゲート | 結果 |
|---|---|
| `cargo build --locked` | exit 0 |
| `cargo fmt --check` | exit 0 |
| `cargo clippy --all-targets -- -D warnings` | exit 0 |
| `cargo test --locked` | exit 0、474 passed / 0 failed |
| snapshot 直接実行 | exit 0、23/23、SKIP 0 |
| gcc E2E 直接実行 | exit 0、23/23、SKIP 0 |
| clang E2E 直接実行 | exit 0、23/23、SKIP 0 |
| `tests/test_output_contract.ps1` | exit 0、178 assertion (`AdversarialCase` 既定の All) |
| `tests/run_compact.ps1` | exit 0、空行を除いて 5 行 |

compact 入口の成功時出力そのもの:

```
rust       ok  passed=474 failed=0 ignored=0  exit=0  0.4s
snapshot   ok  total=23 passed=23 failed=0 skipped=0  exit=0  1.4s
gcc-e2e    ok  total=23 passed=23 failed=0 skipped=0  exit=0  8.4s
clang-e2e  ok  total=23 passed=23 failed=0 skipped=0  exit=0  6.3s
logs: .../target/test-logs/20260903T223737214Z-f929ff3405414e46839315e870f2e534
```

log directory には 4 step 分の `<step>.stdout.log` と `<step>.stderr.log` が
成功時にも残っていた (`rust.stdout.log` は 40171 byte)。R2.5 はこれで満たされている。

CI が呼ぶ `cargo test` と compact が渡す `cargo test --all-targets --no-fail-fast` は
どちらも 474 件を数える。flag の違いは検証範囲の差ではない。

## 内側コマンドの診断 (R2.4) と step 間の接続

per-task review では扱えない、実 runner を貫く経路を 2 回測った。probe は
`tests/e2e/cases/` へ一時的に置いた `// expect: 0` 付きの未定義変数参照で、
どちらの実行後も削除して `git status` が空であることを確認している。

**直接実行** (`run_e2e.ps1 -Compiler gcc`): 該当 case が
`FAIL (トランスパイル失敗)` になり、`command:` / `exit: 1` / `stdout log:` /
`stderr log:` と `--- stderr ---` に続けて
``error: undefined variable `undefined_probe_symbol`` の全文が出た。全体は exit 1。

**compact 入口経由** (`run_compact.ps1`): rust step だけが 1 行の compact 表示のまま残り、
snapshot・gcc-e2e・clang-e2e の 3 step が `step:` と `exit code: 1` を伴って展開された。
トランスパイラの診断文言は compact 出力にそのまま現れ、失敗後も残り step は全部走り、
全体は exit 1、`logs:` 行も出た。R2.1、R2.2、R2.3、R3.2 を同時に押さえている。

`expect` header を書き忘れた最初の probe は SKIP になり、直接実行が exit 1 で終わった。
SKIP を失敗として数える既存規則が生きていることの副次的な証拠になる。

compact 入口を通した SKIP → 全体非0 の経路そのものは、`tests/test_output_contract.ps1`
の probe orchestration が固定している。実 runner で SKIP を起こす形では測っていない。

## 要件の網羅

requirements.md の 5 節 20 基準すべてに対応がある。未カバーの節は無い。

| 節 | 根拠 |
|---|---|
| 1.1–1.4 | compact 成功出力 5 行、4 step 固定順、`Get-CompactValidationSteps` を固定する contract test |
| 2.1–2.3 | 上の compact 入口経由 probe |
| 2.4 | 上の直接実行 probe |
| 2.5 | 成功 run の log directory に 8 file |
| 3.1 | `Test-CompactStepSucceeded` が exit code を先に見る。summary は追加の否定条件でしかない |
| 3.2 | probe run が exit 1。SKIP → 非0 は contract test |
| 3.3 | 成功 run が exit 0 |
| 3.4 | `test --all-targets --no-fail-fast` を contract test が文字列一致で固定 |
| 3.5 | `tests/e2e/cases/` と `tests/snapshot/expected/` に feature の差分が無い。23/23 は据え置き |
| 4.1 | snapshot・gcc・clang の直接実行が従来どおり case 別 PASS と `合計:` 行を出した |
| 4.2 | `-Update` を実行し 23 file 更新。下の Warning のとおり、pre-feature と byte 単位で同じ挙動 |
| 4.3 | `Cargo.toml` に差分無し。PowerShell 7 と .NET Process API だけを使う |
| 4.4 | `.github/workflows/ci.yml` に差分無し。CI が呼ぶ 4 command をそのまま実行して確認した |
| 5.1、5.2、5.4 | contract test の success/failure/start failure/log 準備失敗 probe |
| 5.3 | 上の fresh な compact 実行 |

## 設計との一致

File Structure Plan の 5 path が実ファイルと 1:1 で対応する。feature の差分は
spec 5 file、`tech.md`、tests 5 file だけで、compiler source・fixture・expected C・
CI・他 spec には及んでいない。

`Invoke-CapturedCommand` が native process 起動の唯一の実装になっている。
`run_snapshot.ps1`、`run_e2e.ps1`、`run_compact.ps1` に `& $cmd` や `$LASTEXITCODE`
による生の呼び出しは残っていない。

design が宣言した Allowed Dependencies の外へは出ていない。Out of Boundary に置いた
CI job 構成と他 spec / roadmap にも触れていない。

## Warning: fixture の末尾改行のずれ (UPSTREAM)

`run_snapshot.ps1 -Update` を実行すると `19_numeric_fidelity.c` と `20_cast.c`〜
`23_cast_trap_call.c` の 5 file から末尾改行が消える。gate には見えない。
比較が `$actualText` と `$expectedText` の両方を `TrimEnd()` するためである。

本 spec の defect ではない。pre-feature の `run_snapshot.ps1` も同じ 3 行
(`TrimEnd()`、`Set-Content -NoNewline`、期待値側の `TrimEnd()`) を持っており、
更新モードの挙動は byte 単位で変わっていない。末尾改行は `04b16f8`
(`numeric-literal-and-terminal-fidelity`) と `17878db`
(`core-type-checking-and-inference`) で入った。検証中に書き換えた 5 file は
`git checkout` で戻し、`git status` が空であることを確認済み。

roadmap の Direct Implementation Candidates へ置くのが妥当な粒度である。

## 検証後の追補: contract test の常設 gate 化

検証時点 (`ecec1de`) では `tests/test_output_contract.ps1` がどの gate からも呼ばれず、
R5.1・R5.2・R5.4 が手動実行なしには黙って壊れうる状態だった。利用者の指示により、
CI へ `Test output contract tests` step を足して常設 gate に繋いだ。

design は CI job 構成を Out of Boundary に置き、Regression Boundaries で
`.github/workflows/ci.yml` の不変を求めている。この追補はその境界を意図的に越えており、
利用者の判断による。既存 step の command は 1 つも変えていない。

compact 入口 (`tests/run_compact.ps1`) は 4 step のまま据え置いた。step 集合は R1.4 と
R3.5 が固定しており、contract test は標準検証セットではなく回帰 gate だからである。

CI は ubuntu で走る。`NonexistentDrive` の probe はドライブレターが解決不能である
ことに依存しており、POSIX では `Q:\name` が作成可能な通常のファイル名になって
子プロセスが起動してしまう (WSL で確認済み)。そのため同 case は Windows 限定にし、
非 Windows で明示指定した場合は throw する。成功行にも実行しなかったことを書く。
