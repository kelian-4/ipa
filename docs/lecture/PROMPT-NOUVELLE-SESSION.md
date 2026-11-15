# Prompt pour une nouvelle session : lecture complète de Wine et Darling, puis reprise d'ipart

Colle le texte ci-dessous dans une session neuve.

---

Tu reprends un projet en cours. Réponds en français. Mon shell est fish. Ne mets AUCUN commentaire dans le code. Le code doit compiler avec 0 warning (debug et release). Les messages de commit se terminent par les lignes d'attribution que ta session t'indique. Ne me réveille que lorsqu'un résultat concret est obtenu ou qu'une décision m'appartient.

## 1. Le projet
Dépôt privé `kelian-4/ipa` (clone local à faire avec `gh repo clone kelian-4/ipa` ou l'outil d'ajout de dépôt). C'est un moteur Rust, clean-room, qui exécute des applications iOS (Mach-O arm64) sur Linux, à la manière de Wine pour Windows et de Darling pour macOS : émulation CPU (Unicorn, provisoire), chargement Mach-O, réimplémentation côté hôte des frameworks iOS (UIKit, SwiftUI, Foundation, Network, CoreGraphics, Dispatch...) par liaison des imports vers des fonctions Rust (HLE), session persistante avec temps virtuel, rendu logiciel, et fenêtre hôte qui n'est qu'une surface de pixels + entrées (`host::Driver`). Cible actuelle : mon application `samples/Gamepad-unsigned.ipa` (SwiftUI, manette virtuelle qui parle à un serveur par WebSocket + UDP). But à long terme : faire tourner n'importe quelle app iOS.

Règles de fond (non négociables) :
- Aucune application ciblée en particulier : zéro cas particulier lié à Gamepad, à un nom d'app, à un serveur ou à une chaîne saisie. Si une app échoue, on corrige le comportement général du framework.
- Aucun code Apple, aucun désassemblage de binaires Apple, aucune copie de code externe. Les icônes et ressources viennent de l'app ; on ne dessine jamais un substitut (les SF Symbols fournis par le système ne sont pas dessinés).
- Le système hôte n'est qu'un driver : pas de GTK ni de Qt, tout vient de notre réimplémentation.

