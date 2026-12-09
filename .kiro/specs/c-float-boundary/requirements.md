# Cとの浮動小数点数の受け渡し

## Project Description (Input)
**対象の利用者**: Cライブラリを呼ぶCytlusの利用者と、Cytlusの公開関数（`#[export]`）をCから呼ぶ利用者。

**現状**: `f32`・`f64` は言語の中では使えるが、Cとの境界では使えない。`extern "C"` 関数と `#[export]` 関数の引数・戻り値に書くと、「external function types must be fixed-width integers, C integer types, bool or `#[repr(C)]` structs」で拒否される。そのため、`double` を受け渡すCのAPIは、C側に小さなラッパーを書かないと呼べない。合格条件の `double_scale` シナリオ（`cia_scale`、docs/C_INTEROP_ACCEPTANCE.md）も保留のままである。

**変えること**: `f32`・`f64` を C の `float`・`double` として受け渡せるようにする。対象は、`extern "C"` 関数と `#[export]` 関数の引数・戻り値、および `#[repr(C)]` struct のmemberである。使っている型ごとに、生成したCへ浮動小数点の形式を確かめるコンパイル時検査（`FLT_RADIX`・`FLT_MANT_DIG`・`DBL_MANT_DIG` など）を入れる。検査で止まった場合に備えて、`-mdouble=64` などの設定を文書で案内する。

ロードマップ（.kiro/steering/roadmap.md）のC連携の仕様の3番目にあたる。前提の c-scalar-types は完了している。

## 背景

- 言語は、`f32`・`f64` がIEEE 754のbinary32・binary64であること、最近接偶数への丸め、負のゼロと非正規化数の保持を約束している（roadmapの FLOAT-MODEL・FLOAT-EDGE）。ただし、今の生成Cにはこれを確かめる検査がなく、確かめているのは検証用のテストだけである。
- 2026-12-07に利用者が次を決めた。形式の検査は、C境界で使うときに限らず、`f32`・`f64` を使う全てのプログラムに入れる。言語の約束を、生成したCをコンパイルする処理系に対して強制するためである。

## 用語

- **C境界**: `extern "C" fn` と `#[export]` 関数の引数と戻り値。
- **浮動小数点数の型**: `f32`（Cの `float`）と `f64`（Cの `double`）。
- **形式の検査**: 生成したCをコンパイルするときに、Cの `float`・`double` がbinary32・binary64の形式であることを確かめ、そうでなければコンパイルを止める検査。
- **特別な値**: 負のゼロ、正負の無限大、非正規化数、NaN。

## Boundary Context

- **In scope**:
  - C境界の引数と戻り値での `f32`・`f64`
  - `#[repr(C)]` structのmemberでの `f32`・`f64`
  - `f32`・`f64` を使う全てのプログラムの生成Cでの、形式の検査
  - hostedとfreestandingの両方の出力
  - 合格シナリオ `double_scale` の必須への切り替えと、進み具合の文書の更新
  - 形式の検査で止まったときの案内の文書
- **Out of scope**:
  - Cの `long double`
  - `f32`・`f64` への参照（`&f64` など）のC境界での受け渡し、`f32`・`f64` のスライス
  - NaNの符号とpayloadのビット列を保つこと
  - binary32・binary64でない処理系で動かすための代わりの実装（ソフトウェアによる浮動小数点演算）
  - 丸めモードの変更や、`FLT_EVAL_METHOD` など、形式以外の浮動小数点の環境を生成Cで検査すること
  - Cの整数型を `#[repr(C)]` structのmemberに使うこと（後続の `c-scalar-struct-fields`）
  - コールバックの引数と戻り値（`c-callbacks`）、生成するCヘッダー（`export-headers`）
- **Adjacent expectations**:
  - `c-callbacks` と `export-headers` は、この仕様で入れるC境界の `f32`・`f64` をそのまま使う
  - 合格シナリオの切り替えは、`c-interop-acceptance` の「後続仕様の完了時」の手順に従う

## Requirements

### Requirement 1: C境界で受け渡す

**Objective:** As a Cytlusの開発者, I want `float`・`double` を使うCの関数を、宣言だけで呼び出したり公開したりできること, so that C側にラッパーを書かずに済む

#### Acceptance Criteria

1. The Cytlus Compiler shall `extern "C" fn` の引数と戻り値に `f32`・`f64` を書いた宣言を受け付け、Cの `float`・`double` を引数と戻り値に持つ関数として呼び出す
2. The Cytlus Compiler shall `#[export]` 関数の引数と戻り値に `f32`・`f64` を書いた宣言を受け付け、Cの `float`・`double` を引数と戻り値に持つ関数として公開する
3. When C境界を通して `f32`・`f64` の値を渡したとき, the Cytlus Compiler shall NaN以外の値（負のゼロ、正負の無限大、非正規化数を含む）を、ビット列を変えずに相手へ届ける
4. When C境界を通してNaNを渡したとき, the Cytlus Compiler shall 受け取った側でもNaNとして扱われる値を届ける
5. The Cytlus Compiler shall C境界で `f32` と `f64` を別の型として扱い、宣言と異なる幅の値を変換なしで渡す箇所をコンパイルエラーにする

