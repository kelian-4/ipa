# Journal de Gemini — 30–31 décembre 2026

Branche : `gemini` (fusionnée avec `origin/dev` incluant `safari`). Appareil de référence : iPhone 11 (`iPhone12,1`), iOS 27.3.1 (`24C101`), 414×896 points @2x.

## Ce qui marche (vérifié sur captures et tests)

### Tests unitaires et non-régression
```bash
cargo build --release
cargo test --release
```
- 0 warning de compilation, 0 commentaire dans le code ajouté, **181 tests verts** (168 `ipart` + 2 intégration `run.rs` + 11 `macho`, 2 ignorés nécessitant le cache dyld).

### Harnais `tools/mesure`
```bash
python3 tools/mesure samples --sortie /tmp/mesure-out
```
- `DIMS` mis à jour dans `tools/mesure` pour reconnaître iPhone 11 (`414×896`) et iPhone 18 Pro (`402×874`) en portrait et paysage.
- Résultat : `Amber` et `Gamepad-unsigned` en état `affiche` (`affiche : 2`), 0 import non implémenté, 0 symbole manquant.

### Gamepad (mode `run`)
```bash
IPART_UNIMPL=1 target/release/ipart run samples/Gamepad-unsigned.ipa --png /tmp/gamepad.png
```
- 563 appels HLE, 0 import non implémenté, capture vérifiée inchangée.

### Notes (mode `native-app`, iPhone 11) — saisie et alerte iCloud avec animations activées (`7c4b258`)
- `gettimeofday` synchronisé sur l'horloge virtuelle Mach (`kernel.rs`) et livraison des `CADisplayLink` des fils secondaires sur leur `NSRunLoop` (`vues/horloge.rs`), sans désactiver les animations ni forcer `animationDidStop:finished:`.
- Vérifié sur capture (sur le commit `7c4b258`, avant la fusion de `safari`, non relancé ensuite à la demande de Kelian) : alerte iCloud intacte, transition vers l'éditeur terminée et texte « Bonjour #iOS 😀 » affiché dans la note.

### Amber — 6 symboles Library (`950db69`), `Canvas` (`097c5e3`), `Picker` segmenté (`5fc8e87`), `.task` (`1c47f8f`) et images intermédiaires d'animations (`e3ba46f`)
```bash
for n in 0 1 2 3 4; do
  IPART_UNIMPL=1 target/release/ipart run samples/Amber.ipa --session --events "o$n" --png /tmp/amber-o$n.png
done
IPART_UNIMPL=1 target/release/ipart run samples/Amber.ipa --session --events "o4;b207,148" --png /tmp/amber-o4-lib.png
for ms in 0 150 350 500; do
  IPART_UNIMPL=1 target/release/ipart run samples/Amber.ipa --session --events "o0;k$ms" --png /tmp/anim-o0-$ms.png
done
```
- **0 import non implémenté, 0 crash, 0 symbole manquant** sur les 5 onglets (`o0` Home : 53 069 appels HLE, `o1` New : 48 327, `o2` Podcasts : 52 796, `o3` Library : 59 890, `o4` Search : 53 855, `o4;b207,148` : 57 382).
- **6 symboles Library (`950db69`)** : ajoutés à `tools/symboles-libres` depuis `@tabler/icons` 3.34.0 (`music.note.list` → `playlist`, `music.mic` → `microphone-2`, `square.stack` → `stack-2`, `music.note` → `music`, `folder` → `folder`, `clock` → `clock`) ; `src/symboles_libres.rs` régénéré (85 substituts).
- **`Canvas` de `MeshBackdrop` (`097c5e3`)** : exécution réelle de la closure `Canvas` (`Path`, `GraphicsContext`, `Shading.radialGradient`, filtres de flou, `libm`), rendu vérifié sur la bannière « Your Replay » de Library.
- **`Picker` segmenté (`5fc8e87`)** : lecture réelle de la sélection `Binding` (y compris par pointeur indirect), promotion des `LazyState` inline en stockage persistant dans `attach_states`, surlignage du segment actif et toucher réel (`o4;b207,148` affiche « Library » sélectionné et « Search your library »).
- **Exécution de `.task` (`1c47f8f`)** :
  - Résolution des `OpaqueTypeDescriptor` génériques de l'app (accessor dynamique `0xff 0x09` et noms manglés directs) dans `hle.rs`.
  - Capture et exécution des modificateurs `_TaskModifier`, `_TaskModifier2`, `_TaskValueModifier`, `_TaskValueModifier2` (une fois par `(afp, id_hash)`).
  - Tailles ABI exactes des scalaires Swift (`Int`/`Int64`/`UInt64`/`Double`/`Date`/`Bool`/`UUID`), `CryptoKit.SHA256`/`SHA256Digest`, `IndexingIterator`, et `has_xi` récursif sur les champs de structs.
  - Préservation des registres callee-saved ARM64 (`X19..X29`) dans `_swift_task_create`, suivi des résultats par tâche dans `Task.value` (`x1` = `self`, `x0` = tampon de sortie, préservation de `X21` pour les surcharges non-throwing `Never`), `Task.==`, `AsyncThrowingStream`, `CryptoKit.HashFunction` (SHA-256 pur Rust), `Date.ISO8601Format`, `TimeZone(secondsFromGMT:)` (boîte non nulle), `String.index(_:offsetBy:limitedBy:)`, `String._fromSubstring`, `localizedCaseInsensitiveContains`, `JSONEncoder`.
  - Déduplication des `navigationTitle` imbriqués dans `render.rs` (un seul titre « Podcasts » vérifié sur `o2`).
  - Vérifié sur capture (`o3`) : les 7 lignes avec leurs 6 icônes Tabler, la carte « Sign in for your library » et la bannière « Your Replay » s'affichent complètement.
