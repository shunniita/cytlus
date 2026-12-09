# MSVC での生成 C の検証

Cytlus の生成 C の実行検証は gcc と clang だけで行っており、MSVC（Visual Studio の C コンパイラ）でだけ起きる不具合を見落としていた。実例として、MSVC が `-2147483648` を正の値として扱い、`i64` から `i32` への変換が範囲内の値でも必ず停止する不具合（PR #122）は、手作業で MSVC に通すまで見つからなかった。MSVC を gcc・clang と並ぶ e2e の検証対象に加え、手元の標準検証と CI の両方で回す。

## Project Description (Input)
**誰が困っているか:** Cytlus の生成 C を Windows の MSVC でビルドする利用者と、生成 C の移植性を保証したいコンパイラ開発者。

**現状:** 生成 C の実行検証（e2e・snapshot・arith・float など）は gcc と clang だけで行っている。MSVC の規格からの逸脱で起きる不具合は、gcc・clang の検証では見えない。PR #122 の修正後も、MSVC の警告レベル3で未使用ローカル変数（C4101）と縮小変換（C4244）の警告が e2e の4ケースに残っている。

**何を変えるか:** MSVC を gcc・clang と並ぶ e2e の検証対象に加え、標準検証（`tests/run_compact.ps1`）と CI に組み込む。MSVC の警告は、未使用ローカル変数（C4101）を除いて0件を求める。

## 対象範囲

- **対象:** e2e の全ケースを MSVC でコンパイル・実行し、期待する終了値と照合すること。MSVC の警告レベル3で生成 C が警告を出さないこと。標準検証と CI での実行。
- **対象外:** e2e 以外のテスト群（arith・order・float・hosted-entry・snapshot など）の MSVC 実行。これらは別の spec で扱う。MSVC 固有の拡張機能の利用、32bit（x86）や ARM64 の MSVC。
- **前提:** PR #122（負の定数の綴り）が main に入っていること。e2e の既存ケースと期待値（先頭行の `// expect:`）の形式はそのまま使う。

## Requirements

### Requirement 1: e2e を MSVC でコンパイル・実行する
**Objective:** コンパイラ開発者として、e2e の全ケースを MSVC でも実行したい。gcc・clang では見えない MSVC 固有の不具合を検出するためである。

#### Acceptance Criteria
1. When MSVC 向けの e2e を実行したとき, the e2e runner shall 先頭行に期待値を持つ全ケースについて、生成 C（と同名の補助 C ファイルがあればそれも）を MSVC の C11 モードでコンパイルし、実行結果を期待値と照合する。
2. When ケースの期待値が数値のとき, the e2e runner shall プログラムの終了値がその数値と一致した場合だけ合格とする。
3. When ケースの期待値が停止（`trap`）のとき, the e2e runner shall プログラムが0以外の終了値で終わった場合だけ合格とする。
4. If 生成 C のコンパイル・リンクに失敗したとき, then the e2e runner shall そのケースを失敗として数え、MSVC の出力を記録する。
5. When 全ケースを実行し終えたとき, the e2e runner shall gcc・clang と同じ形式で合計・合格・失敗・未検証の件数を報告し、1件でも失敗または未検証があれば0以外で終了する。

### Requirement 2: MSVC の警告を0件に保つ
**Objective:** 生成 C を MSVC でビルドする利用者として、警告をエラー扱いにしてもビルドが通ってほしい。

#### Acceptance Criteria
1. When MSVC で e2e のケースをコンパイルしたとき, the e2e runner shall 警告レベル3の警告（未使用ローカル変数の C4101 を除く）を1件でも出したケースを失敗とする。
2. The Cytlus compiler shall e2e の全ケースについて、MSVC の警告レベル3で C4101 以外の警告を出さない C を生成する。C4101 は意味を変えず、gcc・clang の e2e でも未使用変数を検査していないため対象外とする。
3. When 生成 C の警告を解消するとき, the Cytlus compiler shall gcc・clang での既存の e2e・snapshot の結果（終了値）を変えない。

### Requirement 3: 標準検証と CI で回す
**Objective:** コンパイラ開発者として、MSVC の e2e を毎回の検証で自動的に回したい。MSVC 固有の退行を変更のたびに検出するためである。

#### Acceptance Criteria
1. Where MSVC が使える Windows 環境で標準検証を実行したとき, the 標準検証 shall gcc・clang の e2e と並んで MSVC の e2e を1段として実行し、その結果を他の段と同じ形式で要約する。
2. If 標準検証を実行した環境に MSVC がないとき, then the 標準検証 shall MSVC の段を未実行として明示し、合格とは数えない。
3. When pull request の CI が走ったとき, the CI shall Windows の実行環境で MSVC の e2e を実行し、失敗または警告があればそのチェックを失敗とする。
4. When MSVC の e2e が失敗したとき, the 標準検証と CI shall 失敗したケース名と原因（コンパイル失敗・警告・終了値の不一致）を出力に示す。
