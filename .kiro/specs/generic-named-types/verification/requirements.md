# 型引数付きstruct/enumの要件審査

2026-11-17 JST。対象は`requirements.md`の8要件・42受入基準。`kiro-spec-requirements`のEARS形式とreview gateを適用した。現行審査版のSHA-256は`3239b07e12273c63d51c79c0e54fb0a36c37a6538a5138b7c496d6db2a075578`。初回審査と6.4の限定再審査を以下に分ける。

## 独立nativeレビュー

担当はfresh contextの`/root/generic_requirements_review`。開始HEADは`4b3695ac15538a4fbe8ba7521a056e530f9fbfc9`で、`target/generic-named-types/requirements-draft.md`を読み取り専用で審査した。判定はGO、必須修正なし。審査版のSHA-256は`06a0f05c94b010820dba6737ea28e9d814e7bae3b66b19383a5fdfb4867e6ba5`。同じbytesを`requirements.md`へコピーし、hash一致を確認した。

宣言、明示型引数、型同一性、module別の名前解決、未使用templateの検査、型展開の停止、Unit・参照保存・move配列・private型漏出・C ABI流入を確認した。具体化したcopy/move型と既存の所有・参照・defer・評価順序も要件に対応している。

途中でroot templateの保持を疑う意見があったが、例示された非root moduleからrootをimportする入力はmodule-imports要件1.6で禁止されており、担当自身が撤回した。現要件4.5と7.1で必要な具体型の保持と標準C出力を保証できると判定した。未具体化templateそのものをC出力する解釈は採用しない。

親と担当が数値ID・EARSをそれぞれ集計し、42基準すべて適合した。直接確認した既存境界は`src/reachability.rs`のroot保持、`src/semantic.rs`の公開型検査とC境界、関連仕様。コード調査は[discovery.md](../discovery.md)の索引制約に従い実ソースを優先した。

## 判定の範囲

要件の静的審査が通過した。実装テストとccccは実行しておらず、実装適合性・feature GO・正式human承認は未判定。設計へ進む許可だけを[委任](../workflow-delegation.md)に基づいて対象hashへ記録する。

日本語lintは`sudachipy`不在で使用できないため、変更の意味と文章を直接確認した。Geminiの補足読解レビューはAGYの`gemini-4-argon-medium`へ同じ要件とbriefを指定して依頼したが、job `review-mwjfgfbj-8fd8a2c8`は`Your AI credits balance is too low to continue`、`RESOURCE_EXHAUSTED`で終了した。レビュー結果はなく、追加意見が得られたとは扱わない。要件のSHA-256は起動前後で同じで、再試行やモデルの置換は行わない。必須のnative技術レビューは通過済みである。

## 設計調査後の6.4限定再審査

設計調査で、同じtemplateへ異なる型引数で戻っても、phantom引数を介して有限の具体化へ収束する例が見つかった。[research.md](../research.md)の反例を受け、拒否条件を「型引数が変化し続け、必要な具体型の集合が有限に定まらない場合」へ明確化した。有限の入れ子と、phantom型引数を介した有限の収束を、この理由で拒否しない。要件6.3の値包含循環は引き続き拒否する。

初回reviewerの再起動とfresh reviewerの作成は、hostの`agent thread limit reached`で実行できなかった。保持されていた別担当`/root/generic_design_integration`を同じ調査文脈で再開し、元の要件との差分が6.4だけであること、2.4・5.1・6.3との整合、8要件・42基準を読み取り確認した。判定はGO。現行draftのSHA-256を親も照合してから本文へコピーした。

この限定確認はfreshな全面再レビューではない。担当は反例を見つけた設計調査のcontextを再利用し、要件本文の編集と実装は行っていない。初回のfresh全面GOと今回の限定確認を、実装の証明や正式human承認へ読み替えない。設計審査では有限収束・無限展開・値包含循環の対を重点的に確認する。
