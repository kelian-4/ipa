# État des apps

Généré par `tools/mesure`. Les états `interactive` et `fidèle` se constatent à la main sous Xvfb.

| App | État | Cause bloquante | Imports non implémentés | Capture | Manques (système) |
|---|---|---|---|---|---|
| Amber | affiche | - | - | Amber.png | - |
| Gamepad-unsigned | affiche | - | - | Gamepad-unsigned.png | - |

ne charge pas : 0 · charge : 0 · démarre : 0 · affiche : 2 · interactive : 0 · fidèle : 0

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
- En mode `run`, `pthread_create` ne lance pas le thread (renvoie 0) : les threads du runtime Kotlin/Native ne s'exécutent pas, l'émulation reste mono-thread.
- `class_getInstanceMethod` sur les classes hôtes ne connaît que quelques encodages de types (NSObject et `alloc`) ; les autres méthodes hôtes renvoient nil.
- Sélecteur de fichiers (`fileImporter`) : la vue enveloppée s'affiche, aucun sélecteur n'existe.
- `JSONDecoder.decode` : lève toujours une erreur, même sur des données valides (décodage non implémenté).
- `UTType.folder` : valeur nulle. `backtrace` : 0 trame. Une exception C++ que personne n'attrape arrête l'application (code 134).

## Limites du harnais

- `charge` : l'archive et le Mach-O sont lus ; `démarre` : le code de l'app s'exécute ; `affiche` : la capture sous Xvfb contient plus de quatre couleurs.
- `interactive` et `fidèle` ne sont pas détectés automatiquement : ils se constatent en rejouant des événements (`ipart gui`, `--events`) et en comparant aux ressources de l'app.

## Images et symboles

- Les images nommées (`Image("nom")`, `Image(ImageResource)`) sont rendues depuis le `Assets.car` de l'app : vecteurs SVG (DWAR) et rasters ARGB/GA8 compressés par blocs LZFSE. Les rasters `dmp2` (DeepMap), les atlas `PackedAsset` et les couleurs nommées ne sont pas encore décodés. `ipart assets <app.ipa> [--sortie dossier]` liste et exporte le catalogue.
- Les symboles SF (`Image(systemName:)`, `Label(_:systemImage:)`) appartiennent au système et ne sont pas dans l'app. Le moteur suit la méthode de Darling (`AppKit/SystemSymbols` et `NSImageSymbolGlyphs.m`, lus dans son code) : ordre de recherche d'un nom = dossier fourni par l'utilisateur (`--symboles <dossier>` ou `IPART_SYMBOLES`, un `<nom>.svg` par symbole, groupe `Regular-M`, par exemple exporté depuis son propre SF Symbols), puis 85 substituts libres embarqués (`crates/ipart/assets/symboles`, issus de Tabler Icons 3.34.0, licence MIT, avec `LICENSE.Tabler`, associés aux noms SF par la table de `tools/symboles-libres`, qui régénère aussi `src/symboles_libres.rs`), puis un glyphe générique (carré arrondi) pour tout autre nom, consigné `[manque] symbole <nom>` dans la colonne « Manques (système) ». Les substituts sont des équivalents approchés, pas les dessins d'Apple. Les trois symboles de haut-parleurs hi-fi n'ont pas d'équivalent Tabler.
- Polices, même principe que Darling (`O2Font_freetype.m`) : aucune police Apple n'est embarquée. La police de l'interface est résolue par fontconfig (`fc-match`) avec la liste de familles `SF Pro Text, San Francisco, .AppleSystemUIFont, sans-serif` (graisse `:bold` pour le gras), donc une SF Pro installée sur l'hôte est utilisée, sinon la police sans-serif de l'hôte. `IPART_FONT_DIRS` ajoute des dossiers de polices à cette résolution (équivalent de `FcConfigAppFontAddDir`). Sans `fc-match`, retour à une liste de polices ordinaires (DejaVu, Liberation, Noto).

