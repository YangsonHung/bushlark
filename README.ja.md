<p align="center">
  <img src="resources/icons/icon.png" width="96" alt="">
</p>
<h1 align="center">Bushlark</h1>
<p align="center"><strong>macOS ネイティブの Git クライアント。履歴の確認から行単位のコミット、競合の解決までをひとつのウィンドウで。</strong></p>
<p align="center">
  <a href="https://github.com/YangsonHung/bushlark/releases/latest">Apple シリコン版をダウンロード</a> &nbsp; / &nbsp;
  <a href="docs/features/2026-11-30-MacOSClient/guide.md">操作ガイド（英語）</a> &nbsp; / &nbsp;
  <a href="https://github.com/YangsonHung/bushlark/issues/new">問題を報告</a>
</p>

<p align="center">
  <a href="README.md">English</a> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.zh-TW.md">繁體中文</a> | <strong>日本語</strong> | <a href="README.ko.md">한국어</a> | <a href="README.de.md">Deutsch</a> | <a href="README.fr.md">Français</a> | <a href="README.es.md">Español</a> | <a href="README.pt-BR.md">Português (Brasil)</a>
</p>

![未選択の変更、3 つのリポジトリをまとめた履歴、選択したコミットのファイルを表示する Bushlark](resources/screenshots/workbench.png)

## インストール

Apple シリコン搭載 Mac、macOS 13.3 以降、システムの Git が必要です。Homebrew で [Bushlark の tap](https://github.com/YangsonHung/homebrew-tap) からインストールします。

```sh
brew install --cask yangsonhung/tap/bushlark
```

更新するには `brew update` に続いて `brew upgrade --cask bushlark` を実行します。

<details>
<summary>DMG の検証と手動インストール</summary>

[同じリリース](https://github.com/YangsonHung/bushlark/releases/latest)から Apple シリコン版の DMG と `SHA256SUMS` をダウンロードし、両方を保存したディレクトリで次のコマンドを実行します。

```sh
shasum -a 256 -c SHA256SUMS
```

チェックサムが一致したら DMG を開き、**Bushlark.app** を「アプリケーション」にドラッグします。不一致ならディスクイメージを破棄してください。アプリはアドホック署名済みですが、Apple の公証は受けていません。

</details>

## 変更の一部だけをコミットする

1. `⌘O` でリポジトリを開き、**コミット** パネルで対象ファイルにチェックを入れます。
2. ファイルをダブルクリックし、`F7` でハンクに移動するか、行番号をドラッグして範囲を選択します。ツールバーのチェックボックスで対象を選択部分だけに絞ります。
3. `⌘K` でメッセージを入力し、`⌘Enter` でコミットします。残りの変更は作業ツリーに残ります。

**インデックスからコミットする場合** は **設定 → バージョン管理 → Git → ステージングエリアを使用** を有効にします。ステージとステージ解除はすぐにインデックスを変更します。

## 主な使い方

- **変更を追跡する。** ブランチ、作成者、パスでグラフを絞り込み、ファイル名変更前の行履歴を調べたり、コミット同士を比較したりできます。
- **履歴を整理する。** ファイル単位でコミットを分割し、対話的リベースで順序を調整できます。作業ツリーを開き直して競合を解決し、処理を続行または中止できます。
- **プロジェクトを切り替える。** 新しいウィンドウで開くか、現在のプロジェクトを置き換えます。ターミナルとコミットの下書きは作業ツリーごとに独立しています。
- **サブモジュールを管理する。** **Git → サブモジュール** から追加、初期化、更新、リモート URL の同期ができます。複数のリポジトリの履歴をまとめて表示し、タイトルバーから操作対象を切り替えられます。

## 言語と設定

`⌘,` で設定を開き、**言語** を選ぶか、`日本語` と検索します。Bushlark はバージョン 0.7.0 から 9 言語に対応しています。

言語、フォント、配色は全ウィンドウでプレビューできます。**適用** で保存して設定を開いたままにし、**OK** で保存して閉じます。**キャンセル** は最後の保存後の変更だけを破棄します。

ツールウィンドウの配置、お気に入りのブランチ、コミットのブックマークは `.bushlark/workspace.json` に保存されます。このディレクトリには専用の `.gitignore` があります。

## ソースから実行

Xcode、Rust、Git をインストールします。リポジトリのルートで次のいずれかを実行し、起動画面または作業ツリーを直接開きます。

```sh
cargo run --locked --release
cargo run --locked --release -- /path/to/project /path/to/linked-worktree
```

### 検証

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --release --all-targets -- -D warnings
cargo test --locked --workspace --release
cargo build --locked --release
cargo xtask verify-native
```

最後のコマンドは一時リポジトリと非表示のネイティブウィンドウで操作を検証します。macOS のグラフィカルセッションが必要です。

### インストーラの作成

```sh
cargo xtask package-macos
```

アプリは `target/macos/Bushlark.app` に、DMG、チェックサム、Homebrew cask は `target/macos/<version>/` に出力されます。

## 開発と謝辞

- [アーキテクチャ](docs/architecture/ARCHITECTURE.md) / [技術選定](docs/architecture/ANALYSIS.md) / [動作確認の記録](docs/features/2026-11-30-MacOSClient/overview.md)
- [開発ガイド](AGENTS.md) / [GPUI](https://github.com/zed-industries/gpui) / [GPUI Kit](https://github.com/longbridge/gpui-kit)

操作設計では次のプロジェクトを参考にしました。 [Rebased](https://github.com/DetachHead/rebased), [OpenIDEA](https://github.com/l0ng-ai/openidea), [Winc](https://github.com/DEEIX-AI/Winc).

## ライセンス

Bushlark 独自のコードは [GPL-3.0-only](LICENSE) で提供されます。DMG をオンライン配布する際は、対応する完全なソースとビルドスクリプトを同じ場所で無償提供してください。旧版には各タグのライセンスが適用されます。

第三者の素材にはそれぞれのライセンスが適用されます。アプリの `Contents/Resources/licenses/` にライセンス表記と MPL 対象の依存関係のソースを収録しています。

[ファイルアイコン](resources/licenses/vscode-icons.txt) / [Inter](resources/licenses/inter.txt) / [JetBrains Mono](resources/licenses/jetbrains-mono.txt)
