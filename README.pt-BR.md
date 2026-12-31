<p align="center">
  <img src="resources/icons/icon.png" width="96" alt="">
</p>
<h1 align="center">Bushlark</h1>
<p align="center"><strong>Cliente Git nativo para macOS. Explore o histórico, faça commits de linhas específicas e resolva conflitos na mesma janela.</strong></p>
<p align="center">
  <a href="https://github.com/YangsonHung/bushlark/releases/latest">Baixar para Apple Silicon</a> &nbsp; / &nbsp;
  <a href="docs/features/2026-11-30-MacOSClient/guide.md">Guia em inglês</a> &nbsp; / &nbsp;
  <a href="https://github.com/YangsonHung/bushlark/issues/new">Relatar um problema</a>
</p>

<p align="center">
  <a href="README.md">English</a> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.zh-TW.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.de.md">Deutsch</a> | <a href="README.fr.md">Français</a> | <a href="README.es.md">Español</a> | <strong>Português (Brasil)</strong>
</p>

![Bushlark mostra as alterações desmarcadas, o histórico conjunto de três repositórios e os arquivos do commit selecionado](resources/screenshots/workbench.png)

## Instalação

Você precisa de um Mac com Apple Silicon, macOS 13.3 ou posterior e o Git do sistema. Use o Homebrew para instalar pelo [tap do Bushlark](https://github.com/YangsonHung/homebrew-tap).

```sh
brew install --cask yangsonhung/tap/bushlark
```

Para atualizar, execute `brew update` e depois `brew upgrade --cask bushlark`.

<details>
<summary>Verificar o DMG e instalar manualmente</summary>

Baixe o DMG para Apple Silicon e o arquivo `SHA256SUMS` da [mesma versão](https://github.com/YangsonHung/bushlark/releases/latest). Execute o comando na pasta que contém os dois arquivos.

```sh
shasum -a 256 -c SHA256SUMS
```

Se a soma de verificação coincidir, abra o DMG e arraste **Bushlark.app** para **Aplicativos**. Caso contrário, descarte a imagem. O aplicativo usa uma assinatura ad hoc e não foi autenticado pela Apple.

</details>

## Fazer um commit parcial

1. Abra um repositório com `⌘O` e marque os arquivos desejados no painel **Commit**.
2. Clique duas vezes em um arquivo. Use `F7` para ir até um bloco ou arraste sobre os números de linha. Use a caixa de seleção da barra de ferramentas para incluir apenas o trecho selecionado.
3. Pressione `⌘K`, digite uma mensagem e confirme com `⌘Enter`. As demais alterações ficam na árvore de trabalho.

**Prefere usar o índice do Git?** Ative **Configurações → Controle de versão → Git → Usar a área de preparação**. Os botões de preparar e retirar alterações modificam o índice imediatamente.

## Outros fluxos de trabalho

- **Rastrear alterações.** Filtre o grafo por branch, autor ou caminho. Acompanhe o histórico de uma linha mesmo após renomear o arquivo ou compare dois commits.
- **Organizar o histórico.** Divida um commit por arquivo ou reordene commits com um rebase interativo. Reabra a árvore de trabalho para resolver conflitos e continuar ou abortar a operação.
- **Alternar entre projetos.** Abra um repositório em uma nova janela ou substitua o projeto atual. Cada árvore de trabalho mantém seu próprio terminal e rascunho de commit.
- **Gerenciar submódulos.** Use **Git → Submódulos** para adicionar, inicializar ou atualizar um submódulo ou sincronizar a URL remota. Consulte o histórico conjunto e alterne entre repositórios pela barra de título.

## Idioma e configurações

Pressione `⌘,` e selecione **Idioma** ou pesquise `Português`. A partir da versão 0.7.0, o Bushlark está disponível em nove idiomas.

Veja o idioma, as fontes e as cores em todas as janelas. **Aplicar** salva sem fechar as configurações. **OK** salva e fecha. **Cancelar** descarta apenas as alterações feitas desde o último salvamento.

O Bushlark salva a disposição dos painéis, as branches favoritas e os favoritos de commits em `.bushlark/workspace.json`. A pasta tem seu próprio arquivo `.gitignore`.

## Executar a partir do código-fonte

Instale Xcode, Rust e Git. Na raiz do repositório, execute um dos comandos para abrir a tela inicial ou abrir as árvores de trabalho diretamente.

```sh
cargo run --locked --release
cargo run --locked --release -- /path/to/project /path/to/linked-worktree
```

### Verificação

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --release --all-targets -- -D warnings
cargo test --locked --workspace --release
cargo build --locked --release
cargo xtask verify-native
```

O último comando controla janelas nativas ocultas com repositórios temporários isolados. É necessária uma sessão gráfica do macOS.

### Criar um instalador

```sh
cargo xtask package-macos
```

O aplicativo fica em `target/macos/Bushlark.app`. O DMG, as somas de verificação e o cask do Homebrew ficam em `target/macos/<version>/`.

## Desenvolvimento e agradecimentos

- [Arquitetura](docs/architecture/ARCHITECTURE.md) / [Decisões técnicas](docs/architecture/ANALYSIS.md) / [Registro de validação](docs/features/2026-11-30-MacOSClient/overview.md)
- [Guia de contribuição](AGENTS.md) / [GPUI](https://github.com/zed-industries/gpui) / [GPUI Kit](https://github.com/longbridge/gpui-kit)

Os fluxos de trabalho foram inspirados em [Rebased](https://github.com/DetachHead/rebased), [OpenIDEA](https://github.com/l0ng-ai/openidea), [Winc](https://github.com/DEEIX-AI/Winc).

## Licença

O código original do Bushlark usa a licença [GPL-3.0-only](LICENSE). Ao distribuir um DMG on-line, disponibilize gratuitamente no mesmo local o código-fonte completo correspondente e os scripts de compilação. Para versões anteriores, consulte a licença na tag correspondente.

Os recursos de terceiros mantêm suas próprias licenças. O aplicativo inclui os avisos e o código-fonte das dependências sob a MPL em `Contents/Resources/licenses/`.

[Ícones de arquivos](resources/licenses/vscode-icons.txt) / [Inter](resources/licenses/inter.txt) / [JetBrains Mono](resources/licenses/jetbrains-mono.txt)
