# str-operations の固定比較

`compat.py` は内部リンケージ変更後の `after.json.gz` を SHA256 で固定し、埋め込まれた1,196ファイル（入力1,191と依存ファイル）を復元する。2環境は hosted / freestanding を指す。Windows と WSL Ubuntu は別々に全2,382観測を実行する。

終了値、診断の全バイト（位置・件数・順序を含む）、生成C、319件のヘッダーを比較する。基準を更新する機能は設けない。比較結果は `--scratch` の `observations.json`（バイト値はhex）と `summary.json` に保存する。

## 事前に固定する段階

| `--through` | 変更を許す入力とprofile | 残りの期待 |
|---|---|---|
| `1.2` | なし | 全2,382件を完全一致 |
| `2.2` | `tests/char_type/compat/docs/blocks/STD/007.cyt` の hosted / freestanding | 残り2,380件を完全一致 |
| `2.4` | `2.2` と同じ2件。走査による追加は0件 | 残り2,380件を完全一致 |

基準全件の診断を確認すると、`str` の `Ord` 拒否はこの2件だけである。既存の for-each 拒否は `tests/iterator_for/compat/generic_source.cyt` の両profileで、入力は `Box<i32>` である。設計 Testing Strategy 1 にある `range_foreach.rs` の文字列拒否は Rust 内部試験であり、このCLI基準には含まれない。基準の1,196ファイルには `strview` の綴りもない。これらは基準の範囲の記述であり、新機能全体の試験を代替しない。

`STD/007.cyt` は「先」と「後」の min を未使用の selected に束縛して終了値0を返す。新規受理の生成Cは main、return 0、selected、汎用関数の生成を独立に検査し、C11でビルドして終了値0・空の標準出力/標準エラーを確認する。さらに元入力の return を `if selected == first { return 0; } return 1;` に置き換えた派生プローブをコンパイル・実行し、実際に「先」が選ばれたことを生成名に依存せず確認する。期待は生成Cから作らない。2.2以降の受理時の検証であり、1.2では既存のOrd拒否を保持する。

```powershell
python3 tests/str_operations/compat.py <saved-compiler> --through 1.2 --scratch $env:USERPROFILE/AI-Temp/work/<unique>/windows
python3 tests/str_operations/compat.py --self-test --scratch $env:USERPROFILE/AI-Temp/work/<unique>/self-test
```

実行は常に直列。`--cc` は新規受理Cの検証用（既定 gcc）。self-test は全正常観測の受理、各観測の欠落、終了値変更、stdout/stderr/headerの1バイト変更（空なら1バイト追加）を確認する。ヘッダー不在と空ヘッダーも区別する。

## v0.3 の負の添字の固定比較（Task 7.1）

`index_compat.py` は統一後専用の厳密な比較器で、既存の比較器・固定物・許容差を変更しない。
統一前の基準は `owned-string` 6.3 の開始版
`b1d721e8fefbae78195165200935401c54b7f73f` で、試験手順の追加を含む記録は
`668c724` に引き継がれた。製品コードと固定入力は同じである。
以前の str-operations 6.4 までの記録もそのまま残す。

所有文字列6.3の保存済み証拠は、記録の基点から Windows は `q63/cmp/`、
WSL Ubuntu は `q63/wsl-cmp/` にある。
各 OS の全観測は同一バイトで、下記の SHA-256 を比較器内にも固定する。
保存物がなければ、下記の開始版から再現する。変更後の実測で基準を更新する機能は持たない。

| `<群>.observations.json` | 観測数 | SHA-256 |
|---|---:|---|
| `frozen` | 2,382 | `1ee43e8d1e3abc96039b1e8374d4a4bba6f5c1ed5f2982c8ae37175b17a969cc` |
| `allocator` | 11,208 | `cf9dbd46585139b5d043b8c497afda9f7e27142187a991a6b118caa3e7ff2d99` |
| `owned` | 988 | `cdfa03a940f79a721eccc86ae59e873bf4a785401eee9562819301221303642d` |

固定入力・依存・従来の期待値を含む3つのアーカイブも読み込み前に照合する。

| 固定物 | SHA-256 |
|---|---|
| `tests/c_internal_linkage/compat/after.json.gz` | `b79831b797c478938c3eb132f3c8f286a4cf254e778cbde21176df1cdfdc6981` |
| `tests/allocator/compat/start.json.gz` | `735a040ac39f6c3d7c3705922dfe0b5a33e5a329cb562b23944bc1058ec1b4f3` |
| `tests/owned_string/start.json.gz` | `8bfd95b19b38120a52f2eb8be21d044e6c9b58dcdc81c29973612ac97f004160` |

