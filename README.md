# ipa — lancer des .ipa (arm64, non chiffrées) sur Linux, en Rust

Moteur de compatibilité indépendant : on lit ce que l'app demande (Mach-O, imports, syscalls) et on le fournit côté Linux.

## État
- Binaire de test Objective-C (`tests/objc/greeter.m`) : classes lues depuis `__objc_classlist`, `alloc`/`init`, méthodes d'instance et de classe, code de sortie 42. Les tests `cargo test` le vérifient.
- Gamepad-unsigned.ipa (SwiftUI) : le code de l'app s'exécute dans l'ordre `main` → `App.main()` → `GamepadApp.init()` → `body` → fermeture de contenu → `ContentView.body` → `Root.init` → `Root.body`. L'arbre de vues affiché par `ipart run` descend jusqu'à `ModifiedContent<Group<_ConditionalContent<…>>>`.
- Le décodeur de noms de types gère maintenant les références symboliques, les génériques imbriqués et les substitutions. Le type exact de `Root.body` est reconstruit : `ModifiedContent<Group<_ConditionalContent<ModifiedContent<EdgeGestureDeferringHost<PadView>, _SafeAreaRegionsIgnoringLayout>, ConnectView>>, _AnimationModifier<ConnectionStatus>>`.
- `ConnectView.body` s'exécute et appelle `TextField`, `Button`, `Text`, `Image(systemName:)`, `Font`, `frame`, `disableAutocorrection`, `textInputAutocapitalization` (aucun n'est encore implémenté).
- Les classes Swift de l'app sont initialisées comme le ferait le runtime : `swift_getSingletonMetadata` exécute la fonction de complétion de l'app, `swift_updateClassMetadata2` calcule les offsets de champs à partir des dispositions de types fournies par l'app et écrit les variables d'offset d'ivars Objective-C. Les énumérations multi-payload (`ConnectionStatus`) ont des étiquettes d'énumération réelles, et `Optional<String>` a la bonne taille.
- `@Published` lit et écrit le vrai champ de l'instance, résolu depuis le key path.
- L'injection d'environnement fonctionne (`.environmentObject` → `@EnvironmentObject`), `@Published` est stocké dans une boîte comme dans Combine, les tailles d'énumérations de l'app sont calculées depuis les descripteurs, et `Root.body` choisit la bonne branche : `ConnectView` (statut `.disconnected`).
- `ConnectView.body` s'exécute et appelle les vraies API SwiftUI de l'écran de connexion : `Image(systemName:)`, `Text`, `TextField`, `Button`, `sheet`, `frame`, `keyboardType`, `buttonStyle`.
- L'écran `ConnectView` est exécuté en entier avec les vraies API SwiftUI émulées (aucun import non implémenté), l'arbre d'éléments est extrait, mis en page et rastérisé (`--png`).
- Interactivité : `ipart gui <app>` ouvre une fenêtre Linux ; clics et frappes sont rejoués comme séquence d'événements (frame = f(événements)). La saisie appelle le vrai setter du key path de l'app, le bouton « Se connecter » exécute le code de connexion de l'app (Network, Task, Date, URL émulés côté hôte).

## Composants
- `crates/macho` : parseur Mach-O arm64 écrit de zéro (fat/thin, segments, fixups chaînés, imports).
- `crates/ipart` :
  - `ipart inspect|imports|run|gui <app.ipa | binaire> [--trace] [--png f.png] [--events 'i0=texte;t2']`
  - `emu.rs` : loader, fixups, trampolines pour chaque import, interception de `svc #0x80`, appels HLE avec continuations.
  - `hle.rs` : libSystem minimal, runtime Swift partiel (métadonnées, tables de témoins, noms mangled, conformances), `App.main`.
  - `objc.rs` : runtime Objective-C (classes, méthodes, `objc_msgSend`, `alloc`/`init`).
  - `foundation.rs` : objets Foundation côté hôte (NSString, NSArray, NSDictionary, NSNumber, NSUserDefaults, NSFileManager, NSURL, NSRunLoop) et ponts Swift.
- Backend CPU provisoire : Unicorn (GPL-2.0), à remplacer par un moteur maison.

## Limites connues
- Les dispositions mémoire des types SwiftUI `@frozen` sont des estimations ; seules ModifiedContent, _EnvironmentKeyWritingModifier et _ConditionalContent sont calculées d'après leur structure, les autres types génériques reçoivent une borne supérieure.
- Rendu approximatif (police DejaVu, symboles SF dessinés à la main) ; pas de vraie connexion réseau : `NWConnection` est un simulacre.

## Gamepad en fonctionnement

`ipart gui samples/Gamepad-unsigned.ipa` ouvre l'application dans une fenêtre : saisie de l'IP et du port, connexion WebSocket réelle, puis manette interactive (sticks, boutons, croix directionnelle) dont les messages JSON sont envoyés au serveur.

![Gamepad](docs/gamepad-running.png)
