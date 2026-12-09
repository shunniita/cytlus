# Requirements Document

## Introduction

明示的なmove型により、資源を表す値を渡した後の再使用をコンパイル時に検出する。既存の型のコピー、評価順序、診断、標準Cへの変換を維持する。各規則は[工程進行の委任](workflow-delegation.md)によるagentの仮決定で、正式な利用者承認は保留する。

「move」は値の所有を渡し、元の束縛を以後使えなくする操作を指す。単独の式文`x;`では値を受け取る先がなく、その所有値を捨てる。この場合も元の束縛は使えなくなるが、資源の解放は呼び出さない。「利用可能」は、関数の入口からその箇所に到達しうるすべての解析経路で、束縛が値を持つことを指す。条件式の相関や関数の内部の成否を推測しない。`return`後の経路を合流に含めず、`&&`・`||`では右辺を実行しない経路も扱う。一般の初期値なし宣言は追加しない。

## Boundary Context

- **In scope**: move型の宣言と伝播、値全体の移動、再初期化、経路ごとの再使用検査、参照とdeferとの整合、moduleをまたぐ使用。
- **Out of scope**: 資源の自動解放・解放漏れの拒否、部分move、move型の配列、move型のC ABI、allocator、slice、所有する文字列、Option/Result、errdefer、break/continue。
- **Adjacent expectations**: 参照は仮引数だけに置く既存の規則を使う。外部Cでの参照・NULLの規則は決めない。fieldの可視性は変えず、copy可能なhandleを取り出してCへ渡すコードの正しさは利用者の責任とする。

## Requirements

### Requirement 1: move型の宣言と型の分類
**Objective:** As a 資源型の作成者, I want コピーできない型を明示したい, so that 既存programのコピーの意味を変えずに所有を表せる。

#### Acceptance Criteria
1. When トップレベルのstructに引数なしの`#[move]`属性を書く, the Cytlus compiler shall そのstructをmove型として受理する。空structと`#[move] pub struct`も含む。
2. When structが直接または入れ子のfieldとしてmove型を含む, the Cytlus compiler shall 属性の有無にかかわらずそのstructをmove型として扱う。宣言順とmoduleの配置によって結果を変えない。
3. The Cytlus compiler shall move型を含まない既存の整数・浮動小数・bool・str・struct・固定長配列のコピーの意味を維持する。
4. If `#[move]`が重複する、引数や値を伴う、またはstruct以外に付く, the Cytlus compiler shall 属性の誤りを診断し、Cを出力しない。`move`は属性名の位置だけで特別扱いし、通常の識別子としての既存の使用を維持する。
5. If 配列の要素型がmove型またはmove型を含む型である, the Cytlus compiler shall 配列型を記述した箇所を診断し、Cを出力しない。local・field・仮引数・戻り値と入れ子の配列を含む。
6. If `#[repr(C)]`structに`#[move]`が付く、またはそのfieldがmove型を含む, the Cytlus compiler shall C互換structにmove型を含められないことを診断し、Cを出力しない。

### Requirement 2: 値全体の移動と再初期化
**Objective:** As a 資源型の利用者, I want 所有値を関数や変数へ渡せるようにしたい, so that 同じ所有値を二度消費しない。

#### Acceptance Criteria
1. When 利用可能なmove型のlocalまたは値仮引数を値として評価する, the Cytlus compiler shall 初期化・代入の右辺・値の実引数・戻り値・structのfield初期値・式文において値全体を移動し、元の束縛を利用不可にする。移動自体に`let mut`は要求しない。
2. When move型のstruct literalまたは関数の戻り値を値として使う, the Cytlus compiler shall 新しい所有値として受理する。literalの各fieldの評価と関数呼び出しは既存の順序に従って一度ずつ行う。
3. If 利用不可のmove型の束縛を値として使う、そのfieldを読む・書く、または参照として渡す, the Cytlus compiler shall その使用箇所を診断し、Cを出力しない。
4. When move型の`let mut`localの全体へ有効な値を代入する, the Cytlus compiler shall 右辺の評価後にそのlocalを利用可能にする。移動済みの状態と分岐で移動されたかもしれない状態の両方から再初期化できる。左辺の束縛指定は、古い値の読み出しとみなさない。
5. If 不変localまたは値仮引数へ再代入する, the Cytlus compiler shall move後でも既存の不変性の規則で拒否する。
6. When 利用可能なmove型の値を別の値で上書きする、値を捨てる、またはscopeを抜ける, the Cytlus compiler shall 自動の解放処理を挿入せず、未消費であることだけを理由に拒否しない。
7. When 同一の式が複数の値を扱う, the Cytlus compiler shall 左から右の既存の評価順序で移動と使用を検査する。`f(x, x)`の二度目の移動、移動後のfield読み出しを拒否し、移動前にcopy可能なfieldを読むことを許す。