- **Images intermédiaires visibles pour les animations (`e3ba46f`)** :
  - Exécution réelle de la closure `body` de `View.animation(_:body:)` (avec `PlaceholderContentView`) et propagation des portées `View.animation(_:value:)` et `withAnimation` (qui ne saute plus directement à la fin).
  - Support de `Animation.delay` et `Animation.spring`.
  - Exécution différée de `_AppearanceActionModifier` par instance `(f, occurrence)` après le premier parcours d'apparition, permettant aux transitions lancées dans `.onAppear` d'avoir un vrai état initial avant la valeur cible.
  - Interpolation temporelle générique (`EtatAnime`) de `_OffsetEffect`, `_OpacityEffect` et `_ScaleEffect` pilotée par `horloge_anim` (`Event::Tick(ms)` en CLI et boucle 60 Hz en mode `gui` dès qu'une animation est active), et rendu visuel dans `render.rs`.
  - Vérifié visuellement sur 4 captures distinctes d'Amber Home (`o0;k0`, `o0;k150`, `o0;k350`, `o0;k500`, 4 empreintes SHA-256 distinctes) : le reflet linéaire balaye les barres de squelette en haut pendant que l'opacité des cartes squelettes pulse en bas.

## Ce qui ne marche pas encore

- **Notes — clavier à l'écran absent** : sur iOS 27, le clavier est rendu hors-processus par `InputUI.app` / `KeyboardArbiter` via `RemoteTextInput` XPC (service absent, réponse documentée « connexion invalide »).
- **Notes — non relancé après la fusion de `safari` (`443c25b`)** : le correctif `7c4b258` avait été vérifié sur capture avant la fusion ; conformément à la consigne de Kelian, Notes n'a pas été relancé après le merge.
- **Notes — lenteur** : un parcours complet reste autour de 7 min 30 s, dominé par l'émulation CPU Unicorn.
- **Amber — données distantes** : `Home`, `New` et `Search` (YouTube) restent sur leurs squelettes faute de réseau/authentification.
- **Amber — `FocusState`** : vaut toujours « sans focus ».

## Pistes écartées

1. **Terminer manuellement les `CAAnimation` depuis l'hôte (`animationDidStop:finished:YES`)** : perturbait `UIAlertController` (alerte iCloud disparue avec voile gris) et ne débloquait pas `UIPacingAnimationForAnimators`. Remplacé par la synchronisation de `gettimeofday` sur l'horloge virtuelle et la livraison des `CADisplayLink` des fils secondaires (`7c4b258`).
2. **Stocker `TimeZone(secondsFromGMT: 0)` directement en entier nul dans le tampon de sortie** : `getEnumTagSinglePayload` interprétait `0` comme l'extra-inhabitant `nil` et déclenchait un piège `brk #1` sur le déballage forcé dans `.task` de `o3`. Remplacé par un pointeur de boîte non nul sur le tas (conforme à la représentation `Foundation._TimeZoneBox`).
3. **Exécuter `_AppearanceActionModifier` dès sa rencontre en interrompant le premier parcours, avec une clé `(f, 0)` unique** : empêchait les vues instanciées plusieurs fois (comme les blocs squelettes) d'exécuter leur `.onAppear` après la première instance, et empêchait le premier parcours d'enregistrer l'état initial avant la mutation animée. Remplacé par une file `pending_appears` drainée en fin de parcours et indexée par `(f, occurrence)`.
4. **Laisser `withAnimation` avancer immédiatement `horloge_anim` à `t = duree`** : sautait directement à l'image finale sans aucune image intermédiaire. Remplacé par l'enregistrement de la transaction d'animation et l'avancement progressif par `Event::Tick`.
