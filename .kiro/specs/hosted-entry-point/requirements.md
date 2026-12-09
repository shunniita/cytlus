# hostedプログラムを起動するmain関数

Cytlusで `fn main() {}` を書くと、現在のコンパイラは変換に成功するが、厳密なhosted C99でビルドできない。引数なしのプログラムを書き、通常のCコンパイラでそのまま実行できるようにする。[公開版での再現](brief.md)

## 対象範囲

通常のコンパイルでrootモジュールが定義した起動関数を扱う。コマンドライン引数の取り込み、freestanding環境のスタートアップ、サポートする整数型の変更は別の課題である。以下の終了値は、生成したCの起動関数がCランタイムへ返す値を指す。親プロセスから見える終了ステータスの幅は実行環境によって異なる。

## 要件

[freestandingの要件](../freestanding-profile/requirements.md) 1.2・1.4・2.3に対し、この仕様はhostedのroot起動関数の署名診断、起動関数の生成、Cytlusからその関数を呼ぶために必要な生成箇所、および第4節の名前衝突を例外とする。ほかの宣言・診断・コード生成には各プロファイルの既存規則を適用する。実行が停止処理に入る場合、戻らない外部関数を呼ぶ場合、終了しない場合は、本体・後始末ともに従来の制御フローに従う。[後始末の規則](../defer-statements/requirements.md)

### 1. 引数のないプログラムを起動する

1. When hosted向けのrootに引数のない `fn main() {}` または同じ意味の `fn main() -> Unit {}` を定義したとき, the Cytlus compiler shall 対応するC規格で引数なし・戻り型がCの `int` と互換の起動関数を持つプログラムを生成する。
2. When hostedの起動元が `Unit` を返す `main` を呼ぶとき, the generated program shall 本体を1回実行し、本体と登録した後始末が正常に完了した場合に0を返す。
3. When hostedの起動元が引数なしの `fn main() -> i32` を呼び、本体と後始末が正常に完了し、戻り値が対象Cの `int` に収まるとき, the generated program shall 本体と後始末を通常どおり1回実行し、その数値をCランタイムへ返す。
4. If hostedで `main` の本体と後始末が正常に完了し、`i32` の戻り値が対象Cの `int` の範囲を外れるとき, the generated program shall 本体と後始末を終えた後、対象C環境の失敗終了値 `EXIT_FAILURE` を返す。

### 2. 起動できない署名をCytlusで診断する

1. If hosted向けのrootの通常の `main` が1個以上の仮引数を取るとき, the Cytlus compiler shall 仮引数のある箇所を指して引数なしの起動関数が必要と診断する。
2. If hosted向けのrootの通常の `main` の戻り型が `Unit` または `i32` 以外の解決済みの型であるとき, the Cytlus compiler shall その戻り型を指して選べる型を診断する。
3. When 起動関数の署名エラーを検出したとき, the Cytlus compiler shall 公開コンパイルAPIに位置付きエラーを返し、CLIでは標準エラーに診断を表示して終了値1・C出力なしとする。

### 3. 通常の呼び出し、ライブラリ、freestanding

1. When Cytlusのコードが有効な `main()` を呼ぶとき, the generated program shall 通常関数と同じ制御フローで本体を実行し、本体と後始末が正常に完了した場合に宣言されたCytlusの戻り型で呼び出し元へ戻る。`i32` の値はこの呼び出しではCの `int` の幅に制限しない。
2. When rootに通常の `main` がないとき, the Cytlus compiler shall 起動関数を要求せず、C側で定義した `main` から公開関数を呼べるライブラリを従来どおり生成する。
3. Where `--freestanding` を選んだとき, the Cytlus compiler shall 従来から有効なroot関数の引数型・戻り型・C名を保ち、起動関数の追加やhosted専用の署名検査を行わない。
4. When root以外のモジュールに関数 `main` を定義するか、既に禁止されている外部公開または型引数付きの `main` を宣言したとき, the Cytlus compiler shall 対応する既存の宣言規則と位置付き診断を適用する。

### 4. 終了値の変換に必要なC名との衝突を扱う

1. If hostedの `i32` 起動関数に必要な整数限界の標準マクロ名と、生成Cに残る `#[export]` または `extern "C"` 関数の固定名が衝突するとき, the build shall その固定名と宣言元を示して失敗する。全対応C規格で衝突する名前（例 `CHAR_BIT`）はCytlusが宣言名の位置で診断し、公開APIとCLIは要件2.3と同じ失敗結果を返す。対象C規格・ヘッダーによってのみ生じる衝突はその環境でのCビルド時に診断できる。外部とのリンクに使う固定名を自動で変更しない。
2. When 該当名をコンパイラが内部で改名できるとき, the compiler shall そのCytlus宣言を受理し、参照先・振る舞い・公開ABIを保つ。起動用の衝突診断は、生成対象から除かれた外部宣言、`Unit` の起動関数、起動関数のないライブラリ、freestandingには適用しない。

利用者は16ビットのC環境でも正確な終了値を優先し、名前が衝突する場合にだけ診断する方針を選択した。[固定C名の従来の契約](../c-export-functions/requirements.md)
