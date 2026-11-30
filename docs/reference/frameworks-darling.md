# Frameworks de Darling (UIKit, IOSurface, EAGL, UserNotifications…) → `hle`, `foundation`, `objc`, `swiftlib` (ipart)

Source : lot K (`docs/lecture/notes/darling-03-frameworks.md`) : fichiers de `frameworks/` lus en entier ou catalogués ; l'essentiel des en-têtes publics est catalogué (663 fichiers hors UIKit/GLKit non lus). Les codes Apple (APSL), Cocotron et Khronos sont exclus. Rien n'est repris.

## 1. Ce que contient Darling

- **Stubs mécaniques** (environ 17 000 fichiers) : chaque méthode non implémentée renvoie zéro, sans erreur visible ; un gestionnaire de stubs (`DarlingStubMethodSignature`, `DarlingStubForwardInvocation`) permet de lancer des apps avec des frameworks partiels. Flottants et structures retournés sont faux.
- **UIKit** (1 429 lignes) : surface minimale (`UIApplicationMain`, `UIWindow`, `UIViewController`, `UIView`, `UILabel`, `UIColor`, `UIFont`, `UIScreen`), fondée sur AppKit (`UIView` = sous-classe d'`NSView`, `UIWindow` crée une `NSWindow`). Sans paramètre `animated:` pour `viewWillAppear`, sans scènes ni arrière-plan, `layoutIfNeeded` jamais automatique.
- **UINibDecoder** : lecteur NIBArchive, traité comme non fiable (voir `controles-themes.md`).
- **IOSurface** : en-tête partagé (magic, version, décalage, taille, identifiant, format de pixel, plans, drapeaux, graine et compteur d'usage atomiques) ; mémoire anonyme ou partagée ; DMA-BUF.
- **EAGL/OpenGL ES** : contexte EGL, groupe de partage, présentation par lecture de pixels ; fonctions GLES par trampolines à résolution paresseuse ; pont d'ABI arm64 pour les arguments de pile (Apple tasse les petits arguments, AAPCS64 à 8 octets).
- **CoreVideo** (`CVPixelBuffer`, pool, caches de textures, `CVDisplayLink`), **CoreMedia** (`CMTime`…), **GLKit**, **ImageIO** (couche mince sur Onyx2D), **Accelerate** (vImage), **CoreServices/LaunchServices** (base de bundles, UTI, schémas d'URL).
- **WebKit** : séparation vue/backend ; sans backend, toute navigation échoue avec `NSURLErrorCannotConnectToHost`, le JavaScript avec `WKErrorWebContentProcessTerminated`.
- **UserNotifications, CloudKit, GameKit, CoreLocation, CoreHaptics, LocalAuthentication, ScreenCaptureKit** : comportement « service indisponible » explicite et complétions toujours asynchrones ; `CKOperation` → `NotAuthenticated`.
- **MediaPlayer** : commandes distantes et « en cours de lecture » prêts mais non branchés.

## 2. Comportements observés à respecter

- Un contexte core 3.2 annonce GL 4.1 (comportement de macOS).
- Arrondi des conversions d'échelle et ordre de comparaison de `CMTime` : cas particuliers à ne pas « corriger ».
- Identifiants d'IOSurface uniques seulement dans le processus ; surface volatile jamais purgée.
- Chaque appel du cache de textures GLES recopie les pixels.
- Complétions de services absents : toujours asynchrones (jamais synchrones dans l'appelant).

## 3. Correspondance avec ipart

| Darling | ipart | Remarque |
|---|---|---|
| gestionnaire de stubs | `hle::lookup(name) -> Action`, `Action` | même rôle : résoudre un import ; ipart peut tracer chaque import manquant |
| runtime Objective-C | `objc::Objc` (`load`, `msg_send`, `msg_send_super`, `alloc_init`, classes hôte) | ipart implémente son propre runtime sur le Mach-O émulé |
| Foundation (NSString, NSArray, NSNumber, NSUserDefaults) | `foundation::HObj`, `msg`, `bridge_string`/`bridge_array`, `defaults_get/set` | objets hôte pontés vers l'invité |
| UIKit sur AppKit | `uikit::UiKit`, `ui` | ipart refait UIKit sur son propre arbre, pas sur AppKit |
| Swift runtime (types, génériques) | `swiftlib`, `hle::make_meta`, `struct_layout`, `enum_info` | non couvert par Darling : lectures des métadonnées Swift propres à ipart |
| UserNotifications, CoreLocation, CloudKit, etc. | non couverts ou stubs | comportement « autorisation refusée / service absent » à ajouter |
| IOSurface, CVDisplayLink | `host::Driver::present`, boucle de rendu | CADisplayLink à modéliser |
| LaunchServices/UTI | `openURL:` / `canOpenURL:` à créer | registre local de schémas, délégation à l'hôte pour http/mailto |
| WKWebView | non couvert | backend à brancher plus tard ; échec propre par défaut |

## 4. Recommandations

1. Mesure d'abord : pour chaque app, journaliser tous les imports non résolus et les sélecteurs inconnus (l'équivalent des traces de stubs), puis implémenter par fréquence d'usage.
2. Valeurs de retour des stubs : renvoyer zéro uniquement quand l'API l'accepte ; sinon `nil` + erreur explicite du domaine attendu (`NSError` avec code « service indisponible »), jamais une complétion synchrone.
3. UserNotifications : `requestAuthorization` répond refus ou accord simulé selon une politique unique, de façon asynchrone ; `getNotificationSettings` cohérent avec ce choix. CoreLocation : état « non déterminé » puis « refusé ». Même principe pour CloudKit, GameKit, LocalAuthentication, CoreHaptics.
4. Pont d'ABI : arguments de pile tassés (Apple arm64) pour tout appel hôte avec arguments entiers de plus de huit registres ; flottants et petites structures à tester explicitement.
5. IOSurface/CVPixelBuffer : un type de tampon de pixels partagé entre décodeur d'images, couches et hôte ; graine atomique pour détecter les modifications.
6. CADisplayLink : un minuteur lié à la cadence de présentation du pilote, comme `CVDisplayLink` (un fil par lien dans Darling ; un seul fil principal pour ipart).
7. WKWebView : séparer vue et backend, échec propre par défaut.
8. Méthode de preuve : « QUIRK + version observée + test nommé » pour tout comportement non documenté.

## 5. À ne pas reproduire

Faire reposer UIKit sur AppKit ; copier en masse les stubs mécaniques ; dépendre de l'apparence Aqua de HITheme ; reprendre le code APSL ou Khronos.

## 6. Questions ouvertes

- 663 en-têtes publics catalogués non lus : on ignore quelles API sont déclarées sans implémentation hors stubs.
- UIView = NSView suppose des fonctions d'AppKit (autoresizing, `drawInRect:`, fenêtres, événements) à revérifier côté Cocotron (voir `rendu.md`, `controles-themes.md`).
- Politique exacte des services absents pour les apps réelles : à mesurer avec les 20 apps cibles.