## Liquid Glass

Le moteur dessine le verre avec `Canvas::glass` : flou du fond sous la forme, saturation relevée, teinte, tirage des pixels vers le centre près du bord (réfraction), reflet spéculaire sur le liseré et ombre portée. La barre d'onglets système, `glassEffect(_:in:)` et les `Material` (`ultraThin`, `thin`, `regular`, `bar` via `flou_arriere_plan`) sont désormais reliés au rendu (vérifié sur la carte `Material.ultraThin` de Library dans Amber).

## Cache partagé dyld

Le cache de l'iPhone19,2 27.2.1 (24B156) est extrait par le workflow `apps-systeme` (option `avec_cache_dyld`) : 79 sous-caches, 4 771 images, format arm64e avec slide info de version 5. `macho::dyldcache` lit l'en-tête, la liste des sous-caches, les mappings de chaque fichier et les images, et renvoie les pages réancrées (pointeurs chaînés réguliers et authentifiés résolus sur la base du cache, bits PAC retirés par `pac_strip`). Le test `the_extracted_cache_exposes_images_and_rebased_pages` le vérifie sur le vrai cache (variable `IPART_DYLD_CACHE`, ignoré par défaut). Le chargement dans l'émulateur est commencé : la commande `ipart native <cache> <image>` exécute le vrai code du cache dans Unicorn, pages lues à la demande, avec le noyau, Mach et dyld émulés par-dessous. Les instructions que Unicorn ne connaît pas sont abaissées à la volée (PAUTH_LR, FEAT_CPA avec les décalages 5 à 7 en additions décalées) ou émulées (FEAT_CSSC). Le commpage porte le nombre de CPU et les pages utilisateur et noyau de 16 Ko. Le noyau émule `getentropy`, `gettimeofday`, `mmap`, `sysctl`, `abort_with_payload`, les traps `vm_allocate` et `vm_map`, et les messages MIG `host_info`, `host_get_clock_service`, `semaphore_create`, `mach_vm_map`, `mach_vm_allocate` et `task_restartable_ranges_*`.

État du démarrage de `libSystem.B.dylib` : l'initialiseur de `libSystem` s'exécute désormais jusqu'au bout (`ipart native <cache> /usr/lib/libSystem.B.dylib`, avec `IPART_NATIVE_DET=1` pour des exécutions reproductibles). `libkernel`, `libplatform`, `libpthread`, `libc`, `libmalloc`, `libdispatch`, `libxpc`, `libsystem_trace`, le vrai `libobjc` (`_objc_init`, `map_images`, `load_images`) et les images ObjC préoptimisées s'initialisent sur le code réel du cache. Seuls le noyau, Mach, MIG et le côté dyld sont émulés.

Services émulés pour y arriver : commpage (CPU, tailles de page), `getentropy`, `gettimeofday`, `sysctl` (dont `sysctlnametomib`, `kern.boottime`, `KERN_PROC_PID`), `proc_info` (saveurs 13 et 17), `sigprocmask`, `mach_msg2` en réception seule (délai dépassé), MIG 3409/3410 (ports spéciaux de la tâche), `task_restartable_ranges_*`, `mach_vm_map`/`mach_vm_allocate`. Côté dyld : `_dyld_objc_register_callbacks` avec les rappels `mapped` et `init` pour toutes les images ObjC chargées (libobjc et libobjcMsgSend compris), les tables préoptimisées de sélecteurs (`__dyld_get_objc_selector` lit la table de hachage parfaite du cache), `dladdr`, `__dyld_lookup_section_info`, l'en-tête du programme et `_NSGetExecutablePath`.

