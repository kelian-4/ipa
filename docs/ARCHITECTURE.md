# Architecture et principes

Notes tirées de la lecture de l'architecture de Wine (couche `win32u` et interface `user_driver_funcs`) et du projet Darling (règles de contribution `AGENTS.md`, découpage en bibliothèques système). Aucun code n'a été copié ; seuls les principes de conception sont repris.

## Principes

1. **Implémenter le contrat documenté, jamais une application.** Aucun cas particulier lié à un bundle, un nom d'app, une chaîne saisie ou un serveur. Si une app échoue, on cherche le comportement général du framework qui manque.
2. **Reproduire l'empilement des couches iOS.** Un framework de haut niveau est construit sur les interfaces du framework du dessous, pas sur un raccourci privé. Un défaut se corrige dans la couche où il naît.
3. **Le système hôte n'est qu'un driver.** Comme `winex11.drv` / `winewayland.drv` pour Wine, la fenêtre, la souris, le clavier et les sockets sont fournis par une interface étroite (`host::Driver`, `conn`), et tout le reste vient de notre réimplémentation de UIKit, SwiftUI et Network. Aucune bibliothèque de widgets (ni GTK ni Qt).
4. **Pas de ressources d'app remplacées.** Les icônes, images et vues viennent de l'app. Ce que le système fournirait (symboles SF) et que nous ne pouvons pas fournir n'est pas dessiné à la place.
5. **Comportements non documentés** : à isoler dans une fonction nommée, avec un test qui les fixe, et jamais déclenchés par une app précise.
6. **Pas de code Apple.** Ni désassemblage de binaires Apple, ni source Apple à accès restreint. Le binaire analysé est celui de l'utilisateur.

## Correspondance avec Wine

| Wine | ipart |
|---|---|
| `win32u` : fenêtres, messages, contrôles | `ui`, `uikit`, `render` : vues, gestes, rendu |
| `user_driver_funcs` | `host::Driver` (X11 aujourd'hui, Wayland à ajouter) |
| `ws2_32` sur sockets hôte | `conn` : TCP, UDP, WebSocket par `NWConnection` |
| chargeur PE | `macho`, `emu` : chargement Mach-O et émulation arm64 |

## À faire dans cette logique

- Driver Wayland natif en plus de X11.
- `NWBrowser` (Bonjour) au-dessus d'un client mDNS conforme aux RFC 6762 et 6763.
- Décodage des images de `Assets.car` pour les vues `Image` de l'app.
- Isoler les sondes de diagnostic (`IPART_*`) derrière une fonctionnalité Cargo.
