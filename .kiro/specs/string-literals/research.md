# Research & Design Decisions

## Summary

- Feature: string-literals。Discovery Scope: Extension。
- 開始時点で文字列は未対応。`TokenType::String`と`TokenType::Char`は定義だけがあり、lexerは生成せず、parserも消費しない（`src/`の`String(`・`Char(`は`token.rs`の定義2件のみ）。
- 所有権・allocator・参照・`Option`は未実装（Phase 3/4）。値をリテラル由来の不変テキストに限ると、静的storageを指す表現で生存期間の問題が生じない。
- 使用手順: ponytail、kiro-spec-init/requirements/design/tasks。既存の型・評価計画・名前レジストリを拡張し、新しい実行時機構は導入しない。

## Research Log

### 既存パイプライン

- 型名: `i32`などはlexerのキーワード、`Unit`は識別子として`semantic::resolve_named`が解決し、`validate_declaration_name`と`scopes.rs`が宣言名として予約する。`str`は`Unit`と同じ扱いにすると、lexerのキーワードを増やさずに型名と予約を実装できる。
- 添字: `type_index_access`は任意の整数型の添字を受理し、配列に実行時の境界チェックはない（`docs/LANGUAGE_SPEC.md`）。評価計画は最大chainをroot→添字で訪問し、基底が配列でない添字をpanicで拒否する（`evaluation.rs`の`access`）。
- 感受性: `intrinsic_sensitive`は「停止・非終了しうる演算」を列挙し、`validate_completeness`が同じ分類で計画の過不足を再検査する。コメントがbounds check追加時の再検証を求めている。
- 関数の結果を起点とするchainは`CallResultTable`が名前付きbackingを割り当て、rootを添字より先に評価する。対象はstructと配列の結果だけ。
- C生成: helperは計画がある場合だけ出力し、名前は`CNames::build`が既存の割当ての後に`cyan_`接頭辞で確保する。trap入口`cyan_trap`は検査を使うプログラムにだけ出力する。
- preludeの`<stdio.h>`は`creserved::HEADERS`から常に出力される（roadmapの記述と一致）。
- 開始HEAD `f7477cb`のRust全953件は成功（`target/str-work/baseline-rust.log`、exit 0）。

### C表現の制約

- `uint8_t`が文字型である保証はない。文字列リテラルは`char`配列なので、`const unsigned char *`へ変換して読むと、`char`の符号に依存せず各byteを0〜255で得られる。
- C11（N1570 5.2.1.1）はtrigraphを規定し、`"??="`は`"#"`になる。C23ではWG14 N2940が削除したとされるが、一次資料（N3220）は2026-10-29に取得できず未確認。`?`を常にエスケープして出力すれば、規格版のtrigraphの扱いに依存しない。
- `$` `@` `` ` ``はC17までの基本ソース文字集合（N1570 5.2.1）に無い。8進で出力する。
- 印字可能ASCIIをそのまま出すと、byte値は実行文字集合で決まる。ASCII互換の実行文字集合をtargetの前提とする。
- `\x`エスケープは後続の16進桁を貪欲に読む。8進エスケープは最大3桁なので、常に3桁で出せば後続の文字と結合しない。
- 処理系が受理を保証する文字列リテラル長は、連結後4095文字（N1570 5.2.4.1）。超過の扱いは配列長の上限と同じtarget制約として後続へ送る。
- 8進エスケープの桁数と`\?`はN1570 6.4.4.4に従う。

## Architecture Pattern Evaluation

| Option | Strengths | Risks / Limitations |
|---|---|---|
| `{pointer, 長さ}`のstruct値と静的リテラル | 値のコピーが定数時間。値0のbyteを含められる。生存期間は静的 | 長さを別に持つ |
| NUL終端の`const char *` | Cの慣習に近い | 値0のbyteを表せない。長さが線形時間 |
| 長さごとの配列wrapper | 既存の配列表現を再利用 | 長さが型に入り、異なる長さの文字列を同じ型で扱えない |
| `s.len`、`s[i]`の既存構文 | parser変更が文字列リテラルだけ。添字の評価順序を既存のchainで扱える | 評価計画のaccessを`str`へ広げる必要 |
| 組み込み関数（`len(s)`など） | 呼び出しの順序計画を再利用 | 一般的な名前を予約し、既存のlocal名と衝突する |

## Design Decisions

- `{pointer, 長さ}`のstructと静的リテラルを採用する。長さは`i64`（配列長の上限`i64::MAX`と同じ領域）。
- 構文は`s.len`と`s[i]`。Zigのsliceと同じ綴りで、新しい予約名を作らない。
- 添字の範囲外は既存のtrap入口で停止する。配列の境界チェックはPhase 4のまま変更しない。新しい型の読み出しにCの未定義動作を持ち込まないための判断。
- 範囲検査helperは符号付き・符号なしの2種類とし、全整数型を値を変えずに`i64`・`u64`へ渡す。

## Risks & Mitigations

- 評価計画の不変条件（基底は配列、indexは非感受）が文字列で崩れる: `access`と`intrinsic_sensitive`を同じ表から判定し、`validate_completeness`の再検査で一致を確かめる。
- 文字列を使わない既存出力の変動: 名前の確保とsupport sectionの出力を文字列の使用時に限り、既存snapshot 100件の一致で確認する。
- 規格版・`char`の符号による値の差: 出力するCリテラルを印字可能ASCIIと固定3桁8進に限定し、16構成のE2Eで同じ値を確かめる。

## References

- `docs/LANGUAGE_SPEC.md`、`.kiro/steering/tech.md`、`src/token.rs`、`src/lexer.rs`、`src/parser.rs`、`src/semantic.rs`、`src/semantic/typing.rs`、`src/semantic/evaluation.rs`、`src/cnames.rs`、`src/codegen.rs`、`src/codegen/sequencing.rs`。
- C11 (N1570, `http://port70.net/~nsz/c/c11/n1570.html`): 5.2.1.1 Trigraph sequences、5.2.4.1 Translation limits、6.4.4.4 Character constants。2026-10-29に取得して節名と4095文字の条項を確認。
