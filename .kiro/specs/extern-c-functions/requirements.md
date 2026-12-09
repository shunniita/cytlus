# Requirements Document

初版の判断は2026-11-01の工程進行委任に基づく仮決定であり、利用者の個別選択・正式承認ではない。

## Project Description (Input)

組み込み開発者と既存C資産の保守者は、Cyanの関数からC側の実装を呼びたい。
現在は外部関数を宣言できない。固定幅整数とboolを値で受け渡すC関数を宣言し、
型を検査した呼び出しを生成CとC実装のlinkまで通せるようにする。

## Boundary Context

- 対象: 単独の外部C関数宣言、固定幅整数とboolの値渡し、Unit戻り値、既存の呼び出し規則、生成Cと外部Cの別translation unitによるlink。
- 対象外: CからCyanを呼ぶexport、repr(C)、pointer・参照・str・配列・struct・floatのABI、variadic、外部変数、module、linker操作を行うCLI。
- 外部実装は同じtarget ABIで、`intN_t`/`uintN_t`/`bool`/`void`の互換prototypeを提供する。サイズが同じだけでは十分でない。
- 外部Cは信頼境界であり、Cの未定義動作を起こさず、正常復帰時にCyanの実行前提（浮動小数の丸め環境を含む）を保つ必要がある。Cyan compilerだけでは外部定義との一致・メモリ安全性を検証しない。
- 初版で外部Cへの呼び出しを示す構文は`extern`宣言とする。`unsafe` block・所有権規則は別の設計で扱う。

## Requirements

### Requirement 1: 外部関数の宣言

**Objective:** As a Cyan開発者, I want 外部C関数の型を宣言すること, so that 既存C実装を名前で呼べる。

#### Acceptance Criteria
1. When トップレベルに`extern "C" fn name(parameter: Type, ...) -> Return;`を書く, the Cyan compiler shall 本体のない外部C関数宣言として受理する。
2. When 外部宣言の戻り値を省略する, the Cyan compiler shall `Unit`を返す関数として扱う。
3. If ABI文字列が`"C"`以外、ABIがない、宣言末尾の`;`がない、または本体を書く, the Cyan compiler shall 不正位置に構文診断を出し、Cを出力しない。
4. The Cyan compiler shall `extern`を予約語として扱い、宣言名として受理しない。
5. When 外部宣言の構文解析に失敗する, the Cyan compiler shall 既存の診断収集規則に従って後続の独立したトップレベル宣言を解析する。

### Requirement 2: 受け渡せる型と名前

**Objective:** As a Cyan開発者, I want ABIで渡す型とsymbolを明示すること, so that 宣言したC関数へ届く。

#### Acceptance Criteria
1. The Cyan compiler shall 外部関数の仮引数と戻り値に8種の整数型と`bool`、戻り値に`Unit`を受理する。
2. If 仮引数に`Unit`、仮引数または戻り値に対象外の型、または可変仮引数を書く, the Cyan compiler shall 宣言位置に診断を出し、Cを出力しない。
3. The Cyan compiler shall 外部関数と通常の関数を同じ名前空間で扱い、同型の外部宣言を含む重複宣言とstruct名との衝突を既存の宣言規則で拒否する。
4. The Cyan compiler shall 外部関数名をCyanの字面どおりのC symbolとして保持し、外部関数名を自動改名しない。
5. If 外部関数名がASCII英字で始まる英数字・underscoreの31文字以内の名前ではない、または既存のCtarget名前安全化規則で宣言を拒否する名前かファイルスコープで改名する名前である, the Cyan compiler shall その宣言名に診断を出し、Cを出力しない。
6. If 外部関数名が、既存規則で字面を保持する通常の関数名と先頭31文字の有意範囲で衝突する, the Cyan compiler shall 外部宣言名に診断を出し、通常の関数名は自動改名せず、Cを出力しない。
7. The Cyan compiler shall 改名結果とcompiler導入名を固定の外部関数名の有意文字範囲と衝突しないように割り当てる。

### Requirement 3: 呼び出しの型検査と評価

**Objective:** As a Cyan開発者, I want 外部関数も通常の関数と同じ呼び方をすること, so that 型や順序の規則を別に覚えず使える。

#### Acceptance Criteria
1. When 宣言の前後から外部関数を呼ぶ, the Cyan compiler shall 既存の実引数個数・型一致・整数リテラルの期待型・戻り値の使用規則を適用する。
2. When 外部関数名と同名のlocal束縛または仮引数が呼び出し位置で見える, the Cyan compiler shall 通常の関数と同じ名前解決規則を適用する。
3. The Cyan compiler shall 呼び出しの各実引数を左から各1回評価し、必要な値を得てから外部関数を1回呼ぶ。
4. If 先行する部分式が停止・非終了する, the Cyan compiler shall 後続の部分式や外部呼び出しを実行しない。
5. The Cyan compiler shall 短絡・分岐・ループ条件の実行回数を保持し、外部関数の呼び出しを別の実行経路へ移動しない。
6. If 外部関数自体が正常復帰しない, the Cyan compiler shall その後に評価されるCyanの処理を実行せず、外部の終了をCyan固有のtrapへ置き換えない。

### Requirement 4: C出力と利用手順

**Objective:** As a Cyan開発者, I want 生成Cを外部C実装とlinkすること, so that 実際のC資産を利用できる。

#### Acceptance Criteria
1. The Cyan compiler shall 外部関数をC99以降の互換prototypeとして宣言し、本体を出力せず、ゼロ引数を`void`とする。
2. The Cyan compiler shall 外部Cの実体やlinkerの設定がない場合にも、型が正しいCyanからCソースを出力する。
3. The Cyan compiler shall 参照されない外部宣言だけでは外部定義のlinkを必要としないCを生成する。
4. The project documentation shall 宣言とC実装の型の対応、実際のcompile/linkコマンド、信頼境界、対象外の型・標準名、未使用のCyan関数内の外部参照もlink依存になる現制約を示す。
5. The Cyan compiler shall `extern`を宣言名に使っていない既存のCyan入力のC出力を変えない。

### Requirement 5: 実生成物の検証

**Objective:** As a Cyan開発者, I want 生成したままのCと外部実装で動作を確認すること, so that 宣言の形だけの対応で終わらない。

#### Acceptance Criteria
1. The project validation shall 未改変の生成Cと別のC実装をgcc/clang、C99/C11/C17/C23、O0/O2で個別にbuild/link/runし、型の端値、bool、Unit、前方宣言、評価順序、外部終了、31文字境界、通常関数との衝突拒否とhelperの衝突回避を検証する。
2. The project validation shall 既存の標準検証を成功させ、失敗診断・不正なABI・名前・型・重複の反例を検査する。
3. The project validation shall 実行対象revisionまたは入力hash、compiler version、完全command、stdout/stderr、終了コードと全16構成の実行結果を保存する。