Services absents, court-circuités et à remplacer par de vrais services : le logd d'Apple (`__os_trace_get_logd_port` renvoie MACH_PORT_NULL), notifyd (`notify_*` renvoient l'échec documenté 1000000), le gestionnaire de conteneurs (`__container_init` ne fait rien) et launchd/bootstrap. `OS_ACTIVITY_MODE=disable` est passé dans l'environnement. Les pointeurs sont étiquetés (TBI) : la mémoire du processus est adossée à l'hôte et les adresses étiquetées sont aliasées sur la même page.

Limites : un seul thread (`pthread_create` ne lance rien), pas de Metal ni de CoreAnimation, pas de vrais services XPC. La prochaine étape est le chargement d'un binaire d'application (MobileNotes) lié aux frameworks du cache, puis UIKit et le rendu.



Lancement natif d'une app (`ipart native-app <cache> <exécutable>`) : l'exécutable Mach-O est chargé par `native::load_exe` (segments, rebases, liaisons résolues par ordinal contre les exports du cache avec les ré-exports, initialiseurs `__init_offsets` et `__mod_init_func`). Le pilote exécute d'abord l'initialiseur de `libSystem`, puis, pour chaque image de la fermeture, le rappel `init` d'ObjC et ses initialiseurs, puis l'exécutable, puis `main`. Les références de sélecteurs de l'exécutable sont unifiées par `sel_registerName` avant son `init` ObjC, ce que dyld fait normalement au lancement. Les emplacements de variantes de fonctions du cache (table à l'offset 0x208 de l'en-tête) sont remplis au chargement des pages avec la dernière variante de chaque descripteur, c'est-à-dire la variante par défaut. Le cache est mappé par blocs de 4 Mo, car Unicorn plafonne le nombre de zones mémoire, et les adresses étiquetées (TBI) sont aliasées par fenêtres de 4 Mo. `_dyld_for_each_objc_class` et `_dyld_for_each_objc_protocol` lisent les tables de classes et de protocoles du cache (entrée : bit 0 = tête de doublons, décalage d'objet sur 47 bits à partir du bit 1, index d'image en tête).

Services absents et leur échec documenté : `launchd` (les messages Mach vers un identifiant inconnu renvoient `MACH_SEND_INVALID_DEST`), `xpc_user_sessions_enabled` (renvoie faux), `notifyd` (`notify_*` échoue), `containermanagerd` (`container_init` renvoie 0), `logd`. `task_info(TASK_AUDIT_TOKEN)` renvoie un jeton fixe (pid 100, uid 501).

Où s'arrête MobileNotes : tous les initialiseurs passent, `main` est atteint et `+[ICUIApplicationShim sharedInstance]` répond. L'arrêt a lieu à l'activation d'une connexion XPC, quand `libdispatch` initialise sa file de travail (`workq_open` et `kevent_workq`), que le noyau émulé ne fournit pas.


Lancement natif de MobileNotes, état au 19 décembre 2026 :
- Franchi : indicateurs de support libpthread (`bsdthread_register` renvoie 0x4000007f, masque requis 0x4000001e), kqueue et kevent sans événement, minuteries Mach (`mk_timer_*`), `mach_port_type`, `task_info` (jeton d'audit).
- Services absents, avec réponse documentée : envois XPC synchrones (erreur « connexion invalide »), `__xpc_look_up_endpoint` (renvoie NULL), `BKSDisplayServicesStart` (sans effet), cfprefsd, launchd.
- Système de fichiers virtuel (`vfs.rs`) : le bundle de l'app sous `/Applications/<app>.app`, un bac à sable inscriptible pour `/var` et `/tmp` (`IPART_VFS_DATA`), `/dev`, et une racine optionnelle pour un volume système extrait (`IPART_VFS_ROOT`). Sans cette racine, les plists et ressources des frameworks système sont absents.
- libdyld : `NSVersionOfLinkTimeLibrary` et `NSVersionOfRunTimeLibrary` lus dans les vraies commandes de chargement, `dlopen`, `dlsym`, `dlclose`, `dlerror`. `dlopen` ne charge pas une image du cache qui n'est pas déjà initialisée.
- libobjc : `imp_implementationWithBlock`, `imp_getBlock`, `imp_removeBlock` réécrits, car `libobjc-trampolines.dylib` n'est pas dans le cache. Un stub par bloc, les blocs de pile sont copiés par le vrai `_Block_copy`.
- Où ça s'arrête : `UIApplicationMain` appelle `-[UISApplicationSupportClient applicationInitializationContextWithParameters:]`, qui attend la réponse de SpringBoard par XPC. Sans réponse, BoardServices réessaie (≈10 000 envois) jusqu'à épuisement du budget d'instructions.
- Reste pour afficher Notes : répondre côté FrontBoard (contexte d'initialisation, scène, configuration d'écran), appeler des méthodes Objective-C du guest depuis l'hôte (arrêt et reprise de l'émulation), puis recevoir les commits de CoreAnimation (serveur de rendu) ou lire l'arbre de calques pour le dessiner.


