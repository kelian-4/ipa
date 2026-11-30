# Couverture de la lecture de Wine et de Darling

Table de couverture finale, construite à partir des sections « Couverture » des 13 notes de `docs/lecture/notes/`. Trois statuts :

- **lu en entier** : lu ligne à ligne (les réserves d'affichage sont dans les notes) ;
- **catalogué** : rôle et taille relevés, contenu non lu (fichiers générés, tests, ressources, familles de stubs identiques) ;
- **exclu** : licence incompatible, jamais lu pour s'en inspirer.

Les nombres sont ceux des notes ; les totaux ci-dessous sont des sommes de ces nombres, non un recomptage.

## 1. Synthèse par lot

| Lot | Périmètre | Note | Lu en entier | Catalogué / non lu | Exclu |
|---|---|---|---|---|---|
| A | `server/` de Wine | wine-02 | 55 604 | 7 075 (fichiers générés) + 478 (build, man) | 0 |
| B | ntdll (PE + Unix) | wine-01 | 48 729 | autres fichiers ntdll hors lot, non comptés | 0 |
| C | user32 et contrôles ; win32u (fenêtres, messages, entrée) | wine-03, wine-05 | 43 140 + 51 932 | 41 (`resource.h`) + 4 247 (`spy.c`, `win32u.spec`) ; tests user32 et win32u : voir H | 0 |
| D | comctl32, uxtheme | wine-04 | 76 394 | 56 416 (tests : comctl32 52 812, uxtheme 3 604), ressources binaires | 0 |
| E | GDI, dibdrv, gdi32 | wine-06 | 62 563 | 0 | 0 |
| F | pilotes Wayland, X11, macOS | wine-07 | 68 762 | 0 | 0 |
| G | réseau (ws2_32, iphlpapi, dnsapi, winhttp, mswsock) | wine-08 | 49 095 | 18 533 (tests, base `services`) | 0 |
| H | loader, winebuild, tests user32/win32u | wine-09 | 115 727 | `resource.rc`, `*.plist`, `wine.desktop` : quelques dizaines de lignes | 0 |
| I | Darling : docs, démarrage, duct, xtrace | darling-01 | 23 285 | 18 liens symboliques non résolus | 129 |
| J | darlingserver | darling-02 | 52 289 | 6 981 (tests : sources hôte, fuzz, fixtures) | 788 219 |
| K | frameworks Darling | darling-03 | 134 869 | 977 771 (22 084 fichiers) | 31 554 (66 fichiers) |
| L | Cocotron : Onyx2D, QuartzCore, CoreGraphics, CoreText, AppKit, CoreData | darling-04 | ≈ 278 866 (voir § 3.L) | ≈ 169 600 (tests) + 84 images + 65 SVG | voir § 4 |
| | **Total lu en entier** | | **≈ 1 061 000** | | |

Le total Wine (A à H) est de 571 946 lignes lues. Le recouvrement entre la note wine-05 et la note wine-06 est écarté : les fichiers GDI que wine-05 renvoyait « à la tâche GDI » (50 307 lignes) sont comptés une seule fois, dans E.

## 2. Wine

### Lot A : `server/` (wine-02)

55 fichiers, 55 604 lignes lues en entier : `sock.c` 4 395, `protocol.def` 4 357, `queue.c` 4 202, `window.c` 3 329, `fd.c` 3 315, `registry.c` 2 430, `thread.c` 2 404, `process.c` 2 056, `mapping.c` 1 866, `token.c` 1 645, `trace.c` 1 741, `named_pipe.c` 1 648, `console.c` 1 563, `change.c` 1 288, `device.c` 1 126, `winstation.c` 995, `async.c` 985, `handle.c` 951, `request.c` 910, `region.c` 888, `ptrace.c` 857, `object.c` 860, `d3dkmt.c` 828, `file.c` 689, `directory.c` 670, `debugger.c` 674, `mailslot.c` 629, `clipboard.c` 619, `hook.c` 573, `mach.c` 548, et les autres fichiers du dossier (atom, class, event, completion, mutex, semaphore, timer, symlink, signal, serial, alpc, unicode, procfs, inproc_sync, main, headers).

| Chemin | Lignes | Statut |
|---|---|---|
| `request_trace.h` | 4 676 | catalogué (généré depuis `protocol.def`, non lu) |
| `request_handlers.h` | 2 399 | catalogué (généré, non lu) |
| `Makefile.in`, `wineserver*.man.in` (×3) | 478 | non lu |

Total des fichiers C/H/def : 62 679 lignes (55 604 + 7 075).

### Lot B : ntdll (wine-01)

| Chemin (`dlls/ntdll/`) | Lignes | Statut |
|---|---|---|
| `loader.c` | 4 965 | lu en entier |
| `thread.c`, `process.c`, `env.c` | 732 + 754 + 732 | lu en entier |
| `sync.c` | 1 506 | lu en entier |
| `threadpool.c` | 3 507 | lu en entier |
| `exception.c` | 1 055 | lu en entier |
| `signal_arm64.c`, `signal_arm64ec.c` | 904 + 2 270 | lu en entier |
| `unix/virtual.c` | 7 068 | lu en entier |
| `unix/file.c` | 7 827 | lu en entier |
| `unix/sync.c` | 3 731 | lu en entier |
| `unix/socket.c` | 2 693 | lu en entier |
| `unix/thread.c` | 2 845 | lu en entier |
| `unix/process.c` | 2 016 | lu en entier |
| `unix/loader.c` | 2 102 | lu en entier |
| `unix/server.c` | 2 053 | lu en entier |
| `unix/signal_arm64.c` | 1 969 | lu en entier |
| autres fichiers (actctx, heap, rtl, registry, debug…) | non compté | hors lot, non lu |
| en-têtes (`include/`, `unix_private.h`) | non compté | consultés ponctuellement, non comptés |

Total : 48 729 lignes (16 425 côté PE, 32 304 côté Unix).

### Lot C : user32 et win32u (wine-03, wine-05)

`dlls/user32` : 43 140 lignes sur 43 181 lues en entier, soit 41 fichiers : contrôles (`edit.c` 5 168, `listbox.c` 3 280, `combo.c` 2 100, `button.c` 1 100, `static.c` 831, `scroll.c` 458), dialogues (`dialog.c` 1 970, `defdlg.c` 443, `msgbox.c` 554), fenêtres et messages (`win.c`, `class.c`, `winproc.c`, `message.c`, `input.c`, `nonclient.c`, `defwnd.c`, `menu.c`, `uitools.c`, `text.c`), MDI 1 902, curseurs 2 531, presse-papiers 1 342, DDE (client, serveur, misc), `sysparams.c` 1 114. Seul `resource.h` (41 lignes) est catalogué.

`dlls/win32u` (hors fichiers GDI, comptés en E) : 51 932 lignes lues en entier, dont `window.c` 6 759, `message.c` 4 907, `input.c` 3 202, `sysparams.c` 8 211, `menu.c` 4 718, `defwnd.c` 3 159, `dce.c` 2 269, `scroll.c` 1 514, `driver.c` 1 472, `class.c` 1 126, `painting.c` 1 039, `winstation.c` 1 049, `main.c` 2 607, `gdi_driver.h` 456, `win32syscalls.h` 4 145 (fichier généré, lu comme structure et inventaire des noms).

| Chemin | Lignes | Statut |
|---|---|---|
| `win32u/spy.c` | 2 705 | catalogué (traceur de messages, non lu) |
| `win32u/win32u.spec` | 1 542 | catalogué (reflété par `win32syscalls.h`) |
| `win32u/Makefile.in` | 58 | non lu (construction) |
| `win32u/tests/` | 9 927 | `win32u.c` 3 136 et `d3dkmt.c` 6 790 relus en H ; le reste catalogué |

### Lot D : comctl32 et uxtheme (wine-04)

| Chemin | Lignes | Statut |
|---|---|---|
| `comctl32/` : `listview.c` 12 056, `toolbar.c` 7 172, `treeview.c` 6 135, `propsheet.c` 3 982, `imagelist.c` 3 862, `rebar.c` 3 789, `tab.c` 3 482, `commctrl.c` 3 221, `monthcal.c` 3 025, `tooltips.c` 2 355, `header.c` 2 305, `comboex.c` 2 178, `trackbar.c` 2 095, `datetime.c` 1 803, `status.c` 1 309, `updown.c` 1 282, `pager.c` 1 162, `dpa.c`, `animate.c`, `progress.c`, `ipaddress.c`, `hotkey.c`, `dsa.c`, `draglist.c`, `string.c`, `flatsb.c`, `smoothscroll.c`, `nativefont.c`, `comctl32.h`, `comctl32.spec`, `Makefile.in` | 67 375 | lu en entier |
| `uxtheme/` (18 fichiers : `draw.c`, `msstyles.c`, `stylemap.c`, `system.c`, …) | 9 019 | lu en entier |
| `comctl32/tests/` | 52 812 | non lu |
| `uxtheme/tests/` | 3 604 | non lu |
| `comctl32.rc`, ressources binaires | n. c. | non lu |

Total lu : 76 394. `listview.c` : les lignes 1 à 9 000 ont été lues par un sous-agent, 9 001 à 12 056 en lecture directe.

### Lot E : GDI, dibdrv, gdi32 (wine-06)

62 563 lignes lues en entier, rien de catalogué : `win32u/font.c` 7 054, `freetype.c` 3 918, `opentype.c` 772, `vertical.c` 178, `emfdrv.c` 580, `dibdrv/` 15 004 (`primitives.c` 8 244, `objects.c` 2 274, `graphics.c` 1 617, `bitblt.c` 1 494, `dc.c` 1 084, `dibdrv.h` 291), puis les fichiers GDI plats de win32u (46 089 au total avec dibdrv), et `gdi32/` 16 474 (`dc.c`, `text.c`, `emfdc.c` 3 004, `enhmetafile.c` 3 012, `metafile.c`, `metadc.c`, `objects.c`, `icm.c`, …).

`win32u/freetype.c` contient une branche d'énumération de polices par CoreText pour macOS : code Wine, pas Apple.

### Lot F : pilotes hôte (wine-07)

| Pilote | Lignes | Statut |
|---|---|---|
| `winewayland.drv` (dont 13 protocoles XML, 5 361) | 14 061 | lu en entier |
| `winex11.drv` | 30 284 | lu en entier |
| `winemac.drv` | 24 417 | lu en entier |

Total : 68 762 lignes. Aucun en-tête Apple/APSL détecté (seul faux positif : le mot `CAPSLOCK`). Réserve de la note : bannières, lignes vides et certaines traces filtrées à l'affichage.

### Lot G : réseau (wine-08)

| Chemin | Lignes | Statut |
|---|---|---|
| `ws2_32/` (`socket.c` 4 510, `protocol.c` 2 446, `unixlib.c` 1 357, `async.c` 462, …) | 9 184 | lu en entier |
| `mswsock/` | 208 | lu en entier |
| `iphlpapi/` | 5 695 | lu en entier |
| `dnsapi/` | 3 747 | lu en entier |
| `winhttp/` (`request.c` 5 280, `session.c` 2 902, `socket.c` 1 214, `net.c` 866, `url.c` 567, …) | 12 112 | lu en entier |
| `ws2_32/tests/sock.c` | 15 187 | lu en entier |
| `ws2_32/tests/afd.c` | 2 962 | lu en entier |
| `ws2_32/services` | 325 | catalogué |
| `ws2_32/tests/protocol.c` 3 227, `winhttp/tests/` (6 604 + 2 131 + 842), `iphlpapi/tests/iphlpapi.c` 4 203, `dnsapi/tests/` | ≈ 18 200 | catalogué (tests, non lu) |

Total lu : 49 095 ; catalogué : 18 533 avec la base `services`.

### Lot H : loader, winebuild, tests (wine-09)

| Chemin | Lignes | Statut |
|---|---|---|
| `loader/` (`main.c`, `preloader.c`, `preloader_mac.c`, plist, desktop) | 2 366 | lu en entier |
| `loader/wine.inf.in` | 1 361 | lu en entier comme données |
| `tools/winebuild/` (`build.h`, `main.c`, `parser.c`, `import.c`, `spec32.c`, `utils.c`, `relay.c`, `res32.c`, `spec16.c`, `res16.c`, man) | 9 791 | lu en entier |
| `user32/tests/` (`msg.c` 21 999, `win.c` 14 854, `input.c` 6 973, `generated.c` 7 337, `sysparams.c` 4 813, …) | ≈ 98 000 | lu en entier ; `generated.c` en format compact |
| `win32u/tests/` (`win32u.c`, `d3dkmt.c` 6 790) | ≈ 9 900 | lu en entier |

Total : 115 727 lignes relues sans filtre d'assertions (loader 3 727 + winebuild 9 791 + tests 102 209). Seules exceptions : `generated.c` (compact), `resource.rc`, `wine.inf.in`, `*.plist` (lus comme données).

## 3. Darling

### Lot I : documentation, démarrage, duct, xtrace (darling-01)

| Chemin | Lignes | Statut |
|---|---|---|
| `AGENTS.md` | 478 | lu en entier |
| `darling-docs/` (50 fichiers) | 3 784 | lu en entier |
| `cmake/` (28 fichiers) | 2 413 | lu en entier |
| `src/startup/` (lanceur, `mldr/`) | 10 398 | lu en entier |
| `src/libelfloader/` | 1 044 | lu en entier |
| `src/duct/` (11 fichiers), `src/lib/` (8 fichiers) | 175 + 422 | lu en entier |
| `src/xtrace/` (22 fichiers) | 4 571 | lu en entier |
| `startup/mldr/include/arm/cpu_capabilities.h` | 129 | exclu (licence Apple) |
| 18 liens symboliques vers le SDK macOS | n. c. | non résolus, non lus |

Total lu : 23 285.

### Lot J : darlingserver (darling-02)

| Chemin | Lignes | Statut |
|---|---|---|
| `CMakeLists.txt`, `include/`, `internal-include/`, `src/*.cpp`, `src/*.h` | ≈ 13 700 | lu en entier |
| `src/codesign/` | 1 349 | lu en entier |
| `scripts/generate-rpc-wrappers.py` | 1 812 | lu en entier |
| `tools/` | 816 | lu en entier |
| `duct-tape/` hors `xnu/` et `pthread/` | ≈ 14 700 | lu en entier |
| `tests/*.md` | 595 | lu en entier |
| `tests/` (sources hôte, fuzz, fixtures, scripts) | 6 981 | catalogué |
| `duct-tape/xnu/` | 782 443 | exclu (APSL) |
| `duct-tape/pthread/` | 5 776 | exclu (APSL) |
| `defines/sys/kdebug_private.h` | n. c. | exclu (licence Apple) |

Total hors exclusions : 59 270 (dont 7 576 de tests : 595 de documentation lus, 6 981 catalogués) ; lu : 52 289.

### Lot K : frameworks (darling-03)

- **Lu en entier** : 707 fichiers, 134 869 lignes (dont `CoreServices` 92 fichiers/37 529 lignes, `Carbon` 24/6 232, `ApplicationServices` 18/4 822, `CloudKit` 47/4 215, `UIFoundation` 16/4 339).
- **Catalogué** : 22 084 fichiers, 977 771 lignes. Ce sont des stubs identiques (vérifiés par programme), des familles de fichiers de même structure et des en-têtes d'API sans logique (`AddressBook`, `Automator`, `AVFoundation`, `Contacts`, `CoreImage`, etc.).
- **Exclu** : 66 fichiers, 31 554 lignes (code Apple, Cocotron ou Khronos), par exemple 24 fichiers (7 387 lignes) de `UIFoundation`, 6 (1 400 lignes) de `DiskArbitration`.
- 17 fichiers binaires non comptés.

Aucun fichier de code écrit par Darling n'est « non lu ». Les tables de données (`MacErrors.h`, `MacErrorNames.inc`, plist), `NSBidiHelper.m`, `OpenAL/CMakeLists.txt` et les trois `classes.m` de `dev-stubs` ont été lus comme données.

### Lot L : Cocotron (darling-04)

| Chemin | Lignes | Statut |
|---|---|---|
| Onyx2D, 97 `.m` hors `O2Context*.m` et tableau de glyphes | 34 084 | lu en entier |
| Onyx2D : en-têtes (106), `platform_Windows/`, CMake/plist | 6 020 + 3 755 + 201 | lu en entier |
| `O2Font.m`, tableau glyphe Adobe → Unicode (569–4 871) | 4 303 | vérifié par motif, non relu ligne à ligne |
| `O2Context.m` 1 627, `O2Context_builtin.m` 1 914 | 3 541 | lu par sous-agent, non revérifié |
| QuartzCore, 39 fichiers (CALayer, animations, transactions…) | 6 361 | lu par sous-agent, non revérifié |
| QuartzCore, 65 autres fichiers | ≈ 1 001 (déduit) | lu en entier par moi |
| CoreGraphics (139 fichiers) | 21 023 | lu en entier |
| CoreText (47 fichiers) | 5 726 | lu en entier |
| AppKit `X11.backend` (29), `Wayland.backend` (76) | 9 256 + 13 061 | lu en entier |
| AppKit noyau (lots a0 à a135) | 20 692 + 95 419 + 5 885 | lu en entier |
| AppKit `Win32.subproj` (69) | 13 526 | lu en entier |
| AppKit `NSColorPicker.subproj` : code | 977 | lu en entier ; nib et images lus comme données |
| AppKit `nib.subproj` (34) | 3 995 | lu en entier |
| AppKit en-têtes `include/AppKit`, parties 1 et 2 | 19 403 + 7 493 | lu en entier |
| AppKit `private-include` (18 fichiers) | 979 | relu en entier |
| AppKit ressources texte | 850 | lu en entier |
| Racine, `Cocoa/`, `formatting/`, `CoreAutoLayout/`, `CollectionViewCore/` | 2 112 | lu en entier |
| `LICENSE`, `THIRD-PARTY-NOTICES.md` | 278 | lu en entier |
| `CoreData/` (78 fichiers) | 8 071 | lu en entier |
| `examples/` (31 fichiers) | 4 427 | code et configuration lus ; nibs lus comme données |
| `tests/` documentation (30 `.md`) | 632 | lu en entier |
| `tests/` programmes et fixtures (960 `.m`, 178 `.c`, 144 `.sh`, 37 `.py`, 9 `.swift`, 7 `.rb`, nibs, `.car`…) | ≈ 169 600 | catalogué |
| `NSSpellingViewController.xib` ×3 | 7 137 | lu comme données (XML parcouru par script) |
| `UnicodeData.txt`, `BidiMirroring.txt` | 11 217 | lu comme données (format vérifié ; 1 ligne mal formée, trou U+01CE–01D1) |
| `defaultBindingOptions.plist`, `StandardKeyBindings.keybindings` | 153 | lus à l'époque, non relus (1 ligne de dérive) |
| nib compilés hors ColorPicker (33 fichiers) | n. a. | lus comme données (classes, connecteurs, chaînes) |
| images/PDF/AI (84 fichiers), SVG (65) | n. a. | catalogué (métadonnées), non décodé |
| Foundation | 0 | absent du dépôt |

Total « lu en entier » retenu pour L : ≈ 278 866 lignes, somme des lignes du tableau marquées lues en entier (les lignes lues comme données ne sont pas incluses).

## 4. Exclusions pour licence

| Élément | Lignes | Motif |
|---|---|---|
| `darlingserver/duct-tape/xnu/` | 782 443 | APSL (Apple) |
| `darlingserver/duct-tape/pthread/` | 5 776 | APSL (Apple) |
| `defines/sys/kdebug_private.h` | n. c. | licence Apple |
| `startup/mldr/include/arm/cpu_capabilities.h` | 129 | APSL (« Copyright Apple Inc. ») |
| Lot K : 66 fichiers (Apple, Cocotron, Khronos) | 31 554 | licences non exploitables |
| Blocs `<copied from="xnu://…">` | — | jamais réutilisés |
| Onyx2D : `O2ColorConversion.m`, `O2ColorICC.m`, `O2ImageSource_PSD.m` et leurs en-têtes | n. c. | en-tête GPLv3 : comportement seul, jamais de texte |
| Onyx2D : `O2EncoderPixels.m` et assimilés | n. c. | copyright Lubos Dolezel 2026 sans texte de licence |
| Wine | — | LGPL 2.1+ : aucun fichier exclu, aucun code copié |

Aucun code, aucune structure de données copiés dans `crates/` : les notes ne rapportent que des principes, des formats et des cas limites.

## 5. Ce qui n'a pas été lu

1. **Tests.** Wine : `comctl32/tests` (52 812) et `uxtheme/tests` (3 604) non lus ; `ws2_32`, `winhttp`, `iphlpapi`, `dnsapi` cataloguées (≈ 18 200). Ceux de `user32` et `win32u` ont été relus en H. Darling : `darlingserver/tests` 6 981 lignes catalogués ; Cocotron ≈ 169 600 lignes catalogués. L'utilisateur a jugé que les tests ne bloquent pas la suite.
2. **Fichiers générés.** `request_trace.h` (4 676) et `request_handlers.h` (2 399), issus de `protocol.def` (lu en entier). `win32syscalls.h` a été lu comme structure et inventaire, pas ligne à ligne.
3. **Stubs du lot K.** Environ 978 000 lignes cataloguées : stubs identiques vérifiés par programme, familles de fichiers de même forme et en-têtes d'API sans logique. Aucun comportement n'en est tiré.
4. **Parties de L lues par sous-agent et non revérifiées.** `O2Context.m`, `O2Context_builtin.m` (3 541 lignes) et 39 fichiers QuartzCore (6 361 lignes) : ce sont les fichiers qui décrivent la composition et le dessin de contexte, donc les plus utiles au rendu d'ipart. À relire avant de s'y fier pour des cas limites. La note les marque « à revérifier ligne à ligne ».
5. **Ressources.** 84 images/PDF/AI et 65 SVG cataloguées, nib lus comme données, `UnicodeData.txt` lu comme données (1 ligne corrompue).
6. **Note wine-05 (win32u).** Journal provisoire écrit avant la lecture GDI. Son tableau de couverture marque comme « non lus, confiés à la tâche GDI » 50 307 lignes qui sont lues ensuite dans wine-06. La couverture correcte de ces fichiers est celle de wine-06 ; les deux notes ne sont pas fusionnées.
7. **Sous-agents.** Partie de `listview.c` (lignes 1–9 000) lue par un sous-agent ; une partie de QuartzCore et de `O2Context*` idem. Les autres lectures sont directes.
8. **Wine, hors lot.** Autres fichiers de ntdll (actctx, heap, rtl, registry, debug), tout le reste de `dlls/`, `programs/`, `libs/` : non lus, hors périmètre fixé.
9. **Instantané.** Le dépôt Darling a avancé entre les passages (`nib.subproj` : 3 995 lignes contre 3 906 ; `private-include` de 10 à 18 fichiers). Les lectures de L portent sur le commit `26c3bee` du 2026-11-29 pour les dernières annexes ; relever le commit exact avant toute comparaison.
