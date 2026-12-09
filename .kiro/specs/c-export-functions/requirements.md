# Requirements Document

本書は2026-11-01の工程進行委任に基づく担当agentの仮決定である。要件の独立レビューはPASS。構文・型・名前・mainの扱いは正式な利用者承認ではなく、human_reviewed=falseのまま次工程へ進む。

## Introduction

既存Cプロジェクトの保守者は、C側の`main`からCyanで書いた関数を呼びたい。通常の関数定義に`#[export]`を付け、Cから呼ぶ固定symbolとscalar ABIを明示できるようにする。現行の通常関数でも別translation unitとのlinkはできるが、この指定の構文と公開ABIの検証契約はない。

## Boundary Context

- 対象: トップレベルの通常関数定義への`#[export]`、8固定幅整数・`bool`の値渡し、`Unit`戻り値、固定名、診断、Cyan内の呼び出しとの共存、別translation unitのCからの利用。
- 対象外: `repr(C)`、pointer・参照・`str`・配列・struct・floatの公開ABI、variadic、外部変数、alias/link-name、生成header、DLL export属性、一般的なvisibility・module・reachability、freestanding profile、linkerを操作するCLI。公開signatureの制限は関数本体の通常のCyan型・機能を制限するものではない。
- 隣接契約: `extern-c-functions`の外部呼び出し、既存の型検査・評価順序・停止規則、Ctarget名前安全化を維持する。既存の予約名集合は本機能を理由に拡張しない。
- C側の利用前提: 同じtarget ABIと互換なprototypeを使用し、Cの未定義動作を起こさず、実行するCyan処理に必要なtarget・実行環境を満たす。関数本体が浮動小数演算を使う場合も既存の形式・丸め等の前提が適用される。scalar ABIの受理だけで任意のFP環境や外部コードの安全性を保証しない。
- `main`の仮決定: 初版のexportはCアプリケーションの入口以外の関数を対象とし、`#[export] fn main`は拒否する。これは汎用scalar ABIとhosted入口契約の混同を避ける境界であり、Cが`main`を一律禁止するという主張ではない。未指定の通常の`main`の扱いは変えない。

## Requirements

### Requirement 1: 関数の公開指定

**Objective:** As a Cyan開発者, I want Cから呼ぶ関数を明示すること, so that 公開ABIを持つ定義をソースで識別できる。

#### Acceptance Criteria
1. When トップレベルの通常の`fn name(...) ... { ... }`定義の直前に引数なしの`#[export]`を書く, the Cyan compiler shall その定義をCから呼べる公開指定付き関数として受理する。
2. When 公開指定付き関数の戻り値注釈を省略する, the Cyan compiler shall 既存の通常関数と同じく`Unit`戻り値として扱う。
3. If 属性名または閉じ区切りがない、`export`に引数や値を付ける、または属性の後に関数定義がない, the Cyan compiler shall 不正箇所に構文診断を出し、Cを出力しない。
4. If 同じ関数に`#[export]`を複数付ける, the Cyan compiler shall 重複した属性の位置に診断を出し、Cを出力しない。
5. If `#[export]`を`extern "C" fn`宣言・struct・field・仮引数・local宣言・文・式に付ける, the Cyan compiler shall 不正な属性位置に診断を出し、Cを出力しない。
6. If 未対応の属性名を書く, the Cyan compiler shall 属性名の位置に未対応であることを示す診断を出し、Cを出力しない。
7. When 属性またはその対象の構文解析に失敗する, the Cyan compiler shall 既存の診断収集規則に従って後続の独立したトップレベル宣言を解析する。
8. When 属性の外で識別子`export`を使う, the Cyan compiler shall 通常の識別子として従来の宣言・参照規則を適用する。
9. If `main`という名前の関数に`#[export]`を付ける, the Cyan compiler shall 関数名の位置に初版の公開指定ではアプリケーション入口を対象にしないことを示す診断を出し、Cを出力しない。

### Requirement 2: 公開signature

