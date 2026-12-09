# Research & Design Decisions

## Summary

- **Feature**: `test-output-compaction`
- **Discovery Scope**: Extension
- **Key Findings**:
  - 現行の `cargo test --all-targets --no-fail-fast` は成功時でも512行・40,788文字を出し、必要な集計行は12行だった。
  - snapshot、gcc E2E、clang E2Eは各30行で、全体では成功時602行・43,072文字だった。
  - snapshot/E2Eランナーは内部の `cargo`、`cyanc`、gcc/clang、生成プログラムのstderrを `2>$null` で破棄しており、外側のラッパーだけでは失敗診断を復元できない。

## Research Log

### 現行テスト入口と出力量

- **Context**: 成功時出力の圧縮余地と、短い結果でも完了証拠を維持できるかを確認した。
- **Sources Consulted**: `Cargo.toml`、`.github/workflows/ci.yml`、`.kiro/steering/tech.md`、現行checkoutでの4ランナー実行結果
- **Findings**:
  - Rustテストは474件が成功し、512行・40,788文字を出力した。
  - snapshot、gcc E2E、clang E2Eは各23/23、FAIL 0、SKIP 0で、各30行だった。
  - Rust test harnessのquiet表示だけでも42行・1,816文字へ減るが、4ランナーの統一された証拠形式とログ参照は提供しない。
- **Implications**: 既存コマンドを置換せず、その出力をバッファして成功時だけ集計する共通入口が最小の統合点になる。

### 失敗診断の欠落箇所

- **Context**: 外側のラッパーが失敗時に完全なログを表示できる前提を検証した。
- **Sources Consulted**: `tests/snapshot/run_snapshot.ps1`、`tests/e2e/run_e2e.ps1`
- **Findings**:
  - snapshotはbuildとtranspileのstderrを破棄する。
  - E2Eはbuild、transpile、C compile、生成プログラム実行のstderrを破棄する。
  - snapshot差分とケース別結果は既に失敗時に表示される。
- **Implications**: 共通入口に加えて、個別ランナーの内部コマンドをstdout/stderr分離で取得し、失敗時だけ再表示する必要がある。

### 既存ゲートとの互換性

- **Context**: 出力圧縮がテスト範囲や合否の意味を変えないことを確認した。
- **Sources Consulted**: `.kiro/steering/skill-routing.md`、`.agents/skills/kiro-verify-completion/SKILL.md`、`.github/workflows/ci.yml`
- **Findings**:
  - SKIPは既存runnerで非0終了となる。
  - feature完了はテスト成功だけでは決まらず、freshなコマンド結果と別の契約検証が必要である。
  - CIは個別コマンドをstep単位で実行しており、統合入口へ置換する必要はない。
- **Implications**: 合否は子プロセスのexit codeを正本とし、集計解析に失敗した場合は短い成功証拠を作らずreporting contract failureとして扱う。

## Architecture Pattern Evaluation

| Option | Description | Strengths | Risks / Limitations | Notes |
|---|---|---|---|---|
| harnessのquiet指定だけ | Rust test harnessのterse表示を利用 | 変更が最小 | snapshot/E2Eを統合せず、ログ参照と内部stderr欠落を解決しない | 補助的には有効 |
| 外側のラッパーだけ | 既存4コマンドの出力を保存し成功時に圧縮 | 共通入口を小さく追加できる | 個別runnerが捨てたstderrを復元できない | 単独では不採用 |
| 共有capture境界と統合入口 | native commandをstdout/stderr分離で取得し、個別runnerと統合入口の両方から利用 | 2段階を同じ契約で解決し、模擬コマンドでテスト可能 | 小さな共有moduleが増える | 採用 |

## Design Decisions

### Decision: 合否と表示を分離する

- **Context**: 出力解析を合否へ使うと、文言変更で誤判定する。
- **Alternatives Considered**:
  1. `PASS`/`FAIL`文字列を解析して合否を決める
  2. exit codeで合否を決め、文字列解析は成功サマリーだけに使う
- **Selected Approach**: exit codeを正本とし、既知の集計形式を解析できない成功stepはreporting contract failureとして非0にする。
- **Rationale**: テストゲートの意味を維持しながら、件数の欠けた成功主張を防げる。
- **Trade-offs**: runnerの集計文言を変更するとcompact runnerのparser更新が必要になる。
- **Follow-up**: contract testで集計形式の変化を検出する。

### Decision: stdoutとstderrを別々に完全保存する

- **Context**: generated Cはstdoutをデータとして使うため、常にstreamを結合できない。
- **Alternatives Considered**:
  1. 全streamを単一ファイルへ結合する
  2. stdoutとstderrを別ファイルへ保存し、失敗時にchannel見出し付きで両方再表示する
- **Selected Approach**: streamごとの内容をそのまま保存し、失敗時はstdout、stderrの順に省略せず表示する。
- **Rationale**: stdoutを生成物として扱う既存runnerと両立する。
- **Trade-offs**: stdout/stderr間の厳密な発生順序は保証しない。
- **Follow-up**: 模擬失敗で両streamのsentinelが保存・表示されることを確認する。

### Decision: CIを置換せずAI向け入口を追加する

- **Context**: GitHub Actionsはstep別の可視性を持ち、ローカルAI実行とは観測要件が異なる。
- **Alternatives Considered**:
  1. CIを単一compact runnerへ統合する
  2. CIは維持し、ローカル/AI向けの推奨入口だけ追加する
- **Selected Approach**: 個別runnerとCIを維持し、steeringへcompact commandを追加する。
- **Rationale**: 段階導入で既存運用を壊さない。
- **Trade-offs**: CIとAI入口のコマンド集合が将来driftする可能性がある。
- **Follow-up**: wrapperのstep集合をcontract testとsteeringで可視化する。

## Risks & Mitigations

- PowerShellのprocess captureがchild process起動失敗を例外にする — start failureを明示的な非0結果へ変換してログへ記録する。
- runner集計文言の変更で件数を失う — parse不能を成功扱いせず、元ログを再表示して修正を促す。
- failure logが大きくコンテキストを消費する — 本仕様では診断完全性を優先し、省略しない。完全ログは生成物領域にも残す。
- current test countの増減 — 件数をハードコードせず実行結果から集計する。

## References

- `.kiro/steering/tech.md` — canonical test commands
- `.kiro/steering/skill-routing.md` — test successと完了判定の境界
- `.agents/skills/kiro-verify-completion/SKILL.md` — fresh evidence contract
- `.github/workflows/ci.yml` — existing CI command set