### Requirement 2: `#[repr(C)]` structのmember

**Objective:** As a Cytlusの開発者, I want `float`・`double` のmemberを持つCのstructを、`#[repr(C)]` structとして宣言できること, so that そのstructを値や参照でCと受け渡せる

#### Acceptance Criteria

1. The Cytlus Compiler shall `#[repr(C)]` structのmemberに `f32`・`f64` を書いた宣言を受け付ける
2. When `f32`・`f64` のmemberを持つ `#[repr(C)]` structをC境界で受け渡したとき, the Cytlus Compiler shall 同じ順序で `float`・`double` のmemberを並べたCのstructと、memberの位置と値が一致するように受け渡す
3. The Cytlus Compiler shall `#[repr(C)]` structのmemberでCの整数型を拒否する現在の扱いを変えない

### Requirement 3: 使える場所の外は拒否したままにする

**Objective:** As a Cytlusの開発者, I want 範囲外の使い方が、分かる理由でコンパイルエラーになること, so that 対応していない受け渡しを誤って書かない

#### Acceptance Criteria

1. If `extern "C" fn` の引数に `f32`・`f64` への参照を書いたとき, then the Cytlus Compiler shall その宣言をコンパイルエラーにする
2. If C境界と `#[repr(C)]` structのmemberに、対応していない型を書いたとき, then the Cytlus Compiler shall 使える型の一覧に `f32`・`f64` を含めたエラーメッセージを出す
3. The Cytlus Compiler shall Cの `long double` に当たる型を提供しない

### Requirement 4: 形式の検査

**Objective:** As a Cytlusの開発者, I want 言語の約束と違う浮動小数点の形式の処理系では、生成したCのコンパイルが止まること, so that 誤った値の計算や受け渡しが、気づかれずに動かない

#### Acceptance Criteria

1. Where プログラムが `f32` を使うとき, the Cytlus Compiler shall 生成したCに、Cの `float` がbinary32の形式（基数2、仮数24ビット、指数の範囲 -125〜128）であることを確かめる形式の検査を入れる
2. Where プログラムが `f64` を使うとき, the Cytlus Compiler shall 生成したCに、Cの `double` がbinary64の形式（基数2、仮数53ビット、指数の範囲 -1021〜1024）であることを確かめる形式の検査を入れる
3. The Cytlus Compiler shall C境界での使用に限らず、ローカル変数・演算・リテラルなど、プログラムのどこかで使う浮動小数点数の型ごとに形式の検査を入れる
4. If 生成したCをコンパイルするC処理系の `float`・`double` が形式の検査を満たさないとき, then the 生成したC shall コンパイルを止め、満たさない型の名前と、案内の文書の場所を示すメッセージを出す
5. Where プログラムが `f32`・`f64` をどちらも使わないとき, the Cytlus Compiler shall 形式の検査を入れず、生成するCを今と同じにする
6. The Cytlus Compiler shall 形式の検査を、hostedとfreestandingのどちらの出力にも入れる

### Requirement 5: 合格シナリオを必須にする

**Objective:** As a Cytlusの保守者, I want `double` を使う合格シナリオが、この仕様の完了で必須になること, so that C連携の合格条件の進み具合が記録と一致する

#### Acceptance Criteria

1. When この仕様が完了したとき, the 合格条件の検証 shall `double_scale` シナリオを必須として実行し、成功させる
2. When この仕様が完了したとき, the 合格条件の文書と完了した仕様の記録 shall 同じ変更で `c-float-boundary` の完了と `double_scale` の必須を示す

### Requirement 6: 処理系ごとの検証

**Objective:** As a Cytlusの保守者, I want 保証する全ての処理系で、受け渡しと形式の検査が働くことを確かめられること, so that 処理系の違いによる食い違いを見逃さない

#### Acceptance Criteria

1. The 検証 shall Windows x64のgcc・clang・MSVCとLinux x64のgcc・clangで、C境界と `#[repr(C)]` structのmemberを通して特別な値を含む `f32`・`f64` の値を往復させ、Requirement 1と2の結果を確かめる
2. The 検証 shall hostedとfreestandingの両方の出力で、受け渡しを確かめる
3. The 検証 shall 形式の検査を満たさない処理系の状態を作り、生成したCのコンパイルが、Requirement 4.4のメッセージで止まることを確かめる
4. The 標準検証とCI shall この仕様の検証を実行する

### Requirement 7: 文書

**Objective:** As a Cytlusの利用者, I want C境界での浮動小数点数の使い方と、形式の検査で止まったときの対処を文書で読めること, so that 自分の処理系で使えるかを判断し、止まったときに直せる

#### Acceptance Criteria

1. The 言語仕様の文書 shall C境界と `#[repr(C)]` structのmemberで `f32`・`f64` を使えることと、Cの型との対応を示す
2. The 言語仕様の文書 shall 形式の検査の内容と、検査で止まったときの対処として、`double` を64ビットにするC処理系の設定（例: AVR向けgccの `-mdouble=64`）を案内する
3. The 言語仕様の文書 shall 範囲外の項目（`long double`、浮動小数点数への参照、NaNのビット列）を示す
