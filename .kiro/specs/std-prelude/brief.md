# 同梱stdの自動読み込み

## 決定（2026-12-03、shunniita）

- すべての `.cyt` ファイルで、`import std;` を書かなくても同梱 `std` を `std.` で参照できるようにする。
- `std` をモジュール名として予約する。rootと同じディレクトリに `std.cyt` があればエラーにし、名前が予約済みであることを示す。現行の「完全一致するローカル `std.cyt` を同梱版の代わりに選ぶ」規則は廃止する。
- 明示的な `import std;` は受理し、何もしない。既存のコードと文書はそのまま動く。
- `Some(1)` のように `std.` を省いて書く形は対象外。型推論と合わせて別に検討する。

## 理由

`bytes.find` の戻り値は `std.Option` だが、呼び出し側が `import std;` を書かないと `match` で取り出せない（2026-12-03 に現行版で確認、`unknown module std`）。自動読み込みでこのつまずきを消す。ローカル `std.cyt` の差し替えを残すと、置いた人が気づかないまま全ファイルの Option・Result と `?`・`checked_*` の前提が変わるため、名前ごと予約する。

## 影響を確かめる仕様

ローカル `std.cyt` の選択規則に触れている仕様と文書: [standard-option-result](../standard-option-result/requirements.md)、`checked_*` 各仕様、[postfix-propagation](../postfix-propagation/requirements.md)、[module-imports](../module-imports/requirements.md)、`docs/LANGUAGE_SPEC.md`。未使用の同梱関数をCに出力しない規則（std-core-functions）は維持する。
