# io-print の調査と設計判断

## 概要

2026-12-16、公開版 `8a98cb2`。既存のモジュール解決、trait、単相化と OS ごとの出力を組み合わせるため、kiro-spec-design の詳細調査・設計統合・レビュー手順を適用した。索引の一覧にこの checkout がなかったため、以下は実ソースと CLI で確認した。

## 調査記録

### モジュールと型検査

- `src/modules.rs:760–783` は完全一致のローカルファイルを先に探し、不在のときだけ bytes を補う。読込エラーを不在に置き換えない。`src/lib.rs:85–102,175–188` ではプロファイルをロード時に渡していない。反復構文を再解析する `src/iterator_syntax.rs:85–95,186` にも同一の選択を伝える必要がある。
- `src/semantic/typing.rs:5461–5506` の修飾呼び出しは個数検査より先にモジュールを解決する。空行だけここで別の固定署名を選べる。`type_slice_argument` と `type_reference_argument` は別経路。スライスを型引数へ追加する必要はない。
- `src/semantic/traits.rs:989–1022` の実装対象に Str がない。`impl Print for str` を現行 CLI に渡すと `impl requires a concrete implementation type`。全 trait への解禁は不要。
- `src/lib.rs:152–167` と `src/reachability.rs:31–96` による選択後にだけ C の補助処理を決める。ルートの全関数や export を含む既存の到達性の定義を使う。

### 小さなコンパイル実験

検証用のローカル io.cyt と main.cyt を作り、`target/debug/cytlusc.exe main.cyt` で型検査と C 生成を確認した。CLI の SHA-256 は `c2e69dce87d86ba98942ad2a8e284978713708baaf8a97f9050dbf3103257cf3`。出力処理は成功を返す代役で、実際の I/O は未検証。

| 入力 | 結果と判断 |
|---|---|
| `x: &T` を `Print::<T>::write(x, ...)` に渡す | 終了1。既存の明示的な再借用 `&x` を使う |
| `print_ref::<Item>` の実装から `print::<i32>` 経由で `print_ref::<i32>` に戻る | 終了1。異なる型引数による汎用関数の再入を診断。制限は維持する |
| `impl io.Print for Item` から `io.Print::<i32>::write(&x.n, s)` へ直接委譲 | 終了0。`#[move]` の Item を `io.print_ref(&x)` で続けて2回使用し、`io.print(42)` も同時に受理 |

## 方式の比較と決定

- 表示、末尾の改行、出力先を別々の責務にする。型ごとの実装を通常の trait に集約する。一般のオーバーロードや可変長引数は追加しない。新しい Rust 依存、外部ランタイム、利用者の C ファイルはいずれも不要。
- [RFC 3629 §4](https://www.rfc-editor.org/rfc/rfc3629#section-4) の許容範囲を使う。NUL 終端関数やロケール依存の変換では、埋め込み NUL と不正な接頭部分の扱いを満たせない。
- [fflush](https://man7.org/linux/man-pages/man3/fflush.3.html) は失敗し得る。トラップ直前に初めて書き出すと既に返した成功を訂正できないため、出力操作の完了時に確認する。[pipe](https://man7.org/linux/man-pages/man7/pipe.7.html) の SIGPIPE と EPIPE の違いを子プロセスで検証する。
- Windows の [テキストモード](https://learn.microsoft.com/en-us/cpp/c-runtime-library/reference/setmode?view=msvc-170) は LF を変換する。元の記述子の設定変更を避け、[複製](https://learn.microsoft.com/en-us/cpp/c-runtime-library/reference/dup-dup2?view=msvc-170)した記述子だけをバイナリにする。[低水準の書き込み](https://learn.microsoft.com/en-us/cpp/c-runtime-library/reference/write?view=msvc-170) の返却長と失敗を確認する。[GetStdHandle](https://learn.microsoft.com/en-us/windows/console/getstdhandle) だけを使う方式は C 側で差し替えたストリームと宛先がずれる可能性がある。

## リスクと再検証

Windows の複製記述子のモード独立性、短い書き込み、C 側との混在は UCRT の実機試験で確認する。仕様資料だけで実測済みとは扱わない。C の呼び出し側が使用中のストリームを同時に閉じたり付け替えたりする状況は想定しない。出力単位の書き出しと記述子複製のコストは、整数連続出力と長い文字列で分けて計測する。速度のために成功条件を変更しない。
