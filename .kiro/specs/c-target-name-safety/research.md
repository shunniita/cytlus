# Research & Design Decisions

## Summary

- **Feature**: `c-target-name-safety`
- **Discovery Scope**: Extension（既存コンパイラへの追加。外部依存は増やさない）
- **Key Findings**:
  - 改名の判定に必要な「その名前が生成 C のどの位置に置かれるか」は、**codegen の出力位置から
    構文的に決まる**。Cyan は関数名と変数名を別の名前空間に置き、関数名は呼び出し位置にしか
    現れないため、名前解決の結果を codegen へ渡さなくても位置は判別できる。
  - C11 §7.1.3 を基準に整理できる 4 つの群は対応規格にも共通するが、具体的な名前は
    版ごとに増減する。実装表は C99・C11・C17・C23 の和集合でなければならない。
  - 既存の `helper_names` が持つ占有集合方式（prelude 名 + ソース中の全識別子で seed し、
    衝突すれば `_` を足す）は、決定性・自己衝突回避・ソース名回避が揃っている。
    本仕様の改名はこれを一般化するだけで足りる。

## Research Log

### 対応規格を C99・C11・C17・C23 の和集合にする

- **Context**: キーワードは後続規格まで扱う一方、マクロ・外部名・ヘッダ由来名は C11 に
  固定されていた。そのため C23 の `INT8_WIDTH` と、C99 に存在して C11 で削除された
  `gets` が manifest から漏れた。
- **Sources Consulted**: WG14 の公開規格一覧、ISO/IEC 9899:1999、ISO/IEC 9899:2011、
  ISO/IEC 9899:2018、ISO/IEC 9899:2024、各版の reserved identifiers と
  future library directions。
- **Findings**:
  - `tech.md` の対象は C99 以上であり、生成 C は C99 と後続規格のどれでもコンパイルされうる。
  - `gets` は C99 の `<stdio.h>` が宣言するため、同じ外部名の関数を出すと gcc / clang の
    `-std=c99` で型衝突になる。C11 だけの表からは導けない。
  - C23 は `<stdint.h>` の幅マクロを規定する。実行環境の UCRT がまだ公開していなくても、
    規格上の衝突は消えないため、ローカルヘッダの走査を正本にはできない。
  - 未発行の C2y まで自動追従すると集合が確定せず、Requirement 1 criterion 5 の境界も
    検証できない。公開済みの C99・C11・C17・C23 を明示して閉じる。
- **Implications**: manifest の `clause` は規格版と節を併記し、4 版の差分を監査する。
  `INT8_WIDTH` と `gets` は回帰例にするが、2 例だけの追加を網羅性の根拠にはしない。

### reserved identifiers の 4 つの群と、要件が持つ 2 集合の対応

- **Context**: C11 §7.1.3 を基準に予約の種類と位置を整理し、対応規格の版間差分を
  同じ分類へ統合する必要がある。
- **Sources Consulted**: ISO/IEC 9899:2011 §7.1.3（Reserved identifiers）、
  §7.31（Future library directions）、§7.18 §7.20 §7.21 §7.22（prelude が取り込むヘッダ）
- **Findings**:
  1. ライブラリの**外部リンケージ識別子** — ヘッダの include と無関係に常に予約。
  2. **アンダースコア名** — `__` 始まりと `_` + 英大文字は any use に対して常に、
     `_` 始まりのその他はファイルスコープで常に予約。
  3. **マクロ名** — 対応するヘッダを include したときに限り予約。
  4. **ファイルスコープの識別子** — 対応するヘッダを include したときに限り、
     ファイルスコープの識別子としての使用を予約（`size_t`、`FILE`、`div_t` など）。
  - 要件の「改名する名前」は 1・2・4 を、「拒否する名前」は 3 を取る。
    当初の要件は 4 を落としていたため、design レビューを受けて追加した。
  - §7.31 は「All external names described below are reserved no matter what headers are
    included」と定めるため、future library directions の**外部名**パターンは
    ヘッダに依存しない。マクロ名のパターンだけがヘッダ依存である。
- **Implications**: 実装表は「個別名」と「名前パターン」の 2 本立てになる。
  群 1・4 はどちらもファイルスコープでだけ問題になるため、位置判定は共通にできる。
  群 2 のうち `__` 始まりと `_` + 英大文字だけが位置を問わない。

### 名前の衝突の実測

- **Findings**:
  - キーワードはどの位置でも gcc が拒否する。`NULL` はマクロ展開後に壊れる。
  - libc 関数名の破損は偶然のシグネチャ一致に依存する。`fn abs(v: i32) -> i32` は gcc を
    通るが `fn remove` / `exit` / `free` は `conflicting types` で拒否される。
    どちらになるかは target 依存であり、受理の可否をこれに委ねられない。
  - `__x` / `_X` / `_x` は gcc を通るが C11 §7.1.3 の予約識別子であり未定義動作である。
  - `_Bool` `_Atomic` `_Noreturn` `_IOFBF` `errno` はいずれも Cyan を通り gcc が拒否する。
    前 4 者はキーワードまたはマクロであると同時に `_` + 英大文字でもある。

