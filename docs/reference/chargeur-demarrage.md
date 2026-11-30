# Chargeur et démarrage : ntdll, winebuild, loader, mldr → `macho`, `ipa`, `emu`, `main`

Sources : lot B (`wine-01-ntdll.md`), lot H (`wine-09-loader-winebuild.md`), lot I (`darling-01-docs-et-demarrage.md`). Aucun code repris ; deux éléments Apple sont exclus (`cpu_capabilities.h` APSL, sous-modules Apple).

## 1. Ce que font Wine et Darling

### Wine
- `loader/` : exécutable minuscule qui réserve l'espace d'adresses avant que la libc n'alloue (préchargeur), puis charge `ntdll.so`. Le préchargeur prouve que la maîtrise des plages compte avant tout.
- `ntdll/loader.c` : mappe l'image, construit un module (liens, slide, relocations), résout les imports par table d'exports triée avec hint, initialise en post-ordre de dépendances. Indirection par noms virtuels (apiset). Liaison retardée par trampolin (sauvegarder les registres d'arguments, résoudre, restaurer, sauter).
- `ntdll/unix/virtual.c` : espace d'adressage invité avec table de protection par page qui fait foi, zones réservées, détection d'écriture dans une page exécutable (write-watch) par faute de page.
- `winebuild` : à partir d'un fichier de description des exports (nom, convention, types), génère tables d'exports, stubs « non implémenté » qui nomment la fonction manquante, thunks d'import, trampolins de liaison retardée, relais de trace. Tests de séquence avec drapeaux `optional`/`todo`.
- `loader/wine.inf` : état « système installé » généré de façon déclarative.

### Darling
- `darling` (lanceur) : préfixe persistant identifié par un profil, classé vide/initialisé/non initialisé avant toute écriture, fichier pid, socket, double fork avec `setsid`, pipe CLOEXEC pour remonter les erreurs d'exec.
- `mldr` (chargeur Mach-O) : parsing défensif des binaires universels (bornes, tranches vides, maximum 64 architectures), sélection de tranche, mappage par segments, bss zéro-rempli, slide, commpage, pile initiale (mh, argc, argv, envp, `applep`) avec variables que `libsystem_c` attend.
- `libelfloader/wrapgen` : ponts hôte/invité par résolveurs paresseux et trampolines qui préservent les registres d'arguments, y compris flottants.
- `xtrace` : crochets d'entrée/sortie sur les appels système et la couche de messages, arguments formatés d'après leur type, indentation par imbrication, un fichier de journal par thread.
- Règles `AGENTS.md` de gouvernance : contrat public d'abord, pas d'application ciblée, comportements non documentés isolés, marqués et testés.

## 2. Correspondance avec ipart

| Wine / Darling | ipart | Remarque |
|---|---|---|
| préchargeur, `mldr`, `load64` | `crates/macho` (`MachO::parse`, `arm64_slice`, segments, `chained_fixups`) | parsing défensif déjà présent ; arm64e détecté (`is_arm64e`), plateforme (`platform_name`), chiffrement (`is_encrypted`) |
| conteneur d'app / préfixe | `ipa::open` (extraction de l'IPA) | à étendre : conteneur persistant Documents/Library/tmp/groupes avec traduction de chemins |
| mappage + fixups + stubs | `emu::start`, `stub_code`, `is_data_symbol` | stubs d'import vers des handlers Rust ; mémoire guest sous `unicorn` (pas de contrainte d'adresse 1:1) |
| stub « symbole non implémenté » | handler par défaut de `hle::lookup` | lier tout import non résolu à un trampolin qui journalise (bibliothèque, symbole) |
| `wrapgen` | table de `hle.rs` | générer depuis une description unique plutôt qu'à la main |
| `xtrace` | `IPART_*` et `trace` de `emu::run` | à isoler derrière une fonctionnalité Cargo (À faire n° 6) |
| `main` du lanceur | `main.rs` (`load`, `print_macho`, `gui`) | séparer diagnostic, exécution et interface |

## 3. Leçons

1. Séparer « mapper l'image » et « construire le module » : table de modules, graphe de dépendances avec compteur, initialisation en post-ordre (`__mod_init_func`, `+load`) lancée par ipart, jamais par l'hôte.
2. Tout import non résolu devient un stub qui journalise ; l'app démarre et les API manquantes se découvrent à l'usage.
3. Prévoir les ré-exports (libSystem ré-exporte ses sous-bibliothèques) : une table de ré-export pour les install names attendus par les apps.
4. Représenter chaque framework système comme un dylib factice dont les symboles sont liés aux fonctions Rust.
5. Espace guest : granularité de 16 Ko (page iOS arm64), `__PAGEZERO` (0 à 4 Go) réservé, base préférée 0x100000000 ; un W^X strict sauf JIT entitlé ; write-watch comme modèle d'invalidation des blocs traduits.
6. Pile initiale : reproduire exactement la disposition attendue, y compris `stack_guard`, `malloc_entropy`, `main_stack` que Darling laisse en TODO.
7. Fichiers : racine de conteneur par app, traduction inverse pour `NSFileManager`, `realpath`, `getcwd` ; résolution insensible à la casse avec cache par répertoire.
8. Threads : un thread invité = un thread hôte avec pile et page de garde ; enregistrement avant d'agir ; terminaison propre.
9. Lire la version SDK du Mach-O (commande de version de construction) et exposer un prédicat unique « lié avec un SDK ≥ N ».
10. Tester la taille, l'alignement et les offsets des structures partagées avec le code invité (CGRect, CGPoint, NSRange).

## 4. À ne pas faire

- Utiliser `x18` comme pointeur de TEB (réservé par la plateforme Apple arm64) ; TLS Darwin via `TPIDRRO_EL0`.
- Reprendre la sémantique de `longjmp` = déroulage de Windows.
- Exposer à l'app un espace de noms qui sort du conteneur.
- Reprendre offsets TEB/PEB, ARM64EC, WoW64, SEH x86, DbgUi ni le modèle de handles NT complet.
- Réimplémenter à la fois dyld et libSystem alors qu'un émulateur peut fournir directement leurs services.

## 5. Questions ouvertes

- Comment `ntdll.so` consomme `wine_main_preload_info` et les signatures « Wine builtin DLL » : hors lot H.
- Génération des thunks `-syscall` de winebuild : non trouvée dans les fichiers lus.
- Capacités annoncées de la commpage arm64 : en-tête exclu.
- `src/kernel/emulation/linux/` (sigexc, bsdthread, vchroot) et `shellspawn`/`launchd` de Darling : hors périmètre (sous-modules non clonés).

## 6. Couverture

- Lot B (ntdll) : `loader.c` 4 965, `unix/virtual.c` 7 068, `threadpool.c` 3 507, `sync.c` 1 506, etc. lus en entier (voir `docs/lecture/notes/wine-01-ntdll.md`).
- Lot H : `loader/`, `winebuild/` relus avec réserves (lignes vides et accolades masquées, coupe à 100–120 colonnes) ; tests catalogués selon le périmètre du lot.
- Lot I : `AGENTS.md`, `darling-docs`, `cmake`, `startup`, `libelfloader`, `duct` lus ; `cpu_capabilities.h` exclu (APSL).
