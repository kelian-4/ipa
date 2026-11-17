Tu participes à une lecture collective de Wine et de Darling pour un projet Rust nommé ipart. Réponds en français. Mon shell est fish. Ne mets aucun commentaire dans le code que tu écris, mais tu n'écris pas de code : tu produis uniquement des notes de lecture en markdown.

## Contexte
ipart est un moteur Rust, clean-room, qui exécute des applications iOS (Mach-O arm64, SwiftUI/UIKit) sur Linux, à la manière de Wine pour Windows et de Darling pour macOS : émulation CPU, chargement Mach-O, réimplémentation côté hôte des frameworks iOS (UIKit, SwiftUI, Foundation, Network, CoreGraphics, Dispatch), session persistante, rendu logiciel, fenêtre hôte réduite à une surface de pixels et des entrées. Pour concevoir ce moteur proprement, on lit en entier le code des sous-systèmes de Wine et de Darling dont il dépend, puis on rédige une documentation fidèle. Tu prends UN lot de lecture (voir plus bas, je te dirai lequel) ; d'autres comptes lisent les autres lots en parallèle.

## Règles non négociables
- Lecture complète : un fichier n'est « lu en entier » que si tu l'as lu ligne à ligne (Read par tranches de 1500 à 2000 lignes). Aucun survol, aucune déduction d'après les noms. Ce que tu ne lis pas est classé « catalogué » (rôle en une ligne) ou « non lu », jamais présenté comme lu.
- Clean-room : ne copie aucun code ni aucun commentaire. Paraphrase les structures, invariants, flux et raisons de conception, avec des références `fichier:fonction`, sans longs extraits.
- Exclusion Apple : n'ouvre pas l'implémentation des fichiers issus d'Apple (licence APSL, « Copyright Apple Inc. » sur du code Apple importé : objc4, libdispatch, mDNSResponder, launchd, corecrypto, Foundation/CoreFoundation Apple, etc.). Note-les comme « exclu (licence Apple) » avec leur chemin.
- Ne modifie ni le code du dépôt ni les notes des autres lots. Ton seul livrable est le fichier de notes de ton lot.

## Mise en place
1. Clone le dépôt privé : `gh repo clone kelian-4/ipa` (ou `git clone https://github.com/kelian-4/ipa`). Lis `docs/lecture/brief.md` : il fixe le format des notes. Lis aussi les notes existantes dans `docs/lecture/notes/` pour reprendre le même style. Chemin des sources : remplace partout `/tmp/ref/full` ou le chemin des sources du brief par le dossier où tu clones ci-dessous.
2. Récupère les sources dans un dossier de travail à part, en clones superficiels :
   - `git clone --depth 1 https://github.com/wine-mirror/wine.git`
   - `git clone --depth 1 https://github.com/darlinghq/darling.git`
   - `git clone --depth 1 https://github.com/darlinghq/darling-docs.git`
   - `git clone --depth 1 https://github.com/darlinghq/darlingserver.git`
   - `git clone --depth 1 https://github.com/darlinghq/darling-cocotron.git`
   Ne clone que ce dont ton lot a besoin. La wiki GitLab de Wine est bloquée (Anubis) : ne perds pas de temps dessus.
3. Utilise des sous-agents si tu veux, un à deux à la fois seulement : en lancer beaucoup épuise vite la limite d'usage.

## Rendu : un fichier de notes par lot
Écris ton fichier `docs/lecture/notes/<nom-du-lot>.md` au fil de l'eau (une section par fichier lu, pour ne rien perdre si ta session est coupée), puis consolide à la fin selon le format du brief :
1. Titre et paragraphe de portée.
2. `## Couverture` : tableau `chemin | lignes | statut` (lu en entier / catalogué / exclu / non lu), avec le total de lignes lues en entier. Chaque fichier ou groupe de fichiers de ton périmètre y figure.
3. `## Architecture` : organisation, acteurs, invariants, flux principaux, schéma ASCII si utile.
4. `## Structures de données et interfaces clés`.
5. `## Flux détaillés` : séquences pas à pas.
6. `## Cas limites, pièges, choix non évidents`.
7. `## Leçons pour ipart` : ce que le moteur iOS doit reproduire ou éviter, avec les fonctionnalités iOS concernées (NWConnection, NWBrowser, UIView, UITextField, UITouch, CALayer, dispatch, RunLoop, SwiftUI).
8. `## Questions ouvertes`.

