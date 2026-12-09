# Requirements Document

本書は2026-11-09の工程進行委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮決定である。規則の元になる`.kiro/steering/ownership-review.md`の`OWN-DEFER`も仮決定で、利用者の正式承認を受けていない。`defer`を予約語にするため、実装の前に利用者の確認を受けることが望ましい。

## Project Description (Input)
Cytlusで外部Cの資源を扱う開発者は、関数の途中の`return`を含むすべての経路で後始末を書く必要があり、経路を足したときに書き忘れる。現行の`cytlusc`に`defer`はない。`.kiro/steering/ownership-review.md`の`OWN-DEFER`（仮決定）に従い、`defer`に続く文またはblockを、そのdeferを書いたblockを抜けるとき（blockの終わり、`return`）に逆順で実行する`defer`文を導入する。詳細は[brief](brief.md)を参照。

## Introduction

`defer`文は、後始末の処理を、それを書いたblockを抜けるときに実行するよう予約する。blockの終わりに達したときと`return`で抜けるときの両方で実行し、検査の失敗による停止や外部Cの関数から戻らないときは実行しない。

## 用語

- **defer文**: `defer`に続く、`;`で終わる式文（呼び出し・代入）、文の位置の`if`（現行の文の`if`と同じく末尾に`;`を要しない）、またはblock。`defer close(fd);`、`defer if (open) { close(fd); }`、`defer { a(); b(); }`。`defer`の直後に`let`・`while`・`for`・`return`を書く形と、単独のblock文は受理しない（`let`・`while`・`for`はblockの中には書ける。`return`は1.3のとおりblockの中でも誤り）。値を要する位置の`if`は従来どおり対象外。
- **deferした処理**: defer文の`defer`に続く式文またはblock。
- **deferのblock**: defer文を直接含むblock（関数本体、`if`・`else`の枝、`while`・`for`の本体）。
- **到達したdefer**: 実行がそのdefer文に到達したもの。到達したdeferはdeferした処理をまだ実行していない。
- **blockを抜ける**: blockの終わりに達すること、またはそのblockの中（入れ子のblockを含む）で`return`を実行すること。
- **停止の入口**: 既存の検査の失敗で呼ぶ共通の停止（hostedは`abort`、`--freestanding`は`cytlus_trap_handler`を呼び、戻っても止まり続ける）。

## Boundary Context

- 対象: defer文の構文・意味解析・生成C、hostedとfreestanding、関数本体・`if`・`else`・`while`・`for`の本体のすべてのblock、文書と検証。
- 対象外: `errdefer`、`break`・`continue`（未対応のまま）、deferを関数の終わりまで溜める形（Go方式）、defer文の時点での引数の保存、move型と`OWN-DEFER-MOVE`、参照。
- 隣接契約: 評価順序（`expression-evaluation-order`の左から各1回）、停止の入口と後続の処理を行わない規則（`checked-integer-arithmetic`、`freestanding-profile`）、外部Cの関数が戻らない場合の規則（`extern-c-functions`）、forの本体が更新より内側のscopeである規則（`for-statements`）、生成Cへ出力する宣言の選択（`module-reachability`）は変えない。
- 互換性: defer文を含まず、`defer`を名前に使わない入力の受理・診断・生成Cは変えない。`defer`を名前に使う入力は新たに誤りになる（意図した受理の変更）。

## Requirements

### Requirement 1: 構文と受理

**Objective:** As a Cytlus開発者, I want 後始末を書いた位置の近くに置くこと, so that 経路を足しても後始末を書き忘れない。

#### Acceptance Criteria
1. When 文を書ける位置に`defer`に続く`;`で終わる式文、または文の位置の`if`がある, the Cytlus compiler shall それをdefer文として受理する。
2. When 文を書ける位置に`defer`に続くblockがある, the Cytlus compiler shall それをdefer文として受理し、blockの中に`let`・`if`・`while`・`for`・式文を書けるようにする。
3. If deferした処理の中（入れ子のblockを含む）に`return`がある, the Cytlus compiler shall その`return`の位置に診断を1件出し、Cを出力しない。
4. If deferした処理の中（入れ子のblockを含む）にdefer文がある, the Cytlus compiler shall 内側の`defer`の位置に診断を1件出し、Cを出力しない。
5. If `defer`を宣言の名前（関数・struct・field・仮引数・局所変数）に使う, the Cytlus compiler shall 既存の予約語と同じく、その名前の位置に診断を1件出し、Cを出力しない。
6. If `defer`の後に、1.1・1.2の形のどれも続かない, the Cytlus compiler shall `defer`の直後のtokenの位置に構文の診断を出し、Cを出力しない。
7. The Cytlus compiler shall deferした処理に、既存の型検査・名前解決・可変性・定数の診断の規則を適用する。
8. When deferした処理が、その処理の外で宣言された名前を参照する, the Cytlus compiler shall その名前を、defer文の位置で見える束縛として解決する（defer文より後に宣言した束縛は参照しない）。deferした処理の中で宣言した名前には、通常のscopeの規則を適用する。
9. If deferのblockの中（入れ子のblockを含む）で、defer文より後に、そのdeferした処理がその処理の外の束縛として参照する名前と同じ名前を宣言する, the Cytlus compiler shall 後の宣言の名前の位置に診断を1件出し、Cを出力しない（shadowingは名前を変えずにCへ写すので、後の宣言がある位置ではdeferした処理が別の束縛を指してしまうため）。後の宣言が別のdeferした処理の中にある場合と、修飾した呼び出し（`util.cleanup()`）の名前は対象外（deferした処理はCで独立したblockになり、修飾した呼び出しは局所変数に隠されないため）。

