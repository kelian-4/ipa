# Fenêtres, messages, focus, Z-order : user32 / win32u (Wine) → `ui`, `uikit`, `host` (ipart)

Sources : lot C (user32, 43 140 lignes sur 43 181 lues en entier) et note win32u (`docs/lecture/notes/wine-03-user32.md`, `wine-05-win32u.md` : 51 932 lignes lues en entier ; GDI/dibdrv traités dans `rendu.md`). Rien n'est repris du code : seuls les principes, structures et cas limites sont retenus.

## 1. Ce que fait Wine

```
application → user32 (contrôles, dialogues, wndproc ANSI/Unicode, presse-papiers)
            → NtUser* → win32u (fenêtres, messages, entrée, peinture/DCE, menus, classes)
            → requêtes wineserver (arbre, Z, files, focus, région sale) + pilote hôte
```

- **Source de vérité** : wineserver tient l'arbre des fenêtres, l'ordre Z, le foreground, les files de messages, les minuteries, la région de mise à jour. Chaque processus garde une copie minimale (`WND`) et lit l'état d'entrée en mémoire partagée par seqlock, sans aller-retour.
- **Invariant central** : une fenêtre n'est modifiée que par son thread propriétaire. Toute demande venue d'un autre thread devient un message interne (`WM_WINE_*`, bit 31) envoyé au propriétaire.
- **Messages** : types ASCII/UNICODE/NOTIFY/CALLBACK/POSTED/HARDWARE/WINEVENT ; bits de réveil `QS_*` (POSTMESSAGE, TIMER, PAINT, SENDMESSAGE, KEY, MOUSEMOVE…) ; envoyés synchrones prioritaires sur entrée, puis dessin, puis minuteries.
- **Création d'une fenêtre** : 21 étapes ordonnées (résolution du parent, styles, requête serveur, hook CBT avec veto possible, `WM_GETMINMAXINFO`, surface, `WM_NCCREATE`, `WM_CREATE`, `WM_SIZE`/`WM_MOVE`…). L'ordre des messages est un contrat externe dont les applications dépendent.
- **Focus, activation, capture** : un seul état par file de messages (active, focus, capture, propriétaire de menu, déplacement/redimensionnement), tous mis à jour côté serveur ; à chaque changement, notifications `WM_KILLFOCUS`/`WM_SETFOCUS`/`WM_ACTIVATE` envoyées, avec re-vérification de l'existence de la fenêtre après chaque envoi (l'application peut détruire l'objet pendant la notification).
- **Z-order** : calculé par le serveur ; `WS_EX_TOPMOST` uniquement via `SetWindowPos` ; popups possédés repositionnés avec le propriétaire ; fenêtre minimisée garée hors écran (-32000).
- **Hit-test** : le serveur renvoie les fenêtres candidates, le client envoie `WM_NCHITTEST` jusqu'à un résultat non transparent.
- **Souris** : mouvements coalescés (jamais les clics, jamais à travers un changement de fenêtre cible ou de bouton) ; double-clic = délai + distance ; seuil de glissement `DragDetect`.
- **Peinture** : région de mise à jour côté serveur ; `WM_PAINT` n'arrive que lorsque rien d'autre n'est prêt ; effacement puis dessin clippé ; flush des surfaces à l'idle, ou après 50 ms (voir `rendu.md`).
- **Presse-papiers** : cache client indexé par numéro de séquence ; rendu paresseux ; formats absents synthétisés ; tout rendre quand le propriétaire disparaît.
- **IME** : la composition est transformée en touche fantôme `VK_PROCESSKEY` ; résultats concaténés tant qu'ils ne sont pas consommés.
- **Syscalls** : 1 540 noms déclarés, 484 implémentés ; table générée par une seule liste de signatures ; les autres lèvent une exception nommée.

## 2. Pièges relevés

