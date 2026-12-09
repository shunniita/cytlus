# Requirements Document

本書は2026-11-05の工程進行委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮決定である。構文・field型・名前の規則は利用者の正式承認を受けておらず、human_reviewed=falseのまま次工程へ進む。

## Project Description (Input)
既存Cプロジェクトの保守者は、小さなstructをCとCytlusの間で値として受け渡したい。現行の`extern "C"`と`#[export]`は固定幅整数・bool・Unitしか受理せず、通常のstructは生成C上の名前が改名されうるため、C側から依存できる契約がない。structの定義に`#[repr(C)]`を付けると、書いた名前のままの宣言順のC互換structとして生成し、`extern "C"`と`#[export]`の引数・戻り値で値渡しできるようにする。詳細は[brief](brief.md)を参照。

## Introduction

structの定義に`#[repr(C)]`を付けると、C側が同じ定義を手書きして共有できるstructになる。struct名・field名はCytlusで書いた字面のままCへ出力され、fieldは宣言順に並ぶ。このstructは`extern "C"`関数と`#[export]`関数の仮引数・戻り値として値で受け渡せる。

## Boundary Context

- 対象: トップレベルのstruct定義への`#[repr(C)]`、field型の制限、struct名・field名の固定、`extern "C"`と`#[export]`の仮引数・戻り値での値渡し、別translation unitのCとの往復、利用手順。
- 対象外: float・配列・`str`・pointer・参照・通常structのC ABI、`packed`・`align`・`transparent`等の他のrepr指定、union・enum・ビットfield、header自動生成、module/import、可視性規則。`#[repr(C)]`はCytlus内での値の意味（コピー、fieldの読み書き、比較の可否）を変えない。
- 隣接契約: `extern-c-functions`と`c-export-functions`の既存のscalar ABI・固定symbol・評価順序・停止規則、`c-target-name-safety`の名前安全化、`array-value-semantics`の値のコピーを維持する。両specの要件本文は変更せず、ABI型の範囲だけを本機能が広げる。
- C側の利用前提: C側の利用者は、同じtag名・同じmember名を同じ順に持ち、Cytlusの型に対応するC型（`intN_t`・`uintN_t`・`bool`、入れ子には同じ条件を満たすstruct）のmemberを持つstruct定義と互換なprototypeを使い、同じtarget ABIでcompileする。Cの未定義動作（`bool` memberへ0・1以外の値を格納することを含む）を起こさない。layoutはCの規則とtarget ABIに従い、Cytlusが独自のpaddingやalignmentを定めない。C側の定義の不一致や未定義動作はCytlus compilerでは検出できない。

## Requirements

### Requirement 1: `#[repr(C)]`の指定

**Objective:** As a Cytlus開発者, I want C互換にするstructをソースで明示すること, so that C側と共有する型を通常のstructと区別できる。

#### Acceptance Criteria
1. When トップレベルの`struct Name { ... }`定義の直前に`#[repr(C)]`を書く, the Cytlus compiler shall その定義をC互換structとして受理する。
2. If `repr`の引数が`C`ちょうど1つではない（引数なし、空の括弧、`C`以外の名前、複数の引数、値の代入、末尾のcommaや文字列リテラルなどの余分なtokenを含む）, the Cytlus compiler shall 不正箇所に診断を出し、Cを出力しない。
3. If 同じstructに`#[repr(C)]`を複数付ける, the Cytlus compiler shall 重複した属性の位置に診断を出し、Cを出力しない。
4. If `#[repr(C)]`を関数定義・`extern "C" fn`宣言・field・仮引数・local宣言・文・式に付ける、または属性の後にstruct定義がない, the Cytlus compiler shall 不正な属性位置に診断を出し、Cを出力しない。
5. If `#[export]`と`#[repr(C)]`を並べて1つの定義に付ける、または`#[export]`をstruct定義に付ける, the Cytlus compiler shall 並びの順によらず、対象に合わない最初の属性の位置に診断を1件出し、Cを出力しない。
6. When 属性またはその対象の構文解析に失敗する, the Cytlus compiler shall 既存の診断収集規則に従って後続の独立したトップレベル宣言を解析する。
7. When 属性の外で識別子`repr`または`C`を使う, the Cytlus compiler shall 通常の識別子として従来の宣言・参照規則を適用する。

### Requirement 2: fieldの型

**Objective:** As a Cプロジェクトの保守者, I want C側で同じ型を書けるfieldだけを持つstructを得ること, so that 手書きのC定義と対応させられる。

