# Structure & Process Steering

更新: 2026-11-13。ディレクトリ構成の同期（CI・docs・tools・chat_log・steering実ファイルの一覧化）と制約事項節の削除。

## 📂 Directory Structure / ディレクトリ構成

```
/
├── .github/
│   └── workflows/      # CI workflows (CI)
├── .kiro/
│   ├── steering/       # Project-wide context & rules (プロジェクト全体の定義・ルール)
│   │   ├── evaluation-order-review.md
│   │   ├── overflow-profile-review.md
│   │   ├── ownership-review.md
│   │   ├── product.md
│   │   ├── roadmap.md
│   │   ├── skill-routing.md
│   │   ├── structure.md
│   │   └── tech.md
│   └── specs/          # Feature specifications (機能ごとの仕様書)
├── chat_log/           # Legacy handoff records (旧名時代の引き継ぎ記録)
├── docs/               # Language specifications and research records (言語仕様と調査記録)
├── src/                # Compiler source code (Cytlus compiler itself) (コンパイラ自体のソース)
├── examples/           # Cytlus example code (Cytlusのサンプルコード)
├── tests/              # Test suite (テストスイート)
├── tools/              # Verification evidence packaging (検証証拠の梱包)
└── target/             # Cargo artifacts and validation logs (ビルド生成物・検証ログ)
```

## Compiler Boundaries / コンパイラの責務

- 意味解析が必要型を記録し、`src/semantic/evaluation.rs`が型確定後に評価計画を完成させる。`ValidatedProgram`は完成した計画だけを生成器へ渡し、生成器からscopeや意味解析の内部表を再参照しない。
- `src/cnames.rs`が役割付きkeyと型で一時名を管理する。同じ完全式の生存値は別slot、別完全式では互換slotを再利用し、storageは関数呼出しごとのlocalにする。
- `src/codegen/sequencing.rs`が値capture・aggregate構築・read/placeのprefixと名前付きstorageを標準Cへ写す。文の制御フローとwhile保護は`src/codegen.rs`に置く。
- `tests/evaluation_order/`は固定oracleと実生成Cの検証、`tests/snapshot/expected/`は生成Cの回帰期待値を持つ。完全command・stdout/stderr・hashは`target/test-logs/`へ保存し、同じsourceに対応する完全証拠はレビューで再利用する。

## 🔄 Development Process (AI-DLC) / 開発プロセス

### Workflow / ワークフロー
1.  **Phase 0: Steering**
    *   Maintain context in `.kiro/steering/`.
        (プロジェクトの方向性を`.kiro/steering/`で管理)
2.  **Phase 1: Specification (仕様策定)**
    *   Create specs in `.kiro/specs/`.
        (`.kiro/specs/`に仕様書を作成)
    *   Iterate: Requirements -> Design -> Tasks.
        (要件定義 → 設計 → タスク分解のサイクルを回す)
    *   Use `spec-*` commands (conceptual).
        (`spec-*` コマンドを使用（概念的）)
3.  **Phase 2: Implementation (実装)**
    *   Implement features based on approved specs.
        (承認された仕様に基づいて機能を実装)
    *   Verify with tests.
        (テストで検証)

### Artifacts Guidelines / ドキュメントガイドライン
*   **Steering Docs**: Keep high-level sources of truth. Update when strategy changes.
    (Steeringドキュメント：高レベルの「正解」情報。戦略変更時に更新)
*   **Spec Docs**: Detailed, actionable plans for specific features.
    (Specドキュメント：特定の機能に関する具体的・実践的な計画)
*   **Generated Code**: Must follow language design principles (Readable C).
    (生成コード：言語設計原則（可読性のあるC）に従うこと)
