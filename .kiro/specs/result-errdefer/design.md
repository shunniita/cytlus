# Result の失敗時に実行する errdefer の設計

取得した所有値を直接 `Ok(item)` に渡せるよう、失敗時だけ有効な後始末を通常 defer の登録列に加える。標準 Result の識別は意味解析で完結させる。Rust 側の変更だけで標準 C を出力でき、ランタイム・ABI・標準モジュールの定義変更は要らない。[要件](requirements.md)・[調査記録](research.md)

## Boundary Commitments

本仕様が扱うのは関数本体直下の登録、戻り値の成否による実行条件、直接の所有権返却の例外である。入れ子の登録、暗黙の破棄、エラー伝播は扱わない。汎用関数では宣言時の不透明な型仮引数と具体化後の型の両方に既存の所有規則を適用する。同梱モジュールの優先順位、enum の表現、文 match・let-else・ループの脱出、停止処理または move 保護を変更したときは該当する統合例を再検証する。

```mermaid
flowchart LR
    Parse[構文と登録条件] --> Body[本体の意味解析]
    Loader[同梱モジュール由来] --> Body
    Body --> Facts[関数ごとの標準Result情報]
    Facts --> Flow[戻り式と後始末の所有検査]
    Facts --> C[退避した値のtagを使うC生成]
    Flow -->|検証成功| C
```

## 構文と意味解析

- `src/token.rs` に予約語を追加する。`src/ast.rs` の既存の Defer 文に「常時／失敗時」の条件を表現し、同じ DeferBody を使う。`src/parser.rs` は両キーワードから同じ本体パーサーを使う。診断のキーワードと位置は実際のトークンから得る。通常 defer の既存診断・受理範囲を維持する。
- `src/semantic.rs` の関数本体解析は関数直下の文と枝・ループ・match 腕・let-else の文を区別する。構文上ブロックを増やさずに再帰する文も含め、直下判定を単なる C の中括弧の数に依存させない。登録の入れ子と return/break/continue は既存 defer 内制限で検査する。登録時の参照解決、同名変数の shadow 制限、body 自体の型検査は実行頻度にかかわらず適用する。
- loader が同梱モジュールを読んだ証拠は `src/modules.rs` → `src/lib.rs` の既存入口から意味解析に渡る。そこで利用できる ModuleId を、具体化元 enum 宣言のモジュール・宣言名 Result と照合する。該当 enum の宣言から Ok と Err の VariantId を取得する。直接構築かどうかは ConstructorSite の EnumId と VariantId で比較する。ID の数値と表示名をハードコードしない。由来のない公開 `validate_program(program)` は通常 defer を従来どおり扱い、errdefer のために標準モジュールを仮定しない。
- `src/semantic/generic_types/functions.rs` の宣言検査、具体インスタンス検査、通常関数検査から同じ判定を使用する。`std.Result<T,E>` の T/E が不透明でも外側の宣言が確定すればよい。生の T を返す宣言は、特定の呼び出しで T に Result を渡すかにかかわらず登録を拒否する。`src/validated.rs` と既存の本体別意味情報に解決済みの成否 variant を保持し、所有検査と生成側が同じ事実を読む。instance を区別せず Span だけをキーにしない。

## 戻り経路と所有権

`src/semantic/moves/flow.rs` の Deferred に実行条件を保持する。捕捉集合は既存どおり宣言位置で束縛を識別する。戻り値がある場合は外側の括弧を除いて、直接の標準 Ok、直接の標準 Err、それ以外に分類する。

| 戻り式 | 戻り式の move 検査 | 検査する後始末 |
|---|---|---|
| 標準 Ok の直接構築 | 唯一の引数が括弧を除いて単一の所有変数なら、その**一回の変数使用**に限り errdefer による保護を免除 | 常時だけ |
| 標準 Err の直接構築 | 全保護を維持 | 常時と失敗時 |
| 呼び出し・変数・式 match など | 全保護を維持し一度検査 | 評価後の同じ状態から成功・失敗の両経路 |

例外は通常 defer の保護、既に移動済みの状態、借用の競合、部分 move 禁止を解除しない。`Ok(helper(item))` は引数が変数そのものでないため例外に該当しない。変数が遅延処理の式に現れるだけで免除される実装にはしない。

