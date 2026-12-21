# C内部リンケージの検証記録

2026-12-22。対象は `4ed094dd89bb355a052e0ce9ac4de39b5fae0ce7`。比較元は `9808ecda9398fa4ee8b8e779b60c7bfd2c310658`。以下のコマンドはリポジトリ直下から実行する。設計とタスクは仮承認。統合と正式承認は別途判断する。

## 比較結果

`tests/c_internal_linkage/compat/inventory.json.gz` 内の1,191入力を hosted と freestanding で比較した。全2,382件で参照出力と一致した。保持集合が変わったのは303件。診断が変わった3件は次のとおり。

| 入力 | 構成 | 変更 |
| --- | --- | --- |
| collision_all.cyt | freestanding | CHAR_BIT の衝突が消えて受理 |
| collision_partial.cyt | freestanding | CHAR_BIT と offsetof の衝突が消えて受理 |
| collision_partial.cyt | hosted | offsetof の衝突だけが消え、CHAR_BIT の衝突で拒否 |

追加17入力の両構成で、先頭コメントと関数の有無・診断を照合した。26件を受理、8件を拒否し、期待との不一致は0件。たとえば roots は api と leaf を残して dead と再帰群を除き、callback は引数として渡す handler を残す。公開関数がない empty では定義を出さず、empty_error では型の誤りを報告した。

## 実行環境と再現手順

Windows x64 は rustc 1.100.1、GCC 16.2.0、Clang 23.1.6。WSL2 Ubuntu 26.04.1 x86_64 は rustc 1.100.1、GCC 14.3.0、Clang 18.1.8、PowerShell 7.7.0。Windows は UCRT64 の bin を、Ubuntu は /usr/lib/llvm-18/bin を PATH の先頭に置く。OSごとに別の checkout で直列に実行する。

```powershell
cargo build --locked
python3 -B tests/c_internal_linkage/compat.py --self-test
python3 -B tests/c_internal_linkage/compat.py target/debug/cytlusc.exe
pwsh -NoProfile -File tests/c_internal_linkage/run_link.ps1
pwsh -NoProfile -File tests/run_compact.ps1
python3 -B tests/run_docs.py
```

互換比較と自己試験は Windows で再実行し、いずれも終了0。追加例は保存済みの `python3 -B target/test-logs/cil-task6/check_inputs.py` で照合した（終了0）。標準検証は同じ版の完走ログを使用した。Windows は32段、Ubuntu は対象24段が成功し、各段と全体の終了コードは0。Ubuntu で MSVC の8段は対象外。Rust は Windows 3,507件、Ubuntu 3,508件、snapshot は各136件。Ubuntu の初回は io-input の構成結果が空で終了1、再実行で16件すべて成功。Ubuntu の作業用コピー削除後も各段の集計ログは残るが、個々の標準検証の詳細ログは残っていない。文書検査は両環境で20/20、終了0。Ubuntu の文書検査では最初に clang の探索、次に Git 情報の取得で失敗したため、上記 PATH を設定して対象版を clone した環境で完走させた。

タスク4のリンク試験39件に、freestanding で新たに受理する collision_partial の GCC・Clang 実行と、凍結した4例の Clang 実行・負例を追加した。両コンパイラで `-Wextra -Werror -Werror=unused-function -pedantic-errors` を指定した。同名共存は root と非 root の通常関数・pub fn、標準関数、callback の6種類を実行した。Windows と Ubuntu で各49件成功、終了0。生成したヘッダを取り込み、CHAR_BIT() が 7、offsetof(42) が 42 を返すことを確認した。Windows GCC の hosted の呼び出し側では stdint.h 経由で offsetof マクロが定義され、生成ヘッダの宣言と衝突した。呼び出し側も生成 C と同じ `-ffreestanding -fno-builtin` で検証した。異なる環境のヘッダを混在させた場合の互換性は保証しない。

16構成比較はタスク4の保存結果を全行照合した。Ubuntu では次のコマンドでパッチの環境変数を設定せずに比較できる。BaselineExe は比較元の Linux バイナリのパス。

```powershell
pwsh -NoProfile -File tests/e2e/compare_baseline.ps1 -BaselineExe target/wt-cil-baseline/target/debug/cytlusc -CurrentExe target/debug/cytlusc -LogDirectory target/test-logs/cil-compare16
```