Commandes utiles : `nix-shell` puis `cargo build --release`, `./target/release/ipart gui samples/Gamepad-unsigned.ipa` ; en test sans fenêtre : `IPART_NET=1 ./target/debug/ipart run <binaire> --session --events 'i0=127.0.0.1;i1=5555;t2;k100'` (le binaire est extrait de l'IPA dans `Payload/Gamepad.app/Gamepad`). Un serveur WebSocket de test minimal en Python existe dans l'historique de la conversation précédente (écoute sur 5555, répond `hello_ack`).

## 2. État d'avancement (tout est poussé sur `main`)
Fait : chargeur Mach-O avec chained fixups, émulation, HLE (Swift ABI, async, dictionnaires, sets), session persistante (`emu::start/deliver`), temps virtuel (Task.sleep, asyncAfter), GUI X11 via `host::Driver`, saisie clavier avec indicateur de focus et filtrage par `keyboardType`, réseau par connexion (`conn.rs` : endpoint décodé depuis `NWEndpoint.url`/`hostPort`, TCP, UDP, WebSocket réels, état `failed` renvoyé à l'app en cas d'échec), rendu sans icônes dessinées. Gamepad s'affiche, la manette réagit à la souris et envoie `stick`/`button`/`dpad`/`ping` à un serveur local.

À faire (par priorité) :
1. Canal UDP d'entrée : l'app envoie `hello` avec `udp:true`. Mon serveur réel n'a pas reçu les entrées. Il faut que je te donne le début du journal `IPART_NET=1` (réponse du serveur au `hello`) pour voir comment l'UDP est annoncé ; implémente ce qui manque dans `NWConnection` de façon générale (receive, états, erreurs), pas pour cette app.
2. `NWBrowser` (Bonjour/mDNS) pour la « recherche automatique » : client mDNS conforme RFC 6762/6763 côté hôte, résultats livrés à `browseResultsChangedHandler`.
3. Faux serveur de test à retirer des tests au profit d'un vrai serveur local de test dans `tools/`.
4. Fidélité du rendu : thème, contours, overlay d'édition, images de `Assets.car` décodées (jamais dessinées à la main), gestes (pinch), `.task`, `.alert`.
5. Driver Wayland natif, en plus de X11.
6. Isoler les sondes de diagnostic `IPART_*` derrière une fonctionnalité Cargo.

## 3. Mission préalable : lire Wine et Darling EN ENTIER, comprendre, documenter
Je t'ai demandé de ne pas toucher au moteur tant que tu n'as pas lu et compris le code et les docs de Wine et de Darling « avec tout ce qui va avec », sans travail partiel. Un `docs/ARCHITECTURE.md` provisoire a été écrit trop tôt à partir d'une lecture partielle : tu le remplaces à la fin.

Une session précédente a préparé :
- `docs/lecture/brief.md` : consignes communes de lecture et format des notes ;
- `docs/lecture/notes/` : notes déjà écrites (Wine `server/` : sock.c, protocol.def, request/object/handle, process, thread, fd, async, completion, event lus en entier ; Wine `win32u` : driver.c et le début de window.c).

Étapes :
1. Récupère les sources (réseau GitHub autorisé) dans un dossier de travail : `git clone --depth 1 https://github.com/wine-mirror/wine.git`, `https://github.com/darlinghq/darling.git`, `https://github.com/darlinghq/darling-docs.git`, `https://github.com/darlinghq/darlingserver.git`, `https://github.com/darlinghq/darling-cocotron.git` (ou le dépôt Cocotron indiqué dans les sous-modules de Darling). La wiki GitLab de Wine est bloquée en clone ; essaie WebFetch sur `https://gitlab.winehq.org/wine/wine/-/wikis/Wine-Developer's-Guide` et `https://www.winehq.org/documentation`.
2. Lis en entier toute la documentation des deux projets, et en entier, ligne à ligne, le code des sous-systèmes dont notre moteur dépend. Wine : `server/`, `dlls/ntdll` (chargeur, threads, sync, threadpool, virtual, socket, signal arm64), `dlls/win32u`, `dlls/user32` (controls : button, edit, static, listbox, combo, scroll, menu, dialog, win, class, message, focus, input), `dlls/comctl32` + `uxtheme` + `gdi32` + `dibdrv` (dessin des contrôles et rendu logiciel), `winex11.drv`, `winewayland.drv`, `winemac.drv`, `ws2_32`, `mswsock`, `winhttp` (WebSocket), `dnsapi`, `iphlpapi`, `loader/`, `tools/winebuild`, conformance tests. Darling : `AGENTS.md`, `darling-docs`, `cmake/`, `src/startup`, `src/libelfloader`, `src/duct`, `src/lib`, `src/xtrace`, darlingserver, le code propre à Darling dans `src/frameworks` et `src/private-frameworks`, et Cocotron (Foundation, AppKit, Onyx2D). Catalogue le reste avec le rôle de chaque dossier. N'ouvre PAS l'implémentation de fichiers issus d'Apple (licence APSL, `objc4`, `libdispatch`, `mDNSResponder`, `launchd`, corecrypto, etc.) : notre moteur est clean-room ; note-les comme exclus.
3. Respecte `docs/lecture/brief.md`. Lance les lectures par sous-agents, **un à deux à la fois** (les lancer par dizaines épuise vite la limite d'usage), chacun écrivant sa note dans `docs/lecture/notes/` au fil de l'eau pour ne rien perdre en cas d'interruption. Poursuis les notes existantes au lieu de les refaire. Tiens à jour un tableau de couverture (fichier | lignes | lu en entier / catalogué / exclu).
4. Écris la documentation finale dans `docs/` : un document par sous-système lu (architecture, structures, flux, pièges, leçons pour ipart), un document de synthèse « correspondance Wine/Darling → ipart » (par exemple win32u ↔ UIKit/SwiftUI, user_driver_funcs ↔ `host::Driver`, ws2_32/afd ↔ `conn`/Network.framework, winebuild ↔ liaison HLE, ntdll threadpool ↔ libdispatch, comctl32 ↔ contrôles SwiftUI), le tableau de couverture complet, et remplace `docs/ARCHITECTURE.md`. Pas de travail partiel : si une partie n'est pas lue, dis-le explicitement dans la couverture.
5. Ne modifie le code du moteur qu'une fois cette documentation terminée et poussée.

## 4. Ensuite
Reprends la liste « À faire » du paragraphe 2, dans l'ordre, en t'appuyant sur ce que tu as lu (par exemple l'état et le polling des sockets de `server/sock.c`, les drivers X11/Wayland, la boucle de messages de `win32u`). Fais tourner l'app sous Xvfb pour vérifier avant de me signaler quoi que ce soit.