**Objective:** As a Cプロジェクトの保守者, I want 値の型が明確な公開signatureを得ること, so that 互換なC prototypeから関数を呼べる。

#### Acceptance Criteria
1. When 公開指定付き関数の仮引数と戻り値に`i8`・`i16`・`i32`・`i64`・`u8`・`u16`・`u32`・`u64`・`bool`を使う, the Cyan compiler shall これらを値で受け渡す公開signatureとして受理する。
2. When 公開指定付き関数の戻り値に`Unit`を指定する, the Cyan compiler shall Cの`void`戻り値と互換なsignatureとして受理する。
3. If 公開指定付き関数の仮引数に`Unit`、または仮引数・戻り値に対象外の型を書く, the Cyan compiler shall 対象の型注釈位置に診断を出し、Cを出力しない。
4. If 公開指定付き関数に可変仮引数またはvariadicを書く, the Cyan compiler shall その不正箇所に既存の仮引数規則に沿った診断を出し、Cを出力しない。
5. When 公開指定付き関数をCから呼ぶ, the generated C shall 各整数型を対応する`intN_t`・`uintN_t`、`bool`をCの`bool`と互換な引数・戻り値で受け渡す。
6. When 公開指定付き関数の仮引数がゼロ個である, the generated C shall C99以降で引数なしを表す`void`のsignatureを提供する。

### Requirement 3: 固定symbolと名前の安全性

**Objective:** As a Cプロジェクトの保守者, I want 呼び出すsymbol名が固定されること, so that 手書きのC prototypeと生成物を対応させられる。

#### Acceptance Criteria
1. When 公開指定付き関数をCへ出力する, the Cyan compiler shall 関数名のCyan上の字面をC symbolとして保持し、自動改名しない。
2. If 公開関数名がASCII英字で始まる英数字・underscoreの31文字以内の名前ではない、または既存のCtarget名前安全化規則で拒否する名前かファイルスコープで改名する名前である, the Cyan compiler shall 関数名の位置に診断を出し、Cを出力しない。
3. If 公開関数名が既存の通常関数・外部関数・structと同じCyan宣言名を持つ, the Cyan compiler shall 同じ型の宣言であっても既存の名前空間・重複宣言規則で拒否する。
4. If 公開関数名が、既存規則で字面を保持する別の通常関数名と先頭31文字の有意範囲で一致する, the Cyan compiler shall 公開関数名の位置に診断を出し、衝突する通常関数を自動改名せず、Cを出力しない。
5. When 比較する名前の一方が31文字より短い, the Cyan compiler shall その完全な名前で有意範囲を比較し、短い名前が他の名前のprefixであるだけでは衝突として拒否しない。
6. When 公開指定付き関数と外部C関数宣言が共存する, the Cyan compiler shall 双方の固定symbolを保持し、それらと通常名の先頭31文字の有意範囲の衝突を宣言順に依存せず拒否する。
7. When 改名結果またはcompiler導入名を生成する, the Cyan compiler shall 公開関数の固定symbolと先頭31文字の有意範囲で衝突しない名前を割り当てる。

### Requirement 4: 通常のCyan処理との統合

**Objective:** As a Cyan開発者, I want 公開した関数を通常の関数としても使うこと, so that Cからの入口を追加しても既存の意味論を保てる。