Suite du lancement natif de Notes (point du 20 décembre) :
- Le guest reçoit `HOME`, `CFFIXED_USER_HOME` et `TMPDIR` dans un conteneur d'application fixe ; le VFS crée ses sous-dossiers. `/etc/passwd` et `/etc/group` (utilisateur `mobile`, uid 501) sont fournis par le VFS, car `CPSharedResourcesDirectory` les lit et qu'ils appartiennent au volume système, absent ici.
- `containermanagerd` n'existe pas : `container_create_or_lookup_app_group_path_by_app_group_identifier` et `container_system_group_path_for_identifier` renvoient un chemin stable (identifiant haché) dans le bac à sable, copié par le `strdup` invité pour que l'appelant puisse le libérer.
- Notes passe `NoteContext` et construit son stockage Core Data, puis s'arrête sur « Cannot create an NSPersistentStoreCoordinator with a nil model » : le modèle `.momd` de `NotesShared` est une ressource du volume système.
- Le workflow `apps-systeme` accepte une entrée `ressources` (frameworks dont on copie les modèles, plists, chaînes, nibs, catalogues, polices) ; le résultat se monte avec `IPART_VFS_ROOT` sur le dossier `os/`.
- Outils : `IPART_NATIVE_EXC=1` affiche nom, raison et pile de la première exception Objective-C ; `IPART_NATIVE_DUMPCLASS` liste les méthodes d'une classe ; le binaire release est environ trois fois plus rapide que le debug.


