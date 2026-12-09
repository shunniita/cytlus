# Implementation Plan

要件8群45基準（`requirements.md` UTF-8 LF SHA-256 `9e1cbbaf05087b977980cb5eed4270c408bebe47add1d28bea267c0346a8dff4`）と設計（`design.md` SHA-256 `08072d7b4bb21898d22acdbf36f6205e1f5df348895ff622cdd5f1738dc24f69`）に対応する。工程の進行許可は `workflow-delegation.md` による仮決定で、正式なhuman承認は保留する。

## 共通の規則

- AST・解決済みpattern・MatchSite・計画の形を共有するため、`(P)` を付けたものを除き記載順に直列で実装する。各sub-taskは1回の実装依頼で終わる大きさとする。
- 各sub-taskの完了時に `cargo build` と `cargo test`（既存testを含む）が通り、Task 1の互換比較が通る状態を保つ。旧形式のmatchの生成Cは変えない。診断は、Taskに明記して互換比較の目録の「期待される変化」に記録したもの（Task 5.3の反例の追加と派生診断の削除など）を除いて変えない。
- 一般のpatternは、parser・型検査・網羅性・C出力がすべて接続されるTask 7.2まで公開compileで受理しない。Task 3.1以降、旧形式（enum対象で、armの先頭が `_` か、payloadがすべて名前・`_` のvariant pattern）以外のmatchは、他の診断がない場合に暫定診断 `general match patterns are not supported yet` を1件出してCを出力しない。この暫定診断を期待するtestは、この文字列そのものをassertし、Task 7.2が文字列で検索して全件を書き換えられるようにする。
- 互換比較の目録（入力の一覧・hash・期待される変化）と埋め込みsourceの抽出fileは、設計の `target/test-logs/match-patterns/compat-baseline/` ではなく、commitする `tests/match_patterns/compat/` に置く。基準の出力（生成C・診断）は設計どおり `compat-baseline/` に置き、無ければ開始版から作り直す。worktreeや `target` の掃除で基準が失われても比較できるようにするための変更である。
- 網羅性・到達性の判定（Task 5.3で接続）は、Task 7.2までは旧形式のmatchだけに行う。暫定診断を出すmatchは網羅性を判定しないので、暫定診断は1件のまま残る。Task 7.2で全matchへ広げる。
- Task 5.1・5.2の網羅性のコードはTask 5.3まで呼ばれないので、未使用の警告を出さないよう、接続まではtestからだけ使う形（`#[cfg(test)]` の呼び出し、または子moduleへの限定した `allow(dead_code)`）にし、5.3で外す。
- 開始版で拒否されていた入力の診断がTaskの変更で変わる場合（旧構文エラーが新しい構文診断・暫定診断になる場合など）は、そのTaskで互換比較の目録の「期待される変化」へ入力ごとに新しい診断を追記する。
- test関数を改名・削除するTaskは、`tests/tagged_unions/coverage.json` の `checks` にある参照を同じTaskで新しいtest関数へ付け替え、`tests/tagged_unions/docs.py` の網羅表検査が通ることを完了条件に含める。58基準・matrix_cases・document_examples は変えない。

- [x] 1. 開始版の互換比較の基準を作る
  - 開始版 `3b6eab4` の `cytlusc` を `target/wt-*` の専用worktreeでbuildする比較script `tests/match_patterns/compat.ps1` を作る。基準の出力（生成C・診断・exit）は `target/test-logs/match-patterns/compat-baseline/` に置き、無い・壊れている場合はscriptが開始版のbuildから作り直す。現在の実行物を根拠なく開始版とみなさない。
  - 比較の対象は設計の「対象一覧」（file fixtureのentryを両profile・support module込みで、`tests/tagged_unions/examples.json` と `tests/generic_types/examples.json` の文書例、Rust testに埋め込まれた `match` を含む受理source）で、開始版の時点で固定する。目録（入力のpath・profile・SHA-256、開始版compilerのhash、期待される変化）と埋め込みsourceの抽出fileは `tests/match_patterns/compat/` にcommitする。比較は目録の入力だけを変換し、開始版の後に増えたfixture・文書例は対象外とする。
  - 開始版で受理された入力は生成Cのbyte一致、拒否された入力は診断の一致を要求し、目録の「期待される変化」に明記した入力だけ差を許す。1byte変えた生成C・欠落した入力・目録とhashの違う入力を失敗として扱うことを負対照で確かめる。
  - 開始版の `src/parser/tagged_unions.rs`・`src/semantic/tagged_unions.rs`・`src/codegen/tagged_unions.rs`・`src/semantic/moves/flow.rs`・`src/semantic/evaluation.rs` を `cccc --no-cache --table` で測り、版・対象数・parse error数とともに保存する。
  - 完了時には、基準の出力を消してから実行してもscriptが同じhashの基準を作り直し、変更前の作業ツリーとの比較が成功し、負対照がすべて失敗として報告される。
  - _Boundary: Validation_
  - _Requirements: 7.3_

