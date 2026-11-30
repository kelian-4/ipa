# Correspondance Wine / Darling → ipart

Synthèse transversale. Chaque ligne renvoie au document de sous-système qui la détaille (`docs/reference/`). « Absent » signifie : aucun module ipart ne couvre encore ce rôle.

## 1. Table générale

| Rôle | Wine | Darling | ipart | État | Doc |
|---|---|---|---|---|---|
| Format exécutable | PE, `ntdll/loader.c` | Mach-O, `mldr`, dyld | `crates/macho` (fat/thin, fixups chaînés, imports), `emu.rs` | partiel : arm64, pas arm64e/dylibs de l'app | chargeur-demarrage |
| Archive d'app | — | bundle `.app` | `ipa.rs` | ouverture, exécutable | chargeur-demarrage |
| Exécution du code | CPU natif | CPU natif | Unicorn (provisoire) dans `emu.rs` | à remplacer par un moteur maison | chargeur-demarrage |
| Appels système | `ntdll` + serveur | XNU duct-tape, darlingserver | interception `svc #0x80`, HLE libSystem dans `hle.rs` | partiel | serveur-ipc |
| Serveur central | `wineserver` (objets, handles, files de messages) | `darlingserver` (microthreads, Mach ports par SCM_RIGHTS) | aucun processus serveur ; état dans le processus | volontaire : un seul processus | serveur-ipc |
| Sécurité | tokens, ACL | codesign, trust store | absent (apps non chiffrées, non signées) | hors périmètre | securite |
| Runtime objet | COM/OLE | runtime Objective-C | `objc.rs` | partiel | frameworks-darling |
| Runtime Swift | — | libswiftCore natif | `swiftlib.rs`, `hle.rs` (métadonnées, témoins, noms mangled) | partiel | frameworks-darling |
| Foundation | — | Foundation (Cocotron + Apple open source) | `foundation.rs` | NSString/Array/Dictionary/Number/URL/Defaults/FileManager/RunLoop | frameworks-darling |
| UIKit | — | stubs ; AppKit Cocotron | `uikit.rs`, `ui.rs` | vues, gestes de base | fenetres-messages, controles-themes |
| SwiftUI | — | absent | `hle.rs` (API émulées), `ui.rs` | écrans simples | controles-themes |
| Fenêtres et messages | `user32`, `win32u` | `NSWindow`, `NSEvent` | `ui.rs`, `uikit.rs`, `host.rs` | une seule fenêtre | fenetres-messages |
| Contrôles, thèmes | `comctl32`, `uxtheme` | AppKit, nib | `ui.rs`, `render.rs` | disposition maison, pas de nib | controles-themes |
| Rendu 2D | `gdi32`, dibdrv | Onyx2D (CoreGraphics) | `render.rs` (`Canvas`) | texte, rectangles arrondis, polygones | rendu |
| Compositeur de couches | surfaces de fenêtre | QuartzCore | absent (arbre rasterisé en une passe) | à créer | rendu |
| Pilote d'affichage | `winex11.drv`, `winewayland.drv` | backends Cocotron | `host::Driver`, `X11Driver` | X11 seul, présent complet | pilotes-hote |
| Réseau | `ws2_32`, AFD, `winhttp`, `iphlpapi` | CFNetwork, Network | `conn.rs`, `net.rs`, `ws.rs` | TCP, UDP, WebSocket | reseau |
| Découverte réseau | `dnsapi` | Bonjour | absent | `NWBrowser` à faire | reseau |
| Polices | backend FreeType | FreeType + Onyx2D | `fontdue` dans `render.rs` | latin, pas de repli | rendu |
| Données | registre | Core Data (Cocotron) | `NSUserDefaults` seulement | à étendre | frameworks-darling |
| Outil de diagnostic | `trace.c`, `spy.c` | `xtrace` | sondes `IPART_*` | à isoler derrière une fonctionnalité Cargo | serveur-ipc |

## 2. Principes qui se retrouvent des deux côtés

1. Une frontière étroite avec l'hôte (pilote d'affichage, réseau).
2. Un état central unique, identifié par des handles ou des ports, jamais par des pointeurs bruts.
3. Les opérations manquantes se ramènent à un petit noyau (null driver de Wine, repli de classe de Darling).
4. Les comportements non documentés sont reproduits en un seul endroit nommé.
5. Les tests de comportement (`tests/`) fixent les cas limites.

## 3. Ce qui ne se transpose pas

- Le modèle Win32 de messages et de contrôles natifs (iOS dessine ses vues lui-même).
- Les ROP3, palettes et rendu non anti-aliasé de dibdrv.
- Les tokens et ACL NT.
- Le code Apple de duct-tape et de pthread, exclu pour licence.
- Les fichiers Onyx2D sous GPLv3 : leurs principes seuls sont retenus.

## 4. Écarts majeurs à combler pour les apps réelles

1. Réseau : généraliser `NWConnection` à UDP et à `NWBrowser`.
2. Rendu : format BGRA prémultiplié, zones sales, clip typé, couches.
3. Fenêtre : clavier physique complet, molette, IME, plusieurs scènes.
4. Frameworks : services absents (notifications, capteurs, médias) avec une politique d'échec explicite.
5. Chargement : arm64e, bibliothèques dynamiques de l'app, `Assets.car`, nib/storyboard.
6. Moteur CPU : remplacer Unicorn (GPL-2.0).
