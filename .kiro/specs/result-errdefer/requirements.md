# Result の失敗時に実行する errdefer

資源を取得して検査する関数の作者は、失敗の分岐が増えても資源を一度だけ閉じ、成功時には呼び出し元へ所有権を渡したい。関数本体直下に後始末を書き、そこに到達した後、その関数が同梱の `std.Result<T, E>` の `Err` を返すときに実行する。[背景と対象範囲](brief.md)

### 1. 後始末を登録する

1. When 同梱の `std.Result<T, E>` を直接の戻り型とする Cytlus 関数の本体直下に `errdefer` がある, the Cytlus compiler shall 通常の `defer` と同じ形の処理（式文、文の `if`・`match`、ブロック）を受理する。型引数には通常の標準 Result で使える型を指定できる。汎用関数でも、宣言した戻り型が同梱 Result なら未具体化の本体に同じ規則を適用する。戻り型が型仮引数そのものなら宣言時に拒否する。
2. If 戻り型が標準 Option、利用者定義の同形の enum、ローカルの `std.cyt` が供給する Result、または標準 Result を内包する別の型である, the Cytlus compiler shall 関数内の `errdefer` を診断して C 出力を停止する。その他の非 Result 戻り型にも同じ規則を適用する。
3. If 関数内の枝・ループなどの内側のブロックで `errdefer` を登録する, the Cytlus compiler shall 登録場所を診断して C 出力を停止する。
4. If `errdefer` の処理内に `return`、`break`、`continue`、`defer` または `errdefer` がある、または通常の `defer` の処理内に `errdefer` がある, the Cytlus compiler shall 内側の禁止された文を診断して C 出力を停止する。
5. If `errdefer` を識別子として使う、または登録する文の形が不正である, the Cytlus compiler shall 他の予約語・不正な defer 文と同様に、その位置を示して C 出力を停止する。

### 2. 関数が返す値によって実行を決める

1. When 実行が登録文に達する, the generated program shall 後始末を予約し、その処理の式は実行時まで評価しない。登録前に返った経路ではその処理を実行しない。
2. When 関数が戻り値を返す, the generated program shall その式を一度だけ評価し、確定した値を保持してから後始末を始める。ローカル変数や別の関数が返した Result にも同じ規則を適用する。
3. When 戻り値が `Err` である, the generated program shall 到達済みの通常 defer と errdefer を、内側のブロックから順に、同じブロックでは種類をまたいで登録の逆順に一度ずつ実行し、保持した値を返す。
4. When 戻り値が `Ok` である, the generated program shall 到達済みの通常 defer だけを従来の順に実行して保持した値を返す。成功時に未消費の資源があっても errdefer による解放は行わない。
5. When 内側のブロックが通常終了・`break`・`continue` で終わる, the generated program shall 関数本体の errdefer を保持する。その後、内側の分岐やループから関数が返る場合も 2.2〜2.4 を適用する。
6. If 検査による停止や外部 C の非復帰が戻り値の評価中または後始末中に起きる, the generated program shall それ以降の後始末を実行しない。

### 3. 失敗時の資源を保護し、成功時に所有権を渡す

1. When errdefer が外側の move 型の変数を使う, the Cytlus compiler shall 登録時の利用可能性を検査し、登録後は通常 defer と同じ規則でその変数を保護する。再代入・借用・copy できるフィールドの読み書きにも既存の規則を適用する。
2. When 戻り式が標準 Result の `Ok` の直接構築で、その唯一の引数が保護中の所有変数そのものである, the Cytlus compiler shall errdefer だけが保護している変数全体の移動を受理する。式や変数を囲む括弧は判定に影響しない。ほかの move・借用制約は引き続き適用する。
3. If 同じ変数が有効な通常 defer にも保護されている, the Cytlus compiler shall 直接の `Ok` への移動も診断して C 出力を停止する。
4. If 保護中の所有変数を戻り式より前、`Err` の引数、関数呼び出しの引数、または式 match の腕で移動する, the Cytlus compiler shall その移動を診断して C 出力を停止する。捕捉した変数を移動しない動的な Result の返却は受理する。
5. When 複数の後始末が同じ所有変数を使う, the Cytlus compiler shall 戻り値に応じて実行されうる順で所有権を検査する。消費前の観察は許し、消費後の観察と二重消費は診断して C 出力を停止する。

### 4. 教材・互換性・検証

1. Where hosted または freestanding の C を生成する, the Cytlus compiler shall 同じ受理・拒否・実行順を提供する。既存の停止処理と外部 C 境界の型制限を適用する。
2. When 新しい予約語を識別子にも文にも使わない既存の入力を変換する, the Cytlus compiler shall 受理・診断・生成 C を維持する。
3. The project documentation shall 取得した所有値を直接 `Ok` で返す例と、`Err` のときにだけ閉じる例を示し、内側の登録・動的式での所有権移動・自動解放の範囲を説明する。
4. The project validation shall 成功・失敗・動的な返却の値、後始末の回数と順序、登録前の返却、ループからの返却と非返却の脱出、停止、同名型の拒否、所有権違反を各 profile で確かめる。実行時の期待値は Cytlus の意味規則から決める。
