# État des apps

Généré par `tools/mesure`. Les états `interactive` et `fidèle` se constatent à la main sous Xvfb.

| App | État | Cause bloquante | Imports non implémentés | Capture | Manques (système) |
|---|---|---|---|---|---|
| Amber | démarre | le parcours va au bout (37 409 appels HLE, 0 import manquant). L'interface de l'app s'affiche : barre d'onglets (Home, New, Podcasts, Library, Search) et, dans Home, le haut du squelette de chargement avec ses pochettes, lignes et pastilles, aux tailles et alignements de l'app ; les icônes d'onglets manquent (symboles SF absents) ; les étagères du bas ne montrent que leur titre (le `ForEach` des cartes lit 0 élément) ; la vraie page d'accueil demande un réseau ou des données simulées | - | Amber.png | - |
| Gamepad | affiche | - | - | Gamepad.png | `symbole gamecontroller.fill`, `symbole qrcode.viewfinder`, `symbole wifi` |

ne charge pas : 0 · charge : 0 · démarre : 1 · affiche : 1 · interactive : 0 · fidèle : 0

## Analyse de la cause bloquante d'Amber

L'app (SwiftUI + noyau Kotlin/Native `AmberShared`) s'initialise : 27 700 appels HLE, aucun import non implémenté. Le démangleur est maintenant un portage fidèle de celui de Swift (0 échec d'analyse). Le runtime Kotlin/Native démarre : initialiseurs, `+load`, `+initialize`, catégories sur les classes hôtes, protocoles ObjC lus dans `baseProtocols`, classes créées à l'exécution (`objc_allocateClassPair`, `class_addIvar`), glissement d'ivars de la superclasse, `std::string` et `printf`. Le parcours atteint `HomeView` (onglets, `PageStack`, modificateurs) et la capture reste blanche.

Les causes précédentes sont levées : le tag de `_ConditionalContent` est lu à la taille propre du `Storage`, les accesseurs de types génériques SwiftUI à arité connue (`NavigationStack`) reçoivent leurs vrais arguments, l'arité des types opaques importés se déduit de leur nom, `Range<Int>` pèse 16 octets et la taille de `ForEach` ne dépend plus de `Content`. `ForEach` est pris en charge (`init(_:id:content:)`, setter `content`, parcours des éléments d'une plage ou d'un tableau). Le parcours descend maintenant dans `HomeFeedSkeleton`, ses piles, ses `GeometryReader` et ses `SkeletonShelf`.

L'élément d'un `ForEach` est passé par adresse (la fermeture est un thunk générique). Les modificateurs HLE qui n'écrivent qu'un nœud (accessibilité) sont suivis par le walker jusqu'à leur contenu, les `GeometryReader` du squelette sont évalués, les dégradés et animations de base existent, et les tailles réelles des structures SwiftUI à disposition fixe (`_AspectRatioLayout` 10 octets, `HierarchicalShapeStyle` 1, `_ForegroundStyleModifier` = taille du style) alignent les offsets de tuple sur ceux que le compilateur a figés dans l'app. Sans réseau, l'accueil passe à l'état d'erreur (`EmptyStateView`). Reste : l'`Image(.ressource)` est construite en ligne par l'app (aucun appel d'init à intercepter) et sa valeur est vide, le `Button<Text>` est une primitive non reconnue, le titre n'est pas dessiné, le texte ne passe pas à la ligne ni ne se centre, les formes (`RoundedRectangle`, dégradés) ne sont pas dessinées, et la référence symbolique de type 0x0c n'est pas gérée (un cas).

## Apps système (iOS 27.2.1, iPhone 18 Pro)

Le workflow `apps-systeme` (branche du même nom) extrait `MobileNotes.app` et `MobileSafari.app` du firmware et publie une archive chiffrée sur la branche `donnees-apps-systeme`.

