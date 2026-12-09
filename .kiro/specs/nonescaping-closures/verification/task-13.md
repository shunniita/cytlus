# Task 13: 公開用文書と掲載例の実行

Task 13の文書と抽出試験を作成し、掲載した5例を検証した。正式承認は保留。開始HEADは`004e5e1b9a6974db4153c6d40f927bb76da7019c`、開始時はclean。Task 14の標準14群と機能全体の検証は含めない。

## 対象版と受入条件

要件2.1、3.1、3.2、4.3を対象とする。要件先頭の実例をそのまま公開文書へ掲載し、作成時のコピーから29を得ること、同期転送先で同じ捕捉値を使って繰り返し呼べること、持ち出す例を位置付きで拒否してCを出さないことを確認する。

設計には節番号がない。「構造とファイル」「型と名前解決」「捕捉と本体の解析」「作成と呼び出しのC表現」「要件と検証」「エラー処理と実装の検証」を照合した。本文から実際のコードブロックを抽出し、生成Cから期待値を作らずCytlusの意味で終了値を定める。

要件・設計・tasksのUTF-8本文をLFへ正規化し、完了チェックを未完了へ戻してSHA-256を求めた。すべて`spec.json`の仮承認SHAと一致した。`target/nc13-evidence/spec-hashes.json`に期待値と実測値を保存した。承認記録とtasks.mdは変更していない。

## 変更と要件の対応

`docs/LANGUAGE_SPEC.md`の関数節に「呼び出し中に使う無名関数」を追加した。本体で読む外側の値だけを作成時にコピーすること、捕捉値は更新できないこと、受け手はその呼び出し中に何度でも呼べることを説明した。署名の引数・戻り型、捕捉可能な型、保存やコピーの制限、外部C境界も記載した。

モジュール節にあった「関数を値として扱う構文は未提供」という文は今回の実装と食い違うため、通常関数名の値化とC関数ポインタの相互変換が未提供であることへ修正し、無名関数の節へリンクした。この作業範囲で見つかった公開文書と実装の食い違いはこの1点で、修正済み。

| 要件 | 掲載例と確認 |
|---|---|
| 2.1、4.3 | `snapshot`は要件先頭のコードと一致。捕捉したしきい値3で5と7が真となり、countが2を返す。元のlimitは9なので10×2+9=29。 |
| 3.1 | `forward`でrelayからtwiceへ転送。作成時のbase=3を両方の呼び出しが使い、4+3と5+3から15。元のbaseへの9の代入は影響しない。 |
| 3.2、4.3 | `return`で戻り型と返却リテラル、`store`で配列へ入れる束縛を拒否。CLI exit 1、位置付きの全診断、stdout空を照合。 |
| 外部C境界の補足 | `external`のextern署名を拒否。pub fn、export本体、通常関数名との違いは本文に記載。 |

拒否診断の文面と位置は実際のCLI出力で取得し、本文と試験に反映した。返却例は1行14列と2行12列の2診断、配列保存は3行18列、外部C署名は1行35列の各1診断。診断数・文面・位置が変わると試験が失敗する。最初の外部C例で使った関数名がC予約語と重なったため、`attach_predicate`に直して外部C境界だけを示す例にした。初回出力は`probe-*.stdout`と`probe-*.stderr`へ残した。

## 抽出試験と実測

`tests/nonescaping_closures/docs.py`は既存の`controls.py`から`flags`と明示判定の`require`を再利用する。全5ブロックの識別子と未識別ブロックの有無、拒否例の本文にある診断文と位置も確認する。Pythonの最適化で消えるassertは使わない。起動済みPythonの版は`sys.executable`で取得する。

受理2例はhosted/freestandingのCLIからCを生成し、GCC/ClangのC99・O2でそれぞれobject化・リンク・実行する。`-pedantic-errors -Werror=incompatible-pointer-types -Werror=implicit-function-declaration`を使い、freestandingのobject化には`-ffreestanding -fno-builtin`を加える。観測用のhost.cはtrap handlerだけを提供し、終了値や生成Cを書き換えない。拒否3例は両プロファイルのCLIで検査する。

環境はWindows、GCC 16.2.0、Clang 23.1.3、Python 3.14.9、cccc 1.8.0。PATHに`C:/msys64/ucrt64/bin;C:/msys64/clang64/bin`を追加した。初回はClangがPATHになく、版の取得で失敗した。これは`docs-normal/results.json`の`passed: false`に記録し、PATHを設定して再実行した。