### Requirement 3: 部分値と参照の境界
**Objective:** As a 資源型の利用者, I want fieldの操作と借用の限界を明確にしたい, so that 部分的に消費された値や借用先からの所有の流出を作らない。

#### Acceptance Criteria
1. If move型のfieldをstructから取り出して値として移動しようとする, the Cytlus compiler shall 部分moveとして拒否する。local・値仮引数・参照仮引数・一時値を起点とする場合を含む。
2. When 利用可能なmove型の値のcopy可能なfieldを読む, the Cytlus compiler shall コピーとして受理し、元のmove型の束縛を利用可能のまま保つ。
3. When 利用可能なmove型の値のcopy可能なfieldを更新する, the Cytlus compiler shall 通常localでは`let mut`、参照仮引数では`&mut T`という既存の権限に従って受理する。右辺の評価でrootの所有値を移動した後にfieldへ書き込む形は拒否する。
4. If move型のfieldを代入で置き換える, the Cytlus compiler shall local・値仮引数・参照仮引数のどれを起点とする場合も初版では拒否する。move型はlocal全体への代入またはstruct全体の構築で扱う。
5. When 利用可能なmove型のlocal・値仮引数、またはそのfieldを`&T`か`&mut T`の実引数として渡す, the Cytlus compiler shall 既存の場所・権限・重なりの規則に従って受理し、その借用では所有値を移動しない。
6. If move型の参照仮引数そのものを値として移動する、または参照先のmove型全体を代入で置き換える, the Cytlus compiler shall 拒否する。copy可能なfieldの読み書きと、同じか弱い権限での再借用は許す。
7. If 一つの呼び出しが受け取る参照の場所と、別の実引数の評価が移動する所有値の場所が重なる, the Cytlus compiler shall 読み取り参照か可変参照か、実引数の記述順にかかわらず拒否する。入れ子の呼び出しによる移動も含み、重なりの判定は既存の参照の場所の規則に従う。

### Requirement 4: 分岐・短絡・ループの検査
**Objective:** As a 資源型の利用者, I want 制御の流れに沿って使用が検査されてほしい, so that 実行経路によって移動後の値が使われる誤りを避けられる。

#### Acceptance Criteria
1. When ifの複数の経路が合流する, the Cytlus compiler shall 合流へ到達する全経路で利用可能な束縛だけを利用可能とする。elseがない場合は本体を実行しない経路を含め、returnで終わる経路は含めない。
2. When `&&`または`||`の右辺が値を移動する, the Cytlus compiler shall 右辺を評価しない経路と評価する経路を合流させる。右辺内では左辺による移動を先に反映する。
3. When whileまたはforが同じ束縛を複数回評価しうる, the Cytlus compiler shall 次の反復へ達する経路で移動済みのままになる所有値の再使用を拒否する。各反復で宣言して初期化するlocal、次の反復前に再初期化するlocal、returnにより反復へ戻らない経路の消費は許す。
4. When loopの後の状態を検査する, the Cytlus compiler shall 初回の条件不成立で本体を実行しない経路と、一回以上反復して条件不成立で抜ける経路を合流させ、全終了経路で利用可能な束縛だけを利用可能とする。条件の評価による移動も反映し、forの初期化は一度、条件・本体・更新は既存の順序で検査する。
5. The Cytlus compiler shall 条件間の相関、整数値による反復回数、呼び出し先から戻るかどうかを推測しない。分岐と短絡はliteral条件でも両経路を検査するが、`while true`および条件なし・`true`条件のforには条件偽による後続経路を作らない。
6. When returnまたは条件偽の経路を持たないloopの後に文がある, the Cytlus compiler shall そこからの所有状態を到達可能な後続へ混ぜない。到達不能な文に対する既存の構文・名前・型の検査は維持する。
7. When 内側のscopeで同名の束縛を宣言する, the Cytlus compiler shall 別の所有値として扱い、内側の移動や再初期化で外側の束縛の状態を変えない。既存のdeferとshadowingの制限は維持する。

### Requirement 5: deferによる消費と保護
**Objective:** As a 資源型の利用者, I want deferで所有値を後始末できるようにしたい, so that scopeの脱出時の順序を明示しつつ移動後の使用を防げる。

