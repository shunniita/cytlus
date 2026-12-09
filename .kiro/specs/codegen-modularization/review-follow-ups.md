# 外部レビューの対応記録

## Context

`be8c882..dc9f1ad`の外部レビューで挙がった指摘を、即時修正、後続作業、不採用に分類する。codegen-modularizationのGO判定は維持する。本記録は、検証済み仕様の範囲を越える意味論変更や追加refactorを無断で混ぜないための追跡先である。

## 今回修正する項目

- `src/codegen.rs`の`integer_bits`と`integer_is_signed`から不要な`pub(super)`を除く。Rustでは子moduleからancestorのprivate itemへアクセスできるため、追加visibilityは不要である。
- testだけが使う`ArithmeticPlan`、`CastPlan`、`CheckedOp`のimportを`src/codegen/tests.rs`へ移す。
- `design.md`、`tasks.md`、`validation.md`のvisibility説明を実装とRustのprivacy規則に合わせて訂正する。
- requirements 1.5と2.2–2.6のtraceabilityを、性質を実際に所有する`src/lib.rs::compile`および親のexpression loweringへ向け直す。

## 後続作業として残す項目

### 整数定数式のemission key

- **課題**: `negated_integer_literal_span`とsemantic側の`innermost_numeric_literal`が別々に木を走査しており、両者の一致が暗黙の不変条件になっている。
- **候補**: `LiteralTable`のinteger emissionを式全体のspanでも参照できる形にし、codegen側の木走査を除く。
- **着手条件**: 単項マイナス、整数literal、shiftのいずれかのsemantic設計を変更する前に、core-type-checking-and-inferenceとの所有境界をrequirements/designで承認する。
- **完了条件**: 重複走査を除き、semanticとcodegenのkey不一致を検出する境界testを追加する。

### 定数マイナス連鎖の中間値

- **課題**: 現状は`-(-(-9223372036854775808))`相当の最終値が範囲内なら受理する一方、`-(-9223372036854775808)`相当の最終値が範囲外なら拒否する。連鎖の中間値を独立に範囲検査するかが仕様に明記されていない。
- **着手条件**: 既存の受理・拒否を変更する前に、core-type-checking-and-inferenceとchecked-integer-arithmeticの継ぎ目をrequirementsで承認する。
- **完了条件**: 最終値だけを判定するのか中間値も判定するのかを明文化し、受理側と拒否側の境界testを固定する。

## 対応済みの後続作業

### コード生成テストから算術ハーネスを分離

2026-11-24。整数演算の期待値を求める処理と、境界値ごとの結果を調べるCプログラムの生成処理を[算術ハーネス](../../../src/codegen/tests/arith_harness.rs)に移した。既存のテスト名で個別に実行できるよう、`codegen::tests::emit_arith_harness` を含む8件の入口を [tests.rs](../../../src/codegen/tests.rs) に残した。

分割前の `77c47c3` と比較し、ライブラリテスト954件の完全名と、生成Cの全4,156,199バイトが一致した。C11ではGCCとClangのそれぞれで最適化なしと `-O2` を試し、各構成で2,391件すべてが通った。

### 整数型metadataの集約

2026-11-24。型検査・C生成・`checked_*` の補助関数が、[IntWidth::bits()](../../../src/types.rs) からビット数を取得するようにした。各幅の値は8・16・32・64を直接期待するテストで固定している。

当初の候補には符号判定の統合もあった。型検査の `ResolvedType::is_signed_integer()` は非整数に `false` を返す。C生成の `integer_is_signed` は検査済みの整数を前提とし、非整数が届くと内部エラーにする。この違いを保つため、符号判定はそれぞれの層に残した。

変更前の `ffb4b8a` と、既存のE2E入力123件、整数演算の入力8件、境界外の診断24件をhosted・freestandingで比較した。計310通りで終了コード・標準出力・標準エラーが一致した。標準検証も14群すべて成功した。

## 今回は採用しない項目

### `cast_helper`の`trap: Option<&str>`を`&str`へ変える

直接変更は採用しない。拡大変換ではtrapを生成しないhelperが存在し、`None`は「trap不要」という実在する状態を表す。単純に`&str`へ変えると、偽の名称または未使用trapを渡す必要がある。callerとhelperの契約を再設計してこの状態自体を型で分ける場合だけ、別taskで検討する。

### `runtime.rs`を親へ戻す、または`RUNTIME_DEPENDENCIES`を単一文字列にする

採用しない。`runtime.rs`の分離はrequirements 4.4の明示要件である。dependency一覧の分解代入は、要素追加時にcompile errorを発生させて更新漏れを知らせるため、単一文字列化やruntime assertionへの置換は保証を弱める。

### `needs_trap`内の`range_checks`再計算を今回除く

採用しない。`range_checks`は副作用がなくvalueにも依存しないため、現状に不整合経路はない。性能または可読性上の実害が測定された場合に、cast API全体の整理と一緒に扱う。

### unsigned planで未使用のsigned minimum文字列を計算しないようにする

採用しない。該当文字列はunsigned helperの出力へ入らず挙動に影響しない。条件分岐を増やすだけの単独変更は避け、整数metadata集約を行う場合に合わせて再評価する。

### 過去commitのmessageを書き換える

採用しない。`da6c1dc`の挙動変更はcore-type-checking-and-inference側の検証記録に残っており、検証済み・積み上げ済みのhistoryを書き換える利益より追跡性への影響が大きい。