- [x] 2. patternと解決済みpatternの形を、振る舞いを変えずに一般化する
- [x] 2.1 AST patternを再帰の形へ置き換える
  - patternを、`_`・名前・variant（payloadもpattern）・タプル・整数・bool・複数候補を表せる再帰の形にし、payload位置の名前と `_` を表していた旧来の型を削除する。この段階のparserは旧文法のまま、payloadを名前か `_` のpatternとして組み立てる。
  - 型検査・所有検査・評価計画でpatternを読む既存の箇所を新しい形へ移す。所有検査の束縛の走査は、全variantを再帰でたどる形にし、旧形式以外の形でもpanicしない。
  - `tests/tagged_unions_contract.rs` のAST testと、旧来の型を参照する `src/parser/tagged_unions.rs` の単体testを、新しい形で同じ内容を確かめるよう移す。
  - 完了時には `cargo test` 全体が通り、互換比較が差なしで通る。
  - _Boundary: PatternSyntax, MatchTyping, Ownership, EvaluationPlans, Validation（形の移行だけを行うintegration task）_
  - _Requirements: 7.3_

- [x] 2.2 解決済みpatternと評価計画を木の形へ移す
  - 設計のData Modelsどおり、解決済みpatternの木（候補ごとのSpanを持つ）、armの束縛表と診断位置、対象の型を持つMatchSite、対象の型を持つ所有対象capture、armごとの計画を導入し、旧来の1段の表現とenum固定の対象を削除する。
  - 型検査は旧形式のpatternから新しい木と束縛表（代表Span、出現順）を作る。評価計画はtemp要求をanchor→対象→束縛の順に出し、計画とMatchSiteの整合検査を新しい形で行う。
  - C出力は木から判定条件と束縛の取り出しを作る。この段階では旧形式だけを扱い、1項の条件は括弧なしの `tag == UINT64_C(n)` とする。
  - 完了時には `cargo test` 全体と `tests/snapshot` が通り、互換比較が差なしで通る。
  - _Boundary: MatchSiteTable, MatchTyping, EvaluationPlans, MatchEmission（形の移行だけを行うintegration task）_
  - _Requirements: 1.6, 7.3_

- [x] 3. pattern構文と `match` の判定を一般化する
- [x] 3.1 一般のpattern文法、未対応の形、guardの予約を実装する
  - 設計の文法で7種のpatternと入れ子を読み、payloadの末尾 `,` を許す。タプルの形（`()`・`(p)`・`(p,)`・末尾 `,`）、`|` の誤り（先頭・末尾・空の候補・`||`）、未対応の形（範囲・残り、文字列・浮動小数literal、配列・struct・名前付きpayload、`@`、`mut`、`ref x`、`&`、定数名、`Name(`）を設計の文言で該当tokenに1件診断する。`E::V(ref) => ref` は束縛として読む。
  - patternの後が `if` ならguard未対応として診断し、`=>` の前に置けるtokenを他に作らない。
  - 意味解析は、旧形式でないpatternを含むmatchでは旧来の1段の検査にそのpatternを通さず、そのmatchの残りのpattern検査を打ち切って、他の診断がなければ暫定診断を1件出す（共通の規則）。検査を打ち切ったpatternの束縛名は型Unknownで登録してから、armの本体を従来どおり検査する（本体で使った束縛が未定義の診断になって暫定診断を抑えないように）。`E::V(Inner::Item(x)) => x` が暫定診断の1件だけになることをtestで確かめる。
  - 旧parser testを、受理になる形と未対応の形のtestへ置き換える。`tests/tagged_unions_contract.rs` の構文エラー入力から `match (x) { 1 => 1 }` を外し、compileが失敗して対象の型の診断（`match` scrutinee must be an enum）が出ることを確かめるassertへ移す（この時点ではi32対象がまだ不正なので、暫定診断は出ない）。`tests/generic_types_contract.rs` の `i32::Some(x)` の期待を `expected a pattern` へ更新する。
  - 完了時には、各形のparser testと既存testが通り、`coverage.json` の付け替え後に `docs.py` の網羅表検査が通り、互換比較（目録に追記した変化だけ）が通る。
  - _Boundary: PatternSyntax, MatchTyping, Validation_
  - _Requirements: 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 2.8, 2.9, 2.12, 2.13, 2.14, 7.1_

