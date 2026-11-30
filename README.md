# Cast Tray

Contrôleur Google Cast léger dans la barre des tâches Windows, développé en **Rust** avec **Tauri v2**.

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)
![Tauri](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri)
![Windows](https://img.shields.io/badge/Platform-Windows-0078D6?logo=windows)
![License](https://img.shields.io/badge/License-MIT-green)

<p align="center">
  <img src="docs/screenshot.png" alt="Aperçu de Cast Tray" width="440" />
</p>

## Téléchargement

Télécharge simplement le fichier `cast-tray.exe` depuis l'onglet **[Releases](https://github.com/BerengerClay/CastTray/releases)** de GitHub et lance-le (aucune installation ni dépendance requise sur Windows 10/11).

## Fonctionnalités

- **Découverte automatique mDNS** : détecte automatiquement les enceintes et appareils Google Cast (`_googlecast._tcp.local.`) sur le réseau local.
- **Multi-appareils** : bascule instantanément entre plusieurs enceintes via des onglets avec indicateur d'état (lecture active, connecté, hors ligne).
- **Contrôles média complets** : lecture / pause, piste précédente / suivante, saut ±10 s et barre de progression interactive en temps réel.
- **Volume & sourdine** : réglage fluide du volume et bouton muet synchronisés avec l'enceinte.
- **Arrêt de diffusion** : coupe proprement la session Cast en cours.
- **Intégration Windows** : fenêtre popup flottante en bas à droite de l'écran actif, masquage automatique à la perte de focus (`Esc` pour fermer), menu contextuel dans la barre des tâches et option de lancement au démarrage de Windows.

## Architecture du projet

```text
cast-tray/
├── .github/workflows/
│   └── release.yml             # Build automatique et publication des Releases
├── docs/
│   └── screenshot.png          # Capture d'écran de l'interface
├── ui/                         # Frontend léger (HTML / CSS / JS natif)
│   ├── index.html              # Structure de la fenêtre popup
│   ├── styles.css              # Thème sombre compact
│   ├── icons.js                # Icônes SVG centralisées
│   └── renderer.js             # Logique UI et liaison Tauri
├── src-tauri/                  # Backend Rust & Tauri v2
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   └── src/
│       ├── main.rs             # Point d'entrée de l'application
│       ├── models.rs           # Structures d'état et commandes appareil
│       ├── cast_v2.rs          # Protocole TLS/Protobuf Google Cast v2
│       ├── cast_manager.rs     # Découverte mDNS et gestion des connexions
│       ├── commands.rs         # Commandes Tauri exposées à l'interface
│       ├── tray.rs             # Icône et menu de la barre des tâches
│       ├── window.rs           # Positionnement et affichage de la fenêtre
│       └── autostart.rs        # Inscription au démarrage Windows (Registre)
├── .gitignore
├── LICENSE
└── README.md
```

## Prérequis & Compilation

### Prérequis

- **Windows 10 / 11** (avec [Microsoft Edge WebView2](https://developer.microsoft.com/en-us/microsoft-edge/webview2/), préinstallé sur Windows 11).
- **Toolchain Rust** (`rustc` et `cargo`) installée via [rustup](https://rustup.rs/).

### Compiler et lancer

```powershell
# Lancer en mode développement
cargo run --manifest-path src-tauri/Cargo.toml

# Exécuter les tests unitaires
cargo test --manifest-path src-tauri/Cargo.toml

# Compiler l'exécutable release optimisé
cargo build --release --manifest-path src-tauri/Cargo.toml
```

Le binaire compilé est généré dans `src-tauri/target/release/cast-tray.exe`.

## Licence

Ce projet est distribué sous licence [MIT](LICENSE).
