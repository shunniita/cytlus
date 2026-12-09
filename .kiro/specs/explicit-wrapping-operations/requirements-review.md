# explicit-wrapping-operations 要件のレビュー記録

## 状態

- 判断状態: **要件全体（Requirement 1〜7、受入基準 43 件）が承認済み（2026-10-05、承認者 `shunniita`）**。
  `spec.json` は requirements を `approved: true`、phase を `requirements-approved` とする。design と tasks は未生成・未承認である
- 草案は、利用者が不在の間に承認を省略して進める指示（2026-10-05）に基づき Claude が書いた。
  承認は、その後の Codex による修正を含む版に対して得た
- レビュー: agy（Gemini）の 1 回。Codex は既定モデルと `gpt-5.4-mini` のどちらも
  「ChatGPT アカウントでは未対応」で起動できず、草案作成時にはレビューを得ていない。
  その後、2026-10-05 に Codex のレビューを受け、利用者の修正依頼に基づき C99 以降の対応保証を修正した。

## agy レビューへの対応

| 指摘 | 対応 |
|---|---|
| 除算・剰余で左が最小値以外・右が -1 の場合が未定義 | 取り込んだ（Requirement 3 criterion 3 の条件を改めた） |
| `wrapping_shl` / `wrapping_shr` が `SG-OVERFLOW` の列挙外で、負の量の剰余化も不自然 | 取り込んだ。草案の Requirement 4 を削除し、Out of scope へ移した |
| 符号なしの `wrapping_neg` は置き換え元の bare 演算が無い | 取り込んだ。符号なしは診断とした（Requirement 1 criterion 9） |
| リテラルの型が決まらない場合の規定漏れ | 取り込んだ（`i32` へ落とす。Requirement 1 criterion 5） |
| 合同の法が未記載 | 取り込んだ（Requirement 2 criterion 2） |
| 規格の列挙に C23 が無い | 当初は CI の C11/C23 に揃え、C99/C17 を外した。後の Codex レビューを受け、Requirement 5 criterion 4 を C99/C11/C17/C23 の対応保証へ修正した |
| 文書更新の主語がコンパイラ | 取り込んだ（Requirement 7） |
| 診断メッセージの文面を固定する | 取り込まなかった。文面は design と tests で固定する。要件は診断の有無だけを定める |

## 2026-10-05 の承認範囲

ユーザーの「validation.mdも含めて、承認と記録してください」に基づき、`requirements.md` 全体を承認済みとする。
承認対象の版の SHA-256 は `ba9828260d075028fe8efa6a5e804b6ea5871836e8cdab2fad22400af170a68f`（基準コミット `b40c1ff` の作業ツリー、改行を LF に正規化した内容）。
下の 5 点は既存の承認から自動的には導けない判断として承認前に提示したもので、今回の承認に含まれる。

承認の記録時は、作業ツリーのファイルからハッシュ `712003a4…` を取った。このファイルは CRLF と LF が
混在しており、`core.autocrlf=true` の `git add` が LF へ正規化してコミットしたため、どのチェックアウトとも
一致しなかった（PR #31 の Codex レビュー指摘）。承認対象の作業ツリーをそのまま `git add` した
コミット `7dd74a7` の blob `f1c4d2f9` が承認版であり、上のハッシュはその内容から取った。差は改行コードだけで、
本文は変わっていない。再発を防ぐため、`.gitattributes` でこの spec の Markdown を LF に固定した。

### 承認した判断

1. **対象を 6 演算に限る**: `wrapping_add`、`wrapping_sub`、`wrapping_mul`、`wrapping_neg`（符号付きのみ）、
   `wrapping_div`、`wrapping_rem`。`SG-OVERFLOW` の列挙に対応する範囲である
2. **`wrapping_shl` / `wrapping_shr` を本仕様に含めない**: `integer-shift-semantics` が本仕様へ委譲した項目を
   外すため、送り先を決める必要がある（範囲外の量を剰余化するか、停止のままにするか）
3. **`wrapping_div` / `wrapping_rem` の導入**: `MIN / -1` だけを折り返し、ゼロ除算は停止し続ける
4. **構文は関数呼び出し形**: 組み込みの演算名を呼び出す。メソッドもジェネリクスも無い現状で追加構文が要らない
5. **C 規格の検証範囲**: 対応保証は既存の target 契約どおり C99 以降とし、feature 検証は C99/C11/C17/C23 を対象とする。
   通常 E2E・整数算術の CI 行列（現行の C11/C23）と区別し、具体的な検証入口と行列を design と tasks で定める

`wrapping_shl` / `wrapping_shr` の送り先の spec は未定である。承認したのは本仕様から外すことだけで、
範囲外の shift 量の意味は決めていない。
