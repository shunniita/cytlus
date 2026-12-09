# 技術的GOの案内文同期

2026-11-17 JST。開始版は`7d01ed0`。Task 8のWindows再検証で完了した内容が案内文へ未反映だったため、roadmap、product、tech、README、言語仕様書、enum/match利用ガイドを同期した。`spec.json.phase`も既存の完了featureと同じ`validated`へ揃えた。正式human承認・merge・releaseの状態は変更していない。

## 確認した証拠

- `verification/task-8.md`のWindows再検証と、`target/tagged-unions/task-8-windows/`の実ログを読んだ。`steps.tsv`のSHA-256は記録された`7de1e8eeb455fb018e7e50d0f9644ba3cff948f42f577bfcd8be22b9336c75ba`と一致した。
- 標準14段の完全ログ末尾は全段成功、専用matrixは32構成・1,408観測成功、元Windows証拠との比較は203 artifact・40観測一致だった。今回再実行した結果とは区別する。
- `git diff a2d503a HEAD -- src tests Cargo.toml Cargo.lock`は空だった。完了記録の追加で検証対象のcompiler・test入力は変わっていない。
- 案内文変更後に`C:/msys64/ucrt64/bin/python.exe tests/tagged_unions/docs.py`を実行し、exit 0。受理4例・拒否9例、29 commandが成功した。ログは`target/test-logs/tagged-unions/docs-20261116T152722501906Z-bb861cbaab4742779abc113e82938524/`。
- `git diff --check`は成功。リンク先と技術的GO・正式承認の区別を直接確認した。

## 文章の確認

`writing`と`natural-japanese`の手順を参照した。日本語lintは既存Pythonに`sudachipy`がなく、作業先のcacheを使った`uv run --offline`でも依存を解決できなかったため未実施。共有環境に依存を追加せず、手動チェックリストで変更段落を確認した。

変更した日本語段落は、roadmap冒頭2段落、feature一覧の見出しと説明、言語仕様書と利用ガイドの状態説明、productのPhase 5一覧。各項目の主語・対象版・実測値・保留範囲はTask 8に対応し、曖昧な指示語や根拠のない追加情報はない。言語仕様書のmove型に残っていた検証保留の2項目も、move-typesの`implementation-validation.md`と`spec.json`のローカルGOに合わせた。過去の不成功記録と承認ハッシュで固定した仕様本文は保持した。