| C規格 | GCC O0 | GCC O2 | Clang O0 | Clang O2 |
| --- | ---: | ---: | ---: | ---: |
| C99 | 136 | 136 | 136 | 136 |
| C11 | 136 | 136 | 136 | 136 |
| C17 | 136 | 136 | 136 | 136 |
| C23 | 136 | 136 | 136 | 136 |

各欄は終了コードと標準出力が一致した件数。全2,176件で標準出力は空。標準出力のある例はリンク試験で別に検証した。保存場所は `target/test-logs/cil-task4/` の compare16-wsl.json と両OSのリンクログ、`target/test-logs/cil-task6/` の各検証ログ（追加後のリンク試験は `link-win-review.log` と `link-wsl-review.log`）。

## レビュー後の再検証

標準検証後の変更は試験、比較用の記録、文書に限る。コンパイラの処理は変更していない。上記の標準検証の件数には後から追加した試験を含めていない。

- 取り込んだ module だけが公開関数を持つ場合にもヘッダを取得した。比較元のパッチ済みコンパイラで `python3 -B tests/c_internal_linkage/freeze_baseline.py target/wt-cil-baseline/target/debug/cytlusc.exe --output target/test-logs/cil-task6/refreeze` を実行した（終了0）。従来の一覧との差は5入力・9観測の baseline と reference のヘッダだけだった。
- ヘッダ319件を比較した。自己試験では受理例からヘッダを消す319件と拒否例に空ヘッダを混ぜる702件をすべて検出した。構造体へのポインターを返し関数ポインターを取る宣言は合成例で検証した。
- `cargo test --lib -- codegen::` は236件、`cargo test --test c_float_boundary` は12件成功。引数だけから必要になる型、宣言だけで使う浮動小数点型、残る補助関数の相対順序を確認した。`cargo fmt --check` と `cargo clippy --all-targets -- -D warnings` も終了0。

## 旧版との境界

旧仕様向けの比較は当時の記録として保持する。`tests/char_type/compat.py` は移行済みの float_values.cyt の入力ハッシュで、`tests/mutable_array_slices/runtime.py` は hosted の sensor-fixed の生成結果で失敗した。いずれも標準検証と CI の対象外。旧比較を成功件数には含めない。今回の比較は旧版の入力本文を保存した一覧を使う。

## 後続仕様の比較基準

```powershell
python3 -B tests/c_internal_linkage/freeze_after.py target/debug/cytlusc.exe --source-revision 4ed094dd89bb355a052e0ce9ac4de39b5fae0ce7
python3 -B tests/c_internal_linkage/freeze_after.py target/debug/cytlusc.exe --check --source-revision 4ed094dd89bb355a052e0ce9ac4de39b5fae0ce7
```

`compat/after.json.gz` は現在の CLI の終了コード・生成C・ヘッダ・診断を記録する。関数の属性と呼び出し辺は比較元で採取した事実を引き継ぐ。保持対象を再計算し、参照出力との照合後に保持フラグとシグネチャを更新する。同じバイナリで再取得し、メタデータを含む展開後の全内容が一致した。保存・再照合とも終了0。受理1,680件、拒否702件。保持判定より前に拒否された692件には呼び出し関係がない。

## 要件と確認箇所

| 要件 | 確認箇所 |
| --- | --- |
| 1.1–1.6 | compat.py の公開名・宣言・定義比較、run_link.ps1 の coexist、export、外部呼出し |
| 2.1–2.7 | roots、closure、callback、empty、empty_error、freestanding、demand、c_internal_linkage_entry.rs |
| 3.1–3.5 | compat.py の診断列・参照出力・ヘッダの比較と自己試験 |
| 3.6–3.8 | 16構成比較、run_link.ps1 の stop と新規受理例 |
| 4.1–4.3 | dep、demand、stop のリンクと実行 |
| 5.1–5.11 | LANGUAGE_SPEC.md の生成Cに含まれる宣言・内部リンケージへの移行・C連携の制約、両言語のREADMEと文書検査 |
| 6.1–6.5 | run_link.ps1、追加17入力の照合、固定した実行結果との比較 |
| 6.6–6.8 | 全2,382件の比較、E2E 16構成 |
| 6.9 | 両OSの標準検証・文書検査と本記録 |
| 6.10 | freeze_after.py と after.json.gz の再照合 |