### 統一後に要求する差

`allocator` 群の `embedded/b8737da87c674c93/main.cyt` の hosted / freestanding
だけが変わる。固定入力の5行目 `t[-1]` に対し、終了値1、空の標準出力、
ヘッダーなし（空ヘッダーも不可）と、次の診断全文を要求する。最後は改行2つ。
文言は承認済みの設計、行・列・ソース行・下線は固定入力から独立に定めた。
旧 C・旧ヘッダーを残した観測は失敗する。

```text
error: string index `-1` cannot be negative
 --> embedded/b8737da87c674c93/main.cyt:5:33
  |
5 |         if mode == 1 { return t[-1]; }
  |                                 ^^

```

残り14,576観測は終了値・stdout・stderr・headerを全バイト比較する。
入力パスをそのまま CLI 引数にし、復元先 `stage` を作業ディレクトリにする既存の
`ByteRunner` を使うため、診断には上記の相対パスが現れる。
JSON のバイト値は既存の小文字 hex、ヘッダーなしは `null`。欠落したフィールドや
重複 JSON キー、群や観測の欠落・追加も拒否する。

### 開始版からの再現

Windows では MSYS2 の `C:/msys64/ucrt64/bin` と `C:/msys64/clang64/bin` を PATH の
先頭に置く。以下は現行 checkout を変えず、一意な未作成フォルダーを使う例。
`git worktree add` には対象コミットを取得済みのローカルリポジトリが必要。

```powershell
$case = "$env:USERPROFILE/AI-Temp/work/index-compat-$(Get-Date -Format yyyyMMddTHHmmssfff)"
git worktree add --detach "$case/before-source" b1d721e8fefbae78195165200935401c54b7f73f
cargo build --locked --manifest-path "$case/before-source/Cargo.toml" --bin cytlusc --target-dir "$case/before-target"
python3 -B "$case/before-source/tests/owned_string/compat.py" "$case/before-target/debug/cytlusc.exe" --through 6.2 --scratch "$case/before-windows"
python3 -B tests/str_operations/index_compat.py --before "$case/before-windows" --self-test --scratch "$case/self-test"
```

WSL Ubuntu でも同じ開始版の入力から Linux 用コンパイラをビルドし、同じ比較を行う。
`CASE` は上の `$case` を `/mnt/c/...` に変換したパスとする。Windows の生成物は実行しない。

```bash
cargo build --locked --manifest-path "$CASE/before-source/Cargo.toml" --bin cytlusc --target-dir "$CASE/before-target-linux"
python3 -B "$CASE/before-source/tests/owned_string/compat.py" "$CASE/before-target-linux/debug/cytlusc" --through 6.2 --scratch "$CASE/before-linux"
python3 -B tests/str_operations/index_compat.py --before "$CASE/before-linux" --self-test --scratch "$CASE/self-test-linux"
```

7.1ではコンパイラを変えず、両OSで従来比較の `--through 6.2` を使う。
7.2以降は、変更後のコンパイラを同じ入力の復元・実行器で測定して新比較器に渡す。
各コマンドは直列に実行する。`--jobs` は同一比較群の CLI 子プロセス数（既定8）。

```powershell
$compiler = (Resolve-Path "target/debug/cytlusc.exe").Path
python3 -B tests/str_operations/index_compat.py --before "$case/before-windows" --compiler "$compiler" --scratch "$case/after-windows"
$savedObservations = "$case/after-windows"
python3 -B tests/str_operations/index_compat.py --before "$case/before-windows" --observations "$savedObservations" --scratch "$case/checked-saved"
```

WSLでも同じ引数を Linux のパスに置き換える。`--compiler` と `--observations` と
`--self-test` はいずれか1つを指定する。`--scratch` は未作成のパスが必須。
比較器は全差分、観測数、入力・基準のハッシュを `summary.json` に残す。
`--compiler` のときはコンパイラのハッシュと3群の全観測も保存する。`--observations` には既存の
`owned_string/compat.py` の結果も指定できるが、統一前の出力は指定2件で必ず失敗する。

自己試験は14,578件の正常記録と、各記録の欠落、終了値と各バイト列の改変、
ヘッダーなしと空ヘッダーの取り違えを検査する。全体比較でも各群の対象外変更、
欠落・追加と、変更対象2件それぞれの診断改変・旧出力の残存を個別に拒否する。
`-O` は従来の実行器の assertion を無効化するため拒否する。
