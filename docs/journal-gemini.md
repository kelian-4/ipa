# Journal de Gemini — 30 décembre 2026

Branche : `gemini` (repartie de `origin/dev`). Appareil de référence : iPhone 11 (`iPhone12,1`), iOS 27.3.1 (`24C101`), 414×896 points @2x.

## Ce qui marche (vérifié sur captures et tests)

### Tests unitaires et non-régression
```bash
cargo build --release
cargo test --release
```
- 0 warning de compilation, 0 commentaire dans le code ajouté, 162 tests verts (149 `ipart` + 2 intégration `run.rs` + 11 `macho`).

### Gamepad (mode `run`)
```bash
IPART_UNIMPL=1 target/release/ipart run samples/Gamepad-unsigned.ipa --png /tmp/gamepad.png
```
- 563 appels HLE, 0 import non implémenté, capture inchangée.

### Amber — 5 onglets, `.buttonStyle`, mise en page, dégradés, matériaux et Liquid Glass (commits `a559177`, `0048a77`, `12f4a73`, `51e296c`)
```bash
for n in 0 1 2 3 4; do
  IPART_UNIMPL=1 target/release/ipart run samples/Amber.ipa --session --events "o$n" --png /tmp/amber-o$n.png
done
```
- **0 import non implémenté** sur tous les onglets (`o0` Home : 44 589 appels, `o1` New : 40 458, `o2` Podcasts : 50 834, `o3` Library : 64 364, `o4` Search : 41 349).
- **`.buttonStyle`** (`a559177`) : `eval_next` ne dépile plus les `Mod` enfants lorsqu'un `ModifiedContent` les enveloppe ; `buttonStyle(.bordered)` sur « Sign In » (`o2`) et `.plain` sur « Your Replay » (`o3`) s'appliquent.
- **Library (`o3`)** (`0048a77`, `51e296c`) :
  - 22 imports manquants comblés (`Divider`, `Material`, `Canvas`, `StrokeStyle`, `Color(hue:…)`, `ScaledMetric`, `Calendar`, `Date.timeIntervalSince`, `asyncAfter`, `withAnimation`, etc.).
  - Taille exacte de `Circle` (`(0, 1)`), `Divider` (`(0, 1)`), `Capsule`/`Material` (`(1, 1)`), `LinearGradient` (`(40, 8)`), `Glass` (`(8, 8)`), `Canvas` (`(16, 8)`).
  - Les 7 lignes `NavigationLink` (`Playlists`, `Artists`, `Albums`, `Songs`, `Downloads`, `Local Music`, `History`) s'affichent avec icône teintée accent et chevron tertiaire, sans faux padding (correction du test de `ModifiedContent` sur le nom de base avant `<` pour ne pas confondre `_OverlayModifier<..._PaddingLayout>` avec `_PaddingLayout`).
  - La carte « Sign in for your library » s'affiche avec fond `Material.ultraThin` arrondi (`r=16`), cercle `accent@0.12`, icône bleue et bouton prominent bleu.
  - La bannière « Your Replay » affiche son titre blanc (`Text.foregroundStyle`), son dégradé linéaire (`LinearGradient`) et ses coins arrondis (`_ClipEffect`).
- **Search (`o4`)** (`12f4a73`, `51e296c`) :
  - `trimmingCharacters`, `CharacterSet.whitespacesAndNewlines`, `Picker` segmenté (`YouTube | Library | Addons`), mangling Swift > 2 Ko.
  - Grand titre `Search` au-dessus du `Picker` grâce à `tag_self_with` (`ModTag` en fin de `QOMQ`, sans déplacer `self` ni casser `TopRow`).
- **Titres de navigation** : `Home`, `New`, `Podcasts`, `Library`, `Search` s'affichent tous en haut de leur onglet.
- **Animations HLE** (`9a91de8`) : courbes Bézier cubiques réelles (`Lineaire`, `EaseInOut`, `EaseIn`, `EaseOut`, `Cubique`), `repeatForever`/`autoreverses`, avancée d'horloge dans `withAnimation`.

