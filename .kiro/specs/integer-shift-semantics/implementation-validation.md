# integer-shift-semantics 統合検証

検証対象実装: `2874bfdf61b5a8f1b2fe122136c14a9fc5a7180d`。2026-09-18実施。
完了記録の更新は文書・進捗メタデータのみで、対象コード・テスト・CI設定には変更を加えない。

## Validation Report

- DECISION: GO
- MECHANICAL_RESULTS:
  - Tests: PASS。標準検証 `pwsh -NoProfile -File tests/run_compact.ps1` はexit 0。元対象 `e67c006` から実装・テスト・CI・Cargo定義の変更なし。Rust 631、snapshot 73、算術880、C11 E2E各73×4、C23名前検証各1×2、出力契約1、float 18、float-release 43で失敗・SKIPなし。
  - 指定CI: PASS。[run 35353798581](https://github.com/shunniita/newlang_to_C/actions/runs/35353798581) は対象SHAと一致し、Ubuntu 24.04 / GCC 14 / Clang 18のC11/C23 × O0/O2全8構成で算術1,760、E2E584が成功。詳細は[5.2の記録](verification/task-5.2.md)。
  - Build / fmt / clippy: PASS。ローカルの全target/all-features検査とCIに未解決の失敗なし。
  - TBD/TODO grep: CLEAN。対象差分に追加されたTBD/TODO/FIXME/HACK/XXXなし。
  - Secrets grep: CLEAN。検索に該当した追加コードはlexerテストの変数 `token` で、秘密情報ではない。
  - Smoke boot: PASS。cyancが65〜73をCへ変換し、指定8構成で生成Cをコンパイル・実行した。値fixtureの正常終了、停止fixtureの異常終了を識別した。
- INTEGRATION:
  - Cross-task contracts: PASS。字句→構文→型検査→演算計画→命名→既存コンマ形→ヘルパの接続を確認。左右1回・左優先を入れ子の各段で保持する。
  - Shared state consistency: PASS。整数保留群だけがshift定数量を保持し、浮動小数保留群は変更しない。量診断後は計画確定を中止する。型/リテラル診断の優先を維持する。
  - Boundary audit: PASS。既存停止入口、定数評価範囲、型付け順序、`src/codegen.rs` の計画なし演算子変換は変更なし。
- COVERAGE:
  - Requirements mapped: 44/44受入基準（7/7節）。下表参照。
  - Coverage gaps: なし。3.6 / 4.3 / 5.6 / 6.6の必須CIも実測で確認した。
- DESIGN:
  - Architecture drift: なし。16本体の完全一致・禁止範囲検査と定義済みC演算の論証を照合した。
  - Dependency direction: 違反なし。CheckedOpと命名の共有境界、型検査による計画作成、既存C生成契約を維持する。
  - File Structure Plan vs actual: 既存モジュールと指定統合テストへ追加。新規shift fixtureは65〜73の9入力と9期待C。
- OWNERSHIP: LOCAL
- UPSTREAM_SPEC: N/A
- BLOCKED_TASKS: なし。全10サブタスクが完了し、5.2も独立レビューAPPROVED・完了確認VERIFIEDを経て `d3419e4` に記録した。
- REMEDIATION: 必須修正なし。

## 要件の対応

| 受入基準 | 実装・観測点 | タスク |
|---|---|---|
| 1.1、1.5、1.6、1.7 | Shl/Shr、parserの登録・優先順位、ASTテスト、fixture 65の24/32 | 2.1、2.2、4.1 |
| 1.2、1.8、1.9 | 整数・同型制約、float/bool/aggregate診断、対象外構文の拒否 | 2.2、3.1 |
| 1.3、1.4 | 左辺型の計画・結果、狭い幅への切り詰め、u64宣言先行 | 1.2、2.2、3.2 |
| 2.1、2.2、2.3、2.7 | 演算前の型幅検査、8型harness、fixture 67〜70 | 1.2、4.2 |
| 2.4、3.1、3.2、3.3、3.4、3.5 | u64左shift・切り詰め・範囲内signed変換、完全一致、fixture 65 | 1.2、4.1 |
| 2.5、2.6 | 既知/保留経路の量診断、型/リテラル診断の優先、定数評価範囲維持 | 2.2、3.1 |
| 3.6、4.3 | 定義済みC演算の論証、16本体の完全一致と禁止範囲検査、指定8構成CI | 1.2、5.2 |
| 4.1、4.2、4.4、4.5 | 非負値だけの右shift、負値の丸め恒等式、harness、fixture 66 | 1.2、4.1 |
| 5.1、5.2、5.3、5.4、5.5、5.7 | 既存trap共有、無条件量検査、direct/call対、非置換fixture 73 | 1.2、4.2 |
| 5.6 | 停止/非停止harnessの指定8構成CI | 5.2 |
| 6.1、6.2、6.3、6.4、6.5 | コンマ形、各オペランド1回、各段の別temp、左trap/右spinの71・72 | 3.2、4.2 |
| 6.6 | 評価順序の生成契約と71・72の指定8構成CI | 5.2 |
| 7.1、7.2、7.3、7.4 | 旧64入力/期待C、既存型付けassertion、旧44ヘルパ/136行の維持、標準回帰 | 1.1、5.1、5.2 |

## 承認・境界・再検証

- 設計SHA-256は `17b11aaac372e3bc0881de73c752b94a2d8d36eb0462375ece20ae88fb881728` で承認記録と一致する。設計冒頭には過去の再承認待ち表示が残るが、現在の承認はspec.json・approval/revision.md・会話の明示承認に従う。承認ハッシュ対象をこの検証で書き換えていない。
- タスク承認版は `74e69b2` の `tasks.md`。SHA-256 `fd1c62d48a1dd9d879bb1fa92bf07f3442984c1301d7aa0e6de915c6378b22a3` と一致し、承認後の差分は完了チェックのみ。
- 比較元 `e978b1a` から既存64入力/期待Cはbyte単位で不変。旧44ヘルパ本体と136harness行も維持する。件数・列挙等の60件化以外に既存assertionの削除・緩和はない。
- `core-type-checking-and-inference` の整数保留群に再検証条件が発火した。既存の合流・入れ子テストと型診断全体を標準検証・CIで再検証した。`checked-integer-arithmetic` の共有計画・ヘルパ列挙も、旧本体/全行維持、生成契約、全harnessで再検証した。
- 停止入口と定数評価の実装は不変。u64 preludeへの依存はu8のみの生成契約テストとCコンパイルで確認した。
- 独立統合レビュアーが44基準、境界、差分を監査し、correctness欠陥・境界違反0。索引HEADは2874bfdと一致したが、metadata_changed範囲は実ソース/Git差分で補い、既存snapshot 63の構文索引gapも直接確認した。
- 別の独立レビュアーが5.2の全7,288ファイルと完全ログ・各構成を照合しAPPROVED / VERIFIED。統合レビュアーはこの報告文も監査し、必須修正なしと判定した。

## 証拠の限界と残す事項

[証拠補修](verification/evidence-repair.md)にある元TDD順序の一部は、今も履歴として未証明である。
事後negative controlはテストの検出能力を裏付けるが、当時のRED→GREEN実施証明やタスク条項の緩和には使わない。
ユーザーが共有した外部レビューの「不足ならnegative controlとして明示的に記録」という対応を実施した。
製品挙動と今回の検証結果の判定は、その履歴上の不足と分ける。

外部レビューの任意改善（ビット幅表の共通化、parser登録の整理、ヘルパ組み立ての短縮等）は今回追加していない。
これらはcorrectness欠陥ではなく、検証済み実装を変える追加のリファクタリングである。
機能GOはリリース・mergeの承認を意味しない。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: FEATURE_GO
- CLAIM: 承認済みinteger-shift-semanticsの全10タスクが要件44件を満たし、既存挙動を保って統合されている。
- EVIDENCE: 上記の標準検証、同一実装の指定CI、生成C実行、独立統合監査、承認版/回帰差分照合。
- GAPS: 製品・統合検証の必須欠測なし。元TDD順序の履歴上の不足は上記のとおり。
- NOTES: 当時のTDD順序の部分的な未証明は上記に明記する。

最終記録ではtasks全10件、spec.jsonの検証状態、roadmapの完了表示、本報告の参照を照合済み。
完了記録を含む版も `git diff 2874bfd -- src tests .github Cargo.toml Cargo.lock` が空であり、
指定CIと標準検証の対象同一性を保つ。`.gitattributes` の追加は検証証拠のLF固定と
取得したCI原ログの末尾空白保持だけに限定し、既存ソース・fixtureの属性には影響しない。
