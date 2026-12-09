# c-buffers-and-strings の検証記録

## 作業開始時の基準（タスク 1）

開始コミットは `687dc10ec9856f153e940055ddcc3c49d54f6adf`（`spec/c-buffers-and-strings`）。2026-12-08 に、追跡対象に差分のない Windows x64 の作業ツリーで測定した。`requirements.md`、`design.md`、`tasks.md` の SHA-256 は `spec.json` の仮承認記録と一致した。[開始時の HEAD](../../../target/test-logs/c-buffers-and-strings/task-1/head/stdout)、[作業ツリーの状態](../../../target/test-logs/c-buffers-and-strings/task-1/status/stdout)

### ビルドと処理系

`cargo build --locked --offline --message-format=json-render-diagnostics` を新規の `target/cbs-task1-build` で実行し、終了コード 0 を確認してから CLI のプローブを実行した。Cargo と rustc は 1.100.1、PowerShell は 7.6.9。`cytlusc.exe` の SHA-256 は `9b1bbb22cd06b914d2c3ef0a2102a7436032daa5f12a2fcf3610bb4e6321cab3`。[ビルドのコマンドと終了コード](../../../target/test-logs/c-buffers-and-strings/task-1/build/command.json)、[生ログ](../../../target/test-logs/c-buffers-and-strings/task-1/build/)、[CLI のパスとハッシュ](../../../target/test-logs/c-buffers-and-strings/task-1/compiler.json)、[PATH とビルド先](../../../target/test-logs/c-buffers-and-strings/task-1/environment.json)

| 環境 | gcc | clang | MSVC x64 |
|---|---|---|---|
| Windows x64 | 16.2.0 (MSYS2 UCRT Rev7) | 23.1.6 (MSYS2 UCRT) | 19.44.35230.0 (toolset 14.44.35207) |
| WSL Ubuntu x64 | 14.3.0 (Ubuntu 14.3.0-14ubuntu1) | 18.1.8 (Ubuntu 20ubuntu8) | 対象外 |

Windows の処理系の版取得コマンドはすべて終了 0。[gcc](../../../target/test-logs/c-buffers-and-strings/task-1/gcc-version/)、[clang](../../../target/test-logs/c-buffers-and-strings/task-1/clang-version/)、[MSVC](../../../target/test-logs/c-buffers-and-strings/task-1/msvc-version/)

WSLでは開始版のbundleを `~/src/cbs-task1-T8wgu4/source` にクローンし、ext4上で同じSHAを検証した。前後の `git status --porcelain=v1 --untracked-files=all` は空だった。gcc-14とclang-18へのリンクを、検証用ディレクトリだけに置いた。Cargoとrustcは1.100.1、PowerShellは7.7.0。`cargo build --locked --offline --message-format=json-render-diagnostics` は終了0。`cytlusc` のSHA-256は `78cff008e87f07ee542d2a21221154e2a1eede23b5540e7f831bc2e509bb2ef2`。[WSLのコマンド・処理系の版・終了コード](../../../target/test-logs/c-buffers-and-strings/task-1/wsl-baseline-jJ6Zmu/)

### 既存の C 連携の合格条件

Windows で `pwsh -NoProfile -File tests/c_interop/run_acceptance.ps1 -Compiler gcc,clang,msvc -Std c11 -Opt O0` が終了 0。各構成で必須 6 件がすべて成功し、5 件が保留だった。`buffer_checksum` と `buffer_fill_letters` は各構成で C 生成時に終了 1 となり、`PENDING ... waiting=c-buffers-and-strings` と表示された。3 構成の合計は必須成功 18 件、保留 15 件、失敗・判定不能・退役 0 件。`tasks.md` の「保留」は、個別行では `PENDING`、集計欄では `保留` と出る。[ランナーの生ログ](../../../target/test-logs/c-buffers-and-strings/task-1/acceptance/stdout)、[終了コード](../../../target/test-logs/c-buffers-and-strings/task-1/acceptance/command.json)、[構成別の判定と生ログ](../../../target/test-logs/c-buffers-and-strings/task-1/acceptance/lanes/)

