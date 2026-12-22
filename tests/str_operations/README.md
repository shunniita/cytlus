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
