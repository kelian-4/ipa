# Contrôles, thèmes, nibs, mise en page : comctl32/uxtheme (Wine), AppKit/NIB/Auto Layout (Cocotron) → `ui`, `uikit`, `render` (ipart)

Sources : lot D (comctl32 + uxtheme : 76 394 lignes lues en entier ; tests catalogués), contrôles de base de user32 (lot C) et parties AppKit/nib/layout du lot L (`docs/lecture/notes/wine-04-comctl32-uxtheme.md`, `wine-03-user32.md`, `darling-04-cocotron.md`). Aucun code repris.

## 1. Modèle des contrôles Wine

- Un contrôle = une classe de fenêtre + une fonction de procédure (grand `switch` sur les messages) + une structure d'état dans les octets supplémentaires de la fenêtre. Pas de hiérarchie d'objets.
- Communication avec le parent uniquement par `WM_COMMAND`/`WM_NOTIFY` (codes de notification, `NMHDR` + structure spécialisée), `WM_DRAWITEM`/`MEASUREITEM` (dessin délégué) et `WM_CTLCOLOR*` (pinceau demandé au parent). Chaque notification a son protocole de valeur de retour (refus, valeur modifiée, page cible).
- Chaque contrôle est une machine à états (souris, clavier, minuteries) + une fonction de dessin pure (état → pixels) + un modèle de données propre. Le dessin passe par un point d'extension `NM_CUSTOMDRAW` (prépeinture, postpeinture, par item).
- **Bouton** : appui → capture → état visuel qui suit le pointeur dedans/dehors → action seulement au relâchement à l'intérieur → `BN_CLICKED`. Perte de capture = annulation.
- **Champ de texte** : texte, sélection (ancre + position), liste de lignes, décalages, annulation à un niveau ; ordre `EN_UPDATE` → repaint → `EN_CHANGE` ; filtrage à l'insertion.
- **Liste/arbre** : items à hauteur fixe ou variable, sélections multiples, mode « ownerdata » (aucun stockage, rappels de données), invalidation minimale ; vue tuiles et groupes partiels dans Wine.
- **Combo** : fenêtre parente + édition + liste déroulante rattachée au bureau, placée sous ou au-dessus selon la zone de travail, capture donnée à la liste.
- **Barres d'outils / rebar / onglets** : repli en menu de débordement, états chaud/appuyé/coché/désactivé, infobulles.
- **Valeurs** : updown (auto-répétition accélérée), trackbar, progress, animate, datetime/monthcal (règles de calendrier), pager.
- **Assistants** : feuille de propriétés = dialogue + onglets + pages ; protocole valider avant de quitter, activer la page cible, appliquer à toutes.
- **Socle partagé** : tableaux DPA/DSA, listes d'images (atlas + masque ou alpha), sous-classage en pile.

## 4. Thèmes (uxtheme)

Trois couches : (1) schéma nom de classe / partie / état / propriété ; (2) chargement et cascade des valeurs depuis une ressource de style ; (3) moteur de dessin générique : fond image à 9 pièces (extensible), bordures, remplissages, dégradés simples, texte, tampon de dessin. Défauts relevés : handle brut sans validation, compteur de références pouvant devenir négatif, animations et mode sombre à l'état de bouchon, ordre d'application des surcharges inversé dans un cas.

## 3. Côté Darling/Cocotron (AppKit, nibs, mise en page)