### 既存 corpus への影響（実測）

- **Findings**:
  - `06_if_else.cyan` は `fn abs` を定義する。改名の対象になる唯一の既存 fixture である。
  - `bool` と `i32` は現在ローカル名として書けてしまう。本仕様で拒否へ変わる。
- **Implications**: 受理・終了コードは維持できる。snapshot は
  `<stdlib.h>` の無条件 include により全件が変わる。

## Architecture Pattern Evaluation

### 改名の決定をどこが持つか

| Option | Description | Strengths | Risks / Limitations |
|--------|-------------|-----------|---------------------|
| 意味解析が束縛ごとに C 名を持つ | `Binding` へ C 名を足し、参照位置を鍵にした側表を作る | 束縛単位で一意にできる | `typing.rs` の 4 か所以上へ表を通す必要がある。型検査に無関係な関心が意味解析へ入る |
| **出力位置から構文的に決める（採用）** | 字面と出力位置の組から C 名を決める純関数 | 意味解析へ変更が要らない。codegen が出力位置を既に知っている | 別関数の同名ローカル 2 つが同じ C 名になる（C のブロックスコープが受け止めるため無害） |
| 独立した命名パスがスコープを再走査 | 意味解析の後に AST を歩いて位置ごとの表を作る | 束縛単位で一意にできる | スコープ規則が意味解析と二重管理になる |

## Design Decisions

### Decision: 改名は字面と出力位置の純関数にする

- **Context**: Requirement 2 は「改名は C 側で実際に予約される位置だけに適用する」と定める。
- **Selected Approach**: 出力位置を codegen の出力地点から構文的に決める。
  関数名・構造体名はファイルスコープ、仮引数とローカルはブロックスコープ、
  構造体フィールドはメンバ。参照側も、呼び出しの callee なら関数名、
  素の識別子ならローカルか仮引数、`.` の右ならメンバと確定する。
- **Rationale**: Cyan は関数と変数を別の名前空間に置く。素の識別子が関数を指すことは無く
  （`ScopeStack::resolve` が未定義変数として拒否する）、関数名は `Call` の callee にしか
  現れない。したがって名前解決の結果を codegen へ渡す必要が無い。
- **Trade-offs**: 別関数にある同名の改名対象ローカル 2 つは同じ C 名になる。
  C のブロックスコープが受け止めるため 2 つが同一の C の実体になることは無い。
  Requirement 2 criterion 7 は当初「同じ生成 C 名を割り当てない」と書かれておりこの写像と
  衝突したため、「同一の実体にならないようにする」へ改めた。

### Decision: 予約名と prelude を 1 つの manifest へ集め、全行をテストへ接続する

- **Context**: 要件は「全識別子および名前パターン」を求める。代表例のテストと件数の確認では、
  名前の入れ替わり、列挙漏れ、パターンの過剰一致のどれも検出できない。
  さらに prelude の知識が 3 か所（予約名の `PreludeType` 群、命名レジストリの seed、
  codegen が実際に出力する include と typedef）へ分散していた。
- **Alternatives Considered**:
  1. 集合ごとに配列を置き、代表例と件数でテストする
  2. 1 行 1 規則の manifest を正本にし、分類器は manifest を走査するだけにする
- **Selected Approach**: 2 を採る。行は `clause`（規格版と節番号）、`header`（include に
  依存する規則だけが持つ `HeaderId`）、`matcher`、`position`、`class`、`positive`、
  `negative` を持つ。prelude も `HEADERS` / `TYPEDEFS` / `RUNTIME_DEPENDENCIES` の
  3 定数を同じモジュールへ置き、codegen の出力と予約名の判定と seed をすべてそこから導く。
- **Rationale**: 分類器と規則が分かれるので、規則を足しても分類器は変わらない。
  `positive` / `negative` を行の一部にすると、全行走査のテスト 1 本で
  「該当するはずの名前が該当する」「隣接する名前が該当しない」の両方を固定できる。
  `header` を `HeaderId` にしたのは、`HEADERS` の値（`<stdlib.h>`）と `clause`（`7.22.4`）を
  照合できないためである。テスト側へ対応表を書き直すと manifest が唯一の正本でなくなる。
- **Trade-offs**: 行が数百になる。書かなかった行はテストでは捕まらないので、
  manifest の作成は独立したタスクとして切り出し、網羅はレビューで担保する。

### Decision: prelude は `<stdlib.h>` を常に include する

- **Context**: Requirement 1 criterion 2 は、拒否する名前の集合がプログラムの内容に
  よらず同一であることを求める。マクロの予約はヘッダを include したときにだけ成立する。
