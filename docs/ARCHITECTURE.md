# Architecture et principes

Cette architecture résulte de la lecture complète de Wine et de Darling (voir `docs/COUVERTURE.md` pour l'état exact de la lecture, notes brutes dans `docs/lecture/notes/`). Aucun code n'a été copié ; seuls les principes, les formats et les cas limites sont repris.

## Principes

1. **Implémenter le contrat documenté, jamais une application.** Aucun cas particulier lié à un bundle, un nom d'app, une chaîne saisie ou un serveur. Si une app échoue, on cherche le comportement général du framework qui manque.
2. **Reproduire l'empilement des couches iOS.** Un framework de haut niveau repose sur les interfaces du framework du dessous. Un défaut se corrige dans la couche où il naît.
3. **Le système hôte n'est qu'un driver.** Fenêtre, entrée, sockets et fichiers passent par des interfaces étroites (`host::Driver`, `conn`). Aucune bibliothèque de widgets (ni GTK ni Qt).
4. **Pas de ressources d'app remplacées.** Icônes, images et vues viennent de l'app. Ce que le système fournirait et que nous ne pouvons pas fournir n'est pas dessiné à la place.
5. **Comportements non documentés** : isolés dans une fonction nommée, fixés par un test, jamais déclenchés par une app précise.
6. **Pas de code Apple.** Ni désassemblage de binaires Apple, ni source à accès restreint, ni copie de code externe.
7. **Un seul processus, un état central.** Contrairement à Wine et Darling, aucun serveur séparé : l'état partagé vit dans le moteur, accessible par handles typés.
8. **Repli sur un noyau.** Les opérations manquantes se ramènent à un petit jeu de primitives, ce qui permet de grandir par ajout et non par réécriture.

## Couches

| Couche | Modules | Rôle | Doc |
|---|---|---|---|
| Chargement | `macho`, `ipa`, `emu` | lire l'IPA, charger le Mach-O arm64, fixups, trampolines | `reference/chargeur-demarrage.md` |
| Système | `hle` (libSystem), `emu` (svc) | appels système, mémoire, fichiers, temps | `reference/serveur-ipc.md`, `reference/securite.md` |
| Runtimes | `objc`, `swiftlib`, `hle` | Objective-C, Swift, ponts | `reference/frameworks-darling.md` |
| Frameworks | `foundation`, `uikit`, `ui` | Foundation, UIKit, SwiftUI | `reference/fenetres-messages.md`, `reference/controles-themes.md` |
| Rendu | `render` | tampon de pixels, primitives, texte | `reference/rendu.md` |
| Réseau | `conn`, `net`, `ws` | TCP, UDP, WebSocket, `NWConnection` | `reference/reseau.md` |
| Hôte | `host` | `Driver { resize, poll, present }` | `reference/pilotes-hote.md` |

## Correspondance avec Wine et Darling

Voir `docs/CORRESPONDANCE.md` pour la table complète. En résumé :

| Wine / Darling | ipart |
|---|---|
| chargeur PE / `mldr` + dyld | `macho`, `emu` |
| `ntdll`, `wineserver`, `darlingserver` | `hle`, état dans le processus |
| `win32u` / AppKit | `ui`, `uikit` |
| `gdi32`/dibdrv / Onyx2D, QuartzCore | `render` |
| `user_driver_funcs` | `host::Driver` |
| `ws2_32`, `winhttp` / CFNetwork | `conn`, `net`, `ws` |

## À faire, dans l'ordre

1. Généralisation de `NWConnection` à UDP.
2. `NWBrowser` au-dessus d'un client mDNS (RFC 6762 et 6763).
3. Serveur de test local dans `tools/`.
4. Fidélité du rendu : BGRA prémultiplié, zones sales, clip typé, couches.
5. Pilote Wayland natif.
6. Sondes `IPART_*` derrière une fonctionnalité Cargo.

La suite orientée « 20 apps réelles » est dans `docs/PROMPT_REPRISE.md`.
