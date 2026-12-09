# c-callbacksの検証記録

## タスク1 開始版

マージ基点は `635557b579451f56926912b504529416f0e004c3`。実装計画までの開始コミットは `5859526085985bcb40a6e5fc3017b146497fe8d1`。作業ツリー、stage済み差分、未stageの差分は採取時に空だった。要件・設計・タスクのSHA-256は仮承認版と一致した。固定Cライブラリと2つの入力のSHA-256を保存した。[コマンドと終了コード](../../../target/test-logs/c-callbacks/task-1/commands.json)、[開始版の一覧](../../../target/test-logs/c-callbacks/task-1/manifest.json)

### 処理系と標準検証

Windows x64はGCC 16.2.0、Clang 23.1.6、MSVC 19.44.35230.0、Cargo・rustc 1.100.1、PowerShell 7.6.9。WSL Ubuntu 26.04.1はGCC 14.3.0、Clang 18.1.8、rustc 1.100.1、PowerShell 7.7.0を使った。[Windowsの版](../../../target/test-logs/c-callbacks/task-1/)、[WSLの版](../../../target/test-logs/c-callbacks/task-1/wsl/)

PR #136の最終版 `f055dc51` と開始版の `src`、`tests`、Cargoの設定とlock、CIの設定の差分は空だった。前機能の標準検証の証拠を再利用した。Windowsでは初回26段が成功した。MSVCの既存E2E 1件の出力パスが長く全体は終了1だった。同じ入力を短いパスで実行したMSVC E2Eは130/130、終了0。2回を合わせて27段が成功した。WSLの標準検証は終了0で、実行した20段が成功、MSVCの7段は理由付きで未実行だった。[Windowsの標準検証](../../../../wt-c-buffers-and-strings/target/test-logs/c-buffers-and-strings/task-7.2/windows-stage-results.json)、[WSLの標準検証](../../../../wt-c-buffers-and-strings/target/test-logs/c-buffers-and-strings/task-7.2/wsl-BIZL4N/stage-results.json)

### 出力の基準

スナップショット130件と既存E2Eの入力130件のハッシュを開始版で照合した。前機能の最終版で採取したhosted・freestandingの260観測について、生成Cと診断の生データを参照先とSHA-256で固定した。260観測は終了0で、stderrは空だった。生成Cのバイト列も保存済みの比較記録に一致した。[入力・生データ・終了値の一覧](../../../target/test-logs/c-callbacks/task-1/manifest.json)

開始時は固定のコールバックシナリオ2件が受理されない。WindowsとWSLのCLIで呼び出し中のシナリオは9件、保存するシナリオは5件の診断が出て、いずれも終了1、stdoutは空だった。Windowsでは前機能の出力比較で使ったCLIのSHA-256とソースの差分を照合した。WSLでは前機能の標準検証の独立クローンで、基点 `c81c36bc` と追加試験1ファイルのハッシュを照合し、そのCLIを使った。[Windowsのコマンドと診断](../../../target/test-logs/c-callbacks/baseline-probe/)、[WSLのコマンドと診断](../../../target/test-logs/c-callbacks/task-1/wsl/)

### 複雑度

設計の変更対象にある既存Rust 22ファイルを `cccc` 1.8.0の `--no-cache --table` とJSON出力で計測した。設定ファイルと閾値は使わなかった。両方とも終了0で、3,362関数、解析エラー0、認知的複雑度4,706、循環的複雑度7,497だった。実装後は共通する変更対象を、同じ版と設定で比較する。[コマンドと対象](../../../target/test-logs/c-callbacks/task-1/commands.json)、[表](../../../target/test-logs/c-callbacks/task-1/cccc-table.stdout)、[集計](../../../target/test-logs/c-callbacks/task-1/cccc-json.stdout)

独立レビューは `APPROVED`。開始版に対するタスク1の完了検証は `VERIFIED`。

## タスク2.1 コールバック関数の属性

変更前のパーサーは `#[callback]` を未知の属性として拒否した。変更後は引数なしの属性とその全範囲を関数ASTに保存する。対象外の定義、重複、引数付き、`#[export]` との両順序での併用など15例で、診断の文言・位置・件数と後続関数までの回復を照合した。独立レビューは `APPROVED` だった。[変更前後のログ](../../../target/test-logs/c-callbacks/task-2.1/)