| App | Binaire | Constat |
|---|---|---|
| Notes | 8 Mo, arm64 sous-type 12, pointeurs chaînés au format 12 (arm64e userland 24 bits, pointeurs signés) | le lecteur de fixups gère maintenant les formats arm64e (1, 9, 12) et le CPU « max » est activé pour ces binaires ; les instructions PAuth_LR (`pacibsppc`, `autibsppc`, `retabsppc`), que le CPU émulé ne connaît pas, sont neutralisées au chargement (l'authentification de pointeurs n'est pas émulée). L'exécution traverse `_UIApplicationMain` (49 appels HLE, 0 import non implémenté ; `_MTLCreateSystemDefaultDevice` renvoie nil, service absent) : le delegate est instancié et `application:didFinishLaunchingWithOptions:` appelé, mais les classes des frameworks privés (`ICAccount`, `ICAccountUtilities`, `ICModelAvailabilityManager`…) ne sont pas chargées, 11 messages de classe restent non gérés. Prochaine cause : charger ces frameworks depuis le cache dyld. En plus, l'app est UIKit (pas SwiftUI) et lie 134 bibliothèques dont plus de 30 frameworks privés (NotesUI, NotesShared, NotesEditor, CloudKit…) qui n'existent que dans le cache partagé dyld |
| Safari | 95 Ko, simple lanceur | l'interface vit dans les frameworks (SafariServices, WebKit) |

Pas de remplaçant de Gamepad à court terme : il faudrait gérer l'authentification de pointeurs (PAC) et fournir UIKit et les frameworks privés, ce que le moteur ne fait pas aujourd'hui.

## Services absents

- `MTLCreateSystemDefaultDevice` renvoie nil (pas de GPU).
- `+[AVAudioSession sharedInstance]` et `+[MPRemoteCommandCenter sharedCommandCenter]` : messages non gérés, l'app reçoit nil.
- `pthread_create` ne lance pas le thread (renvoie 0) : les threads du runtime Kotlin/Native ne s'exécutent pas, l'émulation reste mono-thread.
- `class_getInstanceMethod` sur les classes hôtes ne connaît que quelques encodages de types (NSObject et `alloc`) ; les autres méthodes hôtes renvoient nil.

## Limites du harnais

- `charge` : l'archive et le Mach-O sont lus ; `démarre` : le code de l'app s'exécute ; `affiche` : la capture sous Xvfb contient plus de quatre couleurs.
- `interactive` et `fidèle` ne sont pas détectés automatiquement : ils se constatent en rejouant des événements (`ipart gui`, `--events`) et en comparant aux ressources de l'app.

## Images et symboles

- Les images nommées (`Image("nom")`, `Image(ImageResource)`) sont rendues depuis le `Assets.car` de l'app : vecteurs SVG (DWAR) et rasters ARGB/GA8 compressés par blocs LZFSE. Les rasters `dmp2` (DeepMap), les atlas `PackedAsset` et les couleurs nommées ne sont pas encore décodés. `ipart assets <app.ipa> [--sortie dossier]` liste et exporte le catalogue.
- Les symboles SF (`Image(systemName:)`, `Label(_:systemImage:)`) appartiennent au système et ne sont pas dans l'app. Le moteur n'en embarque aucun et n'en dessine aucun. Si l'utilisateur fournit un dossier de SVG exportés depuis son propre SF Symbols (un fichier `<nom>.svg` par symbole, groupe `Regular-M`), `--symboles <dossier>` ou `IPART_SYMBOLES` les rend, teintés par la couleur de premier plan. Pour disposer de substituts libres (comme le fait Darling avec Adwaita et Tabler, sans les illustrations d'Apple), `tools/symboles-libres <@tabler/icons décompressé> <sortie>` écrit un dossier de SVG nommés comme les symboles SF, issus de Tabler Icons (MIT) selon une table de correspondance (74 symboles) : ce sont des équivalents approchés, pas les dessins d'Apple, et le moteur n'embarque rien. Les polices SF Pro ne sont pas embarquées non plus : `IPART_FONT_DIRS` peut pointer un dossier qui les contient. Sans fournisseur, le symbole reste absent et la ligne `[manque] symbole <nom>` est consignée dans la colonne « Manques (système) ».
