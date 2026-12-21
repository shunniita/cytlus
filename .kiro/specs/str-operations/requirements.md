# Requirements Document

## Project Description (Input)
Cytlus でテキストを処理する利用者は、今は str の長さや添字をバイト単位で扱えるが、文字境界を確認して一部を取り出す操作や、入力バイト列から妥当な文字列を得る操作を自分で補う必要がある。ヒープを使わず、文字境界を検査する部分文字列、Unicode スカラー値単位の走査、&[u8] から UTF-8 を検査して str を得る変換、辞書順比較を hosted と freestanding の両方で提供する。

## Requirements
<!-- Will be generated in /kiro-spec-requirements phase -->
