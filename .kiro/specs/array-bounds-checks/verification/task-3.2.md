# Task 3.2 利用手順を文書化するの完了検証

- STATUS: VERIFIED
- CLAIM: `docs/LANGUAGE_SPEC.md`の「配列アクセス」に、添字の範囲（0以上長さ未満、型の幅に依存しない）、整数定数式の定義と定数の範囲外のcompile時の誤り（診断の文言、代入先・出力されない関数でも同じ、既存の誤りに重ねない）、整数定数式でない`a[1 + 2]`が実行時の検査になる例、hostedの`abort()`とfreestandingの`cytlus_trap_handler`による停止、評価の順序、対象外（slice・可変長の配列、release時の無効化、定数式以外の検査の省略）を加えた。C変換の表に`cytlus_index_i64`の行を足し、「境界チェックは未実装」の記述を、既知の制限事項と評価順序の節の言及も含めて外した。README 2本の状態の表に配列の境界検査の行（feature検証は未完了、正式承認は保留）を足し、評価順序の段落の「境界検査は追加していません」を外した。steeringは`roadmap.md`にentryとビルドprofileのflagの行、`tech.md`に実装範囲と`tests/array_bounds/`の節を足した。
- 要件の対応: 4.1（範囲の規則）、4.2（`a[1 + 2]`とともにcompile時の誤り）、4.3（hostedとfreestandingの停止）、4.4（release時の無効化とsliceは「対象外」と「未定」としてだけ書き、提供する機能として書かない）。
- EVIDENCE: 文書の例を文面どおりに保存して実行した（`target/abc-task32/mine/examples.log`）。範囲外の定数の例は`cytlusc` exit 1で``error: array index `5` is out of range for array of length 3``。`a[1 + 2]`の例は`cytlus_index_i64`を通るCになり、gcc C11 `-Wall -Wextra -Werror`でbuildして実行すると非0（`-1073740791`、abort）で終わる。`--freestanding`の変換と`-ffreestanding`のcompileも成功。定数の添字だけの例は検査を出さず、160を返す。
- 食い違い: 既存の`docs/LANGUAGE_SPEC.md`の配列宣言の例`let empty: [i32; 0] = [];`は、実装では``error: an array type cannot declare zero elements``で拒否される。コードに従って例を削除し、長さ0は宣言できないと書いた。
- NOTES（担当agent）: 文書の下書きはGemini（`implement-mw81v2fs-aed40b46`、`target/abc-task32/examples.log`で例を実行）。担当agentが、消えていた基本の添字の例の復元、評価順序の節の「境界チェック」の言及の削除、「使われない関数」の言い方の修正をした。