### Notes (mode `native-app`, iPhone 11) — animations `CADisplayLink`, bouton « Continue », bouton « nouveau dossier », boutons de l'éditeur et lecture dyldcache (commits `9a91de8`, `0bee345`)
```bash
x=~/ios11/x
IPART_APPAREIL=iPhone12,1 IPART_VFS_ROOT=$x/os IPART_VFS_DATA=$(mktemp -d) \
  IPART_NATIVE_DET=1 IPART_NATIVE_EXC=1 IPART_NATIVE_SECONDES=500 \
  IPART_NATIVE_TOUCHE="207,832;133,509;38,70" IPART_NATIVE_CAPTURE=/tmp/notes \
  target/release/ipart native-app $x/dyld/dyld_shared_cache_arm64e $x/MobileNotes.app/MobileNotes
```
- **Animations activées (`CADisplayLink`)** (`9a91de8`) :
  - `+[UIView setAnimationsEnabled:NO]` retiré de `vues.rs`.
  - Nouveau module `crates/ipart/src/vues/horloge.rs` (`CADisplayLink` interposé + tail-call `addPort:forMode:` avec `NSMachPort` sur le `NSRunLoop` pour que le fil `AnimationKit` s'endorme proprement dans `mach_msg2` à 0 % CPU).
  - Syscalls et Mach traps de synchronisation fils ajoutés : `360` (`__bsdthread_create`), `361` (`__bsdthread_terminate`), `366` (`__bsdthread_register`), `372` (`thread_selfid`), `301`/`302` (`__psynch_mutexwait`/`drop`), `303`/`304`/`305` (`psynch_cv*`), Mach traps `-33`/`-34`/`-36`/`-38` (sémaphores), `-59`/`-61` (cession), MIG `3418` (port distinct par sémaphore) et `3419` (`semaphore_destroy`), réveil Mach ciblé par port et mise en sommeil `mach_msg2` à délai non nul.
  - Les 4 écrans (`bienvenue`, `alerte iCloud`, `liste Notes`, `Folders`) se terminent proprement (`EXIT=0`, ~6 min 30 s) ; sur `Folders`, le bouton « nouveau dossier » à côté de « Edit » est apparu naturellement.
- **Bouton « Continue » visible** (`0bee345`) :
  - Cause identifiée via `IPART_NATIVE_CALQUES=1` : les `CASDFElementLayer` du bouton avaient un cadre `[0, 0, 0, 0]` car pilotés par des animations `match-bounds` / `match-corner-radius`, ce qui empêchait `formes_ou_cadre` dans `vues/composition.rs` de se replier sur le cadre parent (`338×52`, `rayon=26`).
  - Correctif générique (`elements_tous_caches` au lieu de `a_des_elements`) : sur capture, le bouton « Continue » s'affiche désormais en pilule jaune Notes avec texte blanc et ombre Liquid Glass, sans régression sur l'alerte iCloud, la liste ou l'éditeur.
- **Boutons de l'éditeur** (vérifié sur capture avec `IPART_NATIVE_TOUCHE="207,832;133,509;364,846"`) : seule la coche en haut à droite est jaune ; retour, partage, `…` et la barre d'outils du bas restent en verre neutre.
- **Chargement du cache dyld** (`0bee345`) : mise en cache de `SlideV5` par mapping + lecture contiguë par bloc `read_chunk` dans `crates/macho/src/dyldcache.rs` + `BTreeMap` pour `variant_slots` dans `crates/ipart/src/native.rs`.

## Ce qui ne marche pas encore

- **Notes — saisie texte et emoji avec animations activées** :
  - Depuis le retrait de `setAnimationsEnabled:NO`, lors de l'ouverture d'une nouvelle note (`364,846`), `ICTK2NoteEditorViewController` reste bloqué en `state: appearing` (animation `UIPacingAnimationForAnimators` en attente d'un serveur de rendu CoreAnimation `CARenderServer`).
  - Par conséquent, `ICTK2TextView` ne devient pas premier répondeur (`saisir_caractere` retombe sur `UIKeyboardImpl addInputString:`, qui reste sans effet sans `InputUI.app`), et le rendu d'un emoji (`😀`) dans une note n'a donc pas pu être observé visuellement sur ce run.
  - Constat vérifié côté VFS : `/System/Library/Fonts/CoreAddition/AppleColorEmoji-160px.ttc` et `CoreEmoji.framework/emoji.bitmap` sont bien présents dans `~/ios11/x/os`.
- **Notes — clavier à l'écran absent** :
  - Vérifié par désassemblage de `+[UIKeyboard usesInputSystemUI]` (`0x1848b5b08`) et `+[UIKeyboard inputUIOOP]` (`0x184868294`) : sur iOS 27, le clavier à l'écran est rendu hors-processus par `InputUI.app` / `KeyboardArbiter` via `RemoteTextInput` XPC (service absent, `InputUI.app` n'est pas dans l'archive système ; les envois XPC renvoient l'échec documenté « connexion invalide »).
- **Notes — lenteur** :
  - Un parcours complet (démarrage + 4 appuis + saisie) prend environ 7 min 30 s (`452 s`) : après l'optimisation de `dyldcache::read_chunk`, l'essentiel du temps reste l'émulation CPU Unicorn des ~200 initialiseurs dyld/ObjC et de UIKit/CoreData.
- **Amber — `MeshBackdrop` (`Canvas`) et symboles SF de Library** :
  - La bannière « Your Replay » affiche son dégradé linéaire sombre et son texte blanc, mais la closure `Canvas` de `MeshBackdrop` (`GraphicsContext.fill` / `Shading.radialGradient`) n'est pas encore exécutée pour peindre le fond coloré derrière le dégradé.
  - Dans `Library`, 6 symboles SF (`music.note.list`, `music.mic`, `square.stack`, `music.note`, `folder`, `clock`) n'ont pas encore de substitut dans `crates/ipart/assets/symboles` et affichent le glyphe générique.

## Pistes écartées

1. **Terminer manuellement les `CAAnimation` depuis l'hôte (`animationDidStop:finished:YES`)** :
   - Essayé dans `vues/horloge.rs` pour débloquer `UIPacingAnimationForAnimators` sur le push de l'éditeur Notes.
   - **Écarté** après vérification sur capture : appeler `animationDidStop:finished:YES` depuis l'hôte sur les animations de présentation perturbe `UIAlertController` (l'alerte iCloud disparaît tout en laissant son voile gris sur tout l'écran) et ne débloque même pas `ICTK2NoteEditorViewController` (`UIPacingAnimationForAnimators` ayant une durée sentinelle pilotée par `UIViewPropertyAnimator`).
2. **Filtrer tous les `QOMQ` par comparaison stricte `n.text.split('=').next() == Some(short)`** :
   - Essayé pour empêcher `onChange`/`toolbar` de déballer le nœud `Mod("navigationTitle=Search")` avant `TopRow` dans `Amber`.
   - **Écarté** : `RootView` d'Amber imbrique certains `add_mod` (`overlay`, `preferredColorScheme`) sous des types opaques d'app qui ne portent pas le même `short`, ce qui rendait les écrans `o0..o4` blancs. Remplacé par `tag_self_with` (`ModTag` stocké dans les 64 octets de queue du `QOMQ`, sans jamais déplacer `self`), qui préserve intact `RootView` et corrige `Search` (`o4`).
3. **Laisser tourner le fil `AnimationKit` sans source Mach sur son `NSRunLoop` ou sans les Mach traps sémaphore (`-33/-36`)** :
   - Causait un blocage à 100 % CPU dans `-[NSRunLoop run]` et des timeouts de 10 min dès le premier appui sur Notes. Résolu proprement via les sémaphores Mach, `MIG 3418`/`3419` (ports distincts + destruction) et un vrai `NSMachPort` attaché via `addPort:forMode:`.