Complément (suite du démarrage natif de Notes) :
- Système de fichiers virtuel : les ancêtres des montages existent, les binaires du cache existent comme fichiers vides, `/etc/passwd` et `/etc/group` sont fournis (utilisateur `mobile`, uid 501), `statfs64`, `guarded_open_np`, `guarded_close_np`, `guarded_pwrite_np`, `ftruncate`, `fsync` et `futimes` sont pris en charge, et `O_CREAT` en lecture seule crée le fichier.
- Fils de travail : les demandes `workq_kernreturn` sont mémorisées. Aux points d'attente (`ulock_wait`, `psynch`), le vrai `_dispatch_worker_thread2` s'exécute sur le même fil, avec sauvegarde et restauration des registres.
- Images : `_dyld_image_path_containing_address`, `_dyld_image_header_containing_address`, `dladdr` et `_class_getImageName` s'appuient sur les plages de segments de chaque image du cache.
- Mémoire : `madvise(MADV_ZERO)` remet la plage à zéro (l'allocateur xzone en dépend), et un `vm_allocate` à adresse fixe échoue si la plage est occupée.
- Ressources : `IPART_VFS_ROOT` pointe vers le volume système extrait, et l'entrée `ressources` du workflow `apps-systeme` choisit les frameworks à extraire. `IPART_NATIVE_DUMP=adresse:mots` affiche de la mémoire à l'arrêt.
- État : Notes ouvre son magasin Core Data, puis s'arrête sur `NSCache setObject:forKey:cost:` avec une valeur nil pour la clé `folder` (image système introuvable, ressources SFSymbols manquantes).


Lancement natif de Notes, état au 23 décembre 2026 : l'écran principal de Notes est dessiné (`docs/Notes.png`).
- Commande : `IPART_VFS_ROOT=<os> IPART_NATIVE_CAPTURE=<préfixe> ipart native-app <cache> <MobileNotes>` écrit une image PNG de l'écran (`<préfixe>.png`, puis `<préfixe>-appui<rang>.png`) : les fenêtres visibles, superposées par `windowLevel`.
- Exécution : fils coopératifs, déroulement de pile, ports et files Mach, workloops et demandes de fils `libdispatch`, copie complète de `pthread_t`.
- Scène : l'hôte crée une `FBSScene` factice avec des réglages (cadre, configuration d'écran, orientation) et l'annonce à l'application, à la place de FrontBoard.
- Écran (`ecran.rs`) : un `CADisplay` et son mode (390×844 points, échelle 3) sont fournis à la place du serveur de rendu. `+[CAContext remoteContextWithOptions:]` renvoie un contexte local. La source de cadence dynamique est neutralisée.
- Appareil (`appareil.rs`) : `MobileGestalt` répond iPhone19,2, sans bouton principal.
- RunningBoard : l'identité et la poignée du processus sont construites par l'hôte. L'invalidation des connexions BoardServices est ignorée.
- Autres : version du SDK lue dans `LC_BUILD_VERSION`, `mach_port_set_attributes`, `bsdthread_ctl` (parallélisme maximal 1), verrous `fcntl`, terminaisons TLV ignorées.
- Limites de l'image : les effets de flou (`UIVisualEffectView`) et la barre d'état ne sont pas dessinés. Les tables `.loctable` doivent être dans le volume monté (workflow `apps-systeme`, option `LEGER`). Notes garde en base les noms créés au premier lancement : après un changement de ressources, repartir d'un `IPART_VFS_DATA` vide.
- Non fait : aucune entrée (toucher, clavier), aucune boucle d'affichage en direct, pas de fenêtre X11 pour ce mode.

Lancement natif de MobileNotes, état au 24 décembre 2026 :
- L'écran de liste s'affiche (dossier « All On My iPhone », recherche, « Edit », nouvelle note). Un appui sur le bouton de nouvelle note ouvre l'écran de la note (retour, corbeille, partage). La zone de texte reste vide : la note créée utilise l'éditeur HTML à base de `WKWebView`, qui attend un processus WebContent non fourni (non vérifié).
- Appui : `IPART_NATIVE_TOUCHE="x,y;x,y"` (en points) cherche la vue par `hitTest:withEvent:`, remonte jusqu'au premier `UIControl` et lui envoie `sendActionsForControlEvents:`. Aucun `UITouch` n'est synthétisé, les gestes ne sont donc pas déclenchés. Les animations sont désactivées avant l'appui.
- Réseau absent : `SCNetworkReachabilityGetFlags` renvoie faux.
- Aucune synchronisation d'écran : `+[CADisplayLink _displayLinkWithDisplay:target:selector:skipsOverrides:]` renvoie nil.
- Temps virtuel : `mach_absolute_time` avance de 1000 tics par lecture et d'une image (400 000 tics, base 125/3) à chaque tour après un appui. Les minuteries Mach (`mk_timer_arm`, `mk_timer_arm_leeway`) sonnent quand ce temps atteint leur échéance ; sans elles la barre de navigation restait figée sur l'écran précédent.
- `__psynch_cvwait` rend un réveil intempestif (EINTR) après avoir cédé la main, ou ETIMEDOUT si l'attente est bornée et qu'aucun autre fil ne peut avancer.
- Matériel annoncé : profil choisi par `IPART_APPAREIL` (`iPhone12,1` par défaut, ou `iPhone19,2`), pages de 16 Ko. La version et la build d’iOS sont lues dans `SystemVersion.plist` du volume `IPART_VFS_ROOT`.
- Les entrées mémoire Mach (`mach_make_memory_entry` puis `mach_vm_map`) partagent les pages de la source.

