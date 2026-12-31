<p align="center">
  <img src="resources/icons/icon.png" width="96" alt="">
</p>
<h1 align="center">Bushlark</h1>
<p align="center"><strong>Un cliente Git nativo para macOS. Explora el historial, confirma líneas concretas y resuelve conflictos en una sola ventana.</strong></p>
<p align="center">
  <a href="https://github.com/YangsonHung/bushlark/releases/latest">Descargar para chips de Apple</a> &nbsp; / &nbsp;
  <a href="docs/features/2026-11-30-MacOSClient/guide.md">Guía en inglés</a> &nbsp; / &nbsp;
  <a href="https://github.com/YangsonHung/bushlark/issues/new">Informar de un problema</a>
</p>

<p align="center">
  <a href="README.md">English</a> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.zh-TW.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.de.md">Deutsch</a> | <a href="README.fr.md">Français</a> | <strong>Español</strong> | <a href="README.pt-BR.md">Português (Brasil)</a>
</p>

![Bushlark muestra los cambios sin marcar, el historial conjunto de tres repositorios y los archivos del commit seleccionado](resources/screenshots/workbench.png)

## Instalación

Necesitas un Mac con chip de Apple, macOS 13.3 o posterior y el Git del sistema. Instala la aplicación con Homebrew desde el [tap de Bushlark](https://github.com/YangsonHung/homebrew-tap).

```sh
brew install --cask yangsonhung/tap/bushlark
```

Para actualizar, ejecuta `brew update` y luego `brew upgrade --cask bushlark`.

<details>
<summary>Verificar el DMG e instalar manualmente</summary>

Descarga el DMG para chips de Apple y `SHA256SUMS` de [la misma versión](https://github.com/YangsonHung/bushlark/releases/latest). Ejecuta este comando en la carpeta que contiene ambos archivos.

```sh
shasum -a 256 -c SHA256SUMS
```

Si la suma de verificación coincide, abre el DMG y arrastra **Bushlark.app** a **Aplicaciones**. Si no coincide, descarta la imagen. La aplicación tiene una firma ad hoc y no está notarizada por Apple.

</details>

## Crear un commit parcial

1. Abre un repositorio con `⌘O` y marca los archivos que quieres incluir en el panel **Commit**.
2. Haz doble clic en un archivo. Ve a un bloque con `F7` o arrastra el puntero sobre los números de línea. Usa la casilla de la barra de herramientas para incluir solo la selección.
3. Pulsa `⌘K`, escribe un mensaje y confirma con `⌘Enter`. Los demás cambios quedan en el árbol de trabajo.

**¿Prefieres usar el índice de Git?** Activa **Ajustes → Control de versiones → Git → Usar el área de preparación**. Los botones para preparar o quitar cambios modifican el índice de inmediato.

## Otros flujos de trabajo

- **Rastrear un cambio.** Filtra el gráfico por rama, autor o ruta. Sigue el historial de una línea aunque el archivo cambie de nombre o compara dos commits.
- **Reorganizar el historial.** Divide un commit por archivos o reordena commits con un rebase interactivo. Vuelve a abrir el árbol de trabajo para resolver conflictos y continuar o abortar el proceso.
- **Cambiar de proyecto.** Abre un repositorio en una ventana nueva o sustituye el proyecto actual. Cada árbol de trabajo conserva su propio terminal y borrador de commit.
- **Gestionar submódulos.** Usa **Git → Submódulos** para añadir, inicializar o actualizar un submódulo, o sincronizar su URL remota. Consulta el historial conjunto y cambia de repositorio desde la barra de título.

## Idioma y ajustes

Pulsa `⌘,` y elige **Idioma** o busca `Español`. Desde la versión 0.7.0, Bushlark está disponible en nueve idiomas.

La vista previa del idioma, las fuentes y los colores se aplica a todas las ventanas. **Aplicar** guarda sin cerrar los ajustes. **Aceptar** guarda y cierra. **Cancelar** descarta solo los cambios posteriores al último guardado.

Bushlark guarda la disposición de los paneles, las ramas favoritas y los marcadores de commits en `.bushlark/workspace.json`. La carpeta tiene su propio archivo `.gitignore`.

## Ejecutar desde el código fuente

Instala Xcode, Rust y Git. En la raíz del repositorio, ejecuta uno de estos comandos para abrir la pantalla de inicio o los árboles de trabajo directamente.

```sh
cargo run --locked --release
cargo run --locked --release -- /path/to/project /path/to/linked-worktree
```

### Verificación

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --release --all-targets -- -D warnings
cargo test --locked --workspace --release
cargo build --locked --release
cargo xtask verify-native
```

El último comando controla ventanas nativas ocultas con repositorios temporales aislados. Requiere una sesión gráfica de macOS.

### Crear un instalador

```sh
cargo xtask package-macos
```

La aplicación se genera en `target/macos/Bushlark.app`. El DMG, las sumas de verificación y el cask de Homebrew están en `target/macos/<version>/`.

## Desarrollo y agradecimientos

- [Arquitectura](docs/architecture/ARCHITECTURE.md) / [Decisiones técnicas](docs/architecture/ANALYSIS.md) / [Registro de validación](docs/features/2026-11-30-MacOSClient/overview.md)
- [Guía de contribución](AGENTS.md) / [GPUI](https://github.com/zed-industries/gpui) / [GPUI Kit](https://github.com/longbridge/gpui-kit)

Los flujos de trabajo se inspiran en [Rebased](https://github.com/DetachHead/rebased), [OpenIDEA](https://github.com/l0ng-ai/openidea), [Winc](https://github.com/DEEIX-AI/Winc).

## Licencia

El código original de Bushlark se distribuye bajo [GPL-3.0-only](LICENSE). Al distribuir un DMG en línea, ofrece gratis en el mismo lugar todo el código fuente correspondiente y los scripts de compilación. Para versiones anteriores, consulta la licencia de la etiqueta correspondiente.

Los recursos de terceros conservan sus licencias. La aplicación incluye los avisos y el código fuente de las dependencias con licencia MPL en `Contents/Resources/licenses/`.

[Iconos de archivos](resources/licenses/vscode-icons.txt) / [Inter](resources/licenses/inter.txt) / [JetBrains Mono](resources/licenses/jetbrains-mono.txt)
