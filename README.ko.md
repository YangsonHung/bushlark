<p align="center">
  <img src="resources/icons/icon.png" width="96" alt="">
</p>
<h1 align="center">Bushlark</h1>
<p align="center"><strong>macOS용 네이티브 Git 클라이언트. 한 창에서 이력을 살펴보고 필요한 줄만 커밋하고 충돌을 해결하세요.</strong></p>
<p align="center">
  <a href="https://github.com/YangsonHung/bushlark/releases/latest">Apple Silicon용 다운로드</a> &nbsp; / &nbsp;
  <a href="docs/features/2026-11-30-MacOSClient/guide.md">작업 가이드(영어)</a> &nbsp; / &nbsp;
  <a href="https://github.com/YangsonHung/bushlark/issues/new">문제 신고</a>
</p>

<p align="center">
  <a href="README.md">English</a> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.zh-TW.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <strong>한국어</strong> | <a href="README.de.md">Deutsch</a> | <a href="README.fr.md">Français</a> | <a href="README.es.md">Español</a> | <a href="README.pt-BR.md">Português (Brasil)</a>
</p>

![선택하지 않은 변경 사항, 저장소 세 개의 통합 이력, 선택한 커밋의 파일을 보여 주는 Bushlark](resources/screenshots/workbench.png)

## 설치

Apple Silicon Mac, macOS 13.3 이상, 시스템 Git이 필요합니다. Homebrew로 [Bushlark 탭](https://github.com/YangsonHung/homebrew-tap)에서 설치하세요.

```sh
brew install --cask yangsonhung/tap/bushlark
```

업데이트하려면 `brew update` 후 `brew upgrade --cask bushlark` 명령을 실행하세요.

<details>
<summary>DMG 검증 및 수동 설치</summary>

[같은 릴리스](https://github.com/YangsonHung/bushlark/releases/latest)에서 Apple Silicon용 DMG와 `SHA256SUMS`를 내려받은 뒤 두 파일이 있는 폴더에서 실행하세요.

```sh
shasum -a 256 -c SHA256SUMS
```

체크섬이 일치하면 DMG를 열고 **Bushlark.app**을 **응용 프로그램** 폴더로 드래그하세요. 일치하지 않으면 이미지를 폐기하세요. 앱은 임시 서명되었으며 Apple 공증을 받지 않았습니다.

</details>

## 변경 내용 일부만 커밋하기

1. `⌘O`로 저장소를 열고 **커밋** 패널에서 파일을 체크하세요.
2. 파일을 두 번 클릭하세요. `F7`로 변경 블록으로 이동하거나 줄 번호를 드래그한 뒤 도구 모음의 체크박스로 선택한 부분만 포함하세요.
3. `⌘K`를 눌러 메시지를 입력하고 `⌘Enter`로 커밋하세요. 나머지 변경 내용은 작업 트리에 남습니다.

**인덱스에서 커밋하려면** **설정 → 버전 관리 → Git → 스테이징 영역 사용** 을 켜세요. 스테이징과 스테이징 취소 버튼은 즉시 인덱스를 변경합니다.

## 주요 작업

- **변경 이력 추적.** 브랜치, 작성자, 경로로 그래프를 필터링하고 파일 이름을 바꾸기 전의 줄 이력을 보거나 두 커밋을 비교하세요.
- **이력 정리.** 파일별로 커밋을 분할하고 대화형 리베이스로 순서를 바꾸세요. 작업 트리를 다시 열어 충돌을 해결한 뒤 계속하거나 중단할 수 있습니다.
- **프로젝트 전환.** 새 창에서 저장소를 열거나 현재 프로젝트를 바꿀 수 있습니다. 작업 트리마다 터미널과 커밋 초안이 독립적입니다.
- **하위 모듈 관리.** **Git → 하위 모듈**에서 모듈을 추가, 초기화, 업데이트하거나 원격 URL을 동기화하세요. 여러 저장소의 이력을 한눈에 보고 제목 표시줄에서 작업할 저장소를 선택할 수 있습니다.

## 언어와 설정

`⌘,`를 눌러 **언어** 를 선택하거나 `한국어`를 검색하세요. Bushlark는 0.7.0 버전부터 9개 언어를 지원합니다.

언어, 글꼴, 색상을 모든 창에서 미리 볼 수 있습니다. **적용** 은 저장 후 설정을 열어 두고, **확인** 은 저장 후 닫습니다. **취소** 는 마지막 저장 이후의 변경만 버립니다.

도구 창 배치, 즐겨찾는 브랜치와 커밋 북마크는 `.bushlark/workspace.json`에 저장됩니다. 이 폴더에는 별도의 `.gitignore`가 있습니다.

## 소스에서 실행

Xcode, Rust, Git을 설치하세요. 저장소 루트에서 다음 명령 중 하나로 시작 화면을 열거나 작업 트리를 직접 여세요.

```sh
cargo run --locked --release
cargo run --locked --release -- /path/to/project /path/to/linked-worktree
```

### 검증

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --release --all-targets -- -D warnings
cargo test --locked --workspace --release
cargo build --locked --release
cargo xtask verify-native
```

마지막 명령은 격리된 임시 저장소와 숨겨진 네이티브 창에서 동작을 검증합니다. macOS 그래픽 세션이 필요합니다.

### 설치 패키지 빌드

```sh
cargo xtask package-macos
```

앱은 `target/macos/Bushlark.app` 에, DMG, 체크섬, Homebrew cask는 `target/macos/<version>/` 에 생성됩니다.

## 개발 및 감사의 글

- [아키텍처](docs/architecture/ARCHITECTURE.md) / [기술 선택](docs/architecture/ANALYSIS.md) / [검증 기록](docs/features/2026-11-30-MacOSClient/overview.md)
- [기여 가이드](AGENTS.md) / [GPUI](https://github.com/zed-industries/gpui) / [GPUI Kit](https://github.com/longbridge/gpui-kit)

작업 흐름 설계에 참고한 프로젝트는 다음과 같습니다. [Rebased](https://github.com/DetachHead/rebased), [OpenIDEA](https://github.com/l0ng-ai/openidea), [Winc](https://github.com/DEEIX-AI/Winc).

## 라이선스

Bushlark 자체 코드는 [GPL-3.0-only](LICENSE) 로 배포됩니다. DMG를 온라인으로 배포할 때는 해당 버전의 전체 소스와 빌드 스크립트를 같은 곳에서 무료로 제공하세요. 이전 릴리스는 해당 태그의 라이선스를 참조하세요.

타사 리소스는 각 라이선스를 따릅니다. 앱의 `Contents/Resources/licenses/` 에 라이선스 고지 및 MPL이 적용되는 의존성 소스가 포함됩니다.

[파일 아이콘](resources/licenses/vscode-icons.txt) / [Inter](resources/licenses/inter.txt) / [JetBrains Mono](resources/licenses/jetbrains-mono.txt)