#### Acceptance Criteria
1. When 公開指定付き関数の本体を検査する, the Cyan compiler shall 通常の関数と同じ名前解決・型検査・戻り値検査・変数の可変性の規則を適用する。
2. When 定義の前後から公開指定付き関数をCyan内で呼ぶ, the Cyan compiler shall 通常関数と同じ実引数個数・型一致・整数リテラルの期待型・戻り値の使用・localや仮引数によるshadowingの規則を適用する。
3. When 公開指定付き関数が通常関数・別の公開関数・外部C関数を呼ぶ、または直接・相互再帰する, the Cyan compiler shall 既存の関数呼び出し規則を保ってこれらを受理する。
4. When 公開指定付き関数の本体を実行する, the generated C shall 既存の左から各1回の評価・短絡・分岐・loopの評価回数・再帰呼び出しごとの値保持・停止規則を維持する。
5. If 公開指定付き関数の処理がCyanの検査違反で停止する、外部Cの終了に達する、または正常復帰しない, the generated C shall 成功値を返して呼び出し元の後続処理へ進めず、既存の停止・外部終了の区別を保つ。
6. When 本機能が扱う属性構文を含まない既存入力をcompileする, the Cyan compiler shall 従来と同じ受理・診断・C出力を維持する。
7. When 公開指定付き関数と未指定の関数が共存する, the Cyan compiler shall 公開指定の追加を理由に未指定の関数を一律に`static`へ変えたり、隠したり、削除したりしない。

### Requirement 5: Cからの利用と信頼境界

**Objective:** As a Cプロジェクトの保守者, I want 生成したCを既存アプリケーションに組み込むこと, so that C側の入口からCyanの処理を利用できる。

#### Acceptance Criteria
1. When 公開指定付き関数を含み`main`を含まないCyanをcompileする, the Cyan compiler shall 別translation unitの互換なC callerからlinkして呼べるC99以降の関数定義を出力する。
2. When C callerやlinker設定がまだ存在しない, the Cyan compiler shall 型と名前が正しい公開指定付き関数からCソースを出力する。
3. When Cアプリケーションへの組込み手順を説明する, the project documentation shall 8整数型・`bool`・`Unit`・ゼロ引数の手書きの互換prototype、Cyan側に`main`を書かない例、別translation unitの実際のC `main`、compile/link/run commandを示す。
4. When 公開ABIの利用前提を説明する, the project documentation shall 同じtarget ABI・互換prototype・Cの未定義動作の回避・実行するCyan処理に必要な環境を示し、外部translation unitの不一致やメモリ安全性をCyan compilerだけでは検証できないことを明記する。
5. When 公開指定の範囲を説明する, the project documentation shall 未指定関数を非公開にする保証・自動header・DLL visibility・module/reachability・新しいlibrary modeを提供する機能として説明しない。
6. When 外部C呼び出しを含むCyanを組み込む手順を説明する, the project documentation shall 未使用のCyan関数内の外部参照もlink依存になり得る既存の制約を示す。

### Requirement 6: 実生成物と回帰の検証

**Objective:** As a Cyan開発者, I want 宣言と実行の両方で公開契約を確かめること, so that 属性を受理するだけの対応で終わらない。

#### Acceptance Criteria
1. When 公開ABIの実行検証を行う, the project validation shall 公開指定付きCyanから得た未改変の生成Cと別translation unitのC callerをgcc/clang、C99/C11/C17/C23、O0/O2の全16構成で個別にbuild/link/runし、8整数型の端値・bool・明示および省略Unit戻り値・ゼロ引数を検証する。
2. When 呼び出しの統合を検証する, the project validation shall C→公開Cyan→通常Cyan・外部Cの往復、Cyan内の前方呼び出し・直接再帰・相互再帰・評価順序・短絡・停止を観測し、通常関数と同じ結果を確認する。
3. When 不正入力を検証する, the project validation shall 属性の欠落部分・引数付き属性・重複・不正位置・未知の属性・公開`main`・対象外の型・可変仮引数・variadic・重複宣言・予約名・非ASCII・31/32文字境界・31文字衝突を拒否し、診断位置と後続の独立宣言への回復、およびC出力の抑止を確認する。
4. When 名前と互換性を検証する, the project validation shall 固定名の保持・短いprefixの非衝突・helperと改名結果の衝突回避・externとの共存・識別子`export`の従来利用・属性を含まない既存入力の回帰を確認する。
5. When featureの検証を完了として記録する, the project validation shall 既存の標準検証を成功させ、対象revisionまたは入力hash・compiler version・完全command・stdout/stderr・終了コードと全16構成の実行結果を保存する。
