# 3.1 利用文書と実行例

開始版は `76df4f2`。英日README、言語仕様、関連ガイドとsteeringを同期した。公開enumのmodule間参照、過去のWindows標準セットの記録、Linuxの括弧suiteの起動先も現在のコードと証拠に合わせた。旧module要件の本文は保持し、同梱版への解決規則を要件1.1・1.5の追加規則として記載した。

言語仕様の例を抽出し、`cytlusc`で変換した。gccとclangのC99 `-O0 -Wall -Wextra -Werror` でビルドし、実行結果は両方とも期待値39 + 1 + 2 = 42だった。実行・リンク照合の証拠は `target/standard-option-result/task-3.1/`。Windowsの実ファイルで、不正な `Std.cyt` だけがある場合は同梱版が使われて終了0、不正な `std.cyt` がある場合は読込み先の診断が出て終了1かつC出力なしだった。原本は同ディレクトリの `spelling/`。

Geminiの指摘を反映し、直接import、大小文字の具体例と構築・patternの記法を明記した。反映後も例と実行したcompilerのハッシュが一致し、文書リンクの到達先を確認した。独立CodexレビューはAPPROVED。文書変更なのでREDは対象外。
