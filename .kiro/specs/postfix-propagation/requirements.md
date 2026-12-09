# 後置 `?` によるResultの早期返却

同じエラー型を返す処理を順番に呼ぶとき、成功した値を次の式に使い、失敗したらその関数からすぐに返したい。たとえば `let n = read_count()?;` は、`read_count()` が返した成功値を `n` に束縛し、エラーの場合は以降の文に進まず呼び出し元へ返す。[背景と初版の仮範囲](brief.md)

### 1. 成功した値を使い、失敗を返す

1. When `r` の型が同梱の `std.Result<T,E>` で、現在の関数が同梱の `std.Result<U,E>` を直接返す, the Cytlus compiler shall `r?` を型 `T` の式として検査する。`T` と `U` は異なってよい。
2. When `r` が `Ok(value)` を返す, the generated program shall その値を `r?` の結果として評価を続ける。
3. When `r` が `Err(error)` を返す, the generated program shall 同じエラー値を現在の関数の戻り型の `Err` に入れて、直ちにその関数から返す。
4. When `?` を呼び出し、グループ化した式、添字、メンバー参照、または直前の `?` に続けて書く, the Cytlus compiler shall `?` をすぐ左の式に適用する。`f()?.field` は成功値のフィールド参照、`a + f()?` は `f()` の成功値を足す式として検査する。

### 2. 型と伝播先を確かめる

1. If 入力または伝播先が同梱の `std.Result` ではない, then the Cytlus compiler shall `?` の位置で拒否し、Cを出力しない。初版の仮範囲では `Option`、利用者定義の同形enum、ローカルの `std.cyt` で定義したResult、標準Resultを包んだ別型を含む。
2. If 入力と伝播先のエラー型が一致しない, then the Cytlus compiler shall `?` の位置で両方のエラー型を示して拒否する。数値型の幅の違いや、同名でも宣言元の異なる型を暗黙変換しない。
3. When 汎用関数の宣言で両側の標準Resultと同一のエラー型を確認できる, the Cytlus compiler shall 型仮引数を含んでも同じ規則で検査する。宣言が根拠を与えない用法は、具体化の有無によらず診断する。
4. When 無名関数内で `?` を使う, the Cytlus compiler shall その無名関数自身の戻り型を伝播先に使う。内側の関数が返った後、外側の関数はその呼び出し結果に従って実行を続ける。

### 3. 元の評価順、所有権、後始末を保つ

1. When 制御が `r?` に達する, the generated program shall `r` をその位置で一度だけ評価する。短絡で飛ばした右辺や選ばれなかった分岐では評価しない。
2. When 実引数、集成値の要素、添字、または代入の計算の途中で `?` が失敗を返す, the generated program shall それまでの副作用を残し、その式でまだ評価していない部分、代入先への未実行の書込み、以降の文を実行せずに関数から返す。
3. When `?` がエラーを返す, the generated program shall 明示的に同じ `Err` を返したときと同じ順序で、到達済みの `defer` と `errdefer` を実行する。成功して式評価を続けるときは、その位置で関数を退出しない。
4. If 同じ関数本体の `defer` または `errdefer` の後始末内に `?` がある, then the Cytlus compiler shall 到達可能性や入力が既知の `Ok` かにかかわらず、その `?` を静的に診断する。後始末内で作る無名関数の本体は独立に検査する。
5. When `r` またはそのpayloadがmove値を含む, the Cytlus compiler shall 所有するResultを一度の `match` で分解し、成功値を取り出すかエラーを返す場合と同じ移動・借用規則を適用する。既移動の値の使用、禁止された部分move、後始末が保護する値の移動を診断する。
6. If `r` の評価自体がtrapまたは非復帰呼び出しで停止する, then the generated program shall そこまでの停止規則を適用する。返されなかった値を `Err` とみなして後始末を開始しない。

### 4. 両方のCプロファイルで同じ振る舞いを提供する

1. When 同じ入力をhostedまたはfreestandingに変換する, the generated program shall 同じ成功値・エラー値と同じ評価順を示す。`?` のためにヒープ、追加の実行時ライブラリ、C処理系固有の構文を要求しない。
2. When 既存入力が新しい後置式の構文に該当しない, the Cytlus compiler shall 既存の受理・診断と生成Cを維持する。文字列やコメント内の疑問符は従来どおりに扱う。