対象テスト、整形、差分検査は終了0。全Rustテストの初回は生成した実行ファイルの起動時にWindowsのアクセス拒否が1件あり、終了101だった。他の82ターゲットの1,415件が成功した。同じソースと環境で当該テストの単独再実行とライブラリ全1,681件の再実行が終了0だった。2回の結果で計3,096件の成功を確認した。変更した2ファイルの `cccc` 1.8.0は認知的複雑度555から562、循環的複雑度789から801、解析エラー0だった。[終了コードと再実行の集計](../../../target/test-logs/c-callbacks/task-2.1/validation-summary.json)

## タスク2.2 状態の仮引数の属性

外部C宣言の `#[callback_data(name)]` を解析し、名前と属性全体・名前の位置をASTに保存した。引数の個数、重複、同じ仮引数で長さ属性と併用した場合の両順序、外部C以外の位置を、診断の文言・位置・件数と後続の解析で照合した。既存の `#[length_of]` の処理も確認した。

最初の変更前テストは入力に別の構文誤りがあった。入力を修正して実装前に再実行し、未知の `callback_data` 属性の診断だけで終了101となることを確認した。変更後はパーサー102件とRust全3,098件が成功し、整形と差分検査も終了0だった。独立レビューは `APPROVED` だった。[コマンドと出力](../../../target/test-logs/c-callbacks/task-2.2/)

変更したRust 2ファイルは `cccc` 1.8.0の同じ設定で、認知的複雑度562から575、循環的複雑度801から812、解析エラー0だった。`parse_parameter_attributes` は認知8から18、循環7から12だった。[複雑度の前後比較](../../../target/test-logs/c-callbacks/task-2.2/complexity-summary.json)

## タスク3.1 コールバック定義の型

変更前は正しい `#[callback]` 定義の `c_int` 引数・戻り値が通常型位置として拒否された。変更後は、既存のC公開ABIの値型と `Unit` の戻り値、通常の可変参照で借りる状態を1つまで受理する。名前付きの非汎用トップレベル関数に限り、Cの固定シンボルは公開しない。通常と汎用の両経路で、共有参照・スライス・複数の状態、値渡しに使えない型、未定義型などの診断を照合した。

対象9件とRust全3,107件が成功し、整形と差分検査は終了0だった。開始版同士と今回のCLIを使った比較では、いずれもスナップショット130件、生成Cと診断260観測の変更は0件だった。独立レビューは `APPROVED` だった。[検証コマンドと終了コード](../../../target/test-logs/c-callbacks/task-3.1/validation.json)、[既存出力の比較](../../../target/test-logs/c-callbacks/task-3.1/legacy-output/comparison.json)

`cccc` 1.8.0の同じ設定で計測した。既存の3ファイルでは認知的複雑度828から835、循環的複雑度1,508から1,520。定義の形の検査を専用モジュールに置いたため、定義を集める既存関数は認知43・循環27のままだった。新規ファイル込みの5ファイルは836関数、解析エラー0だった。[計測と完全ログ](../../../target/test-logs/c-callbacks/task-3.1/)

## タスク3.2 外部Cのコールバック仮引数の型と宣言

変更前は外部C宣言の関数型と、その内側に置いた `c_int` を拒否した。変更後は外部C仮引数の最外周にある関数型を、通常のクロージャ型と異なるCコールバック型へ解決する。通常・汎用の両経路で、Cの値型、引数0個と `Unit` の戻り値、任意位置の可変状態に対応する宣言を照合した。

Windowsで、通常・汎用 × hosted・freestanding × GCC・Clang C11の8構成が、固定のC宣言を含むヘッダーと一緒にコンパイルできた。戻り型を変えた対照の8構成はすべて型競合で終了1。ヘッダーを強制includeせず生成Cだけをコンパイルした8構成も成功した。このタスクの測定はコンパイルまで。[コマンドと終了値](../../../target/test-logs/c-callbacks/task-3.2/verification.md)、[生成C単独](../../../target/test-logs/c-callbacks/task-3.2/standalone-c11.json)

