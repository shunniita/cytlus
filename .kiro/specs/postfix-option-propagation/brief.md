# ResultとOptionを扱う後置式の初版

利用者の指定は「Result と Option の両方。None も早期返却する」。`lookup(key)?` により `Some` の中身を使い、`None` のときは現在の関数から `None` を返す。これまでの[独立検証](../postfix-propagation/validation.md)はResult単独での結果である。今回の版ではOptionとResultをまたぐ暗黙の変換は設けず、明示的なmatchと結果を比べる。
