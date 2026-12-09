# checked_addの要件レビュー

独立CodexレビューはGO。数値見出し4、受入基準13を確認した。同梱`std`の直接import、既存の整数型と評価順、`Option`の型同一性、他の予約名の扱い、既存の生成Cの維持を四つの周辺仕様と照合した。要件の確定版ハッシュは`spec.json`に記録した。

古い整数演算の要件には、debugとreleaseで既定の算術結果が変わる説明と、hostedに限定する説明が残っている。現在の動作はbare加算で常に範囲超過を検査し、hostedとfreestandingの両profileをサポートする。本仕様は現在の契約を引き継ぐ。承認済みの旧文書は変更していない。[現行方針](../../../steering/tech.md)

開始版で内蔵`checked_add`は未定義。既存の標準型と整数演算だけで作った試作は、8型の36ケースをgcc・clangのC99で通過した。入力と全コマンドは `target/checked-addition/discovery/`。正式な人による承認は保留。