#### Acceptance Criteria
1. When `#[repr(C)]` structのfieldに`i8`・`i16`・`i32`・`i64`・`u8`・`u16`・`u32`・`u64`・`bool`、または別の`#[repr(C)]` structを使う, the Cytlus compiler shall そのfieldを受理する。
2. If `#[repr(C)]` structのfieldに、前項以外の型（float、`str`、配列、`#[repr(C)]`のない通常struct、`Unit`）を書く, the Cytlus compiler shall そのfieldの型注釈位置に診断を出し、Cを出力しない。
3. If `#[repr(C)]` structがfieldを1つも持たない, the Cytlus compiler shall struct名の位置に診断を出し、Cを出力しない。
4. When `#[repr(C)]` structが別の`#[repr(C)]` structをfieldに持つ, the Cytlus compiler shall 既存のstructの包含規則（自己包含・循環の拒否、定義順によらない参照）を同じく適用する。

### Requirement 3: 固定名

**Objective:** As a Cプロジェクトの保守者, I want C側から見えるstruct名とfield名が固定されること, so that 手書きのC定義と生成物を対応させられる。

#### Acceptance Criteria
1. When `#[repr(C)]` structをCへ出力する, the Cytlus compiler shall struct名をstruct tagとtypedef名の両方に、各field名をmember名に、Cytlus上の字面のまま使い、自動改名しない。
2. If `#[repr(C)]` structの名前がASCII英字で始まる英数字・underscoreの31文字以内の名前ではない、既存のC target名前安全化規則で拒否する名前かファイルスコープで改名する名前である、またはC99・C11・C17・C23のいずれかの標準headerがobject-like macroとして定義する名前、または同規格の将来のライブラリ方針（C11 7.31等）がheaderのmacroとして予約する名前（接頭辞の形を含む）である, the Cytlus compiler shall struct名の位置に診断を出し、Cを出力しない。
3. If `#[repr(C)]` structのfield名がASCII英字で始まる英数字・underscoreの31文字以内の名前ではない、既存のC target名前安全化規則で拒否する名前かmemberとして改名する名前である、またはC99・C11・C17・C23のいずれかの標準headerがobject-like macroとして定義する名前、または同規格の将来のライブラリ方針（C11 7.31等）がheaderのmacroとして予約する名前（接頭辞の形を含む）である, the Cytlus compiler shall field名の位置に診断を出し、Cを出力しない。
4. If `#[repr(C)]` structの名前が`main`であり、同名の別の宣言がない, the Cytlus compiler shall struct名の位置に、C側の`main`関数と衝突するため使えないことを示す診断を出し、Cを出力しない。
5. If `#[repr(C)]` structの名前が通常関数・外部関数・公開関数・別のstructと同じCytlus宣言名を持つ, the Cytlus compiler shall 既存の名前空間・重複宣言規則で拒否する。
6. If `#[repr(C)]` structの名前が、既存規則で字面を保持する通常関数・通常struct・外部関数・公開関数の名前と、同一ではないが先頭31文字の有意範囲で一致する, the Cytlus compiler shall 宣言順によらず`#[repr(C)]` structの名前の位置に診断を出し、どちらの名前も自動改名せず、Cを出力しない。比較する名前の一方が31文字より短い場合は完全な名前で比較し、prefixであるだけでは衝突としない。
7. When 改名結果またはcompiler導入名を生成する, the Cytlus compiler shall `#[repr(C)]` structの固定名と衝突しない名前を割り当てる。
8. When `#[repr(C)]` structをCへ出力する, the generated C shall fieldをCytlusでの宣言順に並べる。

### Requirement 4: C関数との値渡し

**Objective:** As a Cプロジェクトの保守者, I want `#[repr(C)]` structをCの関数との間で値で受け渡すこと, so that 座標や範囲のような値を1つの引数・戻り値で扱える。

#### Acceptance Criteria
1. When `extern "C" fn`宣言の仮引数または戻り値に`#[repr(C)]` structを使う, the Cytlus compiler shall その宣言を受理し、呼び出しで値を渡し、返された値を受け取る。
2. When `#[export]`関数の仮引数または戻り値に`#[repr(C)]` structを使う, the Cytlus compiler shall その関数を受理し、Cからの呼び出しで値を受け取り、返す。
3. If `extern "C" fn`宣言または`#[export]`関数の仮引数・戻り値に`#[repr(C)]`のない通常structを書く, the Cytlus compiler shall 対象の型注釈位置に、`#[repr(C)]`が必要であることを示す診断を出し、Cを出力しない。
4. If `extern "C" fn`宣言または`#[export]`関数の仮引数・戻り値にその他の対象外の型を書く, the Cytlus compiler shall 対象の型注釈位置に、固定幅整数・bool・`#[repr(C)]` struct（戻り値では`Unit`も）が受理されることを示す診断を出し、Cを出力しない。
5. When `#[repr(C)]` structを`extern "C"`または`#[export]`の境界で受け渡す, the generated C shall Boundary ContextのC側の利用前提を満たす手書きstruct定義を使う別translation unitのCと、互換なprototypeで値を受け渡せるCを出力する。
6. When `#[repr(C)]` structの値を外部C関数へ渡す、または外部C関数から受け取る, the generated C shall 既存のscalar引数と同じく実引数を左から各1回評価し、受け取った値をCytlus側の独立したコピーとして扱う。

