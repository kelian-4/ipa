# Wine loader/, tools/winebuild et tests user32/win32u : démarrage, préchargeur, génération des tables d'export/import, conformité (notes de lecture)

Portée : lot H. `loader/` (point d'entrée `wine`, préchargeurs Linux et macOS, `wine.inf.in`), `tools/winebuild/` (générateur des DLL builtin : fichiers .spec, thunks d'import/export, relais, ressources), et catalogue des tests de conformité `dlls/user32/tests/` et `dlls/win32u/tests/` avec lecture ciblée de ceux utiles à ipart. Tout est paraphrasé ; aucune ligne de code n'est reprise. Les fichiers de Wine sont sous LGPL 2.1 ; aucun fichier d'origine Apple dans ce périmètre (vérifié par recherche des mentions « Apple Inc » et APSL dans loader/).

(Les sections Couverture / Architecture / etc. sont consolidées en fin de travail ; les blocs « BRUT » ci-dessous sont les notes par fichier.)

## BRUT : loader/main.c, main.h, Makefile.in (188 + 31 + 21 lignes, lus en entier)

### Rôle
`main.c` est le binaire `wine` : un très petit exécutable PIE dont l'unique travail est de retrouver `ntdll.so` (le vrai moteur, côté Unix) et d'appeler son point d'entrée `__wine_main(argc, argv)`. Il ne contient aucune logique d'émulation.

### Flux de `main`
1. `init_reserved_areas` : sous Linux et sur les autres plates-formes sans cas particulier, ne fait rien. Sous macOS x86_64 sans préchargeur, il réserve les mêmes zones que le préchargeur, en ré-appliquant un mapping PROT_NONE fixe sur la section zero-fill `WINE_RESERVE` (8 Gio bas), car seule une section zero-fill empêche les frameworks système d'allouer dans cette zone avant `main`.
2. Résolution de `ntdll.so` : `try_dlopen` est essayé d'abord avec le chemin réel de l'exécutable (`/proc/self/exe` sous Linux/NetBSD, sysctl sous FreeBSD/DragonFly, `_NSGetExecutablePath` sous macOS), puis avec `argv[0]`. Il canonicalise, prend le répertoire ; si ce répertoire se termine par `/loader` (exécution depuis l'arbre de build) il remplace par `dlls/ntdll/ntdll.so` à la racine, sinon il cherche `ntdll.so` à côté du binaire. Chargement par dlopen en RTLD_NOW.
3. Si le handle existe : `dlsym("__wine_main")` puis appel ; en cas d'absence de symbole, message d'erreur et exit(1). Si aucun chargement ne réussit : message avec `dlerror`, puis un `pthread_detach(pthread_self())` volontairement inutile « pour forcer l'import de libpthread (OpenGL) », puis exit(1).

### Interface avec le préchargeur
- `main.h` définit un seul type : `wine_preload_info` = (adresse, taille). Le binaire exporte (visibilité par défaut) le pointeur `wine_main_preload_info`, initialement nul ; le préchargeur le remplit avec la liste des zones réservées terminée par un couple (0,0). C'est ainsi que `ntdll.so` sait quelles plages d'adresses basses sont déjà prises et où placer le PE.
- Le `Makefile.in` dit : `wine` = main.o, lié avec les dépendances du loader et pthread ; `wine-preloader` = preloader.o + preloader_mac.o, lié avec ses propres drapeaux ; le préchargeur est compilé sans fonctions builtin (`-fno-builtin`) et le tout en PIE (`-fPIE`).

## BRUT : loader/preloader.c (1523 lignes, lu en entier ; Linux uniquement, gardé par `__linux__`)

### But et principe
Contourner « exec-shield » et plus généralement les noyaux/ld.so qui placeraient des mappings dans des plages d'adresses dont Wine a besoin (zone DOS 0x10000-0x110000, ~8 Gio bas en 64 bits, partie haute pour les allocations descendantes et les données utilisateur partagées en 32 bits, plage de l'exe PE). Il se comporte comme le noyau qui charge un exécutable ELF dynamique : il réserve la mémoire, mappe le binaire principal (`wine`) et son interpréteur ELF (ld.so), fabrique la pile initiale comme si le noyau l'avait faite, puis saute dans l'interpréteur. Le programme chargé « ne sait pas » qu'il y a eu un préchargeur, sauf que les zones sont déjà réservées. Il est lancé comme `wine-preloader wine args...` : `argv[1]` est le binaire à charger, retiré de la pile avant le saut.

### Indépendance vis-à-vis de la libc
Le préchargeur est construit sans fichiers de démarrage ni libc : tout est local. Sont fournis : wrappers de syscalls écrits en assembleur par architecture (i386 par `int 0x80`, x86_64 par `syscall`, aarch64 par `svc`, arm par `svc` avec mmap2), `wld_open/read/write/close/mmap/mprotect/prctl/getuid...`, `strcmp/strncmp/memset` minimaux, un `printf` à trois formats (%x, %lx/%p, %s), `fatal_error` (affiche et sort), des remplacements vides des symboles de profilage/stack-protector (`__bb_init_func`, `__stack_chk_*`, ce dernier plantant volontairement), et sur ARM 32 une division entière logicielle. Les wrappers convertissent les erreurs noyau (valeurs -1..-4095) en -1.
- Chaque architecture a sa propre `_start` en assembleur : elle installe un bloc TLS minimal (i386 via set_thread_area dans %gs/%fs ; x86_64 via arch_prctl ARCH_SET_FS ; aarch64 via tpidr_el0 ; arm via le syscall set_tls) pour que le code C du préchargeur (en particulier le stack protector) puisse s'exécuter, réserve 144 octets sur la pile pour de futures valeurs auxv, appelle `wld_start` avec un pointeur vers la pile d'origine, restaure la pile modifiée, met à zéro les registres et « retourne » vers le point d'entrée de l'interpréteur (donc le registre de retour est chargé avec cette adresse). On efface aussi %gs sur i386 pour que ld.so reparte propre.

### Zones réservées (`preload_info`)
Tableau de couples (adresse, taille) terminé par (0,0) :
- 32 bits (i386, arm) : 64 Kio bas, zone DOS (1 Mio), zone « mémoire basse » 0x110000 à ~0x67ff0000 et zone haute 0x7f000000 (+0xff0000) pour allocations descendantes + données partagées.
- 64 bits : zone DOS puis « low 8G » de 0x110000 à ~0x200000000.
- Une entrée libre est destinée à la plage du PE, remplie à partir de la variable d'environnement `WINEPRELOADRESERVE`.

### `preload_reserve` (WINEPRELOADRESERVE)
Analyse une chaîne hexadécimale « début-fin » (ou la valeur unique 0 admise). Le début est aligné vers le bas et la fin vers le haut sur la granularité de 64 Kio (0xffff). Toute autre syntaxe est fatale. Garde-fous : plage vide ou inversée → ignorée ; chevauchement avec le préchargeur lui-même → message et ignorée ; chevauchement avec les zones basses (<= 0x110000) → rognée ou annulée. La plage obtenue est écrite dans la première case libre du tableau.