- [x] 3.2 最初のarmの先読みで `match` を判定する
  - 最初のarmの先読みを、`()`・`[]`・`{}`・明示型引数 `::<...>`（`>>` は2つの `>`）の深さ0で、`,` か閉じ `}` より前に `=>` があるかで判定する。これを、条件位置で `match` と読むかの判定と、文位置で文matchか式matchかの判定の両方に使い、旧来の形だけを読む先読みを削除する。
  - parser testで設計の判定例を固定する。`if match(1) {}`・`if match (b) { x; }`・`for i in 0..match(1) { .. }` は呼び出し。`if`/`while` 条件の `{ true => true, false => false }` は `match`。文位置の `match (b) { x => {} }` は文match、`match (b) { x => 1 };` は式match。C形式 `for` の条件は `match`。guardの中の `pred::<i32, bool>(1)` の `,` でarmを終えない。式位置と条件位置のguardは未対応の1件。条件位置の `{ 0..=1 => true, _ => false }` は範囲未対応の1件。
  - 完了時にはこれらのparser testと既存testが通り、互換比較が通る（旧版で受理された入力の読み方は変わらない）。
  - _Boundary: PatternSyntax_
  - _Requirements: 7.1, 7.2, 7.3_

- [x] 3.3 `let` と関数仮引数のpatternを未対応として診断する
  - `let [mut]` の後、分割宣言の要素位置、仮引数名の位置で、patternの開始と分かる形（`(` の入れ子、`_` 以外の識別子の直後の `::`・`.`・`(`・`|`、整数・`-`・`true`・`false`・`[`・参照patternの `&`）を、汎用の構文エラーより先に設計の文言で1件診断する。
  - 通常の `let x = ..`・`let (a, b) = ..`・仮引数の解析結果と既存の診断を変えない。後続の独立した宣言は回復する。
  - 完了時には `let (a, (b, c)) = ..`・`let E::V(x) = e;`・`let 0 = x;`・`let [x] = xs;`・`let &x = e;`・`fn f((a, b): (i32, i32))`・`fn f(E::V(x): E)` がそれぞれ1件の未対応診断になり、既存のlet・仮引数のtestと互換比較が通る。
  - _Boundary: PatternSyntax_
  - _Requirements: 2.13, 2.14_