- **AppKit** est une pile Cocotron sur Onyx2D/QuartzCore/CoreText avec un backend d'affichage (X11/Wayland) ; l'apparence est Aqua, pas iOS.
- **Chargement de nib** : dossier ou fichier ; format détecté ; racine `IB.objectdata` ; table de noms combinée aux objets externes (propriétaire) ; `NSCustomObject` remplacés par des instances ; connecteurs `NSNibOutletConnector` (setter, ivar, `_ivar`, KVC), `NSNibControlConnector` (cible + action), `NSNibBindingConnector` ; attributs d'exécution utilisateur par KVC. Le propriétaire est un placeholder remplacé tardivement (mettre à jour tables ET connecteurs) ; sous-vues d'une vue personnalisée ajoutées en ordre inverse ; classe personnalisée inconnue → repli sur la classe d'origine, avec journal.
- **NIBArchive** (format iOS compact) : en-tête, quatre paires (nombre, décalage) objets/clés/valeurs/noms de classes, entiers variables 7 bits, types Int8/16/32/64, booléens, Float, Double, Data, Nil, Objet. Le fichier est traité comme non fiable (comptes et décalages bornés, profondeur 512).
- **Auto Layout** : modèle de contraintes (items, attributs, relation, multiplicateur, constante, priorité) séparé du solveur ; VFL ; espaces standard ; contrainte sans ancêtre commun = exception.
- **Disposition compositionnelle** : dimension (4 genres), taille, espacement, ancre, groupe, section ; valeurs par défaut et exceptions observées (espacement de bord à zéro, z-index 1 des supplémentaires, groupe répété à copie fractionnelle).
- **Localisation** : `.strings` en UTF-16 avec marque d'ordre, UTF-8 ou plist binaire ; repli sur l'anglais clé par clé ; les nibs localisés peuvent perdre des connecteurs.
- **Clavier et doigts** : table x11 ↔ Carbon (le code 0 est partagé avec `kVK_ANSI_A` : prévoir une représentation « pas de touche ») ; contrat tactile (identifiant réutilisable, test de collision une seule fois, le doigt reste attaché à sa vue, annulation globale).

## 2. État d'ipart

| Wine / Cocotron | ipart | Remarque |
|---|---|---|
| classes de contrôles, `NM_CUSTOMDRAW` | `ui::lookup(name) -> Handler`, `ui::Node`, `UiItem` | handlers par nom de sélecteur ; pas de `UIControl` générique avec états |
| machine à états du bouton | `UiKit::touch` (`HashMap<u64,(u8,f64,f64)>`), `Event` | à faire : touchDown/DragInside/UpInside/Cancel |
| dessin pur d'état | `render::Layout::draw(cv, n, x, y, w, h, st)` | bon principe ; styles réduits à `Style` |
| mise en page partagée | `Layout::measure` (mesure puis dessin) | mesure partagée avec le dessin, comme dans Wine ; pas de hit-test commun hors `render_hits` |
| thèmes uxtheme | `Style`, `font_style`, `named_color` | pas de cascade ni de couleurs sémantiques |
| chargeur de nib | absent (l'app SwiftUI est décodée, pas les nibs) | à créer pour UIKit classique |
| Auto Layout | absent | modèle séparé du solveur à reproduire |
| localisation | non modélisée | UTF-16/UTF-8/plist binaire + repli |

## 5. Recommandations

1. Une seule source de vérité géométrique pour dessin, hit-test et clavier (déjà la direction de `Layout`).
2. `UIControl` : états (normal, highlighted, selected, disabled), événements touch*, actions cible/sélecteur ; ne déclencher qu'au relâchement à l'intérieur.
3. Tables et collections : datasource par rappels (équivalent ownerdata), recyclage de cellules que Wine n'a pas, invalidation par rectangles.
4. Barres (UIToolbar, UINavigationBar, UITabBar) : repli en débordement, états des boutons.
5. UIAppearance et traits : couleurs sémantiques résolues au dessin, compteur de génération, images extensibles (capInsets), choix @1x/@2x/@3x.
6. Chargeur de nib/storyboard : NIBArchive iOS, ordre d'instanciation, placeholders externes, repli de classe inconnue, attributs d'exécution par KVC, tolérance aux connecteurs manquants selon la localisation.
7. Auto Layout : contraintes, priorités, VFL ; solveur à part.
8. Tests : reprendre la méthode des fiches (valeur par défaut, aller-retour, indépendance, sous-classe, `respondsToSelector:`) ; les tests de Wine (comctl32 52 812 lignes, uxtheme 3 604) sont une source d'oracle non lue.

## 6. À ne pas reproduire

Boucles de messages modales imbriquées, handles bruts, double format de notification ANSI/Unicode, dépendance aux ROP GDI, état de thème global, apparence Aqua, tables Unicode embarquées de Cocotron (incomplètes), menus et barre d'état comme fenêtres (services de bureau externes).

## 7. Questions ouvertes

- Comportement des nibs récents pour les outlets de sous-classes Swift (noms décorés) : non établi.
- Granularité du « thème actif » (fenêtre, scène ou global) pour ipart.
- Comportement exact de plusieurs contrôles natifs : dépend des tests non lus.