初回の全テストでは、外部Cの関数型を一律に拒否していた既存テスト2件が失敗した。設計の範囲に合わせ、対応外の内側の型を拒否する検証へ更新し、export側の関数型の拒否を維持した。最終版はRust全3,114件が成功し、終了0だった。既存出力はスナップショット130件・生成Cと診断260観測で変更0件。独立レビューは `APPROVED` だった。[検証記録](../../../target/test-logs/c-callbacks/task-3.2/)、[既存出力](../../../target/test-logs/c-callbacks/task-3.2/legacy-output/comparison.json)

変更したRust 13ファイルについて、同じ設定の `cccc` 1.8.0では認知的複雑度3,285から3,352、循環的複雑度5,479から5,558、解析エラー0だった。型の走査と、旧期待値を更新した2つのテストファイルを含めた。[計測結果](../../../target/test-logs/c-callbacks/task-3.2/cccc-comparison.json)

## タスク3.3 外部C宣言の状態との対応

外部C宣言で可変状態とコールバックを一対一で結び付け、状態の型とCの引数順を確認する。隠し長さ引数を除いた索引で対応を保存する。同じCシンボルは、仮引数名が違っても型と対応が同じなら統合し、型や対応の位置が違えば拒否する。Cの宣言では、外部関数とコールバックの状態の位置に `void *` を出す。固定の `cia.h` と生成Cの宣言を照合したGCC・Clang C11の両プロファイル4件は終了0だった。

最初の独立レビューで、関数型の仮引数が互いを `#[callback_data]` で指定すると、通常経路だけが誤ってCを出力することを再現した。修正後は、状態の形の検査を対象コールバックの解決前に両経路で共通に実行する。循環した指定と、対応先の型にも誤りがある入力のCLIは、通常・汎用と両プロファイルの計8件で終了1、Cの出力0バイトだった。再レビューは `APPROVED` だった。[レビューでの再現](../../../target/test-logs/c-callbacks/task-3.3/review-repro/)、[修正後のCLIの結果](../../../target/test-logs/c-callbacks/task-3.3/correction/cli-summary.json)

修正後に専用22件とRust全3,121件が成功し、整形と差分検査は終了0。既存出力はスナップショット130件・生成Cと診断260観測で変更0件だった。`cccc` 1.8.0で変更7ファイルを計測し、終了時点で924関数、解析エラー0を確認した。[実行コマンドと結果](../../../target/test-logs/c-callbacks/task-3.3/correction/)、[既存出力](../../../target/test-logs/c-callbacks/task-3.3/correction/legacy-output/comparison.json)

## タスク4.1 コールバックの選択と借用

通常・汎用・無名関数の本体ごとに、コールバック実引数の位置と選択した関数を記録する。実引数の個数・型・渡し方と戻り値は、外部宣言のコールバック型と照合する。同名ローカル、可視性、クロージャ、メソッド、外部関数をコールバックとして受理する条件は設計に従い、バッファ・文字列の中継を飛ばす外部関数名も拒否した。

状態を渡す借用には既存の参照とmove検査を適用する。開発中に静的な関数名の処理で本体のmove検証が中断されることを確認し、静的な選択だけを通常の値の検査から外して状態の検証を続けるよう修正した。独立レビューでは `defer` 内の非修飾のコールバック名が既存の再宣言制限に登録されていなかったため、通常の関数と同じ名前記録へ通した。非修飾名の再宣言を拒否し、修飾名で別のローカルを宣言できることを確認した。再レビューは `APPROVED` だった。[変更前のCLI](../../../target/test-logs/c-callbacks/task-4.1/review-defer/)、[修正後のコマンドと結果](../../../target/test-logs/c-callbacks/task-4.1/correction-handoff.json)

修正後、専用33件とRust全3,132件が成功し、整形・差分検査は終了0。スナップショット130件と生成C・診断260観測は変更0件だった。変更11ファイルの `cccc` 1.8.0は最終2,288関数、解析エラー0だった。Cへの出力が整うまでは、検査済みのコールバックを含む入力は生成前の診断で扱う。通常・後置 `?` の両経路で入口を安全に出力できる時点で、タスク5.2がこの診断を取り除く。[全ログ](../../../target/test-logs/c-callbacks/task-4.1/)、[既存出力の比較](../../../target/test-logs/c-callbacks/task-4.1/correction-legacy-output/comparison.json)

## タスク4.2 到達可能性と引数の評価計画

