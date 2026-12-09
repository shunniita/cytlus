# Design Document

## Overview

本機能は、Cyanの標準検証セットをAIエージェントが実行するときの観測量を減らし、失敗時の診断完全性を高める。既存4ランナーを順に呼ぶcompact runnerと、native commandのstdout/stderrを分離取得する共有capture境界を追加する。個別runnerの直接利用とCIは維持する。

成功stepは実行結果から件数を抽出して1行へ正規化する。失敗stepは保存済みstdout/stderrをchannel別に省略なく再表示し、元のexit codeとログ場所を示す。合否はexit codeを正本とし、成功サマリーを安全に生成できない場合はreporting contract failureとする。

### Goals

- 標準検証セットの成功出力を10行以内へ圧縮する
- 失敗した内部commandのstdout/stderrを失わない
- exit code、SKIP、検証範囲、直接実行、CIの意味を維持する
- success/failure両経路を依存追加なしで自動検証する

### Non-Goals

- compiler、test case、snapshot期待値の変更
- CI stepの統合または並列実行
- stdout/stderr間の厳密な時系列再構築
- failure logの切り詰め、外部保存、保持期限管理

## Boundary Commitments

### This Spec Owns

- native commandのstdout/stderr、exit code、duration、log pathを取得する実行結果契約
- 4つの標準検証stepを順に実行し、成功を圧縮・失敗を展開するAI向け入口
- snapshot/E2E内部commandの診断保持
- 圧縮・再表示・exit伝播のcontract tests

### Out of Boundary

- Rust/Cyan compilerの意味や出力
- fixture、期待値、検証ケース集合
- feature GOの判定全体
- CI job構成と外部log service
- ユーザーが既に編集している他spec/roadmap

### Allowed Dependencies

- PowerShell 7と.NET標準process API
- 既存の`cargo`、`cyanc`、gcc、clang
- `target/`配下の追跡対象外生成物領域
- 既存snapshot/E2Eの集計形式とexit code契約

### Revalidation Triggers

- 個別runnerの最終集計形式またはexit code規則の変更
- 標準検証stepの追加・削除・順序変更
- `target/`の追跡対象外規則の変更
- supported shellまたはPowerShell最低versionの変更

## Architecture

### Existing Architecture Analysis

- CIと人間は4つの検証commandを個別に実行する。
- snapshot/E2Eはcase別結果と最終集計を表示するが、内部native commandのstderrを破棄する。
- Rust test harnessは成功した各testを1行ずつ表示し、最大の成功時ノイズ源になっている。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    Agent --> CompactRunner
    CompactRunner --> CaptureBoundary
    CaptureBoundary --> RustTests
    CaptureBoundary --> SnapshotRunner
    CaptureBoundary --> GccRunner
    CaptureBoundary --> ClangRunner
    SnapshotRunner --> CaptureBoundary
    GccRunner --> CaptureBoundary
    ClangRunner --> CaptureBoundary
    CaptureBoundary --> LogDirectory
    CompactRunner --> CompactSummary
    CompactRunner --> FailureReplay
```

**Architecture Integration**:

- Selected pattern: shared process-capture boundary plus sequential orchestration
- Domain/feature boundaries: captureはprocess結果、compact runnerはstep集合と表示、個別runnerはcase意味を所有する
- Existing patterns preserved: PowerShell runner、case別直接表示、非0exit、SKIP failure、CI command
- New components rationale: 外側と内側で同じ診断保持契約を再利用し、模擬processで独立検証するため
- Steering compliance: 外部dependencyを追加せず、明示的なexit codeと追跡可能なevidenceを維持する

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|---|---|---|---|
| Test CLI | PowerShell 7 | compact runner、個別runner、contract tests | 既存stackを維持 |
| Process runtime | .NET Process API | stdout/stderr分離captureとexit code取得 | 外部packageなし |
| Storage | `target/test-logs/` | step別stdout/stderr log | `.gitignore`で既に除外 |

## File Structure Plan

### Directory Structure

```text
tests/
├── run_compact.ps1                   # AI向け標準検証入口と成功/失敗表示
├── test_output_contract.ps1          # captureと表示契約の模擬process検証
├── test_support/
│   └── CapturedCommand.psm1          # native process captureの唯一の実装
├── snapshot/
│   └── run_snapshot.ps1              # 既存case意味を維持して内部診断を保持
└── e2e/
    └── run_e2e.ps1                   # 既存compile/run意味を維持して内部診断を保持