- [x] 4. 対象の型とpatternを位置の型に対して検査する
- [x] 4.1 対象の型と、位置の型に対するpatternの形・literalを検査する
  - pattern検査の新しいmoduleと、網羅性判定用の空の子moduleを作って登録する（Task 5.1が子moduleの中身だけを書けるようにする）。
  - 所有の対象をenum・タプル・整数・boolに広げ、期待型を与えずに対象の式だけで型を決める。Unit・str・浮動小数・配列・struct・型仮引数を対象の位置で診断する。観察はenumだけとし、タプル・整数・boolの観察を設計の文言で診断する。対象の型を使用型として記録する。
  - 各patternを位置の型に対して検査し、解決済みpatternの木を作る。variantは既存の名前解決を入れ子でも使い、payload型は具体化済みinstanceから取る。整数literalは表記によらず値で扱い、値域・符号・接尾辞を式と同じ文面で診断する。形の不一致は名前を解決せずに1件だけ診断する。
  - 束縛は、旧形式と同じく出現ごとに既存の束縛登録へ渡し、同じpattern内の同名を既存の再宣言の診断で報告する（`E::Pair(x, x)` の診断と、それを確かめる既存testを保つ）。複数候補の代表束縛と候補間の規則はTask 4.2で入れる。観察のmatchでmove payloadを名前で束縛した位置の既存の診断（cannot bind a move payload）も、4.2で入れ替えるまで従来どおり出す。失敗した位置の下の束縛は型Unknownで登録し、本体の使用で派生診断を出さない。
  - 旧形式でないmatchの暫定診断は、型検査が通った後にだけ出す。Task 5.3までは、旧形式のmatchの網羅性・重複・末尾 `_` の判定と診断を、既存の1段の判定へ新しい木から入力して従来どおり行う。
  - Task 3.1で `match (x) { 1 => 1 }`（`x: i32`）の対象の型の診断を確かめたassertを、暫定診断の期待へ切り替える。
  - 対象の型の診断文の変化に合わせ、`src/semantic/tagged_unions.rs` の単体test（bool対象）、汎用関数の宣言時検査のtest（型仮引数の対象、`i32` 対象）の期待を更新する。
  - 完了時には単体testで、`match (1) { 1u8 => .. }` の型不一致、`u8` の `1`・`0x1`・`1u8` の同値、`-0`・`256`・`1i8` の拒否、`i64` 最小値の受理、各形の不一致、`match (1) { E::V(x) => x, _ => 0 }` が1件だけになることが確かめられ、更新した既存testを含めて `cargo test` 全体と互換比較（目録に追記した変化だけ）が通る。
  - _Boundary: MatchTyping, PatternTyping, Validation_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.3, 2.4, 2.6, 2.7, 2.10, 2.11, 2.12, 2.14, 5.4_

- [x] 4.2 束縛の重複・候補間の一致・代表束縛・観察の束縛を検査する
  - 束縛集合を下から作り、候補の組み合わせごとの重複を既存の再宣言の文言で2回目の出現に報告する。複数候補では名前集合が違う候補と、確定した型が違う出現を設計の文言で1件ずつ報告する。失敗した位置の束縛は型比較から除き、名前ごとに最初に確定した型を外側の比較へ渡す。
  - 各名前の最も左の出現を代表とし、代表だけを既存の束縛登録へ渡す。他の候補の出現は代表を指す。
  - 観察のmatchで、move型またはcopyと保証できない型の値を名前で束縛した位置を既存の文言で診断する。move型の位置のvariant pattern・literal・`_` は許す。armの先頭の名前（対象全体）も同じ規則にする。
  - 完了時には単体testで、`(x, x)`・`(x | x, x)` の拒否、`(0, x) | (x, 1)` の受理、名前集合・型の不一致の位置、`F::A(x) | E::B(x)` と入れ子の確定型の例、代表Spanが最も左であること、観察の受理と拒否が確かめられる。
  - _Boundary: PatternTyping_
  - _Requirements: 2.2, 2.14, 3.1, 3.2, 3.3, 3.4, 6.3, 6.4_

- [x] 4.3 汎用関数の宣言時に無効になったpatternを具体化へ持ち越す
  - 宣言時の検査で無効になったpatternの位置を、既存の無効な対象の位置と同じ経路で具体化の検査へ渡す。具体化ではその位置を診断なしの解決失敗として扱い、網羅性も判定しない。
  - 完了時には、`b: Box<T>` に対する `match (b) { Box::Some(0) => {}, Box::None() => {} }` を `T = i32` で具体化しても宣言時の1件だけになり、観察で `T` の値を束縛した関数が未具体化・copy型・move型の具体化のいずれでも宣言の位置の1件だけになることがtestで確かめられる。
  - _Boundary: MatchTyping_
  - _Requirements: 2.10, 2.14, 6.4_