### Requirement 5: 通常のCytlus処理との統合

**Objective:** As a Cytlus開発者, I want `#[repr(C)]` structを通常のstructとしても使うこと, so that C互換の指定を追加しても既存の意味論を保てる。

#### Acceptance Criteria
1. When `#[repr(C)]` structをlocal・仮引数・戻り値・structリテラル・fieldの読み書き・配列の要素・通常structのfieldで使う, the Cytlus compiler shall 通常のstructと同じ名前解決・型検査・可変性・値のコピー・評価順序の規則を適用する。
2. If `#[repr(C)]` structの値に、通常のstructで受理しない演算（`==`・`!=`を含む）を適用する, the Cytlus compiler shall 通常のstructと同じ診断を出す。
3. When `#[repr(C)]`を含まない既存入力をcompileする, the Cytlus compiler shall 従来と同じ受理・診断・C出力を維持する。ただし`extern "C"`・`#[export]`の対象外の型に対する診断文は4.3・4.4に従い、その位置と件数は従来どおりとする。
4. When `#[repr(C)]` structと通常のstructが共存する, the Cytlus compiler shall 通常のstructの名前の改名規則とABIでの拒否を変えない。

### Requirement 6: 利用手順

**Objective:** As a Cプロジェクトの保守者, I want C側の書き方を知ること, so that 生成したCを既存アプリケーションに組み込める。

#### Acceptance Criteria
1. When `#[repr(C)]`の使い方を説明する, the project documentation shall Cytlusのstruct定義と対応する手書きのC struct定義・prototype、`#[export]`関数と`extern "C"`関数で値を受け渡す例、別translation unitのC `main`とcompile/link/run commandを示す。
2. When 利用前提を説明する, the project documentation shall 同じtag名・member名・member順と対応するC型（`intN_t`・`uintN_t`・`bool`、入れ子には同じ条件を満たすstruct）の定義、同じtarget ABI、互換prototype、Cの未定義動作（`bool` memberへ0・1以外を格納することを含む）の回避が利用者の責任であり、これらの不一致をCytlus compilerでは検出できないことを明記する。
3. When 対象範囲を説明する, the project documentation shall float・配列・`str`・pointer・通常structのABI、他のrepr指定、header自動生成を提供する機能として説明しない。

### Requirement 7: 実生成物と回帰の検証

**Objective:** As a Cytlus開発者, I want 宣言と実行の両方でC互換の契約を確かめること, so that 属性を受理するだけの対応で終わらない。

#### Acceptance Criteria
1. When C互換structの実行検証を行う, the project validation shall 未改変の生成Cと別translation unitのCをgcc/clang、C99/C11/C17/C23、O0/O2の全16構成で個別にbuild/link/runし、8整数型の端値とboolを含むfield、paddingを含むlayout（`u8`の後の`u64`、`bool`の後の`i32`など）、8 byte以下・9–16 byte・16 byte超のstruct、入れ子の`#[repr(C)]` struct、`#[export]`の仮引数・戻り値、`extern "C"`の仮引数・戻り値、C→Cytlus→Cの往復で値が保たれることを確認する。
2. When layoutの互換性を検証する, the project validation shall 全16構成で、生成Cを改変せずに取り込み、必要な外部C実装とlinkした計測用translation unit（または外部C関数を呼ばないCytlus入力）において、生成Cのstructと別tagの手書きC定義の`sizeof`・各fieldの`offsetof`が一致することを確認する。
3. When 不正入力を検証する, the project validation shall Requirement 1–4の各拒否条件（属性の形・重複・位置・混在、対象外のfield型、fieldなし、名前の文字種・31/32文字境界・予約名・改名対象・struct名とfield名の標準headerのmacro名・予約macro接頭辞・`main`・重複宣言・31文字衝突、ABIでの通常structとその他の型）について、診断位置、後続の独立宣言への回復、C出力の抑止を確認する。
4. When 互換性を検証する, the project validation shall 属性の外での識別子`repr`・`C`の従来利用、未対応の属性名の拒否、`#[repr(C)]`を含まない既存入力の受理・診断・C出力の不変を確認する。
5. When featureの検証を完了として記録する, the project validation shall 既存の標準検証を成功させ、対象revision・compiler version・完全command・stdout/stderr・終了コードと全16構成の実行結果を保存する。