```

### Modified Files

- `tests/snapshot/run_snapshot.ps1` — build/transpile stderrを保存し、該当failureで再表示する
- `tests/e2e/run_e2e.ps1` — build/transpile/C compile/program executionのstdout/stderrを保存し、該当failureで再表示する
- `.kiro/steering/tech.md` — AI向けcompact commandと成功/失敗表示契約をcanonical test guidanceへ追加する

## System Flows

```mermaid
flowchart TD
    Start --> RunStep
    RunStep --> CheckExit
    CheckExit -->|zero| ParseSummary
    CheckExit -->|nonzero| ReplayLogs
    ParseSummary -->|valid| PrintCompact
    ParseSummary -->|invalid| ReplayLogs
    PrintCompact --> NextStep
    ReplayLogs --> MarkFailed
    MarkFailed --> NextStep
    NextStep --> MoreSteps
    MoreSteps -->|yes| RunStep
    MoreSteps -->|no| FinalExit
```

集計parserの失敗は、child commandが0でも検証証拠を短縮できないreporting failureとして扱う。全stepを実行した後、いずれかが失敗していれば全体を非0にする。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1, 1.2, 1.3, 1.4 | 成功時の圧縮と標準step | CompactValidationRunner | Compact output contract | Success flow |
| 2.1, 2.2, 2.3, 2.5 | failure replayとlog参照 | CompactValidationRunner, CapturedCommand | StepResult, failure replay | Failure flow |
| 2.4 | 内部command診断 | SnapshotRunner, E2ERunner, CapturedCommand | Captured process result | Inner failure flow |
| 3.1, 3.2, 3.3, 3.4 | exit codeとRust範囲 | CompactValidationRunner | StepResult | Final exit flow |
| 3.5 | case集合とSKIP維持 | SnapshotRunner, E2ERunner | Existing runner contract | Existing flow |
| 4.1, 4.2, 4.4 | 直接実行とCI互換 | SnapshotRunner, E2ERunner | Existing CLI contract | Existing flow |
| 4.3 | dependency追加なし | CapturedCommand | PowerShell module contract | not applicable |
| 5.1, 5.2, 5.4 | capture contract regression | OutputContractTests | Probe command contract | Probe flows |
| 5.3 | real suite integration | CompactValidationRunner | Compact output contract | Full suite flow |

## Components and Interfaces

| Component | Domain/Layer | Intent | Req Coverage | Key Dependencies | Contracts |
|---|---|---|---|---|---|
| CapturedCommand | Test support | native process結果を欠落なく取得する | 2.1, 2.2, 2.4, 2.5, 3.1, 4.3, 5.1, 5.2, 5.4 | PowerShell, .NET Process API P0 | Service, State |
| CompactValidationRunner | Test orchestration | 標準stepを実行しcompact/failure表示を選ぶ | 1.1-1.4, 2.1-2.3, 2.5, 3.1-3.4, 4.3, 4.4, 5.3, 5.4 | CapturedCommand P0, existing runners P0 | Batch |
| SnapshotRunner | Test oracle | snapshot case意味を維持し内部診断を表示する | 2.4, 3.5, 4.1, 4.2, 4.4 | CapturedCommand P0, cyanc P0 | Batch |
| E2ERunner | Test oracle | C compile/run case意味を維持し内部診断を表示する | 2.4, 3.5, 4.1, 4.4 | CapturedCommand P0, cyanc/gcc/clang P0 | Batch |
| OutputContractTests | Verification | success/failure captureと表示契約を固定する | 5.1-5.4 | CapturedCommand P0, CompactValidationRunner P1 | Batch |

### Test Support

#### CapturedCommand

| Field | Detail |
|---|---|
| Intent | native child processの観測をfileと明示的resultへ変換する |
| Requirements | 2.1, 2.2, 2.4, 2.5, 3.1, 4.3, 5.1, 5.2, 5.4 |

**Responsibilities & Constraints**

- argumentをshell文字列へ再結合せず、file pathとargument listを分離して起動する
- stdout/stderrをUTF-8の別fileへ完全保存する
- exit code、duration、start failureを明示的なresultとして返す
- child outputを成功時に親pipelineへ漏らさない

**Dependencies**

- External: PowerShell 7 — module/runtime (P0)
- External: .NET Process API — process capture (P0)
- Outbound: `target/test-logs/` — generated evidence (P1)

**Contracts**: Service [x] / State [x]

##### Service Interface

```text
Invoke-CapturedCommand(
  name: string,
  filePath: string,
  arguments: string[],
  workingDirectory: string,
  logDirectory: string
) -> CapturedCommandResult
```

`CapturedCommandResult`:

```text
Name: string
Started: bool
ExitCode: int
DurationMs: int64
StdoutPath: string
StderrPath: string
StdoutText: string
StderrText: string
StartError: string|null
```

- Preconditions: log directoryを作成でき、filePathがprocessとして解決可能である
- Postconditions: start後は両stream fileとexit codeが必ずresultに対応する
- Invariants: capture contentをsummary生成のために書き換えない

### Test Orchestration

#### CompactValidationRunner

| Field | Detail |
|---|---|
| Intent | 4stepの結果をtoken-efficientな観測へ変換する |
| Requirements | 1.1-1.4, 2.1-2.3, 2.5, 3.1-3.4, 4.3, 4.4, 5.3, 5.4 |

**Responsibilities & Constraints**

- repository rootから4stepを固定順で実行する
- success logから件数を抽出し、1step1行へ正規化する
- failureまたはsummary parse failureではstdout/stderrをchannel見出し付きで全表示する
- 成功stepは他stepが失敗してもcompact表示を維持する
- 最後にlog directoryを1行表示し、失敗があれば全体を1で終了する

**Dependencies**

- Outbound: CapturedCommand — child execution (P0)
- Outbound: existing test runners — test semantics (P0)
- Outbound: `target/test-logs/` — evidence persistence (P1)

**Contracts**: Batch [x]

##### Batch Contract

- Trigger: `pwsh -NoProfile -File tests/run_compact.ps1`
- Input / validation: repository rootと必須commandを解決する
- Output / destination: parent stdoutへのcompact/failure表示、`target/test-logs/<run-id>/`へのstream logs
- Idempotency & recovery: source/fixtureを変更せず、再実行ごとに新しいrun directoryを作る

### Existing Oracle Runners

#### SnapshotRunner and E2ERunner

既存のCLI、case列挙、期待値、SKIP failure、update modeを維持する。native childの呼出しだけをCapturedCommandへ置換し、非0時にそのstepのstdout/stderrを表示する。E2Eのgenerated Cはcaptured stdoutから従来どおりfileへ保存する。

## Error Handling

### Error Strategy

- process start failure: `Started=false`、`ExitCode=-1`としてerror textをstderr logへ保存し非0扱い
- child nonzero: child exit codeをstep結果へ保持し、両streamを表示
- success summary parse failure: wrapper contract failureとして元logを表示し全体非0
- log directory creation failure: childを起動せず、actionable path errorで非0
- SKIP: existing runnerの非0をそのまま伝播

## Testing Strategy

### Contract Tests

- 成功probeのstdout/stderrがfileへ保存され、capture呼出し自体はchild outputを漏らさない
- 失敗probeのstdout sentinel、stderr sentinel、exit code 7がresultと再表示に残る
- start failureが非0resultと診断logになる
- cargoおよびcase runnerのsummary parserが代表形式を正しく集計し、不明形式を拒否する

### Integration Tests

- compact runner成功時が10行以内、4stepの件数・FAIL 0・SKIP 0・exit 0を表示する
- 個別snapshot/E2E直接実行がcase別PASSと集計を維持する
- 実在する一時的なinvalid inputを使い、runnerがcyancまたはC compilerのstderr sentinelを表示する
- `cargo test --all-targets --no-fail-fast`、snapshot、gcc E2E、clang E2Eをfresh実行する

### Regression Boundaries

- compiler source、fixture、expected Cに差分が無い
- `.github/workflows/ci.yml`のstep構造とcommandが変わらない
- 既存のユーザー編集中spec/roadmapへ差分を加えない