- [x] 5. 網羅性と到達しない候補を判定する
- [x] 5.1 (P) usefulnessと候補ごとの到達判定を実装する
  - Task 4.1が作った網羅性判定の子moduleの中だけで、解決済みpatternの木と型を入力にした判定を実装する。構築子の集合（bool・enum・タプル・整数・構築子を持たない型）、行列の特殊化・既定行列・複数候補の展開による有用性判定を作る。整数は値ごとに行をまとめ、完全性は値の個数を `u128` で `2^bits` と比べる。
  - 到達判定は上のarmから順に行い、判定後にarmを行列へ加える。複数候補のarmでは、祖先の候補を経路に固定した問い合わせと、各段で前の候補だけに置き換えた除外行で、すべての候補を判定する。
  - この段階は型検査へ接続しない。Task 4.2・4.3と並行してよい（触るfileが重ならない）。
  - 完了時には合成した木の単体testで、bool・enum・タプル・入れ子Option/Resultの網羅、`u8` 256値の網羅、要件5.3の3つの例、`(0 | 1, false) | (_, _)` の内側 `1` の到達、`(0, _) | (0, false | true) | (_, _)` の3件、`u64`・`i64` の個数比較が溢れないことが確かめられ、`u8` 全列挙の判定時間が記録される。
  - _Boundary: Coverage_
  - _Depends: 4.1_
  - _Requirements: 5.1, 5.3, 5.4_

- [x] 5.2 反例と網羅性・到達性の診断文を作る
  - 反例をpatternの書き方で作る。enumは同じmoduleなら名前、直接importしたmoduleなら `import名.名前` で型引数なしに書き、構築子が一度も現れなかった列だけを `_` に戻す。整数の反例は列の型の値域から設計の規則で選ぶ。
  - 設計の表どおり、旧形式の不足variant一覧（反例付き）、それ以外の非網羅、旧文言の到達しないvariant・arm、候補の到達しない診断を、それぞれ指定の位置で作る。
  - 完了時には単体testで、`u8` 255値の残り1値、`i8` の `0..=127` に対する `-1`、boolの `true` だけに対する `false`、旧形式になる条件とならない条件、直接importしていないmoduleのenumの `_`、各診断の位置（候補・variant名・pattern全体）が確かめられる。
  - _Boundary: Coverage_
  - _Requirements: 5.1, 5.2, 5.3_

- [x] 5.3 網羅性の判定を型検査へ接続し、1段の判定を取り除く
  - 文matchと式matchの両方で、全armの後に網羅性と到達性を判定し、旧来の1段の判定を削除する。対象またはどれかのpatternが解決できなかったmatchと、暫定診断を出すmatch（旧形式でないmatch）では判定しない（共通の規則）。網羅性の診断は本流の診断と別のリストに貯める。合流の本来の位置はTask 6で移すので、この段階では所有検査より前の暫定の位置で本流へ足し、出力される診断の集合を変えない。
  - 型・束縛・本体の検査が通れば、網羅性の診断があってもMatchSiteを記録する。
  - 旧形式のmatchについて、既存testの期待（`missing variant(s)` の部分一致、`already covered`、`unreachable \`match\` arm` とその位置）が通るようにし、文言の変化は旧形式の非網羅への反例の追加だけにする。この追加を目録の「期待される変化」に明記する。解決できなかったmatchの網羅性・到達性を判定しなくなることで消える派生診断（`A::One()` の後の別enumの `B::One()` での不足variant `Two`、payload個数を誤った `E::Pair(x)` の後の `E::Pair(a, b)` の重複。`src/semantic/tagged_unions.rs` の該当する既存test）は、型と個数の診断だけを期待する形に更新し、該当する入力があれば目録の「期待される変化」に追記する。patternか束縛に診断がある（重複束縛、観察でのmove payloadの束縛を含む）armを持つmatchも、解決できなかったmatchとして網羅性・到達性を判定しない。そのため、それと独立した不足variant・到達しないvariantの診断も出なくなる（宣言時に無効になったpatternの扱いと同じ）。
  - 完了時には既存testと `docs.py` の網羅表検査と互換比較（明記した変化だけ）が通る。
  - _Boundary: MatchTyping, Coverage, Validation（接続のintegration task）_
  - _Depends: 4.2, 5.2_
  - _Requirements: 2.14, 5.1, 5.2, 5.3, 5.4, 7.3_