- **Selected Approach**: 現在 cast がある場合だけ出している `<stdlib.h>` を無条件にする。
- **Rationale**: include するヘッダが内容依存だと、拒否する名前の集合も内容依存になる。
  `EXIT_SUCCESS` を書いたプログラムが、別の場所に cast があるかどうかで通ったり
  通らなかったりする。
- **Trade-offs**: 検査を 1 つも含まないプログラムの生成 C にも `<stdlib.h>` が出る。
  未使用ライブラリの除去は roadmap の Deferred Decision（Phase 3）である。

### Decision: 本仕様の診断は先行仕様の診断が 0 件のときだけ出す

- **Context**: Requirement 3 criterion 4 は、先行仕様の診断が 1 件以上報告される構文要素へ
  本仕様の診断を追加しないことを求める。criterion は当初「両方に該当するとき 1 件だけを
  報告する」と書かれており、下の選択肢 1 を指していた。この決定を受けて要件を改めた。
- **Alternatives Considered**:
  1. 全診断に通し番号の優先順位を付け、宣言名につき常に 1 件だけにする
  2. 先行仕様どうしの関係は変えず、本仕様の診断だけを最下位に置く
- **Selected Approach**: 2 を採る。重複宣言・`Unit` の予約・構造体名との衝突のいずれかが
  既に報告されていれば、拒否する名前の診断を出さない。
- **Rationale**: 1 は先行仕様の契約を壊す。既存の
  `duplicate_diagnostics_remain_independent_of_reserved_unit_on_all_collector_paths` が
  重複と `Unit` 予約の相互独立性を固定しており、これは
  `type-system-and-semantic-analysis` が所有する規則である。
- **Trade-offs**: 宣言名 1 つに対する診断が 2 件になる場合が残る。ただしそれは
  どちらも先行仕様のものであり、本仕様が足した分ではない。
- **Follow-up**: `validate_declaration_name` へ重複判定の結果を渡す。呼び出し元 4 か所は
  いずれも重複判定を先に済ませているため、引数を 1 つ足すだけで済む。

### Decision: 構造体フィールドには拒否の検査だけを足す

- **Context**: Requirement 1 criterion 1 は 5 つの宣言位置を対象にするが、
  `collect_unique_fields` は現在どの名前検査も通っていない（重複しか見ない）。
- **Selected Approach**: 重複でなかった枝へ `classify_rejected` だけを足す。
  `validate_declaration_name` 全体は通さない。
- **Rationale**: `Unit` の予約と構造体名との衝突は `type-system-and-semantic-analysis` が
  所有する規則で、フィールドには適用されていない。フィールド名は C のメンバ名前空間に
  入るため `i32 Unit;` は正しい C であり、拒否する理由が無い。本仕様がそこへ手を伸ばすと、
  要件が求めていない拒否が増える。

## Risks & Mitigations

- **予約名の manifest が大きい** — 標準ライブラリの外部名は数百件あり、列挙の誤りは
  静かな未定義動作として残る。行ごとの `positive` / `negative` で入れ替わりと過剰一致は
  捕まるが、**書かなかった行**は捕まらない。manifest の作成を独立したタスクへ切り出し、
  網羅は C99・C11・C17・C23 の版間差分とサブクローズ順のレビューで担保する。
- **旧経路が残る** — `helper_names`、`PRELUDE_NAMES`、`c_name` を通らない生の名前出力。
  いずれも「置き換えたつもり」で残りうる。移行の完了条件をテストで固定する
  （`__` 始まりの名前を全宣言位置に置いた fixture の生成 C に `__` が現れない、など）。
- **改名が参照側と宣言側でずれる** — 字面と位置の純関数にすることで、同じ組には常に同じ
  結果が返る。宣言・プロトタイプ・定義・参照が同じ組を渡すことをテストで固定する。
- **拒否する名前の追加が既存 corpus を落とす** — `bool` と `i32` は現在ローカル名として
  書ける。既存 fixture・examples に該当が無いことを実装前に確認する。

## References

- [WG14 Projects and Milestones](https://open-std.org/jtc1/sc22/wg14/www/projects.html) — 公開済み規格版の境界
- [WG14 N3096](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n3096.pdf) — C23 の `<stdint.h>` 幅マクロ
- [WG14 N1420](https://open-std.org/jtc1/sc22/wg14/www/docs/n1420.htm) — C99 から C11 へのライブラリ差分
- ISO/IEC 9899:2011 §7.1.3 Reserved identifiers — 予約の 4 群と、ヘッダ include との関係
- ISO/IEC 9899:2011 §7.31 Future library directions — 名前パターンによる予約と、
  外部名がヘッダに依存しないこと
- `src/codegen.rs` `helper_names` — 改名の既存前例
- `.kiro/steering/product.md` 設計原則6「Readable Generated Code」 — 改名を必要な名前に留める根拠
