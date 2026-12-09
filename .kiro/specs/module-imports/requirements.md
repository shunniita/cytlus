# Requirements Document

本書は2026-11-05の工程進行委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮決定である。module構文・公開範囲・探索規則は利用者の正式承認を受けておらず、human_reviewed=falseのまま次工程へ進む。言語の公開面を大きく決めるため、実装の前に利用者の確認を受けることが望ましい。

## Project Description (Input)
Cytlusのプログラムを書く開発者は、関数とstructを複数のファイルへ分け、ファイル間で使う範囲を明示したい。現行の`cytlusc`は1つのsourceファイルだけを読む。rootのsourceから`import geometry;`で同じdirectoryの`geometry.cyt`を読み込み、`pub`を付けた関数とstructを`geometry.area(...)`の形で使えるようにする。詳細は[brief](brief.md)を参照。

## Introduction

1つのsourceファイルを1つのmoduleとし、ファイルの先頭の`import 名前;`で同じdirectoryにある`名前.cyt`を読み込む。importしたmoduleの`pub`付きの関数とstructは`名前.項目`で参照できる。生成Cは従来どおり1つのtranslation unitで、module間の同名の宣言は衝突しない。

## Boundary Context

- 対象: `import`宣言、moduleファイルの探索と読み込み、`pub`による公開、修飾付きの参照（式・型・structリテラル）、moduleごとの名前空間、循環・欠落・重複・非公開の診断、複数ファイルにまたがる診断の表示、生成Cの名前の衝突回避、CLIとcompile APIの複数ファイル対応、利用手順。
- 対象外: 未使用の宣言を生成Cから除く到達可能性の規則（後続spec）、moduleごとのtranslation unitと分割compile、入れ子のdirectory・検索path・package、`use`・別名・glob import・再公開、moduleの初期化、`pub`付きの`extern "C"`宣言、標準library。探索を同じdirectoryに限るのは初版の制限で、`core`等のlibrary tierを導入する後続specで検索pathを扱う。
- 隣接契約: 型検査・評価順序・停止規則・名前安全化・extern・export・repr(C)・freestandingの各契約をmoduleの中でもそのまま適用する。
- 互換性: `import`を含まない単一ファイルの入力は、受理・診断・C出力を変えない。`import`は既存の字句解析ですでにkeywordであり、そのまま使う。`pub`は予約語にせず、トップレベルの宣言の先頭でだけ意味を持つ。rootのファイル名はmodule名の規則に従わなくてよい。
- specの大きさ: 受入基準は約45件で、roadmapが避ける「数十項目」に近い。複数ファイルの診断の表示（4.1–4.4・4.6）を別specへ分ける案は、moduleの読み込みと名前空間なしには単独で使い道がなく、分けても検証面積が減らないため採らず、設計でtaskを細かく分ける。
- 名前の規則の例外: 既存の名前解決の方針では内側のscopeの宣言が外側の名前を隠せるが、importしたmodule名だけは同じファイルの宣言・仮引数・localで隠せない（`名前.項目`の解釈を一意にするため）。

## Requirements

### Requirement 1: importの宣言とmoduleの読み込み

**Objective:** As a Cytlus開発者, I want 別のファイルをmoduleとして読み込むこと, so that 関数とstructを複数のファイルへ分けられる。

#### Acceptance Criteria
1. When ファイルの先頭（他のトップレベル宣言より前）に`import 名前;`を書く, the Cytlus compiler shall importするファイルと同じdirectoryの`名前.cyt`をmoduleとして読み込む。
2. If `import`がほかのトップレベル宣言より後にある、`;`がない、名前が識別子でない、または名前の後に余分なtokenがある, the Cytlus compiler shall 不正なimport宣言ごとに1件の構文診断を出し、後続の独立した宣言を解析し、Cを出力しない。
3. If 同じファイルで同じmoduleを2回importする, the Cytlus compiler shall 2つ目のimportの名前の位置に診断を出し、Cを出力しない。
4. If module名がASCII英字で始まる英数字・underscoreの名前でない、またはCytlusの宣言名として使えない名前（keyword・予約名を含む）である, the Cytlus compiler shall importの名前の位置に診断を出し、Cを出力しない。
5. If importした名前とdirectory内のファイル名（拡張子を除く）が大文字・小文字を含めて完全に一致するファイルがない、または読み込めない, the Cytlus compiler shall importの名前の位置に、探したpathを含む診断を出し、Cを出力しない。
6. If importが循環する（moduleが直接または間接に自分自身をimportする、rootをimportする場合を含む）, the Cytlus compiler shall 循環を閉じるimportの名前の位置に、循環の経路を示す診断を出し、Cを出力しない。
7. When 同じファイルが複数のmoduleからimportされる, the Cytlus compiler shall そのファイルを1回だけ読み込み、1つのmoduleとして扱う。
8. When トップレベルの宣言の先頭以外で識別子`pub`を使う, the Cytlus compiler shall 通常の識別子として従来の宣言・参照規則を適用する。`import`は従来どおりkeywordで、識別子には使えない。