Premier lancement de MobileNotes, parcours vérifié le 24 décembre 2026 (`IPART_NATIVE_TOUCHE="195,780;127,470;362,820"`) : « Welcome to Notes » puis « Continue », alerte « Turn On iCloud » puis « Not Now », liste vide, nouvelle note en mode édition (bouton « Done »).
- Les animations sont désactivées avant la connexion de la scène : sans serveur de rendu elles ne se terminent pas, et l'écran de bienvenue n'était jamais présenté.
- Un bouton d'alerte n'est pas un `UIControl` : l'appui appelle `-[UIAlertController _dismissWithAction:]`.
- Les appels de l'hôte vers l'app s'exécutent sur le fil principal.
- `IPART_NATIVE_FENETRE=1` ouvre une fenêtre X11 cliquable après le lancement (pas encore essayée jusqu'à un clic).
- Limites : pas de flou (la carte de l'alerte n'a pas de fond), zone de texte vide, pas de clavier.

Notes, état au 26 décembre 2026 (ces points remplacent les limites plus anciennes) :
- Écran : 1206×2622 pixels, 402×874 points, marges sûres 62 et 34 (iPhone19,2).
- Les drapeaux de fonctionnalité sont lus par iOS dans les plists du volume système : Liquid Glass est donc actif.
- Les réécritures d'instructions épargnent les sections de données placées dans les segments exécutables.
- `vues/composition.rs` compose l'arbre de calques : verre, teintes, matrices de couleur, masques, ordre par `zPosition`. Le rendu du verre est une approximation.
- Les données ICU (`/usr/share/icu`) viennent du volume système : sans elles, les lignes se coupent au milieu des mots.
- Boucles de travail : un réveil `NOTE_WL_SYNC_WAKE` ne libère qu'un fil qui attend sur la même boucle. Avant cela, « Not Now » bloquait le fil principal.
- La barre de « All On My iPhone » porte « Edit » : pour une collection, l'app ne pose pas `additionalOverflowItems`. Le menu « … » est posé pour un dossier (lu dans le code de l'app, pas encore vérifié à l'écran).
- Diagnostics : `IPART_NATIVE_BARRES`, `IPART_NATIVE_VALEURS`, `IPART_NATIVE_METHODES`, `IPART_NATIVE_APRES`, `IPART_NATIVE_ATTENTES`, `IPART_NATIVE_CALQUES`, `IPART_NATIVE_REGS`.

## Écran en mode `run` et `gui`

- La taille vient du profil d'appareil ; le paysage seulement si l'app ne déclare que des orientations paysage ou si son délégué le demande (`application:supportedInterfaceOrientationsForWindow:`).
- Le fond d'une vue UIKit enveloppée suit `backgroundColor` et `opaque` ; une vue opaque sans couleur reste noire.
- Non vérifié : l'écran de jeu de Gamepad après connexion (il faut un appairage que le serveur d'essai ne reproduit pas).
- Restes : un seul `UIViewRepresentable` est créé ; la barre d'onglets surligne toujours le premier onglet, seul parcouru.

## Notes, état au 30 décembre 2026 (iPhone 11)