## Remise sur le dépôt
Quand ta note est terminée (ou à chaque étape importante, pour ne rien perdre) :
```
git add docs/lecture/notes/<nom-du-lot>.md
git commit -m "Notes de lecture : <nom-du-lot>"
git pull --rebase origin main
git push origin main
```
Comme chaque compte n'écrit que son propre fichier, il n'y a pas de conflit ; si `push` est refusé, refais `git pull --rebase origin main` puis `git push origin main`. Ne pousse rien d'autre que ton fichier de notes.

## Fin de tâche
Termine par un résumé de 10 lignes : ce qui est lu en entier, ce qui ne l'est pas, les trois constats les plus importants pour ipart, et le nom du commit poussé.

## Lots disponibles (je te dirai le tien)
Sources Wine : dossier `wine/`. Sources Darling : `darling/`, `darling-docs/`, `darlingserver/`, `darling-cocotron/`.

| Lot | Fichier de notes | Périmètre à lire en entier |
|---|---|---|
| A | wine-02b-server-fin.md | `wine/server/` : mutex.c, semaphore.c, inproc_sync.c, main.c, signal.c, directory.c, symlink.c, file.c, mapping.c, device.c, change.c, named_pipe.c, console.c (le reste de server/ est déjà lu ou catalogué ; voir `wine-02-server.md`) |
| B | wine-01-ntdll.md | `wine/dlls/ntdll/` : loader.c, thread.c, sync.c, threadpool.c, process.c, env.c, exception.c, signal_arm64.c, signal_arm64ec.c, et `wine/dlls/ntdll/unix/` : virtual.c, socket.c, sync.c, thread.c, process.c, loader.c, server.c, file.c, signal_arm64.c |
| C | wine-03-user32.md | `wine/dlls/user32/` et `wine/dlls/user32/controls/` : button, edit, static, listbox, combo, scroll, menu, dialog, win, class, message, focus, input |
| D | wine-04-comctl32-uxtheme.md | `wine/dlls/comctl32/` (contrôles courants et leur dessin) et `wine/dlls/uxtheme/` |
| E | wine-06-gdi.md | `wine/dlls/gdi32/`, `wine/dlls/gdi32/dibdrv/` et les fichiers GDI de `wine/dlls/win32u/` : bitblt, bitmap, brush, dc, dib, dibdrv/, font, freetype, gdiobj, opentype, palette, path, pen, region, mapping, painting (partie GDI) ; rendu logiciel et dessin des contrôles |
| F | wine-07-drivers.md | `wine/dlls/winex11.drv/`, `wine/dlls/winewayland.drv/`, `wine/dlls/winemac.drv/` : cycle de vie des fenêtres hôte, entrée, surfaces, presse-papiers, correspondance avec `user_driver_funcs` |
| G | wine-08-reseau.md | `wine/dlls/ws2_32/`, `wine/dlls/mswsock/`, `wine/dlls/winhttp/` (WebSocket compris), `wine/dlls/dnsapi/`, `wine/dlls/iphlpapi/`, et les tests de conformité `wine/dlls/ws2_32/tests/` (afd.c, sock.c) |
| H | wine-09-loader-winebuild.md | `wine/loader/`, `wine/tools/winebuild/` (liaison des imports, fichiers .spec), et les tests de conformité `wine/dlls/user32/tests/`, `wine/dlls/win32u/tests/` (catalogue + lecture des tests utiles à ipart) |
| I | darling-01-docs-et-demarrage.md | `darling/AGENTS.md`, `darling-docs/` entier, `darling/cmake/`, `darling/src/startup/`, `darling/src/libelfloader/`, `darling/src/duct/`, `darling/src/lib/`, `darling/src/xtrace/` |
| J | darling-02-darlingserver.md | `darlingserver/` entier (RPC, threads, kqchannels, duct tape) ; exclure ce qui vient d'Apple (XNU) |
| K | darling-03-frameworks.md | Dans `darling/src/frameworks/` et `darling/src/private-frameworks/` : lire en entier uniquement le code écrit par le projet Darling (couches de compatibilité, shims) ; cataloguer le reste avec le rôle de chaque dossier ; exclure ce qui est issu d'Apple |
| L | darling-04-cocotron.md | `darling-cocotron/` : Foundation, AppKit, Onyx2D (rendu), QuartzCore, CoreGraphics, CoreText |

Si ton lot est trop gros pour ta limite d'usage, lis dans l'ordre du tableau, écris la couverture honnêtement (« non lu » pour le reste) et pousse quand même : un autre compte reprendra la suite.
