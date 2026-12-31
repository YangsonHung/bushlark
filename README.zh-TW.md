<p align="center">
  <img src="resources/icons/icon.png" width="96" alt="">
</p>
<h1 align="center">Bushlark</h1>
<p align="center"><strong>原生 macOS Git 用戶端。在同一個視窗裡追蹤提交記錄、逐行提交改動、解決衝突。</strong></p>
<p align="center">
  <a href="https://github.com/YangsonHung/bushlark/releases/latest">下載 Apple 晶片版</a> &nbsp; / &nbsp;
  <a href="docs/features/2026-11-30-MacOSClient/guide.zh-CN.md">工作台指南（簡體中文）</a> &nbsp; / &nbsp;
  <a href="https://github.com/YangsonHung/bushlark/issues/new">回報問題</a>
</p>

<p align="center">
  <a href="README.md">English</a> | <a href="README.zh-CN.md">简体中文</a> | <strong>繁體中文</strong> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.de.md">Deutsch</a> | <a href="README.fr.md">Français</a> | <a href="README.es.md">Español</a> | <a href="README.pt-BR.md">Português (Brasil)</a>
</p>

![Bushlark 工作台左側是尚未勾選的變更，中間顯示三個儲存庫的合併記錄，右側是所選提交的檔案](resources/screenshots/workbench.png)

## 安裝

需要 Apple 晶片 Mac、macOS 13.3 或更高版本及系統 Git。使用 Homebrew 從 [Bushlark tap](https://github.com/YangsonHung/homebrew-tap) 安裝。

```sh
brew install --cask yangsonhung/tap/bushlark
```

升級時依次執行 `brew update` 和 `brew upgrade --cask bushlark`。

<details>
<summary>手動安裝 DMG 並驗證下載檔案</summary>

從[同一釋出頁](https://github.com/YangsonHung/bushlark/releases/latest)下載 Apple 晶片版 DMG 和 `SHA256SUMS`，放在同一目錄，在該目錄執行以下命令。

```sh
shasum -a 256 -c SHA256SUMS
```

驗證通過後開啟 DMG，將 **Bushlark.app** 拖曳到**應用程式**。驗證失敗請丟棄映像檔。應用程式採用 ad hoc 簽名，未經 Apple 公證。

</details>

## 只提交部分改動

1. 按 `⌘O` 開啟儲存庫，在**提交**面板勾選檔案。
2. 按兩下檔案開啟差異。按 `F7` 定位區塊，或拖曳行號選擇幾行，再用工具列的核取方塊將提交範圍限定為選取的變更。
3. 按 `⌘K` 輸入提交訊息，再按 `⌘Enter` 提交。其餘改動留在工作區。

**習慣先暫存再提交？** 在**設定 → 版本控制 → Git**中啟用**使用暫存區提交**。暫存和取消暫存按鈕會立即修改 Git 索引。

## 常用工作流程

- **追蹤改動。** 按分支、作者或路徑篩選提交圖，追溯檔案重新命名前的行歷史，或比較兩次提交。
- **整理歷史。** 按檔案拆分提交，或透過互動式變基調整提交順序。遇到衝突時，重新開啟工作樹即可處理衝突，繼續或中止變基。
- **切換專案。** 可在新視窗開啟儲存庫，或取代目前的專案。各工作樹的終端機與提交草稿各自獨立。
- **管理子模組。** 在 **Git → 子模組** 中新增、初始化、更新子模組或同步遠端網址。選擇**所有儲存庫**瀏覽合併的提交記錄，從標題列切換儲存庫。

## 語言與設定

按 `⌘,` 開啟設定，選擇**語言**，也可以搜尋語言的原文名稱，如 `Deutsch`。Bushlark 從 0.7.0 版起支援九種語言。

語言、字型和配色會在所有視窗同步預覽。**套用**儲存並保留對話框，**確定**儲存並關閉，**取消**只放棄上次儲存以來的改動。

工具視窗配置、常用分支與提交書籤儲存在專案的 `.bushlark/workspace.json` 中。此目錄有自己的 `.gitignore`，預設會排除本機設定。

## 從原始碼執行

安裝 Xcode、Rust 和 Git。在儲存庫根目錄任選一條命令，開啟啟動畫面或直接開啟指定工作樹。

```sh
cargo run --locked --release
cargo run --locked --release -- /path/to/project /path/to/linked-worktree
```

### 驗證

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --release --all-targets -- -D warnings
cargo test --locked --workspace --release
cargo build --locked --release
cargo xtask verify-native
```

最後一條命令需要 macOS 圖形介面，使用隔離的臨時儲存庫和隱藏的原生視窗驗證互動。

### 建置安裝包

```sh
cargo xtask package-macos
```

應用程式位於 `target/macos/Bushlark.app`，DMG、驗證檔案和 Homebrew cask 位於 `target/macos/<version>/`。

## 開發與致謝

- [技術架構](docs/architecture/ARCHITECTURE.md) / [技術選型](docs/architecture/ANALYSIS.md) / [用戶端驗收](docs/features/2026-11-30-MacOSClient/overview.md)
- [協作指南](AGENTS.md) / [GPUI](https://github.com/zed-industries/gpui) / [GPUI Kit](https://github.com/longbridge/gpui-kit)

工作流程設計參考了 [Rebased](https://github.com/DetachHead/rebased)、[OpenIDEA](https://github.com/l0ng-ai/openidea)、[Winc](https://github.com/DEEIX-AI/Winc)。

## 授權條款

Bushlark 自有原始碼採用 [GPL-3.0-only](LICENSE)。線上分發 DMG 時，請在下載處免費提供完整對應原始碼和建置指令碼。舊版授權見對應 Git 標籤。

第三方資源保留各自的授權條款。應用程式套件中的 `Contents/Resources/licenses/` 包含授權聲明及適用 MPL 的相依套件原始碼。

[檔案圖示](resources/licenses/vscode-icons.txt) / [Inter](resources/licenses/inter.txt) / [JetBrains Mono](resources/licenses/jetbrains-mono.txt)