- Presque toute API peut envoyer un message synchrone qui détruit l'objet en cours de traitement : re-vérifier après chaque envoi.
- Un verrou global ne doit jamais être tenu pendant un rappel applicatif.
- Boucles modales imbriquées (menus, déplacement, barres de défilement) : état statique global, un seul suivi à la fois.
- DPI : trois contextes (système, fenêtre, thread) ; conversion à toute frontière publique ; ratios entiers num/den.
- Messages à pointeur : ne traversent pas les threads sans empaquetage.
- Anomalies connues de Wine à ne pas imiter : `SETACTIVEWNDTRKTIMEOUT`, touches mortes, `GetPointerInfoList` sans historique.

## 3. État d'ipart et correspondance

| Wine | ipart | Écart |
|---|---|---|
| `WND`, arbre de fenêtres | `ui::Node`, `UiKit::frames` (`HashMap<u64, [f64;4]>`) | pas de parent/Z-order explicites ni de `CALayer` |
| file de messages, `GetMessage` | boucle d'événements du moteur, `ui::Event`, `host::Driver::poll` | pas de priorités ni de sources de run loop |
| `WM_LBUTTONDOWN/MOVE/UP` | `host::Input { Down, Move, Up, Char }`, `UiKit::touch` | un seul doigt ; pas de phases d'annulation ni de tap count |
| hit-test (`WM_NCHITTEST`) | `render_hits` | pas de descente en Z inverse avec `point(inside:with:)` |
| focus / `SetFocus` | non modélisé (`Char` va au nœud trouvé par `find_node`) | pas de `becomeFirstResponder`, chaîne de répondeurs absente |
| `user_driver_funcs`, null driver | `trait Driver { resize, poll, present }` | conforme ; ajouter focus, taille, presse-papiers |
| surface de fenêtre + zone sale | `present(&[u32])` | tampon entier, sans rectangle sale |
| presse-papiers | absent | UIPasteboard à créer |
| `DefWindowProc` | comportements par défaut de `UIView`/`UIViewController` dans `hle`/`uikit` | à structurer en chaîne de répondeurs |

## 4. Recommandations pour ipart

1. Un arbre de vues unique, un seul propriétaire (le fil principal), pas de serveur externe. L'invariant « UIKit ne se touche que depuis le fil principal » remplace le verrou.
2. Chaîne de répondeurs : `UIResponder.next` correspond au « remonter au parent » de `defwnd.c` ; `becomeFirstResponder`/`resignFirstResponder` avec re-vérification après chaque rappel.
3. Hit-test hiérarchique en ordre Z inverse, vues transparentes sautées ; `UITouch` avec identifiant, phase, position en points depuis le haut gauche, tap count ; coalescer les mouvements mais jamais down/up.
4. Run loop : sources d'entrée, observateurs « avant attente » pour `layoutSubviews` → `drawRect` → commit, minuteries ; `setNeedsDisplay`/`setNeedsLayout` accumulent une zone sale, flush groupé en fin de tour.
5. Ordre des notifications de cycle de vie (`viewWillAppear`, `layoutSubviews` avant dessin, `becomeFirstResponder`) : l'ordre est un contrat ; le fixer par des tests nommés.
6. Points logiques contre pixels : `UIScreen.scale`, conversion à la frontière du pilote uniquement.
7. Presse-papiers : `changeCount` = numéro de séquence, types UTI, rendu paresseux, synchronisation avec l'hôte avant lecture.
8. Table de dispatch générée depuis une seule liste de signatures ; les non-implémentés échouent bruyamment en nommant la fonction (déjà l'esprit des sondes `IPART_*`).

## 5. À ne pas reproduire

Décoration non cliente (barres de titre), menus déroulants Windows, MDI, DDE, WinHelp, handles numériques 32 bits, double API ANSI/Unicode, boucles modales imbriquées (préférer des machines à états), état statique global de suivi.

## 6. Questions ouvertes

- Les `tests/` de user32 (101 011 lignes) sont catalogués, non lus : ils fixeraient les cas limites de messages.
- `spy.c` (traceur de messages) catalogué : modèle possible d'un traceur d'événements UIKit.
- Granularité d'une « scène » iOS par rapport à une fenêtre hôte : non établie par la lecture.
