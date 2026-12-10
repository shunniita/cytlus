# Cytlus for Visual Studio Code

Cytlus のソースファイル（`.cyt`）を色分けする拡張です。コメントの切り替え、括弧の対応表示、自動補完、折りたたみにも対応します。

文法の基準は [Cytlus v0.1.0](https://github.com/shunniita/cytlus/releases/tag/v0.1.0) です。

## ローカルにインストールする

Node.js が使える環境で、このディレクトリから VSIX を作成し、VS Code にインストールします。

```sh
npx @vscode/vsce package
code --install-extension cytlus-lang-0.1.0.vsix
```

`.cyt` ファイルを開くと、VS Code が言語モードを Cytlus に設定します。

## キーワードの追従を確認する

リポジトリのルートで `python tests/vscode_syntax/check_keywords.py` を実行します。字句解析器が予約しているキーワード、型名、真偽値の綴りを TextMate 文法と照合します。
