# ipa — lancer des .ipa (arm64, non chiffrées) sur Linux, en Rust

Moteur de compatibilité indépendant : on lit ce que l'app demande (Mach-O, imports, syscalls) et on le fournit côté Linux.

## État
- Binaire de test Objective-C (`tests/objc/greeter.m`) : classes lues depuis `__objc_classlist`, `alloc`/`init`, méthodes d'instance et de classe, code de sortie 42. Les tests `cargo test` le vérifient.
- Gamepad-unsigned.ipa (SwiftUI) : le code de l'app s'exécute dans l'ordre `main` → `App.main()` → `GamepadApp.init()` → `body` → fermeture de contenu → `ContentView.body` → `Root.init` → `Root.body`. L'arbre de vues affiché par `ipart run` descend jusqu'à `ModifiedContent<Group<_ConditionalContent<…>>>`.
- Le décodeur de noms de types gère maintenant les références symboliques, les génériques imbriqués et les substitutions. Le type exact de `Root.body` est reconstruit : `ModifiedContent<Group<_ConditionalContent<ModifiedContent<EdgeGestureDeferringHost<PadView>, _SafeAreaRegionsIgnoringLayout>, ConnectView>>, _AnimationModifier<ConnectionStatus>>`.
- `ConnectView.body` s'exécute et appelle `TextField`, `Button`, `Text`, `Image(systemName:)`, `Font`, `frame`, `disableAutocorrection`, `textInputAutocapitalization` (aucun n'est encore implémenté).
- Arrêt actuel : un `brk` Swift dans le code de l'app. La valeur d'une énumération (`_ConditionalContent.Storage`) n'est pas écrite car `swift_storeEnumTagMultiPayload` n'est pas implémenté, et les dispositions des types SwiftUI sont des estimations, donc la branche active n'est pas fiable.

## Composants
- `crates/macho` : parseur Mach-O arm64 écrit de zéro (fat/thin, segments, fixups chaînés, imports).
- `crates/ipart` :
  - `ipart inspect|imports|run <app.ipa | binaire> [--trace]`
  - `emu.rs` : loader, fixups, trampolines pour chaque import, interception de `svc #0x80`, appels HLE avec continuations.
  - `hle.rs` : libSystem minimal, runtime Swift partiel (métadonnées, tables de témoins, noms mangled, conformances), `App.main`.
  - `objc.rs` : runtime Objective-C (classes, méthodes, `objc_msgSend`, `alloc`/`init`).
  - `foundation.rs` : objets Foundation côté hôte (NSString, NSArray, NSDictionary, NSNumber, NSUserDefaults, NSFileManager, NSURL, NSRunLoop) et ponts Swift.
- Backend CPU provisoire : Unicorn (GPL-2.0), à remplacer par un moteur maison.

## Limites connues
- Les dispositions mémoire des types SwiftUI `@frozen` sont des estimations ; seules ModifiedContent, _EnvironmentKeyWritingModifier et _ConditionalContent sont calculées d'après leur structure, les autres types génériques reçoivent une borne supérieure.
- Pas de rendu : aucune fenêtre n'est dessinée.