保持する本体からコールバックとして参照する関数を、既存の到達可能性の探索へ加える。別モジュールでは、コールバックとしてだけ使う関数と依存先の関数・型を保持し、生成対象から外れた本体にしか現れない参照先は保持しない。通常・汎用・無名関数の本体で確認した。

変更前は、別モジュールの参照先が探索から落ち、後置 `?` の評価計画が静的な参照の値の一時領域を作ろうとして停止した。変更後は静的参照に値の一時領域を割り当てず、ほかの実引数と状態への参照は既存の順序で評価する。通常と早期返却時の評価計画を検証した。C経由での実行は後続タスクで扱う。

対象48件、Rust全3,134件、行末を開始時のバイト列へ戻した専用テスト33件がそれぞれ終了0だった。既存のスナップショット130件と生成C・診断260観測に変更はない。`cccc` 1.8.0の変更3ファイルは327関数、解析エラー0。独立レビューは `APPROVED` だった。[実行コマンドと結果](../../../target/test-logs/c-callbacks/task-4.2/manifest.json)、[既存出力](../../../target/test-logs/c-callbacks/task-4.2/legacy-output/comparison.json)

## タスク5.1 Cコールバックの入口

保持する本体から参照される関数ごとに、名前が衝突しない静的なCの入口を1つ生成する。通常の関数宣言を先に出し、入口はあとからその宣言の関数を呼ぶ。値引数と戻り値の型、引数0個の `void`、構造体・配列・不透明ハンドルの状態に対する場所ポインターを宣言と照合した。未使用の入口が出ないことと、C出力の保持集合を差し替えた場合の名前も確認した。独立レビューは `APPROVED` だった。

対象7件が成功した。全テストの初回はMSYS版Pythonと混在したPATHによって既存のCコンパイルが失敗し、終了101だった。WindowsのPowerShellでネイティブPythonを使うと同じソースで失敗したテストが通過し、全3,141件も成功して終了0だった。既存出力はスナップショット130件・生成Cと診断260観測で変更0件。整形、差分検査、`cccc` 1.8.0は終了0だった。既存2ファイルと新規1ファイルの解析エラーは0件。このタスクでは入口を生成する範囲を検証した。[検証記録](../../../target/test-logs/c-callbacks/task-5.1/manifest.json)、[既存出力](../../../target/test-logs/c-callbacks/task-5.1/legacy-output/comparison.json)

## タスク5.2 外部C呼び出しで入口と状態を渡す

通常の呼び出しと後置 `?` で、本体と実引数の位置から検査済みの関数を引き、割り当て済みの静的入口を渡す。状態は既存の借用経路で得た原本のアドレスを渡す。不透明ハンドルを状態として渡す場合もハンドルの格納場所を指す。長さ、NUL、nullable戻り値を組み合わせた生成Cで、外部Cの引数順と早期返却時の評価順を照合した。入口の出力が両経路で揃ったため、開発中に置いた生成前の拒否を取り除いた。

開始時は承認済み構文にした固定2シナリオの変換を開発中の診断が拒否した。変更後は、固定2シナリオと組み合わせケース1件を、実CLIの両プロファイルで変換した。GCC・Clang C11でヘッダーを含めた計12件のコンパイルは終了0。固定ヘッダーのコールバック戻り型を変えた対照8件は、型競合で終了1だった。固定ライブラリとシナリオの原本は維持した。Cをリンクして実行する検証はタスク6で行う。[検証記録](../../../target/test-logs/c-callbacks/task-5.2/manifest.json)

専用34件とRust全3,142件が成功し、整形と差分検査は終了0。スナップショット130件、生成Cと診断260観測の変更は0件だった。`cccc` 1.8.0の同じ7ファイルでは、認知的複雑度1,199から1,206、循環的複雑度1,931から1,942、解析エラー0件。`render_expression_without_ordered_values` は認知60から61、循環64から65、`extern_thunk` は認知2・循環2だった。独立レビューは `APPROVED` だった。[既存出力の比較](../../../target/test-logs/c-callbacks/task-5.2/legacy-comparison.json)、[全ログ](../../../target/test-logs/c-callbacks/task-5.2/)

## タスク6.1 固定のコールバック実行例