作業ディレクトリは`C:/build/Documents/GitFiles/newlang_to_C/target/wt-nonescaping-closures`。`cargo build --locked --offline --message-format=json`はexit 0。Cargoが返した実体`target/debug/cytlusc.exe`のSHA-256は`416c6aece8e39cc8a83aa164c3353e4a0ad054540d68d2db8c41dc400fc096ff`。

最終提出版のコマンドは次のとおり。両方ともexit 0で、各37コマンド、CLI 10条件、生成Cの8実行を確認した。

```powershell
python tests/nonescaping_closures/docs.py --compiler target/debug/cytlusc.exe --output target/nc13-evidence/final-normal
python -O tests/nonescaping_closures/docs.py --compiler target/debug/cytlusc.exe --output target/nc13-evidence/final-optimized
```

実際に解決した実行ファイルの絶対パス・SHA、実argv、cwd、exitとstdout/stderrは各ディレクトリの`results.json`に記録した。各プロセスの生ログも同じディレクトリに保存した。外側の実行は`validation-records-v2.json`、ビルドは`setup-records.json`と`build.stdout`・`build.stderr`が正本。入力と生成物のSHAも保存し、検査中の入力変更を拒否する。

## 誤った掲載例の負対照

公開文書のscratchコピーだけで`let mut limit = 3;`を`let mut limit = 10;`へ変更した。本文の期待値29と試験のoracleは変更しなかった。両判定が偽なので、実行値は9となる。

- `wrong-v2-normal`と`wrong-v2-optimized`は、実行値9と期待値29の不一致でexit 1。`results.json`は`passed: false`。抽出やCコンパイルの失敗ではなく、実行結果で検出した。
- scratchを公開文書と同じバイト列へ復元すると、`restored-normal`と`restored-optimized`は各10 CLI条件・8実行でexit 0。
- 最後に公開文書そのものを通常実行と`-O`で検査し、前述の`final-*`が両方成功。公開文書とコンパイラのソースは負対照で変更していない。

最初のscratch作成は改行の二重変換によって抽出時に拒否されたため、oracleの負対照として数えていない。`wrong-normal`にその結果を残した。上記v2ではバイト列の置換だけを使い、実行値の不一致まで確認した。

## 差分・複雑度・残る範囲

`git diff --check`はexit 0。`src`、Cargo設定、build.rs、spec.json、tasks.mdの開始HEADとの差分なしもexit 0で確認した。掲載例は要件先頭のブロックと一致し、`requirement-example.json`にそのSHAを保存した。

新設のdocs.pyは開始時に存在しないため変更前の測定値はない。cccc 1.8.0の`--no-cache`によるJSONとtableはともにexit 0、1ファイル・7関数・解析エラー0。ファイル合計は認知的41・循環的32、最大関数`check`は認知的26・循環的15。`cccc-{json,table}.stdout`が正本。文書とCytlusブロックはccccの測定対象外であり、実際の抽出・CLI・厳密Cコンパイル・実行で確認した。

コンパイラの動作変更ではないため実装前REDはN/A。文書例を守る試験として、誤った例での失敗と復元後の成功を別途確認した。C23・O0を含む機能全体の行列は先行Task 12の証拠、標準14群・fmt・Clippyと最終互換比較は親担当のTask 14へ渡す。本タスクだけで機能全体の完了やFEATURE_GOとはしない。Linux実機での実行と公開先への投稿は行っていない。

提出対象3ファイルのSHA-256、開始HEAD、本文・試験の実行証拠との照合結果は`target/nc13-evidence/submission-manifest.json`に固定する。

## 独立レビューと完了確認

提出した3ファイル、本文の5例、通常実行とPython最適化時の負対照を独立レビューし、APPROVEDを得た。本文が説明する捕捉の時点、同期転送、保存の制限、外部C境界は仮承認済みの設計と一致する。

親の別ビルドでも、本文から抽出したコードを両プロファイルでコンパイルした。掲載例「作成時の値を使う」は要件冒頭のコードと一致した。freestanding向けの生成CをWebAssemblyへコンパイルして実行すると、外部インポートは0件で、作成時の値を使う例は29、同期転送の例は15を返した。最終文書に対して5つのコードブロックのSHA-256を照合した。実測は `../closure-declaration-controls-2sgo_75m/public-examples-3161xbwo/` に保存した。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: 公開用の利用文書の5例で、受理・拒否・終了値が説明と一致した。
- EVIDENCE: 提出3ファイルのハッシュ確認、各モードでCLI 10条件とC実行8件、期待値を誤らせた負対照、release CLIでの独立測定、ccccと差分確認。
- GAPS: 標準14群と機能全体の検証はタスク14で記録する。
- NOTES: 正式承認は保留。
