# Task 1.1 構文・型・束縛・呼び出しの検査を加える（生成は未接続）の完了検証

- STATUS: VERIFIED
- CLAIM: `TypeSyntax::Reference`・`Expression::ReferenceArgument`と、型の`&T`・`&mut T`・`&&T`、式の前置の`&`・`&mut`の解析を加えた（二項の`&`と論理の`&&`は従来どおり）。`FunctionSignature.params`を`ParameterType`（型と渡し方）にし、書けない位置・参照の参照・外部Cとの境界を診断する。参照の仮引数は型`T`の束縛（`BindingOrigin::ReferenceParameter`）で、`check_place_update`を代入と`&mut`の実引数で共有する。呼び出しの渡し方・場所・権限・型、排他性（要件4.1〜4.5）、完全式の中の別名（要件4.6）を新規の`src/semantic/references.rs`で検査し、`ValidatedProgram`に`parameter_passing_at`・`reference_parameter_use_at`・`reference_argument_at`を加えた。codegenは未接続で、参照を含む入力を受理するとcodegenが`unreachable`で止まる（1.2で接続する）。
- EVIDENCE: RED 17件中16件が失敗（exit 101、`target/ref-task11/red.log`）。`cargo test` 1,269件成功（新規21件）、fmt・clippy exit 0、`tests/snapshot/run_snapshot.ps1` 120件成功（参照を含まない入力の生成Cは不変）。担当agentが`cytlusc`で、動的な添字と定数の添字の重なりの拒否、定数の添字の別の要素の受理、要件4.6の`x + upd(&mut x)`の拒否、兄弟の値の実引数`f(&mut a, a[0])`の受理、呼び出しの外の`&`の拒否、既存の`6 & 3`と`true && false`の受理を確かめた。cccc: `type_call` 17/15→26/19（Codexの報告）。診断の文言は`target/ref-task11/diagnostics.log`。
- REVIEW: Gemini（`review-mw8brka0-0855000e`）のコードレビューは、誤った診断や既存の入力の変化はなしとした。保守性の指摘1件（`ReferencePlacePath::overlaps`の`_ => true`）を受け、動的な添字の組み合わせだけを`true`にし、同じ段でfieldと添字が並ぶ組み合わせを`unreachable!`にした（同じrootの同じ段は型が同じため）。修正後も`cargo test` 1,269件成功。
- NOTES（担当agent）: 実装はCodex（`--fresh --write`）。