固定2シナリオを承認済みの構文に更新し、両方の `main` と成功条件を元のバイト列のまま維持した。WindowsのGCC C11 O0で、生成Cに元の `cia.h` を強制includeし、別にコンパイルした `cia.c` をリンクした。同期呼び出しの更新順・早期停止・空区間と、登録前および登録後の複数回の戻り値を確認した。hostedとfreestandingの計4件が終了0で、標準出力と標準エラーは空だった。freestandingでは専用引数で変換し、生成Cだけに `-ffreestanding -fno-builtin` を指定した。固定ライブラリと手書きヘッダーの差分は空だった。[実行結果](../../../target/test-logs/c-callbacks/task-6.1/final-gcc-c11-O0/summary.json)、[入力と検証記録](../../../target/test-logs/c-callbacks/task-6.1/final-checks.json)

初回はソース名の後ろに置いたプロファイル引数がCLIに無視され、hostedを重複して生成していたため、その実行は合格件数から除いた。正しい引数で開始版の拒否4件と変更後の実行4件を取得し直した。Cargoが成功時に出した環境警告を初回ランナーが拒否した記録は、最初の生ログを再試行で上書きしたためツール出力から復元した。[CLI引数の対照](../../../target/test-logs/c-callbacks/task-6.1/profile-invocation-control/comparison.json)、[初回記録](../../../target/test-logs/c-callbacks/task-6.1/first-attempt-incident.json)

ランナーの判定テスト、PowerShellの構文検査、整形、差分検査は終了0。重複構成を渡した対照は終了1だった。`cccc` 1.8.0で新規Cの停止ハンドラー1関数を計測し、認知0・循環1、解析エラー0だった。PowerShellは計測対象外だった。独立レビューは `APPROVED` だった。[検証記録](../../../target/test-logs/c-callbacks/task-6.1/)

## タスク6.2 Cの型と評価順の実行検証

Cの型付き関数ポインターで、固定幅整数8型、Cの整数12型、`bool`、`float`、`double` の入力と戻り値を照合した。整数は0を1に変換し、型ごとの境界値を保持する。入れ子の `repr(C)` 構造体はC側が指定した入力と更新後の全フィールドを比較する。0引数の `void` は2回の外部C呼び出しで計4回実行した。別モジュールの関数は通常・汎用・無名関数の本体から同じポインターを渡し、生成Cの入口数も確認した。

スライスと文字列、nullable戻り値を組み合わせ、C側が受け取る値とコールバックの2回の更新を確認した。Cytlus側は借用を終えた状態 `123` と、有効なハンドルの値 `73` を確認する。通常と後置 `?` の実引数に印を入れ、左から右に1回ずつ評価することを照合した。早期返却では `mark 1`、`mark 2`、戻り先の `mark 5` だけが残った。長さとNULの検査で停止する2例では `mark 1` の後に外部C呼び出しがなく、Windowsのhostedは終了3、freestandingは停止ハンドラーの印を出して終了42だった。[実行結果](../../../target/test-logs/c-callbacks/task-6.2/review-cleanup-native-gcc/summary.json)、[期待する出力](../../../tests/c_callbacks/cases.json)

Windows GCC C11 O0で固定2ケースと追加7ケースを両プロファイルで回し、18件すべて成功した。期待した印を変えた対照は組み合わせケースだけ両プロファイルで失敗し、入口を削除したCは未宣言の診断で終了1だった。独立レビューは `APPROVED` だった。指摘された未使用の宣言と関数を整理して再実行し、18件の生出力と終了値の一致を確認した。再実行の初回ではMSYS版Pythonから起動したGCCの識別に失敗し、WindowsのネイティブPythonで取り直した。最初の説明メモには日本語が `?` に置換された箇所がある。期待値は固定の入力と実行ログで確認した。[対照と実行ログ](../../../target/test-logs/c-callbacks/task-6.2/)、[整理前後の照合](../../../target/test-logs/c-callbacks/task-6.2/review-cleanup-comparison.json)

固定ライブラリ、手書きヘッダー、固定の2シナリオは差分なし。ランナーの判定テスト、PowerShellの構文検査、差分検査は終了0。`cccc` 1.8.0はCとヘッダーの2ファイルから17関数を認識した。型別のテストを展開するマクロ呼び出しで解析エラーが33件あり、マクロの展開部分は未計測。`cbc_visit` は認知4・循環12だった。[複雑度の計測](../../../target/test-logs/c-callbacks/task-6.2/cccc-json.stdout.log)

## タスク6.3 必須シナリオと検証構成