成功の unwind では**実行しない登録を全フレームから除いた状態**で最初の通常 defer を検査する。飛ばす登録より後に登録した処理を検査する際にも、飛ばす登録は所有値を保護しない。失敗の unwind では既存順に pop し、自身だけの保護を外して本体を検査する。動的経路の二回の unwind は本体の複製や戻り式の再評価を伴わず、解析状態（bindings、frames、ループ中の収集情報）を兄弟経路間で共有しない。同一原因の診断は既存の重複除去規則に従う。片方の後始末が非復帰でも他方は独立に検査する。

登録を含まない経路は従来処理を使う。block の終端と break/continue は抜ける内側フレームだけを処理し、関数直下の登録を保存する。到達可能な非 Unit 関数の末尾と空 return は既存の戻り値検査の対象とする。

## C の生成

`src/codegen.rs` の RenderedDefer に登録条件を持たせる。既存の generate_return と確保済みの戻り値名で式を一度評価する。通常 defer と errdefer を同一フレームの逆順で走査し、動的な成否では失敗時の処理だけを `if (退避値.tag == Errのtag)` の中に置く。tag のメンバー名は CNames、値は VariantId の既存表現を使う。直接構築で成否が既知なら不要な条件を省ける。区間ごとの条件をまとめる場合も、間の通常 defer を移動しない。非返却の脱出では失敗時処理を出さない。

普通の defer だけの関数、登録前の return、戻り値用の一時名、freestanding の trap handler は従来の生成を使う。遅延処理が参照した関数・型・一時領域を通常の本体走査で収集する。後始末の途中の trap に別の unwind は追加しない。

## ファイルと担当範囲

| ファイル | 担当 |
|---|---|
| `src/token.rs`、`src/ast.rs`、`src/parser.rs` | 登録の条件と文法、既存の式・block 走査 |
| `src/semantic.rs`、`src/semantic/returns.rs`、`references.rs`、`evaluation.rs` | 本体の検査、到達性、既存の借用・評価計画での遅延本体の扱い（後二者は src/semantic 配下） |
| `src/semantic/generic_types/`、`src/semantic/moves/flow.rs`、`src/validated.rs` | 関数ごとの型由来・所有権・検証済み情報。既存の loader 経路に必要なときだけ lib.rs / checked_operations.rs の受け渡しを整理 |
| `src/cnames.rs`、`src/codegen.rs`、`src/codegen/tagged_unions.rs` | 名前・遅延処理の出力と tag の表現。既存の共通走査で足りる箇所は流用 |
| `tests/result_errdefer.rs`、`tests/result_errdefer/` | ファイル経由のローダー、意味・実行・互換性の試験と期待値 |
| `docs/LANGUAGE_SPEC.md`、`.kiro/steering/{tech,roadmap}.md` | 利用例と検証した機能範囲 |

## 要件対応と検証

| 要件 | 観測する結果 |
|---|---|
| 1.1–1.5 | 関数本体直下の式文・if・文 match・block、入れ子での登録と脱出の拒否。同型のユーザー enum、ローカル std、Option、外側が異なる型を拒否。使わない汎用宣言でも不正な戻り型を拒否し、有効な宣言を異なる型で具体化する |
| 2.1–2.5 | 外部記録関数で登録前の早期返却、直接と動的 Ok/Err、評価回数、内側 defer と異種登録の逆順を記録。let-else、反復、break/continue の後に最外の登録が一度だけ働く例を置く |
| 2.6、4.1 | 戻り式の停止、後始末中の停止、戻らない外部関数で残りの処理が走らないことを子プロセスの記録で判定。hosted・freestanding の双方で確かめる |
| 3.1–3.5 | 実資源を模した move struct の取得・成功返却・失敗時 close。普通の defer との競合、二重 close、動的関数引数、Err payload、式 match、既移動値の拒否。観察後の消費は受理し逆順は拒否 |
| 4.2 | 基準版と変更版を同じ入力・profile で比較し、受理・診断・C の差分を確認する。予約語にした識別子だけは別の負例で確かめる |
| 4.3–4.4 | 文書の成功例・拒否例をコンパイルし、意味規則から決めたログと返却値を GCC / Clang で照合する。最後に標準検証を一度実行する |