WSLで `pwsh -NoProfile -File tests/c_interop/run_acceptance.ps1 -Compiler gcc,clang -Std c11 -Opt O0` が終了0。各構成で必須6件が成功し、5件が保留だった。`buffer_checksum` と `buffer_fill_letters` は両構成で `PENDING ... waiting=c-buffers-and-strings` と表示された。2構成の合計は必須成功12件、保留10件、失敗・判定不能・退役0件。[ランナーの生ログ](../../../target/test-logs/c-buffers-and-strings/task-1/wsl-baseline-jJ6Zmu/acceptance/stdout)、[終了コード](../../../target/test-logs/c-buffers-and-strings/task-1/wsl-baseline-jJ6Zmu/acceptance/exit)、[構成別の生ログ](../../../target/test-logs/c-buffers-and-strings/task-1/wsl-baseline-jJ6Zmu/acceptance/lanes.tar)

### snapshot と生成 C の SHA-256

`pwsh -NoProfile -File tests/snapshot/run_snapshot.ps1` は終了 0。期待 C 130 ファイルに対応する E2E の全 130 入力で成功し、失敗とスキップは 0 件。開始版の CLI でも全入力を hosted と `--freestanding` で個別にコンパイルした。260 観測はいずれも終了 0、stderr は空で、hosted の 130 件は snapshot ランナーと同じ正規化で期待値に一致した。[snapshot の生ログ](../../../target/test-logs/c-buffers-and-strings/task-1/snapshot/)、[生成 C、入力、期待値のハッシュ一覧](../../../target/test-logs/c-buffers-and-strings/task-1/manifest.json)

ハッシュはそれぞれのファイルと生成時の stdout の生バイト列から計算した。タスク 7.2 では同じ入力とプロファイルで生成した出力の SHA-256 を比較する。各観測の argv、終了コード、stdout、stderr はハッシュ一覧のパスからたどれる。[生成ログ](../../../target/test-logs/c-buffers-and-strings/task-1/generated/)、[採取スクリプト](../../../target/test-logs/c-buffers-and-strings/task-1/baseline.py)

### 開始時の拒否診断

下記の入力はすべて終了 1 で、stdout は空だった。位置の行と列は 1 始まり。[入力](../../../target/test-logs/c-buffers-and-strings/task-1/diagnostic-inputs/)、[診断と終了コード](../../../target/test-logs/c-buffers-and-strings/task-1/diagnostics/)

| 入力 | 診断 | 位置 |
|---|---|---|
| 外部 C 関数の `&[u8]` | `slice parameters cannot be used at the external C boundary` | `1:37` |
| 外部 C 関数の `&mut [u8]` | 同上 | `1:37` |
| 注釈付きの `[c_char; 2]` | `` C integer type `c_char` can only be used at the C boundary and in local variables; convert with `as` `` | `3:16`、`3:30`、`3:34` |
| `b'A'` | `` unknown character `\'` `` | `2:19`、`2:21` |