固定のコールバック2シナリオをC連携の必須にした。WindowsのGCC・Clang C11 O0/O2とMSVC C11 O0の計5構成で、両バッファと両コールバックの計20件を含む必須50件が通った。保留のヘッダー生成は計5件だった。固定ライブラリ、手書きヘッダー、固定シナリオの差分は空だった。[WindowsのC連携ログ](../../../target/test-logs/c-callbacks/task-6.3/interop.stdout.log)、[MSVCのC連携ログ](../../../target/test-logs/c-callbacks/task-6.3/interop-msvc.stdout.log)

専用9プログラムを、WindowsとWSL Ubuntuで、それぞれGCC・Clang × C99/C11/C17/C23 × O0/O2 × hosted/freestandingの32構成で実行した。両OSとも288件が成功し、構成・プログラムの欠落や重複はなかった。Windows MSVC C11 O0は両プロファイル18件が成功した。WSLではUbuntuのためMSVCを対象外とした。Windowsで検証した候補6ファイルのハッシュをWSLの実行前後に照合した。[Windowsの行列](../../../target/test-logs/c-callbacks/task-6.3/windows-matrix-final-2-audit.json)、[MSVCの行列](../../../target/test-logs/c-callbacks/task-6.3/windows-msvc-3-audit.json)、[WSLの行列とログ](../../../target/test-logs/c-callbacks/task-6.3/wsl-final/wsl-YPvZUC/)

標準検証に2段を追加し、全29段の順序と引数を契約テストで確認した。Windowsで追加段を実際に起動し、GCC・Clangの72件とMSVCの18件が終了0。成功と失敗の混在、全件失敗、構成エラーの対照では終了1と集計を確認した。初回のMSVC識別では、処理系が標準エラーに出したファイル名を拒否していた。標準ランナー経由の初回では、Windows既定の符号化の集計行をUTF-8として読み込めなかった。識別時のファイル名の扱いと出力エンコーディングを修正し、最終版で行列と追加段を取り直した。[標準段と対照の記録](../../../target/test-logs/c-callbacks/task-6.3/README.md)

CIのYAMLを解析し、UbuntuのGCC・ClangとWindowsのMSVCの構成、ランナー契約の検査、失敗ログの保存先を確認した。GitHubのジョブ実行と標準検証全体はこの時点では未実行。`cccc` の対象ファイルは0件で、PowerShellの複雑度は未計測。独立レビューは `APPROVED` だった。[CI設定の照合](../../../target/test-logs/c-callbacks/task-6.3/ci-yaml-crosscheck.json)

## タスク7.1 言語仕様と実行例