- [x] 6. 所有検査を束縛表へ接続し、網羅性の診断で止めない
  - 所有検査がpatternのASTではなくMatchSiteの束縛表を読み、move型の束縛を代表ごとに1つの新しい所有値として扱う。対象全体の消費、armの入口状態、束縛の除去、合流、loop・短絡・`defer` の扱いは変えない。
  - 網羅性の診断を所有検査の後で本流へ合流し、合流をすべての検査経路（単一file・module・汎用関数の宣言時検査と具体化の検査）で行う。同じSpanの型の誤りは本流に残り、従来どおり関数を飛ばす。
  - 完了時にはtestで、非網羅のmatchの後で消費済み変数を使う関数が2件を報告し、到達しないarmの中の所有の誤りも報告され、値位置の非網羅matchで全armがUnitの関数は従来どおりの診断になり、既存の所有・参照のtestと `docs.py` の網羅表検査と互換比較が通る。
  - _Boundary: Ownership, MatchTyping（合流位置の移動を含むintegration task）_
  - _Requirements: 5.4, 6.1, 6.2, 6.5, 6.6_

- [x] 7. 判定条件と束縛の取り出しを生成し、一般のpatternを公開する
- [x] 7.1 判定条件と束縛の取り出しを木から生成し、構造を検査する
  - 判定と取り出しを、文字列にする前の木（Test・And・Or・Select・Read）として組み立てる。深さ優先・左から右の `&&`、候補の `||`、bool・整数・tagの比較、候補ごとの `?:` による束縛の取り出し、armの先頭の名前による対象全体の取り出し、観察のpointer経由の読み取りを、設計の括弧と定数の規則で文字列にする。
  - 設計の構造検査 (a)〜(e) を単体testとして実装する。読み取りへ至る経路の事実によるtagの確定、候補の枝の中だけでの読み取り、`UINT64_C`・`INT64_C` 以外の関数呼び出しとtrap helperの不在、1項の条件の括弧なし、文字列を木へ読み戻した一致を確かめる。
  - 完了時には、入れ子enum・タプル・bool・整数・複数候補・観察の代表的な木について構造検査が通り、旧形式の生成Cが互換比較で一致する。
  - _Boundary: MatchEmission_
  - _Requirements: 3.3, 3.4, 4.2, 4.3, 4.4, 6.3, 6.5, 7.3_

- [x] 7.2 評価計画を一般の対象へ広げ、暫定診断を取り除く
  - タプル・整数・boolの所有対象のtempと、一般のpatternの束縛のtemp要求を作り、暫定診断を削除する。網羅性・到達性の判定をすべてのmatchへ広げる。
  - C出力の対象の取り込みとmemberの参照（所有のタプル・整数・boolの対象tempの代入、対象全体を指す位置の式）をenum以外の対象へ広げ、7.1で作った判定と取り出しを実際の文match・式matchの生成へつなぐ。
  - 暫定診断の文字列 `general match patterns are not supported yet` をsource全体で検索し、それを期待するtestをすべて本来の結果（受理、または網羅性などの本来の診断）へ書き換える。例えば `match (x) { 1 => 1 }`（`x: i32`）は非網羅の診断になる。暫定診断を期待として追記した目録の「期待される変化」も、本来の結果へ書き換える。
  - 要件冒頭のprogramを公開compile入口からgccで実行し、終了値42を確かめるsmoke testを足す。
  - 完了時には暫定診断の文字列がsourceとtestに残らず、`cargo test` 全体と `docs.py` の網羅表検査と互換比較（明記した変化だけ）が通る。
  - _Boundary: EvaluationPlans, MatchTyping, MatchEmission, Validation（公開のintegration task）_
  - _Requirements: 1.1, 1.6, 2.8, 7.3_

