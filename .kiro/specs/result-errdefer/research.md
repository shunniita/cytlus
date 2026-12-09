# 調査記録

基準は `d6dca0c`。let-else と loop-control のあるローカル作業ツリーを使い、ループ内の返却や脱出を検証する。スライスへの依存はない。

| 調べた箇所 | 確認した事実 | 設計への反映 |
|---|---|---|
| `src/modules.rs`、`lib.rs`、`checked_operations.rs` | ローカル std.cyt が優先される。同梱 std を読んだ場合だけローダーが BundledStd の ModuleId を渡す。checked 演算を使わない入力でもその ID が得られる | 認証されたモジュールの宣言を起点にする |
| `src/semantic.rs` の standard_integer_option、`src/types.rs` の ConstructorSite | 具体化元の宣言とモジュール、構築した列挙型・variant の ID を照合できる | 同名 enum や任意の tag 番号から標準 Result を推測しない |
| `src/parser.rs` の parse_defer_statement | 通常 defer は式文・if・block に加えて文 match も処理する | 古い defer の要件にない文 match もテストする |
| `src/semantic/moves/flow.rs` | 登録時に外側の所有変数を集め、各処理を取り除いてから後始末を検査する。戻り式は unwind より先に検査する | 経路ごとの実行対象を同じ登録列から選ぶ |
| `src/codegen.rs` と `codegen/tagged_unions.rs` | 退避した戻り値・種類ごとの tag・解決済み C メンバー名が既にある | 新しい C ランタイムや所有状態フラグを追加しない |
| `src/semantic/generic_types/functions.rs` と `src/validated.rs` | 具体化前の宣言本体と具体化後の本体が別々に検査される | 同じソース位置でも関数インスタンスをまたいで意味情報を混用しない |

基準版のコンパイラを新規ビルドし、hosted・freestanding の両方で同じ3入力を確認した。失敗分岐で手動で close して成功時に所有値を返す入力は終了0、通常 defer で保護した所有値を返す入力と未実装の errdefer 構文は終了1で C 出力なしだった。

Gemini が挙げた内側ブロック終了時の解放漏れと、動的な成功値が別の資源を持つ場合を検討した。初版では内側の登録を拒否し、成功時に使われなかった資源の解放は既存どおり利用者が担う。全資源の消費を強制すると move 型の契約が変わるため採用しない。