- **Animations et `CADisplayLink`** : `+[UIView setAnimationsEnabled:NO]` est retiré ; `vues/horloge.rs` interpose `CADisplayLink`, attache un `NSMachPort` sur le `NSRunLoop` du fil appelant, et les syscalls/traps de synchronisation (`__bsdthread_*`, `__psynch_mutex*`, sémaphores Mach `-33/-34/-36/-38`, `MIG 3418/3419`) permettent aux fils secondaires (dont `AnimationKit`) de s'endormir proprement. Les 4 écrans (`bienvenue`, `alerte iCloud`, `liste Notes`, `Folders`) se terminent proprement ; le bouton « nouveau dossier » apparaît à côté de « Edit » sur `Folders`.
- **Bouton « Continue »** : visible en pilule jaune Notes avec texte blanc sur l'écran de bienvenue grâce au repli générique de `formes_ou_cadre` (`vues/composition.rs`) pour les `CASDFElementLayer` visibles encore sans taille (`match-bounds`).
- **Boutons de l'éditeur** : vérifié sur capture — seule la coche en haut à droite est jaune ; retour, partage, `…` et la barre d'outils du bas sont en verre neutre.
- **Chargement dyldcache** : `SlideV5` est mis en cache par mapping et les blocs de 4 Mo sont lus en un seul `read_chunk` (`crates/macho/src/dyldcache.rs`), avec `variant_slots` indexé par `BTreeMap`. Un run complet (4 appuis + saisie) reste autour de 7 min 30 s, dominé par l'émulation CPU Unicorn.
- **Services absents constatés** :
  - **Clavier à l'écran (`InputUI.app` / `KeyboardArbiter` via `RemoteTextInput` XPC)** : `+[UIKeyboard usesInputSystemUI]` / `+[UIKeyboard inputUIOOP]` délèguent le clavier hors-processus sur iOS 27 ; `InputUI.app` est absent et les envois XPC renvoient l'échec documenté « connexion invalide ».
  - **Saisie texte et emoji avec animations activées (`7c4b258`)** : `gettimeofday` synchronisé sur l'horloge virtuelle Mach et livraison des `CADisplayLink` des fils secondaires sur leur `NSRunLoop` permettent à `UIPacingAnimationForAnimators` d'avancer et de terminer la transition push vers `ICTK2NoteEditorViewController`, tout en laissant l'alerte iCloud intacte. Saisie « Bonjour #iOS 😀 » vérifiée sur capture (iPhone 11, archive du 30 déc. avec `CoreEmoji.framework/emoji.bitmap`).

## Amber, onglets (31 décembre 2026)

- Les cinq onglets (`o0` à `o4`) se parcourent avec **0 import non implémenté** et **0 symbole manquant** (les 6 symboles de Library sont régénérés depuis `@tabler/icons` 3.34.0).
- `Canvas` (`MeshBackdrop`) exécute la closure de dessin (`Path`, `GraphicsContext`, `Shading.radialGradient`, filtres de flou).
- Le `Picker` segmenté (`Search`) suit la sélection réelle et répond au toucher (`o4;b207,148` passe sur « Library », « Search your library »).
- `.task` s'exécute (`_TaskModifier`, `_TaskValueModifier`, types opaques génériques de l'app, tâches Swift async, `CryptoKit.SHA256`, `Date.ISO8601Format`).
- Les animations SwiftUI (`withAnimation`, `.animation(_:body:)`, `.animation(_:value:)`, `_OffsetEffect`, `_OpacityEffect`, `_ScaleEffect`) produisent des images intermédiaires visibles à chaque `Event::Tick` (`o0;k0`, `o0;k150`, `o0;k350`, `o0;k500` et boucle 60 Hz en mode `gui`).
- Restes : `Home`, `New` et `Search` (YouTube) restent sur leurs squelettes faute de réseau ; `FocusState` vaut toujours « sans focus » ; `trimmingCharacters` ne connaît que `whitespacesAndNewlines` ; les composantes de `Calendar` sont en UTC.

## Safari, état au 31 décembre 2026 (iPhone 11, `native-app`)

