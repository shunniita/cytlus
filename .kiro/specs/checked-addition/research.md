# 調査と設計判断

## 既存の接続先

組み込み`wrapping_*`はparserで構文を分けず、`src/semantic/typing.rs`の`resolve_callee`で無修飾名を判定する。関数本体の式は既存の`body_expressions`で列挙できる。通常関数へ型付き引数と関数IDを記録すると、評価計画、所有検査、到達可能性、C生成が同じIDを読む。ジェネリック型の具体化は本体の型検査に先行するため、結果型は事前に分かる経路が必要である。

## 二つの実装案

| 案 | 調べた結果 |
|---|---|
| C生成で専用の`Option`加算を描画する | 整数の範囲判定を既存のCヘルパーから共有できる。ジェネリック型の事前収集、専用の演算計画、C名、Cのenum構築、出力順と到達可能性への接続が必要になる |
| 型ごとに通常のCytlus関数へ結び付ける | 関数の戻り型から既存の具体化を使え、通常呼び出しの計画で評価順が決まる。ソース組み立て段で内部moduleを追加し、意味解析で関数を選ぶ境界が必要になる |

後者を採る。内部moduleは実際の呼び出しがあるときにだけ生成し、同梱`std`を直接参照できるcompiler側のIDで結び付ける。ユーザーのmoduleに内部宣言を追加する案では、既存の修飾名の診断や名前衝突に影響する。

## 実行して確認したこと

範囲内の値だけ加算へ渡すguardと、既存の折り返し演算を組み合わせた通常関数を試作した。gccとclangのC99で、hostedとfreestandingの各profileについて全8型の36ケースが成功した。生成Cに`cytlus_trap`または`abort(`への参照はなかった。実装済み`checked_add`の検証とは区別する。入力・生成C・原ログ・全コマンドと終了値は `target/checked-addition/discovery/no-trap-receipt.json` と同ディレクトリにある。

変更境界を検討するためにグラフで記号と呼び出し方向を調べた。索引の対象パスはmetadata_changedだったので、`src/modules.rs`、`src/lib.rs`、`src/validated.rs`、`src/semantic.rs`、`src/semantic/typing.rs`、ジェネリック型の収集と到達可能性の該当箇所を実ソースで確認した。
