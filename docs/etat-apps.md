# État des apps

Généré par `tools/mesure`. Les états `interactive` et `fidèle` se constatent à la main sous Xvfb.

| App | État | Cause bloquante | Imports non implémentés | Capture | Manques (système) |
|---|---|---|---|---|---|
| Amber | démarre | arbre de vues incomplet : le type de corps de la vue racine n'est pas entièrement démanglé (table de substitutions décalée), rien n'est dessiné | - | Amber.png | - |
| Gamepad | affiche | - | - | Gamepad.png | `symbole gamecontroller.fill`, `symbole qrcode.viewfinder`, `symbole wifi` |

ne charge pas : 0 · charge : 0 · démarre : 1 · affiche : 1 · interactive : 0 · fidèle : 0

## Analyse de la cause bloquante d'Amber

L'`App` s'initialise, 3311 appels HLE, aucun import non implémenté, aucun arrêt CPU. Le corps de la vue racine est évalué et le parcours descend à travers une trentaine de modificateurs (onChange, onOpenURL, overlay, sheet, alert, fullScreenCover, environment, preferredColorScheme…), mais il s'arrête sur un `ModifiedContent` dont les arguments sont mal découpés, et la capture reste blanche.

Cause : le démangleur interne du moteur reconstruit le type opaque du corps à partir d'un nom très long (plus de 4000 octets, imbrications de types opaques avec `Qo_`, substitutions `A…_`). Sa table de substitutions se décale par rapport à celle de Swift : l'indice 164 attendu pour un `_PreferenceWritingModifier` pointe sur un autre type, et l'analyse s'arrête à ce point. Déjà corrigé : les types opaques nommés n'ajoutent pas de substitution de type, un type opaque sans arguments consomme son propre `Qo_`, le drapeau opaque ne fuit plus entre types. Reste à aligner le compte des entrées entre les indices 53 et 164.

## Apps système (iOS 27.2.1, iPhone 18 Pro)

Le workflow `apps-systeme` (branche du même nom) extrait `MobileNotes.app` et `MobileSafari.app` du firmware et publie une archive chiffrée sur la branche `donnees-apps-systeme`.

| App | Binaire | Constat |
|---|---|---|
| Notes | 8 Mo, arm64 sous-type 12, pointeurs chaînés au format 12 (arm64e userland 24 bits, pointeurs signés) | le lecteur de fixups gère maintenant les formats arm64e (1, 9, 12) et le CPU « max » est activé pour ces binaires ; les instructions PAuth_LR (`pacibsppc`, `autibsppc`, `retabsppc`), que le CPU émulé ne connaît pas, sont neutralisées au chargement (l'authentification de pointeurs n'est pas émulée). L'exécution traverse `_UIApplicationMain` (49 appels HLE, 0 import non implémenté ; `_MTLCreateSystemDefaultDevice` renvoie nil, service absent) : le delegate est instancié et `application:didFinishLaunchingWithOptions:` appelé, mais les classes des frameworks privés (`ICAccount`, `ICAccountUtilities`, `ICModelAvailabilityManager`…) ne sont pas chargées, 11 messages de classe restent non gérés. Prochaine cause : charger ces frameworks depuis le cache dyld. En plus, l'app est UIKit (pas SwiftUI) et lie 134 bibliothèques dont plus de 30 frameworks privés (NotesUI, NotesShared, NotesEditor, CloudKit…) qui n'existent que dans le cache partagé dyld |
| Safari | 95 Ko, simple lanceur | l'interface vit dans les frameworks (SafariServices, WebKit) |

Pas de remplaçant de Gamepad à court terme : il faudrait gérer l'authentification de pointeurs (PAC) et fournir UIKit et les frameworks privés, ce que le moteur ne fait pas aujourd'hui.

## Services absents

Aucun cas consigné pour l'instant.

## Limites du harnais

- `charge` : l'archive et le Mach-O sont lus ; `démarre` : le code de l'app s'exécute ; `affiche` : la capture sous Xvfb contient plus de quatre couleurs.
- `interactive` et `fidèle` ne sont pas détectés automatiquement : ils se constatent en rejouant des événements (`ipart gui`, `--events`) et en comparant aux ressources de l'app.

## Images et symboles

- Les images nommées (`Image("nom")`, `Image(ImageResource)`) sont rendues depuis le `Assets.car` de l'app : vecteurs SVG (DWAR) et rasters ARGB/GA8 compressés par blocs LZFSE. Les rasters `dmp2` (DeepMap), les atlas `PackedAsset` et les couleurs nommées ne sont pas encore décodés. `ipart assets <app.ipa> [--sortie dossier]` liste et exporte le catalogue.
- Les symboles SF (`Image(systemName:)`, `Label(_:systemImage:)`) appartiennent au système et ne sont pas dans l'app. Le moteur n'en embarque aucun et n'en dessine aucun. Si l'utilisateur fournit un dossier de SVG exportés depuis son propre SF Symbols (un fichier `<nom>.svg` par symbole, groupe `Regular-M`), `--symboles <dossier>` ou `IPART_SYMBOLES` les rend, teintés par la couleur de premier plan. Sans fournisseur, le symbole reste absent et la ligne `[manque] symbole <nom>` est consignée dans la colonne « Manques (système) ».