### Requirement 2: 実行の時点と順序

**Objective:** As a Cytlus開発者, I want deferした処理がblockを抜けるときに決まった順で実行されること, so that 確保の逆順で資源を返せる。

#### Acceptance Criteria
1. When 実行がdefer文に到達する, the generated program shall その時点ではdeferした処理を実行しない。
2. When deferのblockの終わりに達する, the generated program shall そのblockで到達した各deferのdeferした処理を、到達した順の逆に1回ずつ実行する。
3. When `return`を実行する, the generated program shall 戻り値を評価してから、`return`を含む最も内側のblockから関数本体のblockまで、内側から順に、各blockで到達したdeferを逆順に実行し、その後で関数から戻る。
4. When `return`の戻り値を評価した後でdeferした処理が変数を変更する, the generated program shall 先に評価した戻り値を返す。
5. If 実行がdefer文に到達しない, the generated program shall そのdeferした処理を実行しない。
6. When `while`・`for`の本体のblockを反復ごとに抜ける, the generated program shall 反復ごとに、その反復で到達したdeferを実行する。forでは更新の前に実行する。
7. When deferした処理を実行する, the generated program shall その中の式をその時点で評価し、defer文の後で変更された変数の値を使う。
8. The generated program shall deferした処理の中の式を、既存の評価順序の規則に従って評価する。

### Requirement 3: 停止と非復帰

**Objective:** As a Cytlus開発者, I want 停止の経路で後始末が走らないことを予測できること, so that 停止の規則と矛盾しない。

#### Acceptance Criteria
1. If 検査の失敗で停止の入口を呼ぶ, the generated program shall その後、まだ実行していないdeferした処理を実行しない。
2. If deferした処理の実行中に検査に失敗する, the generated program shall 停止の入口を呼び、その処理の残りと、まだ実行していないdeferした処理を実行しない。停止より前に実行した処理の結果（外部Cの呼び出しによる出力など）はそのまま残る。
3. If 外部Cの関数が戻らない（deferした処理の中で呼んだ場合を含む）, the generated program shall その後、まだ実行していないdeferした処理を実行しない。
4. Where `--freestanding`を指定し、検査に失敗する, the generated program shall `cytlus_trap_handler`を1回呼び、その後、まだ実行していないdeferした処理を実行しない。

### Requirement 4: 互換性と隣接する規則

**Objective:** As a Cytlus開発者, I want deferを使わないprogramが変わらないこと, so that 導入で既存の動作や生成Cが不必要に変わらない。

#### Acceptance Criteria
1. When defer文を含まず`defer`を名前に使わない入力をcompileする, the Cytlus compiler shall 従来と同じ受理・診断・C出力を返す。
2. When deferした処理が関数・外部関数を呼ぶ, the Cytlus compiler shall その呼び出しを、生成Cへ出力する宣言を選ぶときの使用として扱う。
3. The Cytlus compiler shall hostedと`--freestanding`で同じdeferの受理と実行の規則を適用する。

### Requirement 5: 利用手順

**Objective:** As a Cytlus開発者, I want deferの規則を知ること, so that 後始末の実行を予測できる。

#### Acceptance Criteria
1. The project documentation shall defer文の構文と、`return`・`defer`を中に書けないことを説明する。
2. The project documentation shall blockを抜けるときに逆順で実行すること、`return`では戻り値を先に評価すること、実行の時点で式を評価することを説明する。
3. The project documentation shall 検査の失敗による停止と外部Cの非復帰ではdeferした処理を実行しないことを説明する。
4. The project documentation shall `defer`が予約語になったことを説明する。
5. The project documentation shall `errdefer`、関数単位のdefer、moveとの規則を、提供する機能として説明しない。

### Requirement 6: 検証

**Objective:** As a Cytlus開発者, I want deferを実際のcompilerで確かめること, so that 実行の漏れ・重複・順序の誤りを検出できる。

#### Acceptance Criteria
1. When 診断を検証する, the project validation shall 1.3・1.4・1.5・1.6・1.9の各入力で、診断の位置と件数とC不出力を確認する。
2. When 実行を検証する, the project validation shall 2.2〜2.7の各規則を、実行した処理の順序と回数を記録する出力で確認する。対象は、同じblockの複数のdefer、入れ子のblock、`if`・`else`の枝、`while`・`for`の本体の反復、`return`の経路（戻り値の評価がdeferより先であることを含む）、到達しないdefer、defer文の後の変数の変更とする。
3. When 停止を検証する, the project validation shall 3.1〜3.3の各経路で、停止より前に実行したdeferした処理の出力が残り、停止より後のdeferした処理が実行されないことを確認する。
4. When 実行の検証を行う, the project validation shall 2.x・3.xの実行のcaseを、gcc/clang×C99/C11/C17/C23×O0/O2の16構成で実行する。
5. When freestanding出力を検証する, the project validation shall 3.4のとおりhandlerが1回呼ばれ、その後のdeferした処理が実行されないことを確認する。
6. When 互換性を検証する, the project validation shall 既存のsnapshotが変わらないことと、既存の全E2Eの終了コードと標準出力が変わらないことを確認する。
7. When featureの検証を完了として記録する, the project validation shall 既存の標準検証を成功させ、対象revision・compiler version・完全command・stdout/stderr・終了コードと各構成の結果を保存する。