### Requirement 2: 公開と参照

**Objective:** As a Cytlus開発者, I want module外へ見せる宣言を選ぶこと, so that moduleの中の補助的な関数やstructを隠せる。

#### Acceptance Criteria
1. When トップレベルの関数定義またはstruct定義の直前に`pub`を書く, the Cytlus compiler shall その宣言をimportしたmoduleから参照できるようにする。
2. When 属性と`pub`を併せて書く, the Cytlus compiler shall 属性、`pub`、`fn`または`struct`の順（`#[export] pub fn`、`#[repr(C)] pub struct`）だけを受理する。
3. If `pub`を属性より前に書く、`pub`を関数・struct以外（`extern "C"`宣言を含む）に書く、または`pub`を重ねる, the Cytlus compiler shall `pub`の位置に1件の診断を出し、Cを出力しない。
4. When importしたmoduleの`pub`関数を`module名.関数名(...)`で呼ぶ, the Cytlus compiler shall 通常の関数呼び出しと同じ実引数・型・評価順序・停止の規則を適用する。
5. When importしたmoduleの`pub` structを型注釈・structリテラル・関数の仮引数と戻り値で`module名.struct名`として使う, the Cytlus compiler shall 同じmoduleで宣言したstructと同じ値の意味（コピー、fieldの読み書き、可変性）を適用する。`pub` structのfieldはstructと同じく参照できる。
6. When 式の中で`名前.名前 {`と書き、最初の名前がそのファイルでimportしたmoduleである, the Cytlus compiler shall それをstructリテラルとして解釈する。最初の名前がimportしたmoduleでない場合は、従来どおりfieldの参照として解釈し、`if a.b {}`・`while a.b {}`の意味を変えない。
7. If importしたmoduleの`pub`でない宣言を参照する, the Cytlus compiler shall 参照の位置に、その宣言が公開されていないことを示す診断を出し、Cを出力しない。
8. If importしていないmoduleの名前、またはimportしたmoduleに存在しない名前を修飾付きで参照する, the Cytlus compiler shall 参照の位置に未定義の名前の診断を出し、Cを出力しない。importしたmoduleがさらにimportしたmoduleは、importした側からは参照できない（再公開しない）。
9. If `pub`関数の仮引数・戻り値、または`pub` structのfieldの型に、同じmoduleの`pub`でないstructを使う, the Cytlus compiler shall その型注釈の位置に診断を出し、Cを出力しない。
10. When 別のmoduleの`pub`関数が、importしていないmoduleのstructの値を返す, the Cytlus compiler shall その値を型注釈なしの束縛・実引数・戻り値として受け渡し、fieldを読み書きすることを許す。そのstructの型名を書くには、そのmoduleのimportを要する。
11. When 同じmoduleの中の宣言を参照する, the Cytlus compiler shall 修飾なしの名前で従来どおり参照でき、`pub`の有無に左右されない。
12. When rootのファイルで`pub`を使う, the Cytlus compiler shall 宣言を通常どおり受理し、公開の効果を持たせない。

### Requirement 3: 名前空間と固定名

**Objective:** As a Cytlus開発者, I want module間で同じ名前を使えること, so that ファイルごとに名前の衝突を気にせず書ける。

#### Acceptance Criteria
1. When 異なるmoduleが同じ名前の関数またはstructを宣言する, the Cytlus compiler shall 両方を別の宣言として受理し、生成Cでは衝突しない名前を割り当てる。
2. If ファイル内のトップレベルの宣言・仮引数・local変数が、そのファイルでimportしたmoduleと同じ名前を持つ, the Cytlus compiler shall その宣言の名前の位置に診断を出し、Cを出力しない。
3. When 2つ以上のmoduleが同じ名前で、仮引数と戻り値の型がすべて同じ`extern "C"`関数を宣言する, the Cytlus compiler shall それらを同じ外部関数として受理し、生成Cでは1つの宣言だけを出力する。
4. If 2つ以上のmoduleの`extern "C"`宣言が同じ名前で異なるsignatureを持つ、いずれかのmoduleの`extern "C"`宣言と`#[export]`関数が同じ固定名を持つ、2つ以上の`#[export]`関数または`#[repr(C)]` structが同じ固定名を持つ、またはこれらの固定名が既存の規則で先頭31文字の有意範囲で衝突する, the Cytlus compiler shall 読み込み順で後の宣言の名前の位置に診断を出し、Cを出力しない。
5. If root以外のmoduleに`main`という名前の関数がある, the Cytlus compiler shall その名前の位置に診断を出し、Cを出力しない。rootに`main`がないことは従来どおり許す。
6. The Cytlus compiler shall moduleの中の宣言にも、既存の予約名・改名・固定名の規則を同じく適用する。

