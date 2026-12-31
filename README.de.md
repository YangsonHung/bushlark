<p align="center">
  <img src="resources/icons/icon.png" width="96" alt="">
</p>
<h1 align="center">Bushlark</h1>
<p align="center"><strong>Ein nativer Git-Client für macOS. Verlauf erkunden, einzelne Zeilen committen und Konflikte im selben Fenster lösen.</strong></p>
<p align="center">
  <a href="https://github.com/YangsonHung/bushlark/releases/latest">Download für Apple Chips</a> &nbsp; / &nbsp;
  <a href="docs/features/2026-11-30-MacOSClient/guide.md">Handbuch (Englisch)</a> &nbsp; / &nbsp;
  <a href="https://github.com/YangsonHung/bushlark/issues/new">Problem melden</a>
</p>

<p align="center">
  <a href="README.md">English</a> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.zh-TW.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <strong>Deutsch</strong> | <a href="README.fr.md">Français</a> | <a href="README.es.md">Español</a> | <a href="README.pt-BR.md">Português (Brasil)</a>
</p>

![Bushlark zeigt noch nicht ausgewählte Änderungen, den gemeinsamen Verlauf dreier Repositorys und die Dateien des ausgewählten Commits](resources/screenshots/workbench.png)

## Installation

Du brauchst einen Mac mit Apple Chip, macOS 13.3 oder neuer und das Git des Systems. Installiere Bushlark über den [Homebrew-Tap](https://github.com/YangsonHung/homebrew-tap).

```sh
brew install --cask yangsonhung/tap/bushlark
```

Zum Aktualisieren führe erst `brew update` und dann `brew upgrade --cask bushlark` aus.

<details>
<summary>DMG prüfen und manuell installieren</summary>

Lade das DMG für Apple Chips und `SHA256SUMS` aus [demselben Release](https://github.com/YangsonHung/bushlark/releases/latest) herunter. Führe im Ordner mit beiden Dateien diesen Befehl aus.

```sh
shasum -a 256 -c SHA256SUMS
```

Stimmt die Prüfsumme, öffne das DMG und ziehe **Bushlark.app** in **Programme**. Lösche das Image bei abweichender Prüfsumme. Die App ist ad hoc signiert und wurde von Apple nicht notarisiert.

</details>

## Nur einen Teil der Änderungen committen

1. Öffne mit `⌘O` ein Repository und markiere im Bereich **Commit** die gewünschten Dateien.
2. Öffne eine Datei per Doppelklick. Springe mit `F7` zu einem Block oder ziehe über die Zeilennummern. Grenze den Commit mit dem Kontrollkästchen in der Werkzeugleiste auf diese Auswahl ein.
3. Drücke `⌘K`, gib eine Nachricht ein und bestätige mit `⌘Enter`. Die übrigen Änderungen bleiben im Arbeitsbaum.

**Du arbeitest lieber mit dem Git-Index?** Aktiviere **Einstellungen → Versionsverwaltung → Git → Staging-Bereich verwenden**. Vormerken und Zurücknehmen ändern den Index sofort.

## Weitere Arbeitsabläufe

- **Änderungen verfolgen.** Filtere den Graphen nach Branch, Autor oder Pfad. Verfolge Zeilen über Umbenennungen hinweg oder vergleiche zwei Commits.
- **Verlauf bearbeiten.** Teile einen Commit nach Dateien auf oder ändere die Reihenfolge per interaktivem Rebase. Öffne den Worktree erneut, um Konflikte zu lösen und den Vorgang fortzusetzen oder abzubrechen.
- **Projekte wechseln.** Öffne ein Repository in einem neuen Fenster oder ersetze das aktuelle Projekt. Jeder Worktree hat ein eigenes Terminal und einen eigenen Commit-Entwurf.
- **Submodule verwalten.** Unter **Git → Submodule** kannst du Submodule hinzufügen, initialisieren, aktualisieren und ihre Remote-URLs synchronisieren. Sieh dir den gemeinsamen Verlauf an und wechsle das Repository in der Titelleiste.

## Sprache und Einstellungen

Drücke `⌘,` und wähle **Sprache** oder suche nach `Deutsch`. Ab Version 0.7.0 unterstützt Bushlark neun Sprachen.

Sprache, Schriften und Farben siehst du sofort in allen Fenstern. **Anwenden** speichert und hält die Einstellungen offen. **OK** speichert und schließt sie. **Abbrechen** verwirft nur Änderungen seit dem letzten Speichern.

Die Anordnung der Werkzeugfenster, deine bevorzugten Branches und Commit-Lesezeichen liegen in `.bushlark/workspace.json`. Das Verzeichnis hat eine eigene `.gitignore`.

## Aus dem Quellcode starten

Installiere Xcode, Rust und Git. Starte im Stammverzeichnis des Repositorys das Startfenster oder öffne Worktrees direkt.

```sh
cargo run --locked --release
cargo run --locked --release -- /path/to/project /path/to/linked-worktree
```

### Prüfungen

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --release --all-targets -- -D warnings
cargo test --locked --workspace --release
cargo build --locked --release
cargo xtask verify-native
```

Der letzte Befehl testet ausgeblendete native Fenster mit isolierten temporären Repositorys. Dazu ist eine grafische macOS-Sitzung nötig.

### Installationspaket erstellen

```sh
cargo xtask package-macos
```

Die App liegt unter `target/macos/Bushlark.app`. DMG, Prüfsummen und Homebrew-Cask findest du unter `target/macos/<version>/`.

## Entwicklung und Mitwirkende

- [Architektur](docs/architecture/ARCHITECTURE.md) / [Technikwahl](docs/architecture/ANALYSIS.md) / [Abnahmeprotokoll](docs/features/2026-11-30-MacOSClient/overview.md)
- [Leitfaden für Beiträge](AGENTS.md) / [GPUI](https://github.com/zed-industries/gpui) / [GPUI Kit](https://github.com/longbridge/gpui-kit)

Anregungen für die Arbeitsabläufe stammen von [Rebased](https://github.com/DetachHead/rebased), [OpenIDEA](https://github.com/l0ng-ai/openidea), [Winc](https://github.com/DEEIX-AI/Winc).

## Lizenz

Der eigene Code von Bushlark steht unter [GPL-3.0-only](LICENSE). Stelle bei der Online-Verteilung eines DMG auch den vollständigen zugehörigen Quellcode samt Build-Skripten am selben Ort kostenlos bereit. Für ältere Versionen gilt die Lizenz am jeweiligen Git-Tag.

Materialien Dritter behalten ihre Lizenzen. Die App enthält unter `Contents/Resources/licenses/` die Lizenzhinweise und den Quellcode der MPL-Abhängigkeiten.

[Dateisymbole](resources/licenses/vscode-icons.txt) / [Inter](resources/licenses/inter.txt) / [JetBrains Mono](resources/licenses/jetbrains-mono.txt)