### Réservation effective (`wld_start`)
Pour chaque plage : si la pile initiale (`pargc` moins une page, jusqu'à `av`) se situe dans la plage, la plage est retirée de la liste (`remove_preload_range`) pour ne pas écraser la pile ; sinon un mmap fixe PROT_NONE + NORESERVE est tenté ; en cas d'échec la plage est retirée, avec un avertissement sauf pour la zone des 64 Kio bas (qui échoue normalement quand `vm.mmap_min_addr` interdit). Ensuite, si l'adresse 0x80000000 moins une page est réservée, cette page est rendue lisible+exécutable, pour déjouer des protections « no-exec » défectueuses qui jouent sur la limite du sélecteur de code (anecdote i386).

### Chargement ELF (`map_so_lib`, d'après la logique du chargeur de la glibc)
- Ouvre le fichier, lit exactement 0x800 octets d'en-tête (échec si moins), vérifie le magic et la machine (i386/x86-64/aarch64/arm selon la compilation), vérifie qu'il y a au plus 16 en-têtes de programme et que la table tient dans les 0x800 octets lus.
- Parcourt les en-têtes : PT_DYNAMIC (adresse de la table dynamique), PT_PHDR, PT_INTERP, PT_LOAD (en `loadcmd` : début/fin de mapping, fin de données fichier, fin d'allocation, offset, protections), ignore PT_TLS (le chargeur ELF final installe lui-même le TLS : on « émule le noyau, pas ld.so »), PT_NOTE, etc. Exige alignement multiple de la page et congruence adresse/offset.
- Pour un objet ET_DYN : un seul mmap de toute la longueur depuis le premier segment (adresse préférée = adresse du premier segment, donc le noyau choisit si 0), base calculée, puis mprotect PROT_NONE de la queue au-delà de la fin du premier segment, puis chaque segment est « sauté » vers le post-traitement (l'objet entier est déjà là ; les segments suivants sont remappés avec MAP_FIXED ensuite dans la boucle commune). Pour un type non DYN (exécutable fixe) : vérifie qu'il ne chevauche pas le préchargeur lui-même, puis mappe chaque segment à son adresse fixe.
- Post-traitement de chaque segment : retrouve les en-têtes de programme s'ils tombent dans le segment ; gère la partie « .bss » : met à zéro la fin de la dernière page de données (en rendant temporairement la page écrivable si besoin, puis en restaurant les protections), et mappe des pages anonymes pour le reste. Différence assumée avec la glibc : on arrondit aussi la fin à la page parce que ld.so compte sur une page entièrement à zéro.
- En sortie : `wld_link_map` rempli (base `l_addr`, table dynamique, en-têtes, point d'entrée relocalisé, bornes de mapping, adresse de PT_INTERP).

### Recherche de symbole (`find_symbol`)
Parcourt la table dynamique du binaire chargé pour retrouver chaînes, table de symboles, et soit la table de hachage GNU (bloom ignoré, buckets/chaînes avec bit de fin de chaîne), soit l'ancienne table ELF. Ne retient que les symboles globaux du type demandé (objet). Sert à trouver `wine_main_preload_info` dans `wine` (type STT_OBJECT) pour y écrire l'adresse du tableau `preload_info` ; absence → simple message.

### Pile et auxv
- La pile initiale est : argc, argv, NULL, envp, NULL, puis le vecteur auxiliaire (paires type/valeur terminé par AT_NULL). `wld_start` lit la variable WINEPRELOADRESERVE en parcourant l'environnement, lit AT_PAGESZ (défaut 4096).
- Nouvelles valeurs auxv imposées : AT_PHDR/PHENT/PHNUM du binaire principal, AT_PAGESZ, AT_BASE = base de l'interpréteur, AT_FLAGS conservé, AT_ENTRY = point d'entrée du binaire principal. Si AT_SYSINFO ou AT_SYSINFO_EHDR (vDSO) tombent dans une zone réservée, ils sont supprimés (sinon le programme appellerait dans un vDSO écrasé par la réservation).
- `set_auxiliary_values` : supprime puis ajoute des valeurs en déplaçant tout le bloc de pile (arguments, environnement, auxv) vers le bas ou le haut selon le solde, aligné sur 16 octets ; les valeurs déjà présentes sont écrasées, les nouvelles ajoutées à la fin. La nouvelle valeur de pile est rendue à l'assembleur de `_start`.
- `set_process_name` : calcule le nom court à partir de `argv[1]` (après le dernier « / »), l'applique par prctl(PR_SET_NAME), puis décale toute la zone des chaînes d'arguments vers le bas de la longueur de `argv[0]` afin que `/proc/pid/cmdline` ne montre plus le préchargeur ; le reste est mis à zéro et les pointeurs corrigés. Si prctl échoue, rien n'est décalé.
- Le « retrait du premier argument » est fait en mettant argc-1 dans la case située juste avant argv[1] et en prenant cette case comme nouveau début de pile.

### Débogage
Quatre interrupteurs de compilation, tous désactivés (`DUMP_SEGMENTS`, `DUMP_AUX_INFO`, `DUMP_SYMS`, `DUMP_MAPS` : dump des en-têtes, de l'auxv, des symboles, de /proc/self/maps).

## BRUT : loader/preloader_mac.c (500 lignes, lu en entier ; macOS x86_64 uniquement, gardé par `__APPLE__`)

Même but que le préchargeur Linux mais pour Mach-O : la plage basse est réservée par une section zero-fill `WINE_RESERVE` (de 0x1000 à ~0x200000000), un seul couple dans `preload_info`. Différences notables :
- Pas de chargeur maison : le binaire `wine` est chargé par dlopen (RTLD_NOW) via des pointeurs de fonctions dyld obtenus par `_dyld_func_lookup` (dlopen, dlsym, dladdr, `_dyld_get_image_slide`). Le point d'entrée est calculé à partir de la commande de chargement : LC_MAIN d'abord (l'adresse est un offset depuis l'en-tête Mach-O, et le code appelant doit invoquer `main(argc,argv,env,apple)` puis `exit` du résultat), sinon LC_UNIXTHREAD (RIP + slide, saut direct). Un drapeau `is_unix_thread` renvoyé à l'assembleur de `start` choisit entre les deux chemins.
- La section `__program_vars` (NXArgc, NXArgv, environ, __progname, pointeur d'en-tête) est fournie pour que dyld4 considère libSystem comme initialisé (sinon vmmap se plaint, dlerror renvoie NULL, et Sonoma plante au lancement).
- `fixup_stack` retire argv[0] et décrémente argc, puis place une variable factice `WINEPRELOADERDUMMYVAR=1` en tête de l'environnement décalé (car sur certains OS l'ancien pointeur environ ignore sa première entrée). `set_program_vars` écrit argc/argv/environ dans le binaire chargé ET dans la section locale (cas LC_UNIXTHREAD où environ était nul).
- Le reste (printf, memmove, syscalls Mach avec le préfixe de classe 0x2000000, stubs stack-protector inopérants) reproduit le modèle Linux.
- Pertinence pour ipart : sert surtout d'illustration de ce que doit faire un chargeur Mach-O (LC_MAIN vs LC_UNIXTHREAD, slide, environnement de départ) du point de vue de l'hôte, ce qui est précisément l'inverse de ce qu'ipart doit réaliser en interne pour une app iOS.


## BRUT : loader/wine.inf.in (1359 lignes, lu en entier ; le reste de loader/ : wine.desktop 33 lignes et wine_info.plist.in 30 lignes cataloguées, voir Couverture)

### Rôle
Script INF (format setupapi). Son en-tête indique qu'on l'exécute par `rundll32 setupapi.dll,InstallHinfSection DefaultInstall 128 wine.inf` ; que ce soit `wineboot` qui l'appelle à la création d'un préfixe est une déduction, hors périmètre lu ici. Il décrit, via la section `DefaultInstall` : il peuple le registre, crée les DLL « factices » (fake dlls) dans system32/syswow64, installe quelques fichiers de données, déclare des services. C'est l'état « Windows installé » minimal qu'attendent les applications. Il est paramétré à la compilation (chaîne de version du paquet).

### Structure
- Sections par architecture (`DefaultInstall` + variantes `.ntx86`, `.ntarm`, `.ntamd64`, `.ntarm64`) qui incluent `BaseInstall` (`Needs=`) et ajoutent : clés Wow64 (symlinks `Wow6432Node` vers les vraies clés partagées, clés redirigées CLSID/Interface/MediaFoundation..., chemins Program Files x86/Arm, DLL de traduction `wow64cpu.dll`, `xtajit*.dll`, `wowarmhw.dll`), exécution VC runtime, VersionInfo.
- `BaseInstall` : `RegisterDlls` (liste ordonnée de DLL à enregistrer, certaines avec option 55 = enregistrement via le chemin du dossier d'impression), `WineFakeDlls` (directive propre à Wine, voir plus bas), `UpdateInis` (system.ini/win.ini), `CopyFiles` (ColorFiles, EtcFiles, InfFiles, NlsFiles, SortFiles, WinmdFiles), `AddReg` de ~15 sections thématiques.
- Services : `AddService` pour BITS, EventLog, HTTP, MSIServer, RpcSs, SamSs, scardsvr, Spooler, StiSvc, TermService, PlugPlay, polices, LanmanServer, Schedule, Winmgmt, wuauserv, NDIS, nsiproxy et (en pré-installation) MountMgr. Pilotes noyau (`.sys`, type 1) vs processus (`svchost.exe -k groupe` ou exécutable dédié, type 32/16) ; démarrage 0 (boot) pour MountMgr, 2 (auto) pour NDIS/nsiproxy/EventLog/PlugPlay, 3 (manuel) pour le reste. Les services hébergés dans svchost enregistrent leur `ServiceDll`/`ServiceMain` sous `Parameters` et sont listés dans le groupe `SvcHost`.
- Variante `PreInstall` : crée d'abord `winedevice.exe` et `mountmgr.sys` (fake dlls) et le service MountMgr, avant tout le reste, car le serveur de volumes doit exister pour résoudre les lecteurs.
- `[Strings]` : alias de chemins de registre (CurrentVersion, CurrentVersionNT, Control, FontSubstitutes, MCI).

### Contenu notable du registre
- Classes : associations d'extensions (.chm .cpl .crt .hlp .inf .ini .lnk .msi .msp .pdf .reg .rtf .wri), commandes d'ouverture (notepad, wordpad, regedit, rundll32 setupapi, `winebrowser.exe` pour http/https/ftp/mailto/html/pdf/xml : la couche Wine qui délègue au navigateur de l'hôte), handlers shell.
- Environnement de session : `PATH`, `PATHEXT`, `TEMP`, `windir`, `OS=Windows_NT` ; KnownDLLs (liste des DLL système résolues d'office dans system32 : advapi32, combase, gdi32, imm32, kernel32, ole32, rpcrt4, user32, ws2_32, shell32, …) ; paramètres mémoire (WriteWatch activé, fichiers de pagination).
- VersionInfo : se déclare comme Windows 10 Pro, build 19045, version « 6.3 » héritée, plateforme `WinNT`, `ProductType=WinNT` ; ProductId et DigitalProductId factices.
- Polices : substitutions de noms (Helv, Helvetica, Times, MS Shell Dlg 2, variantes de jeu de caractères Baltic/CE/CYR/Greek/TUR), DPI logique 96 (0x60).
- Débogage : `AeDebug` appelle `winedbg --auto` ; `RelayExclude`/`RelayFromExclude` listent les fonctions bruyantes à exclure de la trace de relais (sections critiques, TLS/FLS, SetLastError, pilotes graphiques).
- Divers : MCI (pilotes et extensions de médias), DirectX/DirectMusic/DirectPlay (fournisseurs de services avec GUID), RPC SecurityService (quels DLL fournissent quels paquets de sécurité), Lsa, Nls\Language 0409, TimeZoneInformation vide, composants Active Setup factices (quatre sous-clés exigées par des applications), thème Aero actif, UAC (`EnableLUA=1`), `ProgramFilesDir`/`CommonFilesDir` via variables de dossier, informations de licence (jeux inclus activés).
- Entrées de répertoire `%nnnnn%` : codes numériques de dossiers INF (10 = Windows, 11 = system32, 12 = drivers, 16422/16426/16427/16428 = Program Files / x86 / Common Files, etc.).

### Directive `WineFakeDlls`
Chaque ligne = répertoire (code), sous-dossier, nom de fichier, éventuellement nom du fichier source (par ex. `.dll16` pour les variantes 16 bits) ou `-` pour « ne pas créer ». Le joker `*` signifie « toutes les DLL builtin restantes du répertoire ». D'après `winebuild --fake-module` (voir spec32.c), un tel fichier est un module PE minimal portant la signature « Wine placeholder DLL » ; le fait que le vrai code soit alors chargé depuis les modules builtin est une déduction (le chargeur de ntdll n'est pas dans ce périmètre), et la mécanique exacte de création de ces fichiers par setupapi n'a pas été lue. Trois jeux : 32 bits seul, 64 bits seul, Wow64 seul. Les DLL Wine Mono (.NET) sont explicitement omises. Ordre d'enregistrement significatif pour msxml*/shdocvw.

### Fichiers copiés
`NlsFiles` (tables de pages de code `c_*.nls`, `locale.nls`, `l_intl.nls`, normalisation `norm*.nls`, tri `sortdefault.nls`) depuis le dossier nls des sources, `WinmdFiles` (métadonnées Windows Runtime), `EtcFiles` (hosts/networks/protocol/services, tirés des ressources de ws2_32), `InfFiles` (INF de périphériques), `ColorFiles` (profil sRGB tiré de mscms). `[WineSourceDirs]` et `[DestinationDirs]` donnent source et destination (par ex. 12,etc ; 11,winmetadata ; 10,globalization\sorting).

### Pertinence pour ipart
Faible directement (pas de registre ni de services Windows côté iOS). Utile en négatif/par analogie : Wine matérialise un « système installé » par un script déclaratif appliqué à la création du préfixe. L'équivalent iOS est le conteneur d'application (Documents/Library/tmp, Info.plist, UserDefaults, Keychain simulé, locale/région, fuseau, polices système présentes), à générer de façon déterministe à la première exécution d'une session persistante.


## BRUT : tools/winebuild/build.h, Makefile.in, main.c, parser.c (376 + 15 + 671 + 1295 lignes, lus en entier)

### Rôle global de winebuild
Programme de construction qui, à partir d'un fichier `.spec` (ou `.def`), de fichiers objet et de ressources, génère : (a) le code assembleur/objet qui fait d'une bibliothèque C un module Windows (tables d'exports, imports, ressources, en-tête PE ou module « builtin » ELF/Mach-O), (b) des bibliothèques d'import, (c) des fichiers `.def`, (d) des « fake modules » PE minimaux. Il est invoqué par le système de build, jamais à l'exécution, mais il fixe le contrat de nommage et d'ABI que le chargeur d'exécution (ntdll) consomme. Modes mutuellement exclusifs : `--dll`, `--exe`, `--def`, `--implib`, `--staticlib`, `--builtin`, `--fixup-ctors`, `--resources`.

### Modèle de données (`build.h`)
- `ORDDEF` = une entrée d'export : type (`variable`, `pascal` 16 bits, `equate` 16 bits, `stub`, `stdcall`, `cdecl`, `varargs`, `extern`), ordinal (-1 = « @ », à attribuer), `hint` (rang dans la table de noms triée), numéro de ligne, drapeaux, `name` (nom public ; nul pour export sans nom), `link_name` (symbole C vers lequel lier, ou « dll.fonction » pour un forward), `export_name` (nom conservé pour un export NONAME), et une union (valeurs de variable, valeur absolue 16 bits, ou description de fonction : nombre et types d'arguments).
- Types d'arguments (jusqu'à 32) : word, s_word, segptr, segstr (16 bits seulement), long, ptr, str, wstr, int64, int128, float, double. Ils servent à calculer la taille des arguments et à générer les relais de débogage.
- Drapeaux d'export : norelay, noname, ret16, ret64, register, private (non importable), ordinal (import par ordinal), thiscall, fastcall, syscall, import (réexport d'un import), forward, ext_link, export32 (export 32 bits dans une spec 16 bits), et un masque de CPU par architecture (i386, arm, x86_64, arm64, arm64ec ; groupes win32/win64).
- `DLLSPEC` : noms de fichier/DLL/identifiant C, fonction d'initialisation, type (Win16/Win32), tailles pile/tas, caractéristiques PE et DLL, sous-système (+ version), application Unicode, liste des entrées, structures d'exports (`exports` pour la cible courante, `native_exports` pour le cas ARM64X), ressources, et un `apiset`.
- `exports` : tableau d'entrées utilisées, tableau de noms (triés), base et limite d'ordinaux, tableau indexé par ordinal.
- `apiset_entry` : nom, hash, longueur de hash, jusqu'à 4 valeurs (nom d'hôte optionnel + cible) ; chaînes mutualisées dans un tampon ; facteur de hachage 31.
- Constantes PE (caractéristiques de fichier et de DLL, sous-systèmes), dont une extension Wine : `PREFER_NATIVE`.

### Options (`main.c`)
Cible (`-b`/`--target`, par défaut déduite du nom du programme), chaînes d'outils (`--as-cmd`, `--cc-cmd`, `--ld-cmd`, `--nm-cmd`, `--strip-cmd`, `-B` préfixe), nom de fichier/DLL (`-F`, `-N`), entrée (`-e`, décoration stdcall retirée), exports (`-E` fichier spec), ressources (`-r`), imports retardés (`-d`), symboles indéfinis forcés (`-u`), `--data-only`, `--fake-module`, `--external-symbols`, `-m16/-m32/-m64` (taille de pointeur forcée), `-municode`, `-marm64x`, `-mcpu/-mfpu/-march`, `-fPIC`, `-fasynchronous-unwind-tables`, `--large-address-aware`, `--nxcompat`, `--disable-dynamicbase`, `--prefer-native`, `--safeseh`, `--without-dlltool`, `--save-temps`, `-v`, `-w`, `-k` (supprimer les décorations @n dans les .def). Beaucoup d'options de compilateur sont ignorées pour compatibilité de ligne de commande.

### Flux de `main` (mode DLL/EXE)
1. Création d'un `DLLSPEC` principal, handlers de signaux (nettoyage à la sortie : supprime le fichier de sortie partiel et les fichiers temporaires sauf `--save-temps`).
2. Après analyse des options, complète l'extension (.exe ou .dll), déduit les noms interne et identifiant C.
3. Selon la taille de pointeur : 32 bits → caractéristique « machine 32 bits » ; 64 bits → « large address aware » et, avec ASLR, entropie élevée.
4. Charge les ressources (`.res` 16 ou 32 bits ; en 32 bits, tout argument reconnu comme `.res` est absorbé, les autres restent des fichiers objet).
5. Analyse la spec (ou def). Si absent, choisit le point d'entrée par défaut : `__wine_spec_dll_entry` (DllMain) pour une DLL, `DriverEntry` pour natif, `__wine_spec_exe_entry`/`__wine_spec_exe_wentry` pour un exécutable (qui appelle main/wmain puis WinMain/wWinMain ; les symboles utilisateur sont ajoutés comme références indéfinies pour forcer leur résolution), ou l'entrée 16 bits.
6. Si `--fake-module` : écrit un module PE factice, fin. Si `--data-only` : écrit une DLL sans code (uniquement des forwards et des apisets). Sinon, pour une cible non PE (ELF/Mach-O), lit les symboles indéfinis des objets (`read_undef_symbols`) et résout les imports (`resolve_imports`), puis écrit le fichier assembleur du module (`output_spec32_file` ou 16 bits).
7. Les cibles non PE ne sont acceptées que pour i386 et x86_64 (« Non-PE builds are not supported on this platform » sinon) : preuve que ce chemin est celui des DLL builtin chargées via le mécanisme natif de l'hôte.

### Analyse des .spec (`parser.c`)
- Lexique : commentaires `#` ou `;`, séparateurs `(` `)`, continuation de ligne par barre oblique inversée, tampon de 512 caractères par ligne. Les fichiers `.def` utilisent `;` et les séparateurs `,` `=`.
- Grammaire d'une ligne : `ordinal type [-drapeaux] nom [(arguments)] [nom_interne_ou_forward]`. L'ordinal est un entier ou `@` (attribué automatiquement) ; la ligne spéciale `apiset nom = valeurs...` n'est valide qu'en mode data-only.
- Drapeaux `-arch=cpu1,cpu2` (avec `!cpu` pour exclure, `win32`/`win64` pour des groupes ; x86_64 implique arm64ec), `-syscall=N` (N < 0x4000), `-private`, `-norelay`, `-noname`, `-ordinal`, `-ret64`, `-thiscall`, `-fastcall`, `-import`, `-register`/`-ret16` (16 bits uniquement).
- Règles de validité : thiscall/fastcall exigent la convention stdcall ; thiscall exige i386 et un premier argument pointeur ; fastcall est ignoré hors i386 et désactive le relais si les deux premiers arguments ne sont pas de taille entière/pointeur ; syscall interdit int64/int128/float/double ; `varargs` désactive le relais ; un nom contenant un point est un forward (« dll.symbole ») ; un nom d'export interdit certains caractères ; les exports de nom connu (DllMain, DllGetClassObject, DllRegisterServer, etc.) déclenchent un avertissement s'ils ne sont pas privés ; exports sans nom ou par ordinal exigent un ordinal explicite ; ordinal 0 invalide, plafond 65535.
- `assign_names` : construit la liste des noms, détecte les doublons (en tenant compte du drapeau export32), trie lexicographiquement et assigne le `hint` = rang trié (c'est ce que le chargeur utilise pour la recherche binaire). `assign_ordinals` : calcule base et limite, place les ordinaux explicites (erreur si doublon), puis attribue séquentiellement les autres en sautant les occupés. `assign_exports` filtre par CPU avant les deux étapes ; en mode ARM64X, une seconde table `native_exports` est construite pour l'architecture native.
- Apisets : nom doit commencer par `api-` ou `ext-` (test écrit avec une logique inhabituelle, voir Questions ouvertes), hash calculé sur la partie avant le dernier « - » avec le facteur 31, rejet des doublons de nom et de hash, au plus 3 valeurs effectives (quatrième case réservée), valeur au format « hôte:cible » ou cible seule.
- Parse `.def` : LIBRARY/NAME, STACKSIZE/HEAPSIZE (convertis en Kio), EXPORTS avec `nom[@n] [= interne] [@ordinal] [NONAME] [PRIVATE] [DATA]` ; la décoration stdcall `@n` donne le nombre d'arguments (n / taille de pointeur, tous typés `long`) ; absence de décoration → cdecl.
- `add_16bit_exports` : fabrique l'équivalent 32 bits d'un module 16 bits (exports `__wine_spec_dos_header` et éventuellement `__wine_spec_main_module`, plus les exports marqués export32 de la spec 16 bits).


## BRUT : tools/winebuild/import.c (1659 lignes, lu en entier)

### Rôle
Décider quelles DLL et quelles fonctions un module importe, puis produire les tables d'import (immédiates et retardées), les thunks, les stubs d'entrées non implémentées, et fabriquer les bibliothèques d'import (style Unix pour les builtin, style Windows pour les cibles PE).

### Détection des imports par symboles indéfinis (cibles non PE)
- Convention de nommage : une bibliothèque d'import Unix expose, pour chaque fonction publique d'une DLL, un symbole portant le préfixe `__wine$func$` ou `__wine$ord$` (import par ordinal), suivi du nom de DLL encodé, d'un `$`, de l'ordinal, d'un `$` et du nom. Le nom de DLL est « encodé » en ne gardant que lettres, chiffres, `_` et `.` ; les autres octets deviennent `$xHH` ; l'extension `.dll` est retirée (puis rajoutée au décodage si aucun point).
- `read_undef_symbols` : assemble un fichier objet « de référence » qui force la présence de tous les symboles d'export non-stub, non-forward de la spec et d'une liste de symboles « extra » (point d'entrée, DllMain en 16 bits, `__wine_spec_unimplemented_stub` si la spec a des stubs, `__delayLoadHelper2` si imports retardés). Il combine les objets de l'utilisateur avec `ld -r` en un seul `.o` puis lance `nm -u` et lit les symboles indéfinis. Ceux qui portent les préfixes `__wine$func$`/`$ord$` deviennent des imports (DLL + fonction ou ordinal), les autres restent dans une liste `undef_symbols`. Les fonctions de la bibliothèque C standard que ntdll exporte aussi (liste fixe d'environ 85 noms : mem*, str*, wcs*, is*, math de base, qsort, sprintf, etc.) sont ignorées, sauf cible msvcrt, parce qu'elles se résolvent par la libc de l'hôte.
- `resolve_imports` : (1) avertit des forwards `dll.fonction` introuvables dans les DLL importées ; (2) pour chaque DLL importée (immédiate puis retardée), cherche dans ses exports (tableau trié, recherche binaire) chaque symbole indéfini restant ; un export privé est sauté, un export qui n'est ni stdcall ni cdecl donne un avertissement (donnée non importable), sinon la fonction est ajoutée à la liste d'imports de cette DLL avec son nom, nom d'export, ordinal et hint, et retirée des indéfinis ; une DLL sans import utile est retirée (avertissement, sauf si un forward l'utilise) ; (3) trie les indéfinis restants ; (4) `check_undefined_exports` : tout export dont le symbole de liaison est encore indéfini est une erreur (« function not defined »), sauf avec `--external-symbols`, où il est marqué lien externe et exposé par un thunk dédié ; pour une donnée non fonction c'est toujours une erreur.
- Les imports retardés se déclarent par `-d DLL` ; si la DLL a déjà été vue en immédiat elle est déplacée dans la liste retardée.

### Sortie de la table d'import immédiate (non PE)
Descripteurs (OriginalFirstThunk, TimeDateStamp, ForwarderChain, Name, FirstThunk) par DLL, terminés par un descripteur nul. Deux copies des tableaux de pointeurs : la table de noms (pointeurs vers des entrées hint+nom, ou ordinal) et la table d'adresses (IAT), cette dernière portant des étiquettes `__imp_nom`. Les entrées hint/nom (hint sur 16 bits, chaîne) suivent, puis les noms des DLL. Les RVA sont émises via `output_rva` (mécanisme dépendant de la cible).
- Thunks d'import : une fonction globale par import qui saute indirectement à travers l'IAT (i386 : saut mémoire direct, ou sous PIC appel d'un « get-pc thunk » + saut relatif ; x86-64 : saut relatif RIP). Le thunk i386 `__wine_spec_get_pc_thunk_eax` est émis à la demande.
- Imports retardés : descripteurs IMAGE_DELAYLOAD (8 DWORD) avec tables IAT, INT, modules (poignées), noms ; chaque fonction a une entrée IAT initiale pointant vers un petit « trampolin » qui charge l'adresse de son slot IAT dans un registre et saute vers un chargeur par DLL. Ce chargeur sauvegarde les registres d'arguments (i386 : ecx, edx, eax ; x86-64 : rdx, rcx, r8-r11 et xmm0-3 dans un cadre de 0x98 octets), appelle `__delayLoadHelper2(descripteur, slot)`, restaure, et saute à l'adresse renvoyée (la vraie fonction, désormais résolue). Les thunks publics passent ensuite par l'IAT retardée.
- Liens externes : tableau de pointeurs vers symboles externes dédupliqués et triés + thunks `__wine_spec_ext_link_*`.

### Stubs (`output_stubs`)
Pour chaque entrée de type stub (hors syscalls), une fonction qui appelle `__wine_spec_unimplemented_stub(nom_fichier, nom_ou_ordinal)` : i386 (avec 9 NOP de remplissage « pour contenter SafeDisc », cadre de 12 octets, version PIC ou non), x86-64/ARM64EC (cadre 0x28 + directives SEH/CFI), ARM et ARM64 (branchement direct, directives SEH). Chaînes : nom de fichier de la DLL puis noms des stubs dans la section des chaînes.

### Bibliothèques d'import
- Unix (`build_unix_import_lib`) : pour chaque export public non C++ (noms avec `?` ou `@` exclus) de type cdecl/stdcall/varargs, génère un objet contenant la fonction (symbole global du nom d'export) qui n'est qu'un mot pointeur vers le symbole `__wine$func$DLL$ordinal$nom` ; c'est ce symbole que `nm -u` retrouvera chez le consommateur. Avertit si la bibliothèque n'exporte rien ; crée un objet vide pour éviter une archive vide ; archive via `ar`.
- Style Windows sans dlltool (`build_windows_import_lib`) : fabrique à la main les sections `.idata$2/4/5/6/7` (et `.didat` pour le retardé) en trois groupes d'objets nommés `_head`, `_syms`, `_tail` pour que l'éditeur de liens les ordonne correctement ; chaque export crée un thunk `jmp *__imp_nom` (par architecture, y compris ARM/ARM64), l'entrée IAT, et l'entrée hint/nom ; variante retardée avec `__wine_delay_load_*` et appel à `__delayLoadHelper2` (non géré pour ARM64EC : assertion). Avec dlltool (`build_dlltool_import_lib`, défaut) : génère un `.def` temporaire (et un `.def` natif en ARM64X) puis appelle `dlltool` avec la bonne machine ; suffixe `.delay.a` → bibliothèque retardée.
- `output_static_lib` : `ar rc` + `ranlib`, ou `lib.exe`-compatible (llvm) pour les cibles PE LLVM.

### Points d'attention
Le nom d'une DLL importée est comparé sans tenir compte de la casse ; le fichier `.o` combiné sert de source de vérité (donc winebuild dépend d'outils externes : as, ld, nm, ar, ranlib, dlltool).


## BRUT : tools/winebuild/spec32.c (1722 lignes, lu en entier)

### Rôle
Générer le « module Win32 » d'une DLL ou d'un exécutable : en-tête PE, tables d'exports, relais de débogage, configuration de chargement, sections CRT, ressources ; ou fabriquer directement des fichiers PE (modules factices et modules data-only) ; ou produire des `.def` ; ou marquer des fichiers comme builtin / corriger les constructeurs ELF.

### Deux familles de sortie
1. **Cibles non PE (ELF/Mach-O, DLL « builtin »)** : `output_spec32_file` émet un fichier assembleur dans cet ordre : en-tête de fichier, `output_module`, stubs, exports, imports, thunk get-pc si besoin, load_config, sections CRT, ressources, note de pile GNU. `output_module` réserve 64 Kio + 1 page (`__wine_spec_pe_header`) dans une section exécutable dédiée (dépend de la plate-forme : `.init` avec saut par-dessus sous Linux, section texte sous Apple et Solaris), puis écrit à la main un en-tête NT dans la section de données : signature PE, machine (i386, AMD64 y compris pour ARM64EC, ARMNT, ARM64), nombre de sections nul, horodatage = hachage FNV-1 du nom de fichier, taille de l'en-tête optionnel, caractéristiques, magie PE32/PE32+, version de l'éditeur de liens factice, point d'entrée = symbole de la fonction d'init (sur 64 bits le champ s'étend en écrasant BaseOfCode), ImageBase = adresse de l'en-tête réservé, alignements 0x1000, versions de sous-système, SizeOfImage = symbole `_end`, sous-système, caractéristiques de DLL, réserves pile/tas (1 Mio par défaut, validation d'une page), et 16 répertoires de données (export, import, ressources, import retardé renseignés selon présence ; chaque entrée = RVA + taille via étiquettes `_end`). Le fichier objet final n'est donc pas un PE mais un binaire natif contenant, à l'intérieur de ses sections, un en-tête PE « virtuel » ; `make_builtin_files` y écrit ensuite la signature.
2. **Cibles PE (cross-compilation mingw/llvm)** : l'éditeur de liens fabrique l'en-tête ; winebuild ne génère que les exports, relais, load_config et ressources (`output_module` ne fait rien ; imports ignorés).

### Exports
- Table d'adresses couvrant ordinaux base..limite (zéro pour trou), pointeurs soit vers le symbole de liaison, soit vers une chaîne de forward (« DLL.fonction »), soit vers un thunk `__wine_spec_imp_*` pour les exports marqués import (réexport d'un import, avec prologue « hotpatch » de 6 ou 8 octets), soit vers un thunk de lien externe. Tables de pointeurs de noms et d'ordinaux (16 bits, indexés depuis la base), ordinaux complétés à un nombre pair, noms triés (le `hint` des importeurs est l'index dans cette liste). Le nom de fichier de la DLL est la première chaîne.
- Un marqueur magique `0xdeb90002` précède un pointeur vers le descripteur de relais quand des relais existent.
- ARM64EC : les exports passent par des directives `-export:` du linker dans une section `.drectve` (le linker génère les thunks x86-64 et métadonnées), jamais par une table écrite à la main.

### Relais de débogage (« relay debugging »)
Chaque export de type stdcall/cdecl (non norelay, non forward, non stub sans arguments) peut avoir un point d'entrée de relais : un petit thunk par ordinal qui empile un identifiant `(offset de chaîne d'arguments << 16) | index d'export` et le descripteur, puis appelle une fonction de relais installée à l'exécution dans le descripteur (champ « relay func » initialement nul). Le descripteur contient : magie, fonction de relais, donnée privée, début des thunks, table d'offsets par export, chaîne de types d'arguments. La chaîne de types encode chaque argument en un caractère (s = chaîne ANSI, w = chaîne large, f = float, d = double, i = entier/pointeur, j/k = int64/int128 sur 32 bits, t = registre thiscall/fastcall ; suffixe I ou J pour le type de retour) ; les chaînes sont dédupliquées par recouvrement et triées par nombre d'arguments décroissant. Les thunks existent pour i386 (avec prologue hotpatch, injection des registres ecx/edx pour thiscall/fastcall, `ret n` pour stdcall), ARM, ARM64 et x86-64/ARM64EC (sauvegarde des 4 registres d'arguments en zone d'ombre, en choisissant xmm pour les flottants). C'est la raison pour laquelle Wine peut tracer tous les appels d'API (`WINEDEBUG=+relay`).

### `load_config` et CRT
Structure IMAGE_LOAD_CONFIG remplie de zéros (taille 0xc0 ou 0x140), sauf le pointeur de relais et, en ARM64EC, les métadonnées CHPE (table de code hybride, redirections, fonctions de dispatch `__os_arm64x_*`, pointeurs de garde). `output_crt_sections` émet les symboles de début/fin des sections `.CRT$XIA/XIZ`, `XCA/XCZ`, `XTA/XTZ` (initialiseurs C/C++/terminateurs), triées par nom par l'éditeur de liens.

### Fabrication directe de fichiers PE (`output_pe_file` et appelants)
Mini-assembleur d'image : tampon de sortie, table de sections (jusqu'à 8), répertoires, alignements de section/fichier. Écrit : en-tête DOS minimal, **32 octets de signature**, puis NT headers, 16 répertoires, tables de sections, données alignées. Les signatures : « Wine builtin DLL » (module data-only, ou fichier marqué par `--builtin`) et « Wine placeholder DLL » (module factice). ImageBase 0x10000000 en 32 bits, 0x180000000 en 64 bits. Sections possibles : `.text` (code fictif), `.rdata`, `.edata` (exports), `.apiset`, `.rsrc`, `.reloc` (vide, nécessaire dès qu'il y a du code).
- **Module factice** (`--fake-module`) : une DLL factice contient 5 octets de code (retour 0 en nettoyant 12 octets de pile, soit un DllMain trivial) ou, pour un exe, 8 octets (retour 1) ; ses exports sont ceux d'une spec, avec noms seulement ; pour les modules 16 bits il expose aussi `__wine_spec_dos_header` et `__wine_spec_main_module`. Sert à peupler system32 de « fichiers placeholders » (voir wine.inf.in) : le chargeur de ntdll les reconnaît par signature et sait alors qu'il doit charger le builtin.
- **Module data-only** (`--data-only`) : uniquement exports (forwards seulement) et section `.apiset`. Utilisé pour les DLL « api-ms-win-*.dll » qui ne sont que des redirections.
- **Section apiset** : format version 6 : en-tête (version, taille, drapeaux, nombre, offsets d'entrées et de hachage, facteur 31), entrées de noms (drapeaux, offset/longueur du nom en UTF-16, longueur hachée, offset/nombre de valeurs), valeurs (drapeaux, nom d'hôte optionnel, cible), chaînes UTF-16, puis table de hachage triée (hash, index). Les chaînes d'origine ASCII sont doublées en 16 bits à l'écriture.

### Sorties diverses
- `.def` : `LIBRARY nom`, `EXPORTS`, une ligne par export avec nom, décoration stdcall `@octets` sur i386 (sauf `-k`), `=interne` ou forward si différent, `@ordinal`, `NONAME`, `DATA`, `PRIVATE` ; les stubs sont marqués PRIVATE et exclus des bibliothèques d'import ; fastcall préfixé `@` pour PE. Pour un module 16 bits, convertit d'abord vers la spec 32 bits correspondante.
- `make_builtin_files` : après éventuel `strip`, ouvre chaque fichier en lecture/écriture, vérifie « MZ » et que l'espace avant le PE suffit, écrit la signature de 32 octets juste après l'en-tête DOS ; avec `--prefer-native`, positionne le bit correspondant dans DllCharacteristics (offset 0x5e dans l'en-tête optionnel).
- `fixup_constructors` : pour tout ELF 32/64 bits, parcourt la section dynamique et **renomme les tags DT_INIT, DT_INIT_ARRAY, DT_INIT_ARRAYSZ vers des valeurs privées (0x60009994 à 0x60009996)**, de sorte que le chargeur dynamique de l'hôte (ld.so/dlopen) n'exécute pas les constructeurs ELF d'une DLL builtin ; l'intention évidente est que ce soit le chargeur de ntdll qui les appelle lui-même au bon moment (déduction : ce code n'est pas dans le périmètre lu ici, à vérifier dans le lot ntdll).


## BRUT : tools/winebuild/utils.c (996 lignes, lu en entier)

### Services généraux
- Diagnostic : `fatal_error`, `error` (compte les erreurs, le programme sort en échec en fin de traitement), `warning` (silencieux sauf `-w`) ; tous préfixent par fichier:ligne quand un fichier d'entrée est ouvert.
- Recherche d'outils : `find_binary` parcourt les répertoires `-B` puis `PATH` en essayant `préfixe-cible-outil` ; `find_tool` essaie les noms alternatifs, puis un compilateur clang (`-print-prog-name=llvm-outil`), puis `llvm-outil`. `get_as_command` : choisit entre `cc` fourni, `as` de la cible (ARM64EC se rabat sur la cible x86_64 équivalente), ou clang en assembleur (`-xassembler -c`) en ajoutant -m32/-m64, -mcpu/-mfpu/-march, -B ; `get_ld_command` ajoute l'émulation correcte selon plate-forme et taille de pointeur (elf_i386, elf_x86_64, variantes FreeBSD, i386pe/i386pep, `-arch` pour Apple) ; `get_nm_command` refuse une commande nm à plusieurs arguments. `spawn` trace (-v), exécute et sort avec une erreur explicite en cas d'échec.
- Tampons : lecture mémoire d'un fichier d'entrée avec `get_byte/get_word/get_dword` (avec inversion d'octets optionnelle, détection de troncature) ; écriture mémoire (`put_*` définis ailleurs). `put_pword` écrit un mot de la taille d'un pointeur.
- Fichier de sortie : si le nom se termine par `.o`, winebuild écrit d'abord un `.s` temporaire puis l'assemble à la fermeture ; sinon écrit directement (ou sur stdout). L'en-tête standard indique « généré automatiquement » et « librement copiable » ; en mode safe-SEH il déclare le symbole de fonctionnalité `@feat.00`.
- `alloc_dll_spec` : valeurs par défaut d'une spec : Win32, exécutable image, sous-système console, version de sous-système 4.0, NX-compat + ASLR, base des exports = max.

### Nommage ABI et assembleur
- `make_c_identifier` : remplace tout non alphanumérique par `_` (tronque à 255). `remove_stdcall_decoration` : n'agit que sur i386 (suffixe `@n` numérique).
- `get_abi_name` : seul i386 décore. PE : stdcall → `nom@octets` (sauf thiscall : pas de décoration ; fastcall : `@nom@octets` ; `-k` supprime), pascal+register ajoute la taille du contexte ; non PE : préfixes `__thiscall_` / `__fastcall_`. `get_link_name` : les stubs non-syscall utilisent un nom interne `__wine_stub_<nom|ordinal>` (nom nettoyé si non identifiant C).
- `get_args_size` : taille des arguments sur la pile : int64/double 8 octets (alignés sur 8 en ARM), int128 16 (pointeur sur x86-64), le reste 1 mot de pointeur.
- Préfixe de symbole (`asm_name`) : underscore sur Windows i386 et Apple, rien sinon ; les étiquettes locales `.L` ne sont jamais préfixées. En-têtes de fonction par plate-forme : `.type/.globl/.hidden` (ELF), `.private_extern` (Apple), `.def ... .scl 2 .type 32` (PE) ; `.size` seulement sur ELF.
- Directives conditionnelles : `.cfi_*` seulement si les tables de déroulement sont demandées ; `.seh_*` seulement pour PE ; `.rva` natif pour PE, sinon `.long x - .L__wine_spec_rva_base` (RVA simulée par rapport à l'en-tête virtuel).
- `output_thunk_rva` : une entrée de table de thunks est soit une RVA (import par nom) soit une valeur d'ordinal avec bit de poids fort (0x8000xxxx en 32 bits, 0x80000000 0000xxxx en 64 bits).
- Alignement de section : 0x10000 pour ARM64/ARM64EC, 0x1000 sinon. Mots-clés de sections (export, rodata, rsrc, chaînes) selon plate-forme ; note GNU-stack non exécutable sur ELF.

## BRUT : tools/winebuild/relay.c (597 lignes, lu en entier)

Ne concerne que les thunks Win16↔Win32 pour i386 (pile 16 bits, sélecteurs, CONTEXT86). Trois routines générées : « call from 16 » (standard, avec contexte de registres, et variante C16ThkSL), « call to 16 » (standard et avec registres) et le stub de retour 16 bits. Principe : changer de pile (pile 32 bits mémorisée dans le TEB), reconstruire un cadre `STACK16FRAME` (registres segment et généraux), appeler une routine de conversion d'arguments qui appelle l'entrée 32 bits, puis revenir et convertir la valeur de retour au format DX:AX. Utilise des décalages TEB/PEB codés en dur (pile à 0x10c, gs à 0x1d8, LDT à 0x220). **Aucune pertinence pour ipart** (pas de segmentation x86 ni de code 16 bits) ; seule leçon : un pont entre deux « mondes d'exécution » (ici 16/32 bits) a besoin d'un changement de pile, d'un cadre de sauvegarde explicite et d'une conversion de convention d'appel, ce que ipart devra faire entre le code ARM64 émulé et les fonctions hôte réimplémentées.


## BRUT : tools/winebuild/res32.c (640 lignes, lu en entier)

### Rôle
Lire des fichiers `.res` Win32 (sortie de `wrc` ou d'un compilateur de ressources Windows), construire l'arbre de ressources PE, et l'émettre soit en assembleur (inclusion binaire du contenu), soit en binaire pour les modules fabriqués directement, soit regrouper plusieurs `.res` en un seul objet.

### Format d'entrée
- Un `.res` commence par une entrée « vide » de 32 octets (taille de données 0, taille d'en-tête 0x20, type et nom = identifiant 0, tout le reste à zéro) : `check_header` la vérifie (c'est aussi le test qui décide si un fichier passé sur la ligne de commande est une ressource ; sinon il reste dans la liste des objets). Si la taille d'en-tête se lit 0x20000000, le fichier est en ordre d'octets inversé et la lecture inverse ensuite tous les mots.
- Chaque ressource : taille des données, taille d'en-tête (alignée sur 4, au moins 32), type puis nom (soit chaîne UTF-16 terminée par zéro, soit marqueur 0xffff + identifiant 16 bits), alignement 4, version de données, options mémoire, langue, version, caractéristiques, puis données alignées sur 4. winebuild retient un pointeur direct dans le tampon du fichier (pas de copie) et l'offset d'entrée, pour pouvoir plus tard faire une inclusion binaire du fichier d'origine.

### Arbre à trois niveaux (type, nom, langue)
`build_resource_tree` trie (type, nom, langue, version) avec la règle PE « les noms textuels avant les identifiants numériques », supprime les doublons de version différente (garde la dernière ; deux ressources identiques jusqu'à la version = erreur « duplicate resource »), crée les nœuds type → noms → langues et calcule les offsets : répertoire des types, puis répertoires de noms et de langues, puis entrées de données (4 DWORD), puis chaînes. Offsets de chaîne marqués avec le bit de poids fort ; identifiants stockés tels quels.
- Sortie assembleur : sections `.rsrc` (ou données selon plate-forme), répertoires avec `.long`, entrées de données avec RVA vers `.L__wine_spec_res_N`, chaînes en UTF-16 (longueur puis caractères, avec commentaire lisible), puis un `.incbin` par ressource du fichier d'origine à l'offset retenu. Sur cible non PE, un symbole de fin `.L__wine_spec_resources_end` est ajouté.
- Sortie binaire (`output_bin_resources`) : même structure mais les RVA de données sont calculées à partir d'une RVA de départ fournie par l'appelant (utilisé par `output_pe_file`).
- Mode `--resources` (`output_res_o_file`) : réécrit toutes les ressources dans un seul `.res` normalisé (avec en-tête vide initial) ; si la sortie finit par `.res` l'écrit tel quel, sinon appelle `windres` (avec `-F pe-i386` ou `pe-x86-64`) pour produire l'objet. Sert aux builds PE, parce que l'éditeur de liens PE n'accepte qu'un seul fichier de ressources.

## BRUT : tools/winebuild/spec16.c et res16.c (949 + 288 lignes, lus en entier ; Win16 uniquement)

- `spec16.c` : génère pour un module 16 bits (NE) à la fois un faux en-tête DOS (avec la signature « placeholder »), un en-tête NE complet (table de segments : 1 segment de code 32 bits marqué, 1 de données ; table de ressources ; table de noms résidents en majuscules ; table d'entrées groupée en « bundles » de 255 max par sélecteur : code = 1, données = 2, constante = 0xfe), un segment de code contenant, pour chaque export, un petit appelant qui pousse BP et l'adresse 32 bits cible puis appelle un stub commun « callfrom16 » par signature de types (le stub fait un `lcall` vers le cœur de `relay.c`, convertit le retour en DX:AX ou AX selon `-ret16`, puis `lretw n` pour nettoyer les arguments pascal), un segment de données (variables), les ressources 16 bits, et enfin des fonctions de conversion d'arguments en code 32 bits (`__wine_spec_call16_*`) qui lisent les arguments sur la pile 16 bits, convertissent chaque pointeur segmenté en pointeur linéaire via la copie de la LDT (`sélecteur >> 3`, table de bases) et appellent la fonction 32 bits. Les types d'arguments sont encodés sur 3 bits chacun dans deux mots (20 arguments au plus) pour le débogage de relais. `output_fake_module16` fabrique l'équivalent binaire minimal (2 octets de code, 16 octets de données) pour les modules « placeholder ».
- `res16.c` : charge un `.res` 16 bits (type et nom = octet 0xff + id ou chaîne ASCII préfixée), trie par type puis nom, construit la table NE de ressources (2 niveaux, entrées de 12 octets) et l'émet en assembleur ou en binaire.
- **Aucune pertinence directe pour ipart.** Seul enseignement : une DLL « builtin » peut avoir deux faces (module 16 bits + wrapper 32 bits) pour garder l'ordre de chargement ; et la conversion d'arguments par table de signatures (une fonction de conversion par signature, partagée entre les exports de même signature) est un schéma efficace pour générer des ponts d'appel.

## BRUT : tools/winebuild/winebuild.man.in (584 lignes, lu en entier)

Page de manuel : reprend les modes et options déjà notés, plus la **spécification de la syntaxe .spec** qui fait office de documentation officielle du format : ordinal ou `@`, types `stdcall`/`pascal`/`cdecl`/`varargs`/`variable`/`extern`/`stub`/`equate`, drapeaux (`-norelay`, `-noname`, `-ret16`, `-ret64`, `-register`, `-private`, `-ordinal`, `-thiscall`, `-fastcall`, `-syscall[=n]`, `-import`, `-arch=[!]cpu`), types d'arguments (`word`, `s_word`, `long`, `int64`, `int128`, `float`, `double`, `ptr`, `str`, `wstr`, `segptr`, `segstr`), forwards « dll.fonction », et « apiset ». Points à retenir : un export `stub` « termine l'exécution avec un message d'erreur » s'il est appelé ; `-syscall` : « un thunk de système d'appel sera généré et la fonction réelle sera appelée par `__wine_syscall_dispatcher` de ntdll », numérotation séquentielle depuis 0 par défaut ; `-private` interdit l'import mais pas GetProcAddress ; `-import` est préféré au forward quand l'application s'attend à trouver l'implémentation dans la DLL ; `--prefer-native` sert aux DLL « surtout non implémentées ». Section BUGS : on ne peut pas encore importer une DLL au format PE natif, seulement des DLL Wine.


## BRUT : tests de conformité user32/tests et win32u/tests (lecture partielle, voir Couverture)

### Ce qui a été lu
- `win32u/tests/Makefile.in` (5 lignes) : la DLL de test est « win32u.dll » et elle importe imm32, user32, gdi32, dwmapi, setupapi, opengl32, d3d9/10/11/12, dxgi et win32u ; deux sources seulement : `d3dkmt.c` et `win32u.c`.
- `win32u/tests/win32u.c` : **lignes 20 à 1260 lues** (sur 3131). Contenu de cette tranche : utilitaires (`run_in_process` : relance le même exécutable de test avec un argument pour tester un comportement inter-processus ; `flush_events` : boucle de pompage de messages bornée à ~200 ms), puis les tests `NtUserEnumDisplayDevices` (valeurs de retour pour index invalide, structure de taille 0, pointeur nul), `NtUserCloseWindowStation` (handle nul → ERROR_INVALID_HANDLE), propriétés de fenêtre (`NtUserSetProp/GetProp/RemoveProp/BuildPropList`, avec atomes globaux et vérification que le tampon fourni reste intact en cas d'erreur de paramètres), `test_class` (atomes pré-enregistrés : 0xc001-0xc016 pour des noms de formats OLE/DDE dans la table « user », 0xc017-0xc01c pour les classes prédéfinies Button, Edit, Static, ListBox, ScrollBar, ComboBox ; une table d'atomes globaux 0xc001-0xc017 pour DDE ; troncature de `NtUserGetAtomName`/`NtUserGetClassName` quand le tampon est trop court — valeur de retour = nombre de caractères réellement copiés, ERROR_INSUFFICIENT_BUFFER quand il n'y a pas de place pour même un caractère ; nom de classe « réel » vs « sous-classé » via un booléen ; classes nommées « #1 » équivalentes à l'atome entier 1 ; une fenêtre créée avec un atome non classe échoue avec ERROR_CANNOT_FIND_WND_CLASS), `NtUserAlterWindowStyle` (modification de bits de style sans envoyer de message à la procédure de fenêtre), `NtUserCreateInputContext/QueryInputContext/UpdateInputContext/DestroyInputContext` (contexte IME : attribut 0 = pid, 1 = tid, etc.), `NtUserBuildHimcList` (liste des contextes IME d'un thread / de tous), `NtUserBuildHwndList` (énumération de fenêtres avec filtres : bureau, parent, enfants inclus ou non, thread ; la liste est toujours terminée par la valeur sentinelle HWND_BOTTOM ; taille insuffisante → STATUS_BUFFER_TOO_SMALL mais la taille requise est renvoyée et le tampon n'est pas touché ; les fenêtres « message-only » sont dans un arbre séparé ; l'ordre est parent, enfant, petit-enfant, puis frère suivant), `NtUserBuildNameList` (noms de window stations/bureaux, format = compteur + chaînes consécutives + terminateur supplémentaire ; même convention de tampon trop petit), début de `NtUserQueryWindow` (indices : processus, thread, fenêtre active, etc.).
- Le marqueur `todo_wine` dans ces tests signale des comportements Windows que Wine ne reproduit pas encore (par ex. création paresseuse du contexte IME par défaut, certaines erreurs d'atomes).
- `user32/tests/msg.c` (21 999 lignes) : **seulement le dispositif de test** : types et mécanisme d'enregistrement de séquences de messages (lignes ~140-200, ~2370-2400, ~2479-2530, ~2905-3010, repérés par recherche ciblée), le reste n'est pas lu.

### Le dispositif « séquences de messages » (msg.c)
Chaque test déclare une **séquence attendue** : une liste de `struct message` (code, drapeaux, wParam, lParam, masques de comparaison wParam/lParam) terminée par un zéro. Pendant l'exécution, des procédures de fenêtre (et des hooks CBT, hooks d'événements WinEvent, hooks clavier) **enregistrent** chaque message reçu dans une séquence globale protégée par une section critique, avec la fenêtre, les drapeaux, la ligne source et un texte de trace. `ok_sequence(attendu, contexte, todo)` compare les deux listes message par message. Drapeaux : `sent` / `posted` (le message doit arriver par envoi synchrone ou par file), `parent` (reçu dans la fenêtre parente plutôt que l'enfant), `wparam` / `lparam` (comparer ces champs), `defwinproc` (doit avoir été émis depuis la procédure par défaut), `beginpaint` (émis pendant BeginPaint), `optional` (peut manquer selon la version de Windows), `hook` / `winevent_hook` / `kbd_hook` (provenance), `msg_todo` (divergence connue), `wine_only` (spécifique à Wine). Exemple de séquence : création d'une fenêtre « overlapped » = HCBT_CREATEWND (hook), WM_GETMINMAXINFO, WM_NCCREATE, WM_NCCALCSIZE, deux messages internes facultatifs, WM_CREATE, EVENT_OBJECT_CREATE. En cas d'échec, la séquence réelle est affichée entière (dump) pour comparaison. Le résultat est que l'**ordre exact et la provenance** des messages deviennent des assertions testables, indépendamment de l'implémentation.

### Catalogue des autres fichiers (non lus ; rôles d'après leurs noms de fonctions de test obtenus par recherche, jamais par lecture)
Voir tableau de Couverture.


## Couverture

Sources : clone superficiel de `wine-mirror/wine` (dépôt GitHub), dossiers `loader/`, `tools/winebuild/`, `dlls/user32/tests/`, `dlls/win32u/tests/`. Aucun fichier d'origine Apple ; `wine_info.plist.in` est un modèle Wine qui ne fait que citer l'URL du DTD de plist. « Lu en entier » = lu ligne à ligne, hors bloc de licence des ~20 premières lignes.

| Chemin | Lignes | Statut |
|---|---|---|
| loader/main.c, main.h, Makefile.in | 240 | lu en entier |
| loader/preloader.c | 1523 | lu en entier |
| loader/preloader_mac.c | 500 | lu en entier |
| loader/wine.inf.in | 1359 | lu en entier |
| loader/wine.desktop, wine_info.plist.in | 63 | lu en entier |
| tools/winebuild/build.h, Makefile.in | 391 | lu en entier |
| tools/winebuild/main.c | 671 | lu en entier |
| tools/winebuild/parser.c | 1295 | lu en entier |
| tools/winebuild/import.c | 1659 | lu en entier |
| tools/winebuild/spec32.c | 1722 | lu en entier |
| tools/winebuild/utils.c | 996 | lu en entier |
| tools/winebuild/res32.c | 640 | lu en entier |
| tools/winebuild/relay.c, spec16.c, res16.c | 597 + 949 + 288 | lu en entier (Win16, sans intérêt pour ipart) |
| tools/winebuild/winebuild.man.in | 584 | lu en entier |
| dlls/win32u/tests/Makefile.in | 5 | lu en entier |
| dlls/win32u/tests/win32u.c | 3131 | **partiel : lignes 20-1260 lues** ; lignes 1261-3131 non lues |
| dlls/user32/tests/msg.c | 21999 | **partiel : environ 250 lignes du dispositif de séquences** ; le reste non lu |
| dlls/win32u/tests/d3dkmt.c | 6790 | catalogué : tests D3DKMT (adaptateurs, périphériques, propriété VidPn) |
| dlls/user32/tests/win.c | 14854 | catalogué : fenêtres (parenté, propriétaires, zone non cliente, MDI, énumération) |
| dlls/user32/tests/generated.c | 7337 | catalogué : tests de taille/alignement/offsets des structures (fonctions `pack_*`, 493 fonctions) |
| dlls/user32/tests/input.c | 6973 | catalogué : clavier, souris, SendInput, entrées brutes |
| dlls/user32/tests/sysparams.c | 4813 | catalogué : SystemParametersInfo |
| dlls/user32/tests/menu.c | 4443 | catalogué : menus |
| dlls/user32/tests/monitor.c | 4321 | catalogué : écrans, adaptateurs, zones de travail |
| dlls/user32/tests/edit.c | 3563 | catalogué : contrôle de saisie de texte |
| dlls/user32/tests/cursoricon.c | 3151 | catalogué : curseurs et icônes |
| dlls/user32/tests/listbox.c | 2793 | catalogué : listes |
| dlls/user32/tests/dde.c | 2764 | catalogué : DDE |
| dlls/user32/tests/class.c | 2739 | catalogué : classes de fenêtres |
| dlls/user32/tests/dialog.c | 2563 | catalogué : boîtes de dialogue |
| dlls/user32/tests/clipboard.c | 2424 | catalogué : presse-papiers |
| dlls/user32/tests/combo.c | 1111 | catalogué : listes déroulantes |
| dlls/user32/tests/winstation.c | 1140 | catalogué : stations/bureaux |
| dlls/user32/tests/scroll.c | 1091 | catalogué : barres de défilement |
| dlls/user32/tests/text.c, dce.c, static.c, wsprintf.c, resource.c, broadcast.c, uitools.c, testdll.c | 958, 838, 519, 337, 501, 220, 211, 32 | catalogués : texte, contextes de dessin, contrôle statique, formatage, ressources, diffusion, rectangles, DLL de test |
| dlls/user32/tests/Makefile.in, resource.rc, testdll.spec, *.bmp | n.d. | non lus |

**Total lu en entier (loader + winebuild + 1 fichier de config de test) : 13 482 lignes.** Lecture partielle : environ 1 240 lignes de win32u.c et environ 250 lignes de msg.c. Le lot est donc complet pour `loader/` et `winebuild/` ; il ne l'est **pas** pour les tests, dont la grande majorité (~95 000 lignes) est cataloguée sur la seule foi des noms de fonctions.

## Architecture

Trois sous-ensembles, tous liés par un même principe : **un module Windows est une bibliothèque native de l'hôte qui contient un faux en-tête PE**.

```
                       build                                         exécution
 .spec / .def ──► winebuild ──► asm (en-tête PE virtuel, exports,     wine ──dlopen──► ntdll.so
 objets .o   ──┘   │            imports, relais, ressources)            │  __wine_main(argc, argv)
 .res        ──────┘             │ as + ld                              ▲
                                 ▼                                     │ (sur Linux/macOS, optionnel)
                       module.so  ──► --builtin (signature)       wine-preloader ─► réserve les plages
                                  ──► --fixup-ctors (DT_INIT*)       basses, charge wine + ld.so,
                                                                     publie la liste dans wine_main_preload_info
```

Acteurs et invariants :
1. **`wine` (loader/main.c)** : binaire minimal sans logique d'émulation. Invariant : tout le travail est dans `ntdll.so`, trouvé à côté de lui ou dans l'arbre de build. Il exporte `wine_main_preload_info` (liste de plages d'adresses déjà réservées, terminée par (0,0)).
2. **Préchargeur (Linux : chargeur ELF autonome sans libc ; macOS : section zero-fill + dlopen)** : invariant : les plages basses (zone DOS, premiers ~8 Gio en 64 bits, zone haute en 32 bits, plage du PE via `WINEPRELOADRESERVE`) sont réservées avant toute allocation de la libc ou du chargeur dynamique, puis le programme est lancé comme si le noyau l'avait chargé (pile, auxv, point d'entrée de l'interpréteur).
3. **`winebuild`** : génère, depuis une description déclarative des exports, tout ce qui rend un `.so` « Windows-compatible ». Invariants : noms triés + `hint` = rang trié ; ordinaux uniques ; ordinal/nom/forward/stub/extern cohérents ; les imports sont découverts par **symboles indéfinis** portant un préfixe codé (`__wine$func$` / `__wine$ord$`) ; un module builtin porte une signature de 32 octets après l'en-tête DOS ; les constructeurs ELF sont désactivés (tags DT_INIT* renommés) pour que le chargeur de Wine contrôle l'ordre.
4. **`wine.inf.in`** : description déclarative de l'état initial d'un « système installé » (registre, fake dlls, services, fichiers de données).
5. **Tests de conformité** : suites exécutables sous Windows et sous Wine, qui fixent le comportement attendu (valeurs de retour, erreurs, ordre des messages).

## Structures de données et interfaces clés

- `ORDDEF`, `DLLSPEC`, `struct exports`, `struct apiset`, `struct import`/`import_func` (voir blocs BRUT build.h et import.c).
- Interface préchargeur ↔ moteur : `struct wine_preload_info { void *addr; size_t size; }` + pointeur exporté `wine_main_preload_info` (loader/main.h, preloader.c).
- Interface moteur ↔ module : points d'entrée `__wine_spec_dll_entry`, `__wine_spec_exe_entry`/`_wentry`, `__wine_spec_unimplemented_stub(fichier, nom_ou_ordinal)`, `__delayLoadHelper2(descripteur, slot)`, descripteur de relais (magie `0xdeb90002`, fonction de relais, table des points d'entrée, offsets, chaîne de types), `__wine_spec_nt_header`, `__wine_spec_pe_header`, symbole `_load_config_used`.
- Convention d'imports : préfixes `__wine$func$` et `__wine$ord$` suivis de `DLL$ordinal$nom` ; DLL encodée en `$xHH`.
- Format du fichier `.spec` : voir bloc BRUT de la page man.
- Signatures : « Wine builtin DLL » (module complet marqué) et « Wine placeholder DLL » (module factice), 32 octets chacune, juste après l'en-tête DOS.

## Flux détaillés

**1. Lancement d'un programme (Linux, avec préchargeur).**
1. `wine-preloader wine prog.exe …` démarre dans son `_start` assembleur : installe un TLS minimal, appelle `wld_start` avec la pile initiale.
2. `wld_start` lit `WINEPRELOADRESERVE` (si présent) et ajoute la plage ; pour chaque plage de `preload_info`, retire la plage si elle contient la pile initiale, sinon la réserve par un mmap fixe PROT_NONE (échec toléré, plage retirée).
3. Charge `wine` (argv[1]) puis son interpréteur ELF (PT_INTERP) en émulant le noyau ; trouve `wine_main_preload_info` dans `wine` et y écrit l'adresse du tableau.
4. Réécrit auxv (PHDR, PHENT, PHNUM, PAGESZ, BASE, ENTRY ; supprime SYSINFO/vDSO s'il tombe dans une zone réservée), retire `argv[1]` de la pile, renomme le processus (prctl + décalage de la zone d'arguments) et saute à l'interpréteur.
5. ld.so charge `wine` ; `main` fait `dlopen(ntdll.so)` puis appelle `__wine_main`.
Sans préchargeur (ou sur macOS x86_64), `main` réserve lui-même les zones via la section zero-fill puis fait la même chose.

**2. Fabrication d'une DLL builtin.** (a) `winebuild --dll -E x.spec objets… -o x_spec.o` : parse la spec, assigne noms/ordinaux, lance `ld -r` + `nm -u` pour récolter les symboles indéfinis, résout les imports contre les specs des DLL importées (ajoute chaque fonction trouvée à la liste d'imports de sa DLL), vérifie que chaque export est défini, puis écrit l'assembleur (en-tête PE virtuel, stubs, exports, relais, imports, load_config, sections CRT, ressources) et l'assemble. (b) L'éditeur de liens produit `x.so`. (c) `winebuild --fixup-ctors x.so` renomme les tags d'initialisation. (d) `winebuild --builtin x.so` écrit la signature. (e) Pour les builds PE : `--def`, `--implib`, `--resources` produisent des intermédiaires standards.

**3. Appel d'une fonction importée retardée.** L'IAT retardée pointe d'abord sur un trampolin `__wine_delay_imp_DLL_fonction` qui charge l'adresse du slot IAT dans eax/rax et saute au chargeur de la DLL ; celui-ci sauvegarde les registres d'arguments, appelle `__delayLoadHelper2(descripteur, slot)`, restaure, et saute à l'adresse renvoyée (désormais écrite dans l'IAT).

**4. Appel tracé (relay).** Le point d'entrée exporté d'une fonction relayée pousse (offset de chaîne de types, index), appelle la fonction de relais stockée dans le descripteur, qui peut afficher les arguments d'après la chaîne de types, appeler la vraie fonction, puis afficher le retour.

**5. Fonction non implémentée.** Un export `stub` appelle `__wine_spec_unimplemented_stub(nom_de_dll, nom_ou_ordinal)`, qui arrête l'exécution avec un message (comportement documenté par la page man ; l'implémentation de cette fonction est hors périmètre).

## Cas limites et pièges relevés

- Le préchargeur doit retirer de la liste toute plage contenant la pile, sinon il écraserait sa propre pile ; une plage non réservable n'est pas fatale.
- `/proc/pid/cmdline` : le préchargeur décale la zone de chaînes pour masquer son propre nom.
- vDSO/sysinfo : supprimés de l'auxv s'ils sont dans une zone réservée.
- Les fonctions de la libc standard (liste d'environ 85 noms) sont exclues de la résolution d'imports PE sauf cible msvcrt.
- Un export de type donnée (`extern`) ne peut pas être importé de façon générique : avertissement.
- `thiscall` / `fastcall` n'ont de sens que sur i386 ; sur les autres CPU la convention est ignorée ou refusée selon le cas.
- Dans `parse_spec_apiset`, le test censé valider le préfixe `api-`/`ext-` est écrit avec une conjonction de deux comparaisons mutuellement exclusives : il ne se déclenche donc jamais (probable défaut de validation, à signaler sans conclure).
- Les noms de DLL sont comparés sans casse ; les doublons de hash d'apiset sont refusés.
- Les structures et décalages TEB/PEB du code Win16 sont codés en dur (relay.c, spec16.c) : fragilité connue.
- Tests : `win_skip` et `optional` montrent que les comportements de Windows varient entre versions (par ex. un test d'atomes détecte un décalage de table sous Windows 11).

## Leçons pour ipart

Distinction : (A) ce qui découle du code lu ; (B) propositions de conception, non issues du code.

1. **(A) Déclarer les exports dans un format de description, générer le reste.** Un fichier de description (nom, convention, types d'arguments, drapeaux) suffit à produire : tables d'exports triées avec hint, stubs « non implémenté » qui nomment la fonction manquante, thunks d'import, trampolins de liaison retardée et relais de trace. (B) Pour ipart, l'équivalent est une description des symboles/classes/sélecteurs des frameworks iOS réimplémentés, d'où l'on génère les ponts « code ARM64 émulé → fonction Rust hôte » avec un type d'argument par registre AAPCS64 (x0-x7, d0-d7), et un comportement par défaut « log du symbole manquant puis arrêt » : c'est l'outil de découverte le plus efficace pour savoir quelle API UIKit/SwiftUI implémenter ensuite.
2. **(A) Liaison retardée par trampolin** : sauvegarder les registres d'arguments, résoudre, restaurer, sauter. (B) Correspond aux stubs paresseux Mach-O (`__stubs` / `__la_symbol_ptr`) : ipart peut résoudre à la demande contre sa table d'exports plutôt que tout lier au chargement.
3. **(A) Indirection par noms virtuels (apiset)** : un nom logique (« api-ms-… ») redirige vers une DLL réelle, avec cible dépendant de la DLL hôte appelante. (B) Analogue des ré-exports Mach-O (libSystem qui ré-exporte ses sous-bibliothèques) : prévoir une table de ré-export pour que les installs names attendus par les apps (par ex. /usr/lib/libSystem.B.dylib) soient résolus vers l'implémentation d'ipart.
4. **(A) Marquer les modules « fournis par le moteur » par une signature reconnaissable** et distinguer module complet / module factice (placeholder). (B) ipart peut représenter chaque framework système comme un dylib factice dont les symboles sont liés aux fonctions Rust.
5. **(A) Contrôler l'ordre d'initialisation** en empêchant le chargeur hôte d'exécuter les constructeurs (renommage des tags DT_INIT*). (B) Pour ipart, les initialiseurs Mach-O de l'app (`__mod_init_func`) et les `+load` doivent être lancés par ipart dans l'ordre des dépendances, jamais par l'hôte.
6. **(A) Réserver l'espace d'adresses avant tout.** Le préchargeur prouve que ce qui compte est la maîtrise des plages avant que la libc/le chargeur n'alloue. (B) Si ipart émule le CPU avec une mémoire invitée virtualisée (pages gérées en Rust), ce problème disparaît ; s'il mappe la mémoire invitée directement dans l'espace hôte, il faut un mécanisme équivalent. À trancher ; noter aussi la différence de taille de page (iOS arm64 : 16 Kio, Linux hôte courant : 4 Kio) hors code lu.
7. **(A) Relay debugging** : un descripteur + un thunk par export + une chaîne de types donnent une trace des appels sans toucher aux implémentations. (B) À reproduire dès le début dans ipart (trace par appel d'API avec arguments formatés d'après leur type).
8. **(A) Un état « système installé » généré de façon déclarative** (wine.inf). (B) Pour la session persistante : générer le conteneur d'app (Documents, Library, tmp, Info.plist, préférences par défaut, locale, fuseau, polices) à partir d'une description unique et versionnée.
9. **(A) Tests de séquence** : enregistrer les événements reçus avec leur provenance (envoyé/posté, parent/enfant, émis par le comportement par défaut) et comparer à une séquence attendue avec drapeaux `optional` et `todo`. (B) À adapter au cycle de vie UIKit (didFinishLaunching, loadView/viewDidLoad/viewWillAppear/layoutSubviews, touchesBegan/Moved/Ended) : le comportement de référence ne pouvant pas être mesuré ici, il faudrait le tirer de captures sur appareil ou de la documentation, et marquer `todo` les écarts connus.
10. **(A) Conventions de tampon des appels système utilisateur** vues dans win32u.c : appel avec taille insuffisante → statut « tampon trop petit » + taille requise renvoyée + tampon intact ; liste terminée par une valeur sentinelle ; erreurs de paramètres n'altèrent pas les sorties. (B) Bonne base de style pour les interfaces internes entre le moteur et les frameworks réimplémentés.
11. **(A) Tables à identifiants fixes** (atomes 0xc001…) dépendent de la version de l'OS. (B) Ne pas figer d'identifiants internes que des apps pourraient observer sans vérifier la version d'iOS ciblée.
12. **(A) Les tests de disposition de structures (`generated.c`, fonctions `pack_*`) existent.** (B) ipart devrait tester la taille, l'alignement et les offsets des structures partagées avec le code invité (CGRect, CGPoint, NSRange, etc.) ; non vérifié ici car ce fichier n'a pas été lu.

## Questions ouvertes (zones non lues)

- Comment `ntdll.so` consomme exactement `wine_main_preload_info`, les signatures builtin/placeholder, les tags DT_INIT* renommés, et le point d'entrée `__wine_spec_dll_entry` : hors lot H (lot ntdll).
- Où sont générés les thunks d'appel système pour `-syscall` (la page man les annonce) : introuvable dans les fichiers winebuild lus, probablement ailleurs dans la chaîne de build.
- Corps de `__wine_spec_unimplemented_stub` et de `__delayLoadHelper2` : non lus.
- win32u.c lignes 1261-3131, msg.c, win.c, input.c, edit.c, scroll.c, static.c, text.c, class.c, generated.c : non lus. Les plus utiles à ipart seraient, dans cet ordre : msg.c (ordre des événements), input.c (entrées pointeur/clavier), edit.c (saisie), scroll.c, win.c (hiérarchie de fenêtres), generated.c (ABI).
- Mode `native_arch` / ARM64X de winebuild : lu mais non éprouvé.

## SUITE (lecture complète des tests) : win32u/tests/win32u.c lignes 1261-3131, désormais lu en entier

Fin du fichier (le début est dans le bloc précédent) :
- `NtUserQueryWindow` : balaye les 32 indices : processus (deux indices), thread, fenêtre active, fenêtre de focus, « est bloquée » (toujours faux), base client (faux), « thread au premier plan » (marqué `flaky`, car le premier plan peut changer), fenêtre IME par défaut, contexte d'entrée par défaut ; tous les autres indices renvoient 0.
- Curseurs/icônes (`NtUserGetIconSize`, `NtUserGetCursorFrameInfo`, `NtUserGetIconInfo`, `NtUserDestroyCursor`) : une icône 16×16 monochrome fait remonter une hauteur de 32 (masque AND + XOR empilés) ; point chaud par défaut au centre ; une icône système (IDI_HAND) renvoie le module « user32 » et l'identifiant de ressource sous forme d'entier ; les tampons de chaînes non demandés ne sont pas touchés ; un handle détruit donne ERROR_INVALID_CURSOR_HANDLE.
- `NtUserMessageCall` avec sept modes d'envoi : `SendMessage` (avec booléen « ANSI »), `SendMessageTimeout` (structure de paramètres avec drapeaux, délai, résultat), `SendNotifyMessage`, `SendMessageCallback` (callback + donnée), `DefWindowProc`. Vérifie la conversion ANSI↔Unicode de WM_SETTEXT, une valeur d'`lparam` de 64 bits intacte, et ERROR_INVALID_WINDOW_HANDLE pour un handle invalide.
- Texte de fenêtre (`NtUserInternalGetWindowText`, WM_SETTEXT/WM_GETTEXTLENGTH via DefWindowProc, en ANSI et en Unicode).
- Menus : `NtUserThunkedMenuItemInfo` pour insérer à une position, au-delà de la fin (insère en tête avec position invalide), ou modifier un identifiant.
- Hook WH_MSGFILTER : le MSG passé au hook est **une copie** ; sur processus 64 bits les modifications du hook sont renvoyées à l'appelant.
- Minuteries (`NtUserSetTimer`/`KillTimer`/`DispatchMessage`) : une minuterie dont le callback pompe lui-même les messages (réentrance) ; l'ordre d'appel est `timer0, timer1, crash, crash` (le test provoque volontairement une faute d'accès dans le callback, ce qui montre que l'exception est interceptée par le dispatcher).
- `NtUserDisplayConfigGetDeviceInfo` : taille d'en-tête invalide → STATUS_INVALID_PARAMETER ; adaptateur inconnu → échec.
- Messages inter-processus (`test_inter_process_messages`) : un processus fils envoie à une fenêtre du parent WM_SETTEXT, CB_FINDSTRING, WM_GETTEXT, CB_GETLBTEXT, EM_GETLINE, WM_GETTEXTLENGTH, WM_GETDLGCODE, WM_MDICREATE ; vérifie le marshalling de l'lparam (chaînes, structures MDICREATESTRUCT, tampons de sortie dont la taille est donnée par wParam) et la conversion ANSI/Unicode entre processus ; plusieurs `todo_wine` sur CB_GETLBTEXT.
- **Pointeurs (`NtUserGetPointerInfoList`, `NtUserEnableMouseInPointer`)** : API d'entrée de pointeur. Sans entrée, échec avec ERROR_INVALID_PARAMETER ; avec « souris-en-pointeur » activée, un clic simulé produit un enregistrement (type PT_MOUSE, identifiant 1, drapeaux dont INRANGE et PRIMARY, fenêtre cible, positions en pixels et en himétrique, temps, compteur de performance, `historyCount` = 1) ; mêmes données lues comme PT_PEN et PT_TOUCH (les structures pen/touch commencent par la structure pointeur) ; la taille de structure passée doit être exacte (sinon ERROR_INVALID_PARAMETER) ; un thread sans fenêtre n'y a pas accès ; activer l'option est irréversible dans le processus (ERROR_ACCESS_DENIED au changement) ; pointeurs invalides → ERROR_NOACCESS (todo).
- **Hooks de procédure de fenêtre (`test_wndproc_hook`)** : table de ~45 messages (WM_NCCALCSIZE, WM_MOVING/SIZING, EM_GETRECT/SETRECT, WM_GETTEXT, CB_GETLBTEXT, LB_GETTEXT, WM_GETMINMAXINFO, WM_MEASUREITEM, WM_WINDOWPOSCHANGING/CHANGED, WM_COPYDATA, WM_STYLECHANGING/CHANGED, SBM_*, EM_GETSEL, EM_GETLINE, EM_SETTABSTOPS, LB_GETSELITEMS, WM_NEXTMENU, WM_MDICREATE, CB_GETCOMBOBOXINFO …) décrivant pour chacun : quelle partie de l'lparam est une entrée, une sortie, ou les deux, et sa taille. Règles observées : (1) un `SendMessage` sans hook passe l'lparam tel quel ; (2) `NtUserMessageCall` et les envois avec hooks WH_CALLWNDPROC/CALLWNDPROCRET passent **une copie sur la pile** de l'lparam au récepteur, puis recopient la sortie vers l'appelant ; (3) chaque hook reçoit sa propre copie, et les modifications faites par un hook ne se propagent pas ; (4) seul le premier hook partage la copie avec la procédure ; (5) certains messages (WM_DRAWITEM) sont interdits via NtUserMessageCall ; (6) un message n'ayant pas de structure en lparam (WM_USER, WM_NOTIFY, chaînes en entrée) est transmis sans copie.
- DPI : `NtUserSetProcessDpiAwarenessContext` n'accepte que des valeurs concrètes (0x6010, 0x40006010, 0x11|dpi<<8, 0x12, 0x22 …) et refuse les valeurs « abstraites » (UNAWARE, SYSTEM_AWARE, PER_MONITOR_AWARE …) ; définissable une seule fois par processus ; `NtUserGetPointerDeviceRects` renvoie un rectangle de périphérique en himétrique (2540 unités par pouce) et un rectangle d'affichage en pixels = écran virtuel.
- Formats de presse-papiers et messages enregistrés : `"#123"` renvoie l'entier 123 ; `"#49152"` (hors plage) est refusé ; `"#0xabc"` (non décimal) est enregistré comme chaîne ; chaîne vide → 0 ; ces atomes ne sont pas visibles via `NtQueryInformationAtom`.
- `START_TEST(win32u)` : programme multi-modes : sans argument il exécute tous les tests, avec argument il joue le rôle de processus fils (« ipcmsg », « NtUserEnableMouseInPointer », « NtUserSetProcessDpiAwarenessContext », « NtUserGetPointerDeviceRects ») : technique pour tester l'état global d'un processus.

Intérêt pour ipart : la section « pointeurs » est le modèle le plus proche de UITouch (identifiant stable de pointeur, trame, phase par drapeaux, position en plusieurs systèmes de coordonnées, historique) ; la règle de copie d'lparam illustre la frontière de marshalling entre composants (ici : entre le code invité et les fonctions hôtes réimplémentées, toute structure de sortie doit être copiée vers/depuis la mémoire invitée selon un schéma entrée/sortie/entrée-sortie déclaré).


## SUITE : petits fichiers user32/tests lus en entier (Makefile.in, testdll.spec/.c, uitools.c, broadcast.c, static.c, wsprintf.c, resource.c, resource.rc, text.c)

- **Makefile.in** (user32/tests) : DLL de test « user32.dll », imports user32 gdi32 advapi32 hid imm32 setupapi, sous-système console 5.2, 27 sources (broadcast, class, clipboard, combo, cursoricon, dce, dde, dialog, edit, generated, input, listbox, menu, monitor, msg, resource(.c/.rc), scroll, static, sysparams, testdll(.c/.spec), text, uitools, win, winstation, wsprintf). **testdll.spec / testdll.c** : mini-DLL exportant `dummy_hook_proc`, un hook qui se contente de `CallNextHookEx` (sert aux tests de hooks inter-DLL).
- **uitools.c** : `FillRect` (le pinceau 0 = dernier pinceau sélectionné dans le DC mémoire), `SubtractRect` (résultat vide → FALSE ; la destination peut être l'une des sources ; deux rectangles disjoints → copie du premier), `EqualRect` (pointeurs nuls → FALSE ; rectangles « inversés » comparés brut), `IsRectEmpty` (largeur ou hauteur ≤ 0, y compris coordonnées négatives et extrêmes), `SetRect` (pointeur nul → FALSE, aucune normalisation des rectangles inversés).
- **broadcast.c** : `BroadcastSystemMessage[Ex]A/W` ; drapeau invalide 0x80000000 → ERROR_INVALID_PARAMETER ; `BSF_POSTMESSAGE|BSF_SENDNOTIFYMESSAGE` doit être asynchrone, `BSF_SENDNOTIFYMESSAGE` avec `BROADCAST_QUERY_DENY` doit être synchrone dans le même processus ; les cas de drapeaux de blocage sont désactivés (`if (0)`).
- **static.c** : contrôle statique : WM_CTLCOLORSTATIC envoyé à chaque repeinture avec un DC dont la région de clipping est définie (4 envois attendus par séquence d'invalidation, 2 pour les styles ETCHEDHORZ/VERT dont le rectangle client est vide) ; styles ETCHED*/SUNKEN → WS_EX_STATICEDGE ; `STM_SETIMAGE` selon le type de contrôle (icône/bitmap/EMF : l'ancienne image n'est renvoyée que si le type correspond et un nouveau WM_CTLCOLORSTATIC n'est émis que dans ce cas) ; texte de titre « \uffff + id » ou « \xff + id » = chargement d'une ressource image ; **le premier mot d'octets supplémentaires de fenêtre est réservé au contrôle** (accès → ERROR_INVALID_INDEX après initialisation, possible avant le premier traitement de message) et le processus extérieur peut écrire dessus sans erreur.
- **wsprintf.c** : formatage de `wsprintf` : `%I64X/%I32X/%I64d/%Ix/%p` (largeur de pointeur selon 32/64 bits), remplissage par zéros d'un négatif (`%010ld` → « -000000001 »), `%S/%C/%c` entre ANSI et Unicode, troncature `%.nS` en page de codes à deux octets ; `CharUpperA/CharLowerA` : un argument qui tient dans 16 bits est un caractère, pas un pointeur, et le résultat reste sur 16 bits ; `CharPrevA/ExA` sur chaînes DBCS (936, 949, 950).
- **resource.c + resource.rc** : `LoadStringW` avec tampon de longueur 0 renvoie un pointeur direct vers la ressource (chaînes non terminées, préfixées par leur longueur par blocs de 16), `LoadStringA` avec tampon trop court tronque sans erreur et termine par zéro, tampon de longueur 0 → -1 ; identifiant de chaîne 65534 et formes `MAKELONG(id, 0x8000/0xffff)` équivalentes ; table de chaînes intégrée à user32 (800-810 : OK, Annuler, Abandon, Réessayer, Ignorer, Oui, Non, Fermer, Aide, Réessayer, Continuer ; 2 = « Error » ; 13 = « &More Windows... ») ; tables d'accélérateurs (`CreateAcceleratorTable`, `CopyAcceleratorTable` : seuls 7 bits de `fVirt` sont conservés, comptage sans tampon, table vide refusée) ; `PrivateExtractIcons` ; `LoadBitmap` avec identifiant ou chaîne « #100 ». Le fichier `.rc` définit les ressources des tests de dialogues, d'édition, de menus et d'accélérateurs (dialogues avec classe, avec contrôle de style mixte WS_CHILD|WS_POPUP, boutons radio, édition multi-lignes / lecture seule / WANTRETURN, contrôle personnalisé avec données de création, menu « &File/&Edit/&Quit »). Les deux `.bmp` (58 et 66 octets) ne sont pas lus (binaires minuscules : bitmap 1x1 32 bits et bitmap monochrome).
- **text.c** : `DrawText/DrawTextEx` : calcul de rectangle (`DT_CALCRECT`) en mappe MM_TEXT (bas positif) vs MM_HIENGLISH (bas négatif) ; texte vide ou nul avec compte 0 : rectangle inchangé et hauteur 0 ; avec `-1` et chaîne vide : rectangle vide mais hauteur ≠ 0 (sauf `DT_SINGLELINE`, où le rectangle prend la hauteur d'une ligne) ; marges gauche/droite de `DRAWTEXTPARAMS` ; `uiLengthDrawn` ; césure `DT_WORDBREAK` (la ponctuation après espace reste sur la ligne précédente) ; `DT_EDITCONTROL` casse mot par mot ; tabulations `DT_EXPANDTABS/DT_TABSTOP` ; `DC` invalide → 0 sans toucher aux autres paramètres ; `GetTabbedTextExtent` (tabulations positives = multiples, négatives = valeurs absolues) ; `DrawState` ; `CharToOem/OemToChar` pour les 65 536 caractères.

Intérêt pour ipart : text.c et static.c documentent à quel niveau de détail le texte doit être mesuré pour réutiliser des règles de mise en page (retour à la ligne, hauteur d'une ligne vide, rectangle de calcul) ; c'est la matière d'une réimplémentation de `NSString.boundingRect`/`UILabel` : les cas « chaîne vide », « compte zéro » et « rectangle inversé » sont ceux à tester en premier.

