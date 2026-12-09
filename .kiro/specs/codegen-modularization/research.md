# 調査記録と設計判断

## Summary

- **Feature**: `codegen-modularization`
- **Discovery Scope**: 既存コードの内部構造を変えるExtension
- **Key Findings**:
  - `src/codegen.rs`は2425行で、production codeは1–771行、inline testは772–2425行にある。
  - `range_checks`、`cast_helper`、`checked_helper`、`trap_entry`は状態を持たず、文字列を返すprivate関数である。
  - 外部の算術runnerは`codegen::tests::emit_arith_harness`を名前指定するため、test module名と関数名は固定契約である。

## Research Log

### 現在の呼び出し境界

- **Context**: 分割後も公開入口と生成順序を変えない境界を特定する必要がある。
- **Sources Consulted**: `src/codegen.rs`、`src/lib.rs`、`tests/arith/run_arith.ps1`、Codebase Memoryのfull index。
- **Findings**:
  - compiler libraryは`CodeGenerator::new(&ValidatedProgram).generate()`を呼ぶ。
  - `generate`がheader、typedef、trap、cast helper、arithmetic helper、宣言、関数の出力順を所有する。
  - `CNames`は親の`CodeGenerator`が一つだけ所有し、各helperには確定済みの名前を渡す。
  - full indexは5335 nodes、13736 edges、partial/skipped 0だった。coverageは`src/codegen.rs`を`metadata_changed`としたため、行範囲と実装は実ソースでも照合した。
- **Implications**: 子moduleはhelper本文の組み立てだけを所有し、順序、名前割当、semantic判断を所有しない。

### 検証契約

- **Context**: 内部移動を挙動変更から区別できるoracleが必要である。
- **Sources Consulted**: `.kiro/steering/tech.md`、`tests/run_compact.ps1`、snapshot/E2E/arithmetic runner。
- **Findings**:
  - 標準入口はRust test、snapshot、arithmetic、gcc/clang E2E、C23 name-safety、output contractを逐次実行する。
  - snapshotは生成Cの文字単位一致を検査する。
  - arithmetic runnerはgcc/clangの`-O0`/`-O2`で評価順序とtrapを含む実行結果を検査する。
- **Implications**: 最初のproduction code変更前にcommitと完全ログを固定し、各移動後に関係する検証を実行する。

## Architecture Pattern Evaluation

| Option | Description | Strengths | Risks / Limitations | Decision |
|---|---|---|---|---|
| Private child modules | 親が順序と共有規則を持ち、純粋なhelper生成とtestを子へ移す | 差分が狭く、公開APIを増やさない | 最小限の`pub(super)`が必要 | 採用 |
| Public helper API | helperを公開module/APIにする | 外部再利用が可能 | 未要求の契約と互換性責任を増やす | 不採用 |
| Backend trait | hosted/freestanding実装を抽象化する | 将来の差し替えを表現できる | freestanding方針を先取りする | 不採用 |
| expr/stmtまで全面分割 | codegen全体を細分化する | ファイルはさらに短くなる | 今回の回帰範囲と設計判断を拡大する | 不採用 |

## Design Decisions

### Decision: 親moduleを唯一のorchestratorに保つ

- **Context**: 出力順序と名前割当の正本を増やすと生成Cが変わり得る。
- **Alternatives Considered**: 各子moduleが出力へ直接書く、親が完成文字列を受け取る。
- **Selected Approach**: 子moduleは既存と同じ引数から同じ文字列を返し、親だけが出力bufferへ追加する。
- **Rationale**: 移動前後の制御フローを保ったまま責務だけを物理分離できる。
- **Trade-offs**: 子moduleは親の整数型補助関数へ限定的に依存する。
- **Follow-up**: snapshot差分がないこととhelper出力順を各段階で検証する。

### Decision: test pathをmodule宣言で維持する

- **Context**: PowerShell runnerがtestを完全修飾名で選択する。
- **Alternatives Considered**: integration test化、test名変更、`#[path]`指定。
- **Selected Approach**: `src/codegen/tests.rs`を`#[cfg(test)] mod tests;`で読み込む。
- **Rationale**: Rustの論理module pathを`codegen::tests`のまま維持できる。
- **Trade-offs**: testは親とprivate子moduleの内部項目を従来どおり参照する必要がある。
- **Follow-up**: `cargo test --lib codegen::tests::emit_arith_harness -- --exact`で確認する。

## Risks & Mitigations

- private importの変更でtestからhelper名が見えなくなる — 親でprivate `use`し、既存の`use super::*`経路を維持する。
- 移動時に空白や改行が変わりsnapshotが変化する — 関数本体を機械的に移し、snapshot更新を禁止する。
- 複数の抽出を同時に行うと原因が不明になる — test、cast、arithmetic、runtimeの順に1段ずつ検証する。

## References

- `requirements.md` — 受入条件と基準実装の定義
- `.kiro/steering/tech.md` — 数値意味論と標準検証入口
- `src/codegen.rs` — 現行実装とunit test
- `tests/arith/run_arith.ps1` — 算術harnessのtest path契約
