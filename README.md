# ipa — lancer des .ipa (arm64, non chiffrées) sur Linux, en Rust

Moteur de compatibilité indépendant : on lit ce que l'app demande (Mach-O, imports, syscalls) et on le fournit côté Linux.

## État (Gamepad-unsigned.ipa, SwiftUI)
Le code de l'app s'exécute dans le moteur, dans cet ordre :
`main` → `App.main()` (HLE) → `GamepadApp.init()` → getter `body` (WindowGroup, SceneBuilder)
→ fermeture de contenu (StateObject, EnvironmentObject) → évaluation récursive des `body` des vues de l'app :
`ContentView → Root → Group<_ConditionalContent<…, EdgeGestureDeferringHost<PadView>, …>, ConnectView>`.
L'arbre est affiché par `ipart run` (section « arbre de vues »).
Il s'arrête dans `Root.init` : le code appelle le runtime Objective-C (`objc_msgSend`, NSString/NSArray
bridgés) et des initialiseurs SwiftUI (`AppStorage`, `Published`) qui ne sont pas encore implémentés.

## Composants
- `crates/macho` : parseur Mach-O arm64 écrit de zéro (fat/thin, segments, fixups chaînés, imports).
- `crates/ipart` :
  - `ipart inspect|imports|run <app.ipa | binaire> [--trace]`
  - `emu.rs` : loader, fixups, trampolines pour chaque import, interception de `svc #0x80`, appels HLE avec continuations.
  - `hle.rs` : libSystem minimal, runtime Swift partiel (métadonnées, tables de témoins, noms mangled, conformances), `App.main`.
- Backend CPU provisoire : Unicorn (GPL-2.0), à remplacer par un moteur maison.

## Limites connues
- Les dispositions mémoire des types SwiftUI `@frozen` sont des estimations ; seules ModifiedContent et
  _EnvironmentKeyWritingModifier sont calculées d'après leur structure.
- Pas de rendu : l'arbre de vues n'est pas encore construit puis dessiné.
