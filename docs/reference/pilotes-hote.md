# Pilotes hôte : winewayland.drv, winex11.drv, winemac.drv (Wine) → `host::Driver` (ipart)

Source : lot F, notes détaillées dans `docs/lecture/notes/wine-07-drivers.md`. Couverture : 68 762 lignes lues en entier (Wayland 14 061, X11 30 284, macOS 24 417), aucun fichier non lu. Seuls les principes sont repris.

## 1. Contrat

Le moteur de fenêtres de Wine (`win32u`) ne parle jamais à l'hôte. Il appelle un pilote par une table de pointeurs de fonctions que le pilote enregistre au chargement. Les points d'entrée utiles à une surface de pixels et à des entrées sont : changement de position/style/ordre Z d'une fenêtre, création de la surface de pixels, affichage, commandes système (déplacer, redimensionner, fermer), curseur, activation, titre et icônes, clavier, presse-papiers, modes d'affichage.

## 2. Ce que les trois pilotes ont en commun

- **Surface de pixels logicielle** : le moteur dessine dans un tableau de pixels 32 bits par fenêtre puis appelle un flush avec la zone sale. Wayland : anneau de 3 tampons partagés avec suivi des dégâts PAR tampon. macOS : deux surfaces échangées. X11 : fenêtre X et envoi d'image.
- **Seuls les toplevels ont un objet natif.** Les fenêtres enfants n'existent pas côté hôte ; elles sont dessinées dans la surface du toplevel.
- **Trois façons de recevoir les événements** : un descripteur par thread (X11), un thread de lecture dédié qui injecte l'entrée (Wayland), la boucle principale de l'application avec une file par thread (macOS).
- **Machine à états à trois niveaux** (voulu, demandé à l'hôte, confirmé par l'hôte) avec un numéro de série par propriété pour rejeter les notifications périmées.
- **Presse-papiers** : rendu paresseux, type MIME privé marqueur anti-boucle, données échangées en bloc.

## 3. Pièges relevés

- Hôte asynchrone : ne pas envoyer plusieurs changements d'état en rafale ; Wayland ne présente pas tant que la configuration n'est pas acquittée ; retirer maximisé/plein écran avant d'en ajouter.
- Une fenêtre minimisée est parquée hors écran côté moteur ; ne pas la mapper côté hôte.
- Ne jamais détruire une fenêtre à la demande de l'hôte : fermeture = demande postée, l'application décide.
- Wayland : le déplacement interactif exige le numéro de série du dernier clic ; le positionnement du curseur n'est pas réalisable ; perte de connexion = fin du processus ; une surface détruite doit d'abord être retirée de tous les focus.
- Pixels : prémultiplication alpha exigée par Wayland et macOS.
- Interblocages : un thread qui attend une réponse de l'hôte doit continuer à traiter les requêtes entrantes.

## 4. Correspondance avec ipart

| Wine | ipart | Remarque |
|---|---|---|
| Table du pilote USER | `trait Driver` dans `host.rs` : `resize`, `poll`, `present` | Frontière étroite déjà conforme au principe 3 de `ARCHITECTURE.md` |
| Surface de pixels + flush | `present(&[u32])` | À étendre : rectangles sales et anneau de tampons |
| Événements d'entrée | `enum Input { Down, Move, Up, Char }` | À étendre : clavier physique + disposition, souris, molette, IME, focus, taille |
| winex11.drv | `X11Driver` (minifb) | Fonctionne sous X11 et XWayland |
| winewayland.drv | à créer : pilote Wayland natif | Fil dédié, anneau de 3 tampons SHM, viewport, text_input |
| winemac.drv | sans objet (hôte Linux) | Source d'idées seulement (file par thread, IOSurface) |

## 5. Leçons pour ipart

1. Le pilote se résume à : une surface de pixels par fenêtre, l'injection d'entrées, quelques notifications (taille, focus, plein écran, presse-papiers, clavier). Garder cette frontière étroite.
2. Rendu : tableau logiciel + flush par rectangles sales vers un anneau de 2 à 3 tampons, avec dégâts cumulés par tampon.
3. Séparer les fils : lecture des événements hôte d'un côté, état fenêtre de l'autre ; fusionner les mouvements de pointeur pour ne pas inonder le moteur.
4. La machine à états voulu/demandé/confirmé avec série devient nécessaire dès que l'hôte peut contredire le moteur (rotation, redimensionnement, plein écran).
5. Clavier : code physique + modèle de disposition construit depuis l'hôte ; le moteur fait conversion, répétition et état IME.
6. Tout `UIView` est dessiné dans la surface de sa `UIWindow` ; seul `UIWindow` a une surface hôte.
7. Presse-papiers : rendu paresseux, sans glisser-déposer au départ.

## 6. Questions ouvertes

- Comportement réel des compositeurs et gestionnaires de fenêtres : connu seulement par ce que Wine contourne ; à valider par essais sur les hôtes ciblés.
- Les protocoles Wayland de base ne figurent pas dans les sources lues : détail déduit de l'usage.
- Les parties GDI, XRender, palette, wintab et GL des pilotes ne sont pas reprises.
