# 既存処理との接続点

- src/lexer.rs の十進数読み取りはドット直後が数字のときだけ小数部を消費する。0..6 の識別にはドット側での二文字判定を加える。
- src/parser.rs の parse_statement から parse_for_statement に入り、現在は直後に左括弧を要求する。同ファイルの is_struct_literal_start は条件式内で空の波括弧を本体と区別できる。
- src/ast.rs の文を src/semantic.rs が検査し、src/semantic/evaluation.rs、references.rs、returns.rs、moves/flow.rs もループを個別に扱う。新しい文の各式について走査時点を明示する必要がある。
- src/semantic/moves.rs は move 型を含む配列要素を診断する。配列反復でも値読み取りの制約を共有する。
- src/cnames.rs は文を走査して C 名を扱う。src/codegen.rs の既存 for は本体のブロック処理の後で更新する。src/codegen/runtime.rs はターゲット別の停止入口を持つ。
- 既存 for の更新式への単純な置換では、最終更新の整数オーバーフローと配列の評価回数を別途扱う必要がある。このため反復元の区別をコード生成まで保持する。