### Requirement 4: 診断と入出力

**Objective:** As a Cytlus開発者, I want 誤りがどのファイルのどこにあるか分かること, so that 複数のファイルを直せる。

#### Acceptance Criteria
1. The Cytlus compiler shall moduleの読み込み順を、rootを最初とし、各ファイルのimportを書いた順に深さ優先でたどり、各ファイルを初めて現れた位置で1回だけ数える順とする。
2. When importしたmoduleのファイルに誤りがある, the Cytlus compiler shall 診断に、rootのpathとして与えられた文字列のdirectory部分にmoduleのファイル名をつないだpath（区切りは`/`）と行・列を示し、Cを出力しない。rootのファイルの診断は、従来どおり与えられたpathをそのまま示す。
3. If いずれかのファイルに字句・構文の誤り、または読み込みの誤り（1.3–1.6）がある, the Cytlus compiler shall 読み込んだすべてのファイルの字句・構文と読み込みの診断だけを、読み込み順、ファイル内では位置の順に出力し、意味の診断を出さない。
4. When 字句・構文と読み込みの誤りがなく意味の誤りがある, the Cytlus compiler shall すべてのファイルの意味の診断を、読み込み順、ファイル内では位置の順に出力する。
5. When `cytlusc <root>`または`cytlusc --freestanding <root>`を実行する, the Cytlus compiler shall rootからimportをたどって全moduleを読み込み、1つのCを標準出力へ出す。
6. When compile APIの利用者がrootのsourceとimportされるmoduleのsourceをファイルを読まずに与える, the Cytlus compiler shall ファイルから読んだ場合と同じ受理・診断・C出力を返す。`import`を含まないsourceを渡す既存のcompile APIの呼び出しは、従来と同じ結果を返す。
7. When `import`を含まない単一ファイルをcompileする, the Cytlus compiler shall 従来と同じ受理・診断・C出力を維持する。
8. When moduleを含むprogramをcompileする, the generated C shall 1つのtranslation unitとして、各moduleの宣言を、型の依存の順序を保って含む。

### Requirement 5: 利用手順

**Objective:** As a Cytlus開発者, I want moduleの書き方を知ること, so that プログラムを分割できる。

#### Acceptance Criteria
1. When moduleの使い方を説明する, the project documentation shall `import`・`pub`・修飾付きの参照・ファイルの置き方の例と、compile commandを示す。
2. When 規則を説明する, the project documentation shall 探索が同じdirectoryだけでファイル名の完全一致を要すること、循環の禁止（moduleをまたぐ相互再帰の関数は1つのmoduleへまとめること）、再公開しないこと、`main`はrootだけであること、module名を宣言・仮引数・localで隠せないこと、同じsignatureの`extern "C"`は複数のmoduleで宣言できること、`#[export]`・`#[repr(C)]`の固定名がprogram全体で一意であること、`import`を含まない入力が変わらないことを示す。
3. When 対象範囲を説明する, the project documentation shall 未使用コードの除外、分割compile、入れ子のdirectory・package・検索path、`use`・別名・再公開を提供する機能として説明しない。

### Requirement 6: 検証

**Objective:** As a Cytlus開発者, I want 複数ファイルのprogramを実際のcompilerで確かめること, so that 名前の衝突や順序の誤りを実行で検出できる。

#### Acceptance Criteria
1. When 構文と意味の検証を行う, the project validation shall Requirement 1–4の各拒否条件と診断の順序の規則について、診断のファイル・位置・件数、Cの不出力を確認する。
2. When 実行の検証を行う, the project validation shall 複数のmoduleを持つprogram（同名の宣言、moduleをまたぐstructの値渡し、ひし形のimport、moduleの中の検査の停止、extern・exportとの併用を含む）を、gcc/clang×C99/C11/C17/C23×O0/O2の16構成でbuild/runし、各programの終了コードと標準出力が、同じ処理を1つのファイルに書いたprogramと一致することを確認する。
3. When 互換性を検証する, the project validation shall `import`を含まない既存の全入力の受理・診断・C出力（snapshot）の不変と、識別子`pub`の従来の利用、`if a.b {}`の従来の解釈を確認する。
4. When featureの検証を完了として記録する, the project validation shall 既存の標準検証を成功させ、対象revision・compiler version・完全command・stdout/stderr・終了コードと各構成の結果を保存する。
