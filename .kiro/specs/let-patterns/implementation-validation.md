# let宣言と仮引数のパターン束縛の検証

`b4c02c5` の技術判定は **FEATURE_GO**。独立担当者はWindows x64での実行ログ、追加試験の期待値、全23基準と実装の対応を照合し、未解決の指摘はなかった。利用者による正式承認は保留中。要件・設計・タスクの正規化SHA-256は、`spec.json` の `27854e7d…`、`e9405ef8…`、`91032034…` とそれぞれ一致した。チェック済みの19項目（親タスクを含む）に保留項目はない。

| 確認方法 | 実測結果 |
|---|---|
| `pwsh -NoProfile -File tests/run_compact.ps1` | 標準14段すべて成功、終了値0。Rust 1,975件（専用49件）、snapshot 124件、整数演算9,564件を含む。ログは `target/test-logs/20261128T073640306Z-03a91fdb9d5b4d8f9b418c4626ac104b/`。 |
| `pwsh -NoProfile -File tests/let_patterns/compat.ps1 -NegativeControls` | 200入力×両プロファイルで、開始版 `e1c82d5` と終了値・標準出力・標準エラーが400件一致（受理384、拒否16）。新しく構築した開始版の観測ハッシュ400件は以前の保存記録とも一致。C出力の改変、入力欠損、入力の改変の3対照を検出、終了値0。 |
| 補助試験 | GCC・Clang、hosted・freestanding、O0/O2で正常系と停止系を計16回実行。正常系の出力は `123 4 5 7 8`。停止系は最初の記録1しか出力せず、hostedでSIGABRTを受けて43、freestandingでtrap hookから42で終了。整数範囲の拒否はlet・仮引数それぞれ両プロファイルで診断位置と反例の有無を確認。入力・生成C・56コマンドの実測は `target/combine/cases/`。 |
| `python tests/let_patterns/docs.py` | 利用文書の受理例を両Cコンパイラ・両プロファイルで4回実行。拒否例を両プロファイルで確認。計6観測、終了値0。 |
| 書式・静的検査 | `cargo fmt --all -- --check` と `cargo clippy --locked --offline --all-targets -- -D warnings` はともに終了値0。追加差分から未解決TODOや秘密情報の候補は見つからなかった。 |
| cccc 1.8.0 | 開始版と同じ6ファイルでは1,415→1,456関数、認知的複雑度の最大50→59、循環的複雑度の最大48→48。変更したRust全22ファイルでも計測し、2,455関数、解析エラー0件。 |

初回の互換性試験ではMSYS版Gitが返すパス形式が起動スクリプトの検査に合わなかった。Windows版Gitで再実行すると、深い作業ツリーの比較ログ保存時に `WinError 206` を再現した。プロジェクトのループ制御試験にある長いパスへの対応を移植し、比較対象のパス名、凍結入力、期待値は同じ条件で再検証した。最終の互換性ログは `target/test-logs/let-patterns/compat-2653155b024d4feda37d0963fbef0a7a/`。

## 要件との対応

| 要件 | 検証した振る舞いと根拠 |
|---|---|
| 1.1・1.2 | 型注釈の有無、入れ子の各要素の型、型が一致しない場合の診断。専用試験の `e2e_nested_tuple_let`、`e2e_annotated_tuple_let`、`type_mismatch_in_pattern_let_reported` が対象。 |
| 1.3・1.4 | 配列の残余、enum、タプルとOR候補は共通のpattern解釈を使用。専用試験で副作用のある右辺を一度だけ評価。補助試験でORの両候補と、型注釈付き分解の右辺で停止する経路を実行。 |
| 1.5・1.6 | 同じscopeの重複と初期化中の読取りを拒否。以前から使える名前束縛と平らなタプル束縛は、開始版とのCLIバイト比較で確認。 |
| 2.1・2.2 | 通常関数内でstruct・タプル仮引数から値を取り出す。副作用のある3実引数を使う補助試験で、左から各1回の結果123を確認。 |
| 2.3 | 未具体化の汎用関数も宣言時に検査し、2回具体化しても不正なpatternの診断は1回。`double_instantiated_generic_with_refutable_param_reports_once` など。 |
| 2.4・2.5 | parameter間の重複を確認。export・extern・参照仮引数を拒否し、参照引数の検査後も本体からの不要な追加診断を抑える。最終修正版で加わった名前規則の2試験を含む。 |
| 3.1・3.2 | 整数・浮動小数点数・文字列・真偽値・enumの取りこぼしを反例付きで診断。範囲patternはlet・仮引数とも補助試験で確認。単一variantでも子patternが反駁可能なら拒否。 |
| 3.3・3.4・3.5 | 入れ子の型、重複、ORの各候補の名前集合と型を確認。不正な宣言の後も次の宣言に進むことを `error_recovery_checks_later_declarations_after_pattern_error` で検査。 |
| 4.1・4.2・4.3 | 全体の移動後の再使用とフィールドからの部分moveを拒否。分解で束縛したmove値を1回移動する生成Cと、仮引数側での移動後使用診断を確認。 |
| 5.1・5.2 | 開始版との全400条件比較、および対象外の位置での診断件数・位置を確認。 |
| 5.3・5.4 | 使用しない束縛を含む生成CをGCC・Clangの厳格な警告設定でコンパイル。利用文書の受理例と拒否例を本文から抽出して確認。 |

専用Rust試験は [let_patterns.rs](../../../tests/let_patterns.rs)、既存のタプル束縛との対照は [tuple_let_bindings.rs](../../../tests/tuple_let_bindings.rs) にある。

## 仕様記録と実装の差

- `tasks.md` 冒頭は古い設計ハッシュ `d50b…` を参照している。照合に使った設計は `spec.json` が指定する `e9405ef8…` で、設計本文の実測ハッシュも一致した。
- 設計の網羅性判定の例は戻り値を省略している。実装では真偽値を返し、検査で失敗したpatternが登録されるのを防ぐ。
- export仮引数の診断には既存の `patterns are not supported in function parameters` を使う。設計書の診断例とは文面が異なる。
- 設計の単一variantの例は `struct Wrapper(i32)` と記されている。試験は実際のenum構文 `enum Boxed { Item(i32) }` を使う。
- 設計に挙げた `scopes.rs`、`typing.rs`、`instances.rs` のAPIはそのまま再利用した。