言語仕様に呼び出し中と保存型のコールバック例を掲載した。状態を借りる期間、排他、同一アドレスの受け渡し、Cからの直接の読み書きと呼び出し後の保持を禁止する条件を記載した。保存型の登録と置き換え、C APIの登録解除を固定ライブラリと照合した。[Cコールバックの仕様](../../../docs/LANGUAGE_SPEC.md#cコールバック)

従来の外部C宣言の拒否例が現在のCLIでは両プロファイルで終了0となることを確認した。説明を現在のコールバック規則に更新し、型を拒否する例は `#[export]` の署名に置き換えた。実CLIの両プロファイルは終了1で、1行34列に同じ診断が1件出た。通常の関数名の値化、C整数型と参照の適用箇所の説明も更新した。標準検証の案内を現在の29段・MSVC 8段に合わせた。[旧例の出力](../../../target/test-logs/c-callbacks/task-7.1/old-closure-example/comparison.json)、[変更後の検証記録](../../../target/test-logs/c-callbacks/task-7.1/handoff.json)

掲載したCytlusの2例を固定シナリオと、Cの宣言を `cia.h` とバイト単位で照合した。専用ランナーのWindows GCC C11 O0、両プロファイル18件が成功し、掲載例に対応する4件は終了0だった。最終文書のチェッカー19件と、無名関数の個別チェッカーの変換10件・実行8件も成功した。リンク・UTF-8・差分検査は終了0。`cccc` 1.8.0の文書チェッカーは前後とも7関数、解析エラー0で複雑度に変化はない。独立レビューは `APPROVED` だった。[実行例の結果](../../../target/test-logs/c-callbacks/task-7.1/runtime/summary.json)、[文書チェッカー](../../../target/test-logs/c-callbacks/task-7.1/final-run-docs.stdout.log)

## タスク7.2 WindowsとWSLで機能を通し検証する

`d0351d050cc83f403eae8031d8055c7975a3cb4b` の `tests/run_compact.ps1` をWindows x64とWSL Ubuntuで順に実行した。WindowsはGCC 16.2・Clang 23.1.6・MSVC 19.44、WSLはGCC 14.3・Clang 18.1を使用した。Windowsは全29段、WSLは21段が成功し、どちらも終了0。WSLのMSVC 8段は非Windows環境のため対象外だった。Windowsではコンパイル時のパスを短縮するため、同じ作業ツリーを指すジャンクションから標準ランナーを起動した。[Windowsの実行コマンドと結果](../../../target/test-logs/c-callbacks/task-7.2/windows/canonical-result.json)、[WSLの全ログと段の照合](../../../target/test-logs/c-callbacks/task-7.2/wsl-MEha6V/)

C連携の必須はWindowsで50件、WSLで40件が成功した。バッファ2シナリオとコールバック2シナリオを各構成で照合し、Windows計20件・WSL計16件が必須として通った。保留のシナリオは生成ヘッダーを使う `export_generated` のみだった。コールバック専用の標準段はWindowsで72件とMSVC 18件、WSLで72件が成功した。[Windowsの段と件数](../../../target/test-logs/c-callbacks/task-7.2/windows/stage-summary.json)、[WSLの照合](../../../target/test-logs/c-callbacks/task-7.2/wsl-MEha6V/standard-audit.json)

開始版と比べ、既存のスナップショット130件と、hosted・freestandingの生成C・診断・終了値260観測は差分0件だった。別にコピーしたスナップショット・標準出力・標準エラーを改変すると差分が検出され、コピーを復元すると差分0件に戻った。固定のCライブラリ4ファイルは開始版とハッシュが一致した。[既存出力の比較](../../../target/test-logs/c-callbacks/task-7.2/windows/compatibility/comparison.json)、[改変の対照](../../../target/test-logs/c-callbacks/task-7.2/compat-control/)

`cccc` 1.8.0の同じ設定で既存のRust 26ファイルを比較し、認知的複雑度は5,397から5,530、循環的複雑度は8,277から8,452だった。新規Rust 3ファイルは90関数。既存・新規ともRustの解析エラーは0件で、対象29ファイルのハッシュは標準検証の版と一致した。Cのテスト用マクロ展開部分とPowerShellの未計測範囲は、それぞれタスク6.2と6.3に記録した。[既存22ファイルと新規3ファイル](../../../target/test-logs/c-callbacks/task-7.2/cccc-comparison.json)、[追加の既存4ファイル](../../../target/test-logs/c-callbacks/task-7.2/cccc-extra-comparison.json)、[実行版との照合](../../../target/test-logs/c-callbacks/task-7.2/cccc-source-rebind.json)

機能全体のレビューで、浮動小数点数の型付きポインターと `void *` で渡すコールバック状態の説明が混同されていた箇所を修正した。実CLIの両プロファイルで、`f32`・`f64` の状態を渡す4件が成功し、型付き参照を直接渡す宣言4件は終了1だった。変更箇所は説明文のみで、標準検証に使ったコンパイラ・テスト・設定と本文中のコードブロック224件は一致した。最終文書のチェッカー19件は終了0だった。[CLI対照](../../../target/test-logs/c-callbacks/task-7.2/float-state-doc-check/results.json)、[変更箇所と文書検証](../../../target/test-logs/c-callbacks/task-7.2/float-state-doc-check/)

## 機能全体の判定

独立レビューのタスク判定は `APPROVED`、機能全体の技術判定は `GO`。27基準を全タスクと照合し、属性の解析からCの静的入口までの契約、状態の原本への借用、通常・後置 `?` の実引数の評価順、既存の文字列・バッファ・不透明型の経路との組み合わせを確認した。未完了タスクと未解決の修正必須事項はない。要件・設計・タスクの仮承認記録は、対象のハッシュと一致する。正式な人間承認は保留。[要件の対応](../../../target/test-logs/c-callbacks/task-7.2/task-traceability.json)、[仮承認と対象版](../../../target/test-logs/c-callbacks/task-7.2/approval-provenance.json)