`design.md:493` では、期待する配列型のない分岐が必ず注釈なしの診断に到達すると記述している。実際には `type_array_literal` が `c_char` の要素ごとの診断を追加して早期に戻る。注釈なしの `let _buf = [ch, ch];` で終了 1、要素位置 `3:17` と `3:21` に同じ C 整数型の診断が出ることを確認した。[設計](design.md)、[実装](../../../src/semantic/typing.rs#L5729)、[CLI の実測](../../../target/test-logs/c-buffers-and-strings/task-1/diagnostics/c-char-array-without-annotation/stderr)

### Rust ファイルの複雑度

`cccc` 1.8.0 で、設計の File Structure Plan に列挙された既存 Rust 28 ファイルを `--no-cache --table` と `--no-cache`（JSON）で計測した。どちらも終了 0。関数 3,451 件、解析エラー 0 件、認知的複雑度の合計 4,714、循環的複雑度の合計 7,692。設定ファイル・閾値・キャッシュを使わず、既定の除外設定を使用した。新規予定の Rust 3 ファイルは開始時点で存在しないため未計測。[対象ファイルとフラグ](../../../target/test-logs/c-buffers-and-strings/task-1/cccc-table/command.json)、[関数別の表](../../../target/test-logs/c-buffers-and-strings/task-1/cccc-table/stdout)、[集計 JSON](../../../target/test-logs/c-buffers-and-strings/task-1/cccc-json/stdout)、[設定ファイル探索結果](../../../target/test-logs/c-buffers-and-strings/task-1/cccc-config-files.json)

### WSLでの再試行履歴

サンドボックス内の `wsl.exe -d Ubuntu --exec /bin/true` と `wsl.exe --list --quiet` は `Wsl/E_ACCESSDENIED` で終了した。サンドボックス外で起動した最初の試行は、LinuxのGitがWindows作業ツリーのGit管理パスを読めず、bundleの照合で終了128だった。作業ディレクトリをWSLの独立したディレクトリに移して再実行したところ、前述のとおり成功した。[起動時のログ](../../../target/test-logs/c-buffers-and-strings/task-1/wsl/)、[bundle照合の失敗ログ](../../../target/test-logs/c-buffers-and-strings/task-1/wsl-baseline-y8tcIN/bundle-head/stderr)、[再試行に使ったスクリプト](../../../target/test-logs/c-buffers-and-strings/task-1/run-wsl-baseline.sh)

独立クローン用に `git bundle create <start.bundle> HEAD` と `git bundle verify <start.bundle>` を実行した。両方とも終了 0 で、bundle の `HEAD` は開始コミットと一致した。[bundle](../../../target/test-logs/c-buffers-and-strings/task-1/start.bundle)、[固定 SHA とファイルハッシュ](../../../target/test-logs/c-buffers-and-strings/task-1/bundle.json)、[検証ログ](../../../target/test-logs/c-buffers-and-strings/task-1/bundle-verify/)

### タスク1の独立レビュー

レビュアーはWindowsとWSLの生ログ、承認版のハッシュ、生成Cのハッシュ、診断と `cccc` の結果を確認し、タスク1を `APPROVED` と判定した。重い検証は保存済みの結果を再利用した。

## タスク2.1 `c_char` の配列とスライス

開始版のCLIは通常・汎用の両入力をC整数型の位置の診断で拒否した。実装後は同じ入力からCを生成し、gccとclangのC11および `-Werror` で4件ともコンパイル終了0。指定のCLIとC整数型テスト47件、`cargo test --locked --offline` の全3,066件、`cargo fmt --all -- --check` が成功した。独立レビューは `APPROVED` だった。[REDのコマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-2.1/red-inputs/)、[検証のコマンドと終了コード](../../../target/test-logs/c-buffers-and-strings/task-2.1/)

型位置の許可判定は、通常・汎用の両経路で同じ `TypePosition::allows_c_int(kind)` を呼ぶ。設計に記した `allows_c_char_element()` との組み合わせをこのメソッドに集約した。既存の4ソースファイルでは `cccc` 1.8.0の認知的複雑度が918から922、循環的複雑度が1,627から1,633になった。テスト2ファイルを含む6ファイルの解析エラーは0件。[同じ設定での前後比較](../../../target/test-logs/c-buffers-and-strings/task-2.1/)

最初の実装ビルドでWindowsの開始時CLIの実体を上書きした。開始時のCLIハッシュ、入力、生成Cと診断の生ログは採取時のまま保存している。タスク7.2で比較するのは保存済みの出力である。以後の実装ビルドは `target/cbs-implementation` を使う。

## タスク2.2 仮引数の属性

変更前のCLIは、外部C関数の仮引数に書いた `#[length_of(data)]` を終了1で拒否した。変更後のパーサーテスト152件で、属性と対象名の位置、未知・個数不正・重複の診断、後続の仮引数と宣言の解析を確認した。不正な属性に続く同名属性は、実CLIで個数不正と重複の順に診断した。[変更前のログ](../../../target/test-logs/c-buffers-and-strings/task-2.2/red.stderr)、[重複の診断](../../../target/test-logs/c-buffers-and-strings/task-2.2/duplicate.stderr)

公開・move・repr(C)・未知の属性を仮引数名の直前に書いた場合の期待値を、設計どおり仮引数専用の診断と属性全体の位置にそろえた。宣言の位置など、仮引数以外の属性は既存の検査で確認した。最終の `cargo test --locked --offline --no-fail-fast` は全3,070件が成功し、終了0。`cargo fmt --all -- --check` も終了0、独立レビューは `APPROVED` だった。[全件のログと終了コード](../../../target/test-logs/c-buffers-and-strings/task-2.2/)

`cccc` 1.8.0の `--no-cache` で変更6ファイルを同じ設定で測定した。認知的複雑度は806から828、循環的複雑度は1,192から1,212。解析エラーは前後とも0件だった。[変更前](../../../target/test-logs/c-buffers-and-strings/task-2.2/cccc-before-six.json)、[変更後](../../../target/test-logs/c-buffers-and-strings/task-2.2/cccc-after-six.json)

## タスク2.3 バイトリテラル

変更前のCLIはバイト表記を終了1で拒否し、対応する数値表記は終了0だった。変更後は字句20テストとCLI統合5テストが終了0。印字可能なASCII 93種と6エスケープを確かめ、式・定数・パターン・範囲でバイト表記と数値表記の生成Cが両プロファイルで一致した。`cargo test --locked --offline --no-fail-fast` は全3,074件が成功し、終了0。`cargo fmt --all -- --check` も終了0、独立レビューは `APPROVED` だった。[コマンド・終了コード・出力](../../../target/test-logs/c-buffers-and-strings/task-2.3/)

整数値を保存する型は、検査したバイトから既存の整数リテラルを作るため `ParsedIntegerLiteral::from_byte` を持つ。この生成口を置いた `src/numeric.rs` を変更対象に含めた。`cccc` 1.8.0の `--no-cache` で変更4ファイルを測定し、認知的複雑度は145から175、循環的複雑度は284から332、解析エラーは前後とも0件だった。[変更前](../../../target/test-logs/c-buffers-and-strings/task-2.3/cccc-before.json)、[変更後](../../../target/test-logs/c-buffers-and-strings/task-2.3/cccc-after.json)

## タスク3.1 外部C宣言のスライス・長さ・文字列

変更前のCLIは通常・汎用の両経路でスライスと `str` の仮引数宣言をそれぞれ終了1で拒否した。変更後の意味解析のテスト3件で、20種類の長さ型、2つのスライスとC側の宣言順、型や位置が異なる同名宣言の拒否、結び付けの各誤りでの診断の文言・位置・件数を確認した。[変更前と意味解析のログ](../../../target/test-logs/c-buffers-and-strings/task-3.1/)

外部C関数の `str` 仮引数を拒否する旧期待値を更新し、戻り値の拒否は維持した。関連5群113件と最終の `cargo test --locked --offline --no-fail-fast` 全3,077件が成功し、終了0。`cargo fmt --all -- --check` も終了0、独立レビューは `APPROVED` だった。新しい外部C宣言の検証は意味解析の入口で打ち切り、そのC出力はタスク5.2で検証する。[全件のコマンドと終了コード](../../../target/test-logs/c-buffers-and-strings/task-3.1/cargo-test-final.command.json)

無名関数の意味モデルも、親と同じC側の仮引数表を受け取る。`cccc` 1.8.0の `--no-cache` で既存13ファイルを比較し、認知的複雑度は2,154から2,183、循環的複雑度は3,623から3,647。新規1ファイルを含め、解析エラーは0件だった。[変更前](../../../target/test-logs/c-buffers-and-strings/task-3.1/cccc-before-final.json)、[変更後](../../../target/test-logs/c-buffers-and-strings/task-3.1/cccc-all-final.json)

## タスク3.2 外部C呼び出しの意味解析

通常・汎用の両経路で、既存の8形式のスライス引数と共有での再借用を受理した。長さの明示、可変の借用を含む重なり、完全式内の重なるアクセス、`&mut frame` と `&frame[i]` の重なり、外部C境界で許可されない型を、期待した診断で拒否した。このタスクでは検証を追加した。`cargo test --locked --offline --no-fail-fast` は全3,079件成功で終了0、整形確認も終了0、独立レビューは `APPROVED` だった。変更したテストファイルの `cccc` 1.8.0の解析エラーは0件だった。[コマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-3.2/)

## タスク4.1 `str` のバイト列の借用の型付け

変更前のCLIで通常の `&s.bytes`、一時値、可変借用の診断を採取した。変更後は、許可しない参照・添字・値利用、範囲の誤り、可変借用との重なりを期待した診断で拒否した。通常の構造体フィールド `bytes` の診断は変更前のCLIと比較し、通常・汎用の両経路で維持した。許可する借用を評価の計画と常時の検証に通す確認は4.2、生成Cの確認は5.1で行う。[CLIとテストのログ](../../../target/test-logs/c-buffers-and-strings/task-4.1/)

設計にある `const S: str` の例は、既存のコンパイラが具体整数型と `bool` のみを定数型として受理するため、宣言時点で拒否される。定数型の診断を維持し、文字列リテラルと関数の戻り値からの借用で4.8の案内を確認した。

最終の対象テスト8件と全件テスト3,082件が成功した。`cargo clippy --locked --offline --lib -- -D warnings`、`cargo fmt --all -- --check`、`git diff --check` も終了0だった。最終差分の独立レビューは `APPROVED` だった。変更したRust 4ファイルの認知的複雑度は996から1,042、循環的複雑度は1,698から1,739、`cccc` 1.8.0の解析エラーは0件だった。[検証ログ](../../../target/test-logs/c-buffers-and-strings/task-4.1/)

## タスク4.2 バイト列の借用の評価計画

変更前のCLIは、全体と部分範囲の両方で参照経路の照合に失敗して終了101だった。変更後は、ローカル変数・仮引数・フィールド・配列とスライスの要素からの借用を、通常関数・汎用関数・メソッド・外部C関数への引数として意味解析した。後置 `?`、値の `if`、`let ... in` を含む例も、標準の評価計画の検証を通過した。部分範囲の計画では基底の `str` を値として1回退避する。生成Cは5.1で検証する。

対象テスト2件、全件テスト3,084件、整形と差分の検査が終了0だった。独立レビューは `APPROVED` だった。変更したRust 4ファイルの認知的複雑度は1,628から1,633、循環的複雑度は2,609から2,619、`cccc` 1.8.0の解析エラーは0件だった。[コマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-4.2/)

## タスク4.3 外部C実引数の検査と評価順

変更前のテストでは、長さを検査する先頭のスライス実引数の退避がなく終了101だった。変更後は、長さの型に変換検査が必要なスライスと識別子・リテラルで渡す `str` の検査を記録し、副作用を持つ引数との並びに応じて期待どおりに退避した。通常関数の `str`、外部C関数へ渡す `i64` の長さは検査を記録しない。後置 `?`、汎用関数の実体、無名関数、別モジュールにある同名の外部宣言も確認した。生成Cへの反映は5.2・5.3で行う。

設計の表は、実装では型付け済みの呼び出しから評価計画の直前に本体ごとに構築し、式の位置をキーに引く。これにより型付けの候補と診断が確定してから、正規化した呼び出し先に対して検査を記録できる。スライスを持たない `str` の外部宣言では、設計どおり長さの配置表を持たない。

最終の対象テスト3件、全件テスト3,086件、整形と差分の検査が終了0だった。独立レビューは `APPROVED` だった。変更したRust 9ファイルの認知的複雑度は2,472から2,489、循環的複雑度は4,164から4,197、`cccc` 1.8.0の解析エラーは0件だった。[コマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-4.3/)

## タスク5.1 バイト列の借用のC生成

変更前のCLIは添字付きの全体借用と部分範囲の生成時に終了101だった。変更後は、全体借用を保持する本体がある場合にだけスライス型の定義後に補助関数を出した。添字の関数呼び出しと境界検査が、通常の借用と後置 `?` を含む借用で各1回だった。GCCのC11で全体・部分範囲・後置 `?` を含む部分範囲を実行し、読み取るバイトと添字の呼び出し回数を照合した。範囲外では停止処理の出力と終了42を確認した。

対象テスト4件、全件テスト3,089件、整形と差分の検査が終了0だった。独立レビューは `APPROVED` だった。変更したRust 7ファイルの認知的複雑度は1,576から1,579、循環的複雑度は2,754から2,769、`cccc` 1.8.0の解析エラーは0件だった。[コマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-5.1/)

## タスク5.2 外部Cの宣言と中継関数

変更前のCLIは合格条件のバッファ2件で、ポインターと長さの位置にスライス記述子を置くプロトタイプを出した。変更後は宣言順のCプロトタイプと、使われる外部関数1件につき1つの中継関数を生成した。別モジュールで宣言した同名関数の呼び出し、長さだけが `size_t` の場合のヘッダー、NULLを返し得る不透明型の戻り値の `Option` 変換を確認した。中継関数の仮引数が外部関数名を隠す場合は、登録した別名を中継関数内で使う。

Windowsのgcc・clangの16レーンとMSVC C11 O0の1レーンで、必須136件が成功し、残り51件は保留だった。バッファ2件は各レーンで必須として成功した。合格条件ランナーの自己テストと文書照合、snapshot 130件、対象テスト3件、全件テスト3,092件が終了0だった。独立レビューは `APPROVED` だった。Rustは既存5ファイルの認知的複雑度1,667・循環的複雑度2,921に対し、新設ファイルを含む6ファイルで1,694・2,977、`cccc` 1.8.0の解析エラーは0件だった。[コマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-5.2/)

## タスク5.3 実引数の長さとNULの検査

変更前は検査を包む生成Cがなく、NULを含む文字列でも後続引数とC関数が実行された。変更後は、長さの型とスライス型の組ごとに補助関数を出し、文字列やスライスの値を引数の位置で1回検査した。関数の戻り値のフィールド、後置 `?`、部分範囲を使うコンマ式も確認した。`i64` の長さには補助関数を出さず、freestandingの生成Cに `strlen` や `memchr` の呼び出しは現れなかった。

GCC C11で、NULを含む文字列と128要素を `i8` の長さへ渡すケースが停止した。停止前の引数の印と停止処理の印、終了42を確認した。後続引数と外部C関数の印はなく、127要素はCに渡って成功した。対象テスト16件、全件テスト3,094件、snapshot 130件、WindowsのGCC・Clang・MSVC C11 O0の必須24件が成功した。保留は9件だった。Clippy、整形、差分の検査が終了0で、独立レビューは `APPROVED` だった。変更したRust 10ファイルの認知的複雑度は1,777から1,786、循環的複雑度は3,094から3,129、`cccc` 1.8.0の解析エラーは0件だった。[コマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-5.3/)

## タスク6.1 スライスの専用実行テスト

GCC C11 O0で2プログラムをhosted・freestandingで実行し、4件すべてが成功した。生成CをCの宣言ヘッダーと照合して別翻訳単位でコンパイルした。全8形式のスライスと共有での再借用、長さの位置と4種類の型、2つのスライス、可変スライスへの書き込みを確認した。長さ0ではC側で有効な基底からの既知位置と一致することを確かめ、内部の位置と末尾直後の位置をそれぞれ検証した。

C側の読み取りの比較値を1だけ変えると、両プロファイルで対象のケースだけ失敗してランナーは終了1だった。元のバイトを復元し、SHA-256の一致と4件の再成功を確認した。独立レビューは `APPROVED` だった。C・ヘッダー3ファイルの `cccc` 1.8.0は7関数、解析エラー0だった。[コマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-6.1/)

## タスク6.2 文字列と `c_char` の専用実行テスト

リテラル・空文字・フィールド・配列要素の `str` をCへ渡し、C側で文字列の長さと内容を照合した。全体・部分範囲のバイト列借用、C側が変更した `c_char` の部分バッファと要素、周辺要素の保持、0〜127の値を `u8`・`i8` と往復する変換を確認した。最初の試行で変数名の `unsigned` と `signed` が既存のC予約語の診断を受けたため、テスト内の変数名を改めた。

GCC C11 O0で4プログラムをhosted・freestandingで実行し、最終の8件すべてが成功した。独立レビューは `APPROVED` だった。変更したC・ヘッダー2ファイルの認知的複雑度は17、循環的複雑度は34、`cccc` 1.8.0は11関数、解析エラー0だった。[コマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-6.2/)

## タスク6.3 停止・評価順序・組み合わせ

GCC C11 O0で13プログラムを両プロファイルで実行し、26件すべてが成功した。停止5種はhostedの終了3とfreestandingの終了42で、前の引数の印から停止までの標準出力が期待どおりだった。長さ127は外部Cへ渡り、128は実引数の検査で停止した。先頭・中央・末尾のNUL、範囲外の借用、後置 `?` を含む呼び出しも照合した。WindowsではC側で `SIGABRT` を捕え、Cランタイムの異常停止を終了3として記録した。

通常と後置 `?` を含むバイト列の借用で、添字関数の実行回数と生成Cの境界検査回数を確認した。外部宣言を統合した中継関数を `defer`・無名関数・汎用関数・別モジュールから使い、不透明型の `Option` で成功とNULLを区別した。初回の長さ2例は配列の末尾カンマを除いて再実行した。独立レビューは `APPROVED` だった。C・ヘッダー2ファイルの `cccc` 1.8.0は20関数、認知的複雑度27、循環的複雑度56、解析エラー0だった。[コマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-6.3/)

## タスク6.4 専用実行テストのマトリクス

13プログラムを両プロファイルで実行した。GCC・Clang × C99・C11・C17・C23 × O0・O2の16レーンはWindowsとWSL Ubuntuの各416件、MSVC C11 O0はWindowsの26件がすべて成功した。WSLではext4上の独立したチェックアウトに候補のランナー2本を置き、Windows側のSHA-256と照合した。WindowsとWSLの自己テストはそれぞれ終了0で、停止コード・出力・照合回数・コンパイラ診断・タイムアウト・集計の判定を確認した。

独立レビューは `APPROVED` だった。別のレビュアーによる6.2と6.3の抜き取り確認も通過した。変更したPowerShell 2ファイルは `cccc` 1.8.0の対象が0件で、複雑度は未計測だった。[Windowsのコマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-6.4/) [WSLのコマンド・ハッシュ・実行ログ](../../../target/test-logs/c-buffers-and-strings/task-6.4/wsl-3yiUq6/)

## タスク6.5 標準検証とCI

標準検証の順序と件数の契約を27段に更新し、WindowsとWSL Ubuntuで契約テストを実行して終了0を確認した。標準検証から追加した段を選んで実際に実行した。GCC・Clang C11の4レーンでは両環境で104件、WindowsのMSVC C11 O0は26件が成功した。WSLのMSVC段は非Windowsの理由を出して終了した。

CIの構文を読み込み、Ubuntuの全レーン、WindowsのMSVC段、自己テスト、失敗ログの保存先が対応していることを確認した。GitHub上の実行結果はPRで確認する。独立レビューは `APPROVED` だった。PowerShell、YAML、Markdownは `cccc` の対象外だった。[Windowsのコマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-6.5/) [WSLのコマンドと出力](../../../target/test-logs/c-buffers-and-strings/task-6.5/wsl-9kS7eT/)

## タスク7.1 言語仕様と実行例

外部Cへのスライス・長さ・文字列の型対応と契約、バイト列の借用、バイトリテラル、`c_char` の使える位置を言語仕様に記載した。独立レビューの指摘を受け、`c_char` を含む配列の `for ... in` の制限をC整数型と反復の両方の節に追記した。

最終版で `tests/run_docs.py` の文書チェッカー19件と個別の `tests/*/docs.py` 13本が終了0だった。仕様から抽出した使用例と実行テストのソースが一致することを確認した。同じ例はWindowsで34件、WSL Ubuntuで32件が成功した。Windowsの例の実行後は全シナリオの一覧を元のSHA-256に復元した。独立レビューは `APPROVED` だった。[文書チェッカー・Windowsの実行ログ](../../../target/test-logs/c-buffers-and-strings/task-7.1/) [WSLの実行ログ](../../../target/test-logs/c-buffers-and-strings/task-7.1/wsl-Gpad9D/)

## タスク7.2 機能全体の検証

候補は `c81c36bc` と `tests/c_buffers_and_strings/cases/strings.cyt` の追加2ケース。文字列の末尾と空文字列を基底とする長さ0の範囲を渡し、C側でポインターが有効な基底と期待位置の和に一致することを確認した。WindowsとWSLで追加ケースのSHA-256が `003d30bf3be99c74b59c642e555362af7de0d98e451a8794f759fe3daa94e677` に一致した。[Windowsの入力](../../../target/test-logs/c-buffers-and-strings/task-7.2/windows-input-hash.json)、[WSLの入力](../../../target/test-logs/c-buffers-and-strings/task-7.2/wsl-BIZL4N/input-hash/stdout)

### 標準検証

- Windowsでは `pwsh -NoProfile -File tests/run_compact.ps1` を単独で実行した。初回は27段中26段が成功した。既存のMSVC E2E 1件で長さ265文字のオブジェクト出力パスを使い、MSVCが `C1083` を出したため全体コマンドは終了1だった。短いパスから同じ作業ツリーとビルド先を使ってその段の全130件を単独で再実行し、失敗とスキップは0件、終了0だった。2回のログで全27段の成功を確認した。追加した専用段はGCC・Clangで112件、MSVCで28件が成功した。合格条件の2つのバッファのシナリオは、GCC・ClangのC11 O0/O2とMSVC C11 O0で計10件が必須として成功した。[全体ログ](../../../target/test-logs/20261208T145157318Z-210dd2d1856443baaede258aecabd228/)、[全体のコマンドと終了コード](../../../target/test-logs/c-buffers-and-strings/task-7.2/windows-compact.command.json)、[MSVC E2Eの再実行ログ](../../../target/test-logs/c-buffers-and-strings/task-7.2/windows-msvc-e2e-short.stdout)、[再実行のコマンドと終了コード](../../../target/test-logs/c-buffers-and-strings/task-7.2/windows-msvc-e2e-short.command.json)、[ケース別の再実行ログ](../../../target/test-logs/e2e/msvc-c11-O0-20261208T151728288Z-52724/)

- WSL Ubuntuではext4上の独立したクローンで同じ標準検証を単独で実行し、終了0だった。GCC 14.3.0、Clang 18.1.8、PowerShell 7.7.0を使い、実行対象の20段がすべて成功した。MSVC 7段は非Windows環境の理由を出して未実行だった。専用段は112件、C連携では2つのバッファのシナリオがGCC・ClangのC11 O0/O2で計8件、必須として成功した。[標準検証のログと終了コード](../../../target/test-logs/c-buffers-and-strings/task-7.2/wsl-BIZL4N/compact/)、[段別ログのアーカイブ](../../../target/test-logs/c-buffers-and-strings/task-7.2/wsl-BIZL4N/compact.tar)、[必須シナリオの結果](../../../target/test-logs/c-buffers-and-strings/task-7.2/wsl-BIZL4N/buffers-required/stdout)

### 既存プログラムの出力と複雑度

開始版 `687dc10e` の保存済み出力と照合した。期待スナップショット130件とE2E 130入力の両プロファイル260観測で、生成Cのハッシュとstdout・stderrの生バイト列および終了コードが一致した。比較スクリプトは終了0だった。[開始版との比較結果](../../../target/test-logs/c-buffers-and-strings/task-7.2/comparison.json)、[コマンドと終了コード](../../../target/test-logs/c-buffers-and-strings/task-7.2/baseline-comparison.command.json)

`cccc` 1.8.0の `--no-cache --table` で同じ設定とパスを使い、開始時からあるRust 36ファイルを比較した。関数数は3,782から3,871、認知的複雑度は5,183から5,348、循環的複雑度は8,382から8,603だった。新規3ファイルを含む終了時の39ファイルでは3,932関数、認知的複雑度5,411、循環的複雑度8,719だった。全計測が終了0で、解析エラーは0件だった。[計測コマンドと終了コード](../../../target/test-logs/c-buffers-and-strings/task-7.2/cccc-replay/commands.json)、[各ファイルの結果](../../../target/test-logs/c-buffers-and-strings/task-7.2/cccc-replay/)

### 要件と設計の照合

要件1〜7の58基準をタスクと照合した。実装の入口から値の検査、外部宣言と中継関数、呼び出し先のCまで確認した。既存Cライブラリと手書きヘッダーに差分はない。承認版 `d0313599` に対し、要件・設計・タスク本文と仮承認記録の一致を確認した。設計と実装の差は各タスクの記録に記載した。[要件とタスクの対応](../../../target/test-logs/c-buffers-and-strings/task-7.2/integration-audit.json)、[仮承認版のハッシュ照合](../../../target/test-logs/c-buffers-and-strings/task-7.2/approval-basis.json)

タスク7.2の独立レビューは `APPROVED` だった。