- [x] 7.3 公開compile入口で受理・拒否・実行を検証する
  - 公開compile入口とgcc/clang（`-std=c11 -Wall -Wextra -Werror -pedantic-errors`）の結合testを作る。`(0, x, _) | (_, 1, x)` に `(0, 1, 9)` で `x == 1`、本体で元の値を更新しても束縛が変わらない、上から順の選択と非選択armの未実行、対象の副作用が1回、観察の添字の境界停止が通常の規則どおり、式・文・`defer` 内のmatch、generic instanceと宣言時の検査、move payloadの再所有とmatch後の使用の拒否、module修飾のpattern、hostedとfreestandingの生成Cがともにcompileできることを確かめる。
  - 拒否例は単独違反で1件になり、後続の独立した宣言が回復することを確かめる。
  - 完了時にはこの結合testがgcc/clangの両方で通る。
  - _Boundary: Validation_
  - _Requirements: 1.4, 1.6, 2.3, 2.12, 2.14, 3.3, 3.4, 4.1, 4.2, 4.3, 4.4, 6.1, 6.2, 7.4_

- [x] 8. (P) 一般のpatternの実行matrixを作る
  - `tests/match_patterns/` に、`mp_run` をexportするfixture、module修飾patternのsupport module、既存driverをmacroで再利用するdriver、固定oracle、`-SuiteDirectory $PSScriptRoot` を渡すrunner wrapperを設計どおりに作る。fixtureはtrace関数と停止関数を `extern "C"` で宣言する。
  - oracleは、入れ子enum・タプル・bool・整数（`u8` 境界、`i64` 最小値、`u64` 最大値）・候補の束縛選択・観察でのmove位置の検査・非選択payloadを読まないこと・式/文・`defer`・停止の順序を、fixtureの定数と規則から決める。実行結果から作らない。
  - 完了時には `-Probe` の1構成が通り、続いて32構成（gcc/clang × C99/C11/C17/C23 × O0/O2 × hosted/freestanding）が全ケース通り、freestandingで停止を期待しないケースにtrap出力がない。
  - _Boundary: Validation_
  - _Depends: 7.2_
  - _Requirements: 1.6, 3.3, 4.1, 4.2, 4.3, 4.4, 6.3, 7.4_

- [x] 9. (P) 利用者文書と文書例の検証を更新する
  - `docs/TAGGED_UNIONS.md` にpatternの節を足す。受理例（要件冒頭のprogram、タプルと整数、観察とmove payload）と拒否例（非網羅の反例、到達しない候補、候補の束縛不一致、guard）を、終了値・診断つきの完全なprogramで載せる。未提供の一覧を設計どおりに更新する。
  - `docs/LANGUAGE_SPEC.md`（冒頭、観察matchの記述、Phase 5の「一般のpatternは未実装」）、`docs/GENERIC_TYPES.md` の観察の記述、`.kiro/steering/product.md`・`roadmap.md` の「一般のpatternは未実装」を更新する。
  - `tests/tagged_unions/examples.json` に例を足し、すべての拒否例に `message` を付ける。`docs.py` の件数定数を合わせ、拒否例のstderrの `error:` 行が `message` を含むことも検査する。
  - 完了時には `docs.py` がPASSし、拒否例の `message` を1文字変えると失敗することを確かめる。
  - _Boundary: UserDocumentation, Validation_
  - _Depends: 7.2_
  - _Requirements: 8.1, 8.2, 8.3_

- [x] 10. 機能全体を検証する
  - 標準検証 `pwsh -NoProfile -File tests/run_compact.ps1` を単独で実行し、全群の結果とログを記録する。
  - 互換比較を最終版で実行し、差が目録に明記した変化だけであることを確かめる。
  - `tests/match_patterns`・`tests/tagged_unions`・`tests/standard_option_result`・`tests/generic_types` の32構成matrixと、`tests/tagged_unions/docs.py`・`tests/generic_types` の文書例検査を直列に実行する。
  - `cargo fmt --check` とwarnings-deniedのclippyを通す。Task 1と同じ版・設定で変更したRustファイルを `cccc --no-cache --table` で測り、Coverageの再帰関数を含む変化を記録する。
  - 45基準と検証（test名・matrixのケース・文書例）の対応を確かめ、未実行の範囲を明記する。
  - 完了時にはすべての検証の終了コードが0で、記録した結果と対応表から各基準の証拠へたどれる。
  - _Boundary: Validation_
  - _Depends: 7.3, 8, 9_
  - _Requirements: 7.3, 7.4, 8.3_