- Safari s'affiche : page de démarrage, barre d'onglets en haut et barre d'adresse (capture produite par le mode natif).
- Non vérifié : toucher, saisie d'une adresse, chargement d'une page web (aucun processus WebContent ni réseau).
- Ajouts génériques du moteur : conteneur de données du processus, chargement d'images à l'exécution (`dlopen`), `TASK_DYLD_INFO`, nombre de classes du cache fourni à objc, attentes à durée limitée qui dorment jusqu'à leur échéance virtuelle.
- Service absent : un envoi XPC asynchrone avec réponse reçoit l'erreur « connexion invalide » dans son bloc de réponse.

## Amber : flux asynchrones et réseau (31 décembre)

- `AsyncThrowingStream` est implémenté (`flux.rs`) : construction, `yield`, `finish`, lecture, avec un lecteur qui attend la valeur suivante. `onTermination` n'est jamais appelé. `AsyncStream` reste à faire.
- Le chargement de l'accueil va maintenant jusqu'à la création de la session `NSURLSession`. Aucune requête ne part encore.
- Ensuite : `NSURLSession` (absente, les messages renvoient nil), à brancher sur `http.rs`, puis les rappels du délégué.

## Fils d'exécution du mode `run` (31 décembre, soir)

- `fils.rs` : fils coopératifs, verrous, variables de condition, boucles `CFRunLoop`, partage du temps par tranches.
- Activés par défaut. `IPART_SANS_FILS=1` les désactive.
- Le blocage entre fils Kotlin venait des exceptions C++ à héritage multiple, jamais attrapées : le verrou d'initialisation restait pris.
- Avec eux, l'accueil d'Amber finit sur son propre écran « Your feed couldn't load » (délai dépassé) au lieu des blocs gris.
- Aucune requête réseau ne part encore : `NSURLSession` renvoie nil.

## Fenêtre

- Wayland natif, repli automatique sur X11. Vérifié sous Weston avec Gamepad (affichage seulement, pas les clics).


## Réseau en mode `run` et `gui`

`NSURLSession` est reliée au client HTTPS d'ipart : les requêtes d'Amber partent réellement et les réponses arrivent à son délégué ou à son bloc de fin.

- `IPART_RESEAU=1` affiche chaque requête et son résultat.
- `IPART_SANS_RESEAU=1` n'envoie rien et répond par une erreur « réseau désactivé ».
- `IPART_RESEAU_VERS=http://127.0.0.1:8765` envoie tous les hôtes vers un serveur local.

Limites :

- `JSONDecoder.decode` et `JSONEncoder.encode` ne sont pas implémentés. Ils échouent avec une erreur et écrivent `[absent]`. Amber ne peut donc pas encore afficher son contenu, même quand les réponses arrivent.
- Les requêtes sont synchrones : l'interface attend la réponse.
- L'annulation, les redirections signalées au délégué et les API `async` de `URLSession` manquent.
- Sans réseau, l'accueil d'Amber reste sur son écran de chargement au lieu d'afficher une erreur. La cause n'est pas encore connue.
- Les essais ont été faits contre un serveur local, pas contre YouTube.

## Fenêtre (`gui`)

- Le moteur ne libère pas la mémoire de l'app émulée. Une animation permanente, comme les blocs de chargement d'Amber, reconstruit l'écran en continu et remplit le tas. Aux trois quarts de 1 Gio, les animations se figent et l'écran reste affiché.
- Seules les animations encore présentes à l'écran provoquent une reconstruction.

## Ce qui manque pour qu'Amber se comporte comme sur un iPhone

- Défilement : les listes et les `ScrollView` ne défilent pas.
- Feuilles et plein écran (`sheet`, `fullScreenCover`) : enregistrés mais jamais présentés, donc « Sign In » ne fait rien.
- Navigation : ouvrir une ligne de Library n’a pas pu être vérifié, l’écran s’est vidé sur un plantage pendant l’essai.
- Transitions entre écrans et retour visuel à l'appui : absents.
- Des plantages intermittents vident parfois l'écran (surtout Library et Search). La fenêtre les écrit avec le préfixe `[ipart] arrêt CPU`. Leur cause n'est pas trouvée.