#### Acceptance Criteria
1. When deferがその外で宣言されたmove型の束縛を読み出す・参照する・消費する文を登録する, the Cytlus compiler shall その外側の束縛を、当該deferが実行されるまで移動できないものとして扱う。fieldだけの使用もrootの所有値を保護し、returnの値としての移動も禁止する。defer内で宣言するlocalは登録時の保護の対象にしない。
2. If deferを登録する時点でそれが使う外側のmove型の束縛が利用不可である, the Cytlus compiler shall defer内の該当使用を診断し、Cを出力しない。登録より後の再初期化を期待した登録は許さない。defer内のlocalは実行順に初期化と移動を検査し、`defer { let y = make(); consume(y); }`を許す。
3. When blockの通常終了またはreturnでdeferを実行する, the Cytlus compiler shall returnの値を先に評価し、内側blockから逆順にdeferを検査する。各deferは自分による保護だけを外し、未実行のdeferによる保護を維持し、消費後の状態を次のdeferへ引き継ぐ。
4. When defer内でmove型の値を値渡しして消費する, the Cytlus compiler shall それを許し、そのdeferの実行後に元の束縛を利用不可にする。外側scopeの束縛を消費した場合は外側の後続にも反映する。
5. When `defer consume(x); defer inspect(&x);`の順で登録する, the Cytlus compiler shall 後に登録した`inspect`が先に実行され、その後`consume`が消費するものとして受理する。`defer inspect(&x); defer consume(x);`という記述順と、同じ所有値を二度消費するdeferは拒否する。
6. When 有効なdeferが保護するmove型localの全体を有効な値で再代入する、またはcopy可能なfieldを更新する, the Cytlus compiler shall 既存の可変性の規則に従って受理する。deferは実行時の値を使い、上書き前の値を自動解放しない。
7. The Cytlus compiler shall 検査の失敗による停止、外部Cから戻らない場合、defer内のreturn/deferの拒否について既存のdeferの規則を維持する。

### Requirement 6: C出力・module・互換性
**Objective:** As a 組み込み開発者, I want 所有の検査を実行時の負担なしに使いたい, so that 既存のCとの接続と予測可能な出力を維持できる。

#### Acceptance Criteria
1. When move型を使う有効なprogramを変換する, the Cytlus compiler shall 標準C99以降の通常のstructと値渡しで同じ値・副作用の順序を実現し、所有状態の実行時flag・自動破棄・heap確保を追加しない。hostedとfreestandingの双方で成立させる。
2. When moduleで公開されたmove型またはmove型を含むstructを別moduleから使う, the Cytlus compiler shall 同じ移動と診断の規則を適用する。生成Cに必要な宣言を保持し、既存の非公開・名前解決・未使用宣言の除外を維持する。
3. If `extern "C"`または`#[export]`の値の仮引数・戻り値がmove型である, the Cytlus compiler shall 外部C境界で未対応であることを診断し、Cを出力しない。Cへ渡せる型の範囲を拡張しない。
4. When move属性とmove型を含まない既存programを変換する, the Cytlus compiler shall 受理・診断・生成Cを維持する。新しい予約語を追加しない。
5. When 所有に関する不正な使用を診断する, the Cytlus compiler shall 既存の構造化診断・source位置・module pathの形式を使う。単独の違反fixtureでは当該違反一件を報告し、Cを出力せず、後続の有効な独立宣言まで失わない。

### Requirement 7: 利用例と検証
**Objective:** As a 利用者と保守者, I want 移動の規則と保証の限界を例と検証で確認したい, so that 資源を解放する責任とコンパイラが検出する誤りを区別できる。

#### Acceptance Criteria
1. The Cytlus project shall 属性・暗黙のmove型伝播・値渡し・戻り値・再初期化・参照・分岐・ループ・deferの受理例と拒否例を利用文書に示し、受理例を実際に実行する。
2. The Cytlus project shall 自動解放と解放漏れの検査がないこと、copy可能なhandleと外部Cの操作は保証の外であること、配列・部分move・C境界・参照越しの置換が初版では未対応であることを明記する。
3. The Cytlus project shall 要件1〜6の受理と拒否を契約テストへ対応付け、診断の位置・件数・C不出力、module、shadowing、再帰、短絡、loopとdeferの組み合わせを検証する。defer内localの初期化と消費・内部shadowingは受理例とし、外側の移動済みの値を使うdeferは拒否例とする。
4. The Cytlus project shall 実生成Cの値と副作用の順序を、gcc/clang × C99/C11/C17/C23 × O0/O2の16構成とhosted/freestandingで検証し、完全なcommand・入力hash・stdout/stderr・終了コードを保存する。
5. The Cytlus project shall 標準14段、参照・defer・評価順序と関連moduleの検証、既存全E2Eの変更前との比較、fmt・clippy・変更Rustの複雑度確認、全要件の対応付けと独立統合レビューを完了してから技術的GOを判定し、正式承認と区別する。
