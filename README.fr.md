<p align="center">
  <img src="resources/icons/icon.png" width="96" alt="">
</p>
<h1 align="center">Bushlark</h1>
<p align="center"><strong>Un client Git natif pour macOS. Parcourez l’historique, validez quelques lignes et résolvez les conflits dans la même fenêtre.</strong></p>
<p align="center">
  <a href="https://github.com/YangsonHung/bushlark/releases/latest">Télécharger pour puce Apple</a> &nbsp; / &nbsp;
  <a href="docs/features/2026-11-30-MacOSClient/guide.md">Guide en anglais</a> &nbsp; / &nbsp;
  <a href="https://github.com/YangsonHung/bushlark/issues/new">Signaler un problème</a>
</p>

<p align="center">
  <a href="README.md">English</a> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.zh-TW.md">繁體中文</a> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a> | <a href="README.de.md">Deutsch</a> | <strong>Français</strong> | <a href="README.es.md">Español</a> | <a href="README.pt-BR.md">Português (Brasil)</a>
</p>

![Bushlark affiche les modifications non cochées, l’historique commun de trois dépôts et les fichiers du commit sélectionné](resources/screenshots/workbench.png)

## Installation

Il vous faut un Mac avec puce Apple, macOS 13.3 ou ultérieur et le Git du système. Utilisez Homebrew avec le [dépôt de formules de Bushlark](https://github.com/YangsonHung/homebrew-tap).

```sh
brew install --cask yangsonhung/tap/bushlark
```

Pour mettre à jour l’application, lancez `brew update` puis `brew upgrade --cask bushlark`.

<details>
<summary>Vérifier le DMG et installer manuellement</summary>

Téléchargez le DMG pour puce Apple et `SHA256SUMS` depuis [la même version](https://github.com/YangsonHung/bushlark/releases/latest). Exécutez cette commande dans le dossier contenant les deux fichiers.

```sh
shasum -a 256 -c SHA256SUMS
```

Si la somme de contrôle correspond, ouvrez le DMG et faites glisser **Bushlark.app** dans **Applications**. Sinon, supprimez l’image disque. L’application porte une signature ad hoc et n’a pas été notariée par Apple.

</details>

## Créer un commit partiel

1. Ouvrez un dépôt avec `⌘O`. Cochez les fichiers voulus dans le panneau **Commit**.
2. Double-cliquez sur un fichier. Utilisez `F7` pour atteindre un bloc ou faites glisser le pointeur sur les numéros de ligne. Cochez la case de la barre d’outils pour ne retenir que cette sélection.
3. Appuyez sur `⌘K`, saisissez un message et validez avec `⌘Enter`. Les autres modifications restent dans l’arbre de travail.

**Vous préférez utiliser l’index Git ?** Activez **Réglages → Gestion de versions → Git → Utiliser la zone d’index**. Les boutons d’indexation et de désindexation modifient l’index immédiatement.

## Autres usages

- **Suivre une modification.** Filtrez le graphe par branche, auteur ou chemin. Remontez l’historique d’une ligne au-delà d’un renommage ou comparez deux commits.
- **Réorganiser l’historique.** Scindez un commit par fichier ou réordonnez les commits par rebase interactif. Rouvrez l’arbre de travail pour résoudre un conflit, puis poursuivez ou abandonnez l’opération.
- **Changer de projet.** Ouvrez un dépôt dans une nouvelle fenêtre ou remplacez le projet en cours. Chaque arbre de travail possède son terminal et son brouillon de commit.
- **Gérer les sous-modules.** Utilisez **Git → Sous-modules** pour ajouter, initialiser ou mettre à jour un sous-module, ou synchroniser son URL distante. Consultez l’historique commun et changez de dépôt dans la barre de titre.

## Langue et réglages

Appuyez sur `⌘,` puis choisissez **Langue** ou recherchez `Français`. Depuis la version 0.7.0, Bushlark est disponible en neuf langues.

Prévisualisez la langue, les polices et les couleurs dans toutes les fenêtres. **Appliquer** enregistre sans fermer les réglages. **OK** enregistre et ferme. **Annuler** abandonne uniquement les changements depuis le dernier enregistrement.

Bushlark enregistre la disposition des panneaux, les branches favorites et les signets de commit dans `.bushlark/workspace.json`. Ce dossier contient son propre fichier `.gitignore`.

## Exécuter depuis les sources

Installez Xcode, Rust et Git. À la racine du dépôt, utilisez l’une des commandes pour afficher l’accueil ou ouvrir directement des arbres de travail.

```sh
cargo run --locked --release
cargo run --locked --release -- /path/to/project /path/to/linked-worktree
```

### Vérification

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --release --all-targets -- -D warnings
cargo test --locked --workspace --release
cargo build --locked --release
cargo xtask verify-native
```

La dernière commande pilote des fenêtres natives masquées avec des dépôts temporaires isolés. Elle nécessite une session graphique macOS.

### Créer un programme d’installation

```sh
cargo xtask package-macos
```

L’application se trouve dans `target/macos/Bushlark.app`. Retrouvez le DMG, les sommes de contrôle et le cask Homebrew dans `target/macos/<version>/`.

## Développement et remerciements

- [Architecture](docs/architecture/ARCHITECTURE.md) / [Choix techniques](docs/architecture/ANALYSIS.md) / [Rapport de validation](docs/features/2026-11-30-MacOSClient/overview.md)
- [Guide de contribution](AGENTS.md) / [GPUI](https://github.com/zed-industries/gpui) / [GPUI Kit](https://github.com/longbridge/gpui-kit)

Les flux de travail s’inspirent de [Rebased](https://github.com/DetachHead/rebased), [OpenIDEA](https://github.com/l0ng-ai/openidea), [Winc](https://github.com/DEEIX-AI/Winc).

## Licence

Le code original de Bushlark est sous licence [GPL-3.0-only](LICENSE). Si vous distribuez un DMG en ligne, proposez gratuitement au même endroit l’intégralité des sources correspondantes et les scripts de compilation. Pour les versions antérieures, consultez la licence du tag associé.

Les ressources tierces conservent leur licence. Le dossier `Contents/Resources/licenses/` de l’application contient les mentions de licence et les sources des dépendances sous MPL.

[Icônes de fichiers](resources/licenses/vscode-icons.txt) / [Inter](resources/licenses/inter.txt) / [JetBrains Mono](resources/licenses/jetbrains-mono.txt)
