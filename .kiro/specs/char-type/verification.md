# char-type 検証記録

## 7.3 開始版との生成物の比較

- 日時: 2026-12-20
- 対象: `spec/char-type` の `72b9e55`（Windows、MSYS2 の gcc・clang を PATH の先頭に置いた Git Bash）。比較に使ったコンパイラは `target/debug/cytlusc.exe`（SHA-256 の先頭 `f3f14eaf1126f488`）。
- 基準: 開始版 `79a00d5` のコンパイラで保存した 1,174 入力 × hosted・freestanding の 2,348 件（`tests/char_type/compat/inventory.json.gz`）。
- コマンド: `python3 -X utf8 -B tests/char_type/compat.py . target/debug/cytlusc.exe <新しい出力先>`
- 結果: 終了コード 0、`PASS char-type compatibility: 2348 observations (1174 inputs), 0 differences`。
- 意味:
  - 生成 C（標準出力のハッシュ）と終了コードは、全件で開始版と一致した（要件 8.1）。
  - 診断の差分は、タスク1で事前に固定した意図した差分だけだった。`match` の対象の型の一覧に `char` が加わる診断（`docs/TAGGED_UNIONS.md` の例 003 と `tagged_unions/unit_bare`）と、名前に `char` を使う確認用の入力の拒否・後続の診断（`char_name_*`、完全一致で固定）である。
  - std の互換性の入力（root の `fn n()`・`fn value()`・`fn char_from_u32()`）と io の互換性の入力（root の `fn value()`・`fn dest()`・`fn leaf_char()`）でも、関数の C 名は開始版と同じだった。
- 各タスクの完了時にも同じ比較を行い、すべて差分なしだった。
