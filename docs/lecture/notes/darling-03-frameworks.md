# Darling : frameworks propres à Darling (lot K)

**ÉTAT : INCOMPLET.** Ce document couvre `darling/src/frameworks/` et `darling/src/private-frameworks/` (clone superficiel de darlinghq/darling au commit 003f0c0e, sans sous-modules). Sur 22 857 fichiers texte (1 144 194 lignes), 77 fichiers (17 912 lignes) sont lus en entier ; 630 fichiers de code écrits par Darling (116 957 lignes brutes, environ 85 000 lignes effectives après compaction des stubs) restent NON LUS ; le reste est catalogué par un contrôle mécanique (stubs identiques, en-têtes d'API) ou exclu (code Apple, Cocotron, Khronos). Aucun code ni commentaire n'est recopié ; les références sont de la forme `fichier:fonction`. Les dossiers lus sont ceux qui ont le plus de valeur pour ipart : UIKit, OpenGLES (EAGL), IOSurface, CoreVideo, CoreMedia, GLKit, OpenGL (CGL), UserNotifications, ainsi que UTType et LSInfo de LaunchServices.

## Méthodologie et limites

- Inventaire par script de tous les fichiers de `src/frameworks` et `src/private-frameworks` : provenance lue dans le PREMIER bloc de licence de chaque fichier (Apple / APSL, Cocotron [Christopher J. W. Lloyd, MIT], Khronos / SGI, « part of Darling », aucune en-tête). Les fichiers Apple, Cocotron et Khronos sont exclus de la lecture (Cocotron est traité par le lot L).
- Contrôle mécanique des stubs : (1) fichiers `.m` dont le corps (hors licence) est EXACTEMENT le modèle de redirection (`methodSignatureForSelector:` / `forwardInvocation:` de classe et d'instance via `darling-stub-forwarding.h`) : 7 435 fichiers ; (2) `.h` dont le corps n'est qu'un `@interface Nom : Parent` vide : 9 604 fichiers ; (3) familles de 5 fichiers ou plus de même structure après normalisation des identifiants (4 144 fichiers) ; (4) pour les fichiers C/Objective-C : analyse des blocs de fonctions de premier niveau ; une fonction est un stub identique si son corps est seulement la trace « STUB: … called » (optionnellement conditionnée par `verbose`) suivie d'un retour de valeur vide. Les fichiers qui ne contiennent plus que des stubs et un constructeur sont catalogués (250 fichiers). Ces contrôles sont des tests de forme faits par programme ; je n'ai pas lu chacun de ces fichiers.
- Les en-têtes publics `include/` qui ne contiennent aucune fonction `inline` (663 fichiers : déclarations d'API) sont catalogués ; ceux qui en contiennent (ex. GLKit) sont dans la liste à lire. Les 12 en-têtes UIKit ont été lus bien qu'ils soient de simples déclarations.
- Pour les fichiers lus, les fonctions stub identiques ont été compactées à l'affichage (`[N fonctions stub identiques : première .. dernière]`) ; tout le reste est lu tel quel, ligne à ligne, y compris les CMakeLists (listes de sources consécutives compactées). Certaines lectures ont été relancées parce que mon affichage avait coupé la fin de fichiers longs : toutes les lacunes constatées ont été comblées pour les fichiers déclarés lus.
- Aucune ligne des en-têtes de licence n'a été relue pour les fichiers lus.

## Couverture

Nombres : fichiers texte, puis lignes entre parenthèses. « catalogué » = stubs identiques, familles, en-têtes d'API ; « exclu » = code Apple, Cocotron ou Khronos ; « non lu » = code écrit par Darling restant à lire (dont, dans CoreServices, 12 444 lignes de fichiers `.plist` qui sont des DONNÉES). 17 fichiers binaires ne sont pas décomptés.

| dossier | fichiers texte | lignes | lu en entier | catalogué | exclu | non lu |
|---|---|---|---|---|---|---|
| frameworks/(racine) | 1 | 210 | - | - | - | 1 (210 l) |
| frameworks/AGL | 3 | 524 | - | 1 (1 l) | - | 2 (523 l) |
| frameworks/AVFAudio | 119 | 4 717 | - | 113 (3 750 l) | - | 6 (967 l) |
| frameworks/AVFoundation | 1061 | 36 210 | - | 1054 (34 483 l) | - | 7 (1 727 l) |
| frameworks/AVKit | 384 | 13 498 | - | 382 (13 255 l) | - | 2 (243 l) |
| frameworks/Accelerate | 40 | 58 802 | - | 23 (57 271 l) | - | 17 (1 531 l) |
| frameworks/Accounts | 94 | 3 354 | - | 93 (3 285 l) | - | 1 (69 l) |
| frameworks/AddressBook | 1035 | 36 371 | - | 1032 (35 643 l) | - | 3 (728 l) |
| frameworks/ApplicationServices | 38 | 11 254 | - | 20 (6 432 l) | - | 18 (4 822 l) |
| frameworks/AudioVideoBridging | 342 | 12 100 | - | 341 (11 909 l) | - | 1 (191 l) |
| frameworks/AuthenticationServices | 247 | 8 124 | - | 244 (7 895 l) | - | 3 (229 l) |
| frameworks/Automator | 1244 | 44 316 | - | 1241 (43 209 l) | - | 3 (1 107 l) |
| frameworks/CalendarStore | 34 | 1 175 | - | 33 (1 133 l) | - | 1 (42 l) |
| frameworks/Carbon | 66 | 12 459 | - | 42 (6 227 l) | - | 24 (6 232 l) |
| frameworks/CloudKit | 539 | 23 095 | - | 492 (18 880 l) | - | 47 (4 215 l) |
| frameworks/Collaboration | 26 | 891 | - | 25 (854 l) | - | 1 (37 l) |
| frameworks/ColorSync | 3 | 962 | - | 1 (195 l) | - | 2 (767 l) |
| frameworks/Contacts | 527 | 17 375 | - | 526 (17 102 l) | - | 1 (273 l) |
| frameworks/ContactsUI | 519 | 17 610 | - | 518 (17 364 l) | - | 1 (246 l) |
| frameworks/CoreAudioKit | 141 | 4 833 | - | 140 (4 744 l) | - | 1 (89 l) |
| frameworks/CoreBluetooth | 57 | 1 947 | - | 55 (1 848 l) | - | 2 (99 l) |
| frameworks/CoreDisplay | 2 | 41 | - | 1 (22 l) | - | 1 (19 l) |
| frameworks/CoreHaptics | 10 | 927 | - | 8 (452 l) | - | 2 (475 l) |
| frameworks/CoreImage | 848 | 28 820 | - | 839 (27 804 l) | - | 9 (1 016 l) |
| frameworks/CoreLocation | 71 | 2 865 | - | 66 (2 309 l) | - | 5 (556 l) |
| frameworks/CoreMIDI | 19 | 1 456 | - | 18 (1 421 l) | - | 1 (35 l) |
| frameworks/CoreML | 18 | 1 416 | - | 16 (526 l) | - | 2 (890 l) |
| frameworks/CoreMedia | 14 | 11 276 | 4 (1 281 l) | 10 (9 995 l) | - | - |
| frameworks/CoreMediaIO | 3 | 1 037 | - | 2 (1 010 l) | - | 1 (27 l) |
| frameworks/CoreServices (+3 binaire) | 162 | 42 588 | 2 (2 100 l) | 70 (5 059 l) | - | 90 (35 429 l) |
| frameworks/CoreTelephony | 205 | 11 806 | - | 204 (11 698 l) | - | 1 (108 l) |
| frameworks/CoreVideo | 23 | 3 992 | 7 (2 918 l) | 16 (1 074 l) | - | - |
| frameworks/CoreWLAN | 101 | 5 216 | - | 100 (5 144 l) | - | 1 (72 l) |
| frameworks/CryptoTokenKit | 17 | 763 | - | 13 (600 l) | - | 4 (163 l) |
| frameworks/DeviceCheck | 3 | 72 | - | 2 (47 l) | - | 1 (25 l) |
| frameworks/DirectoryServices (+1 binaire) | 1 | 29 | - | - | - | 1 (29 l) |
| frameworks/DiscRecording | 63 | 3 664 | - | 62 (3 608 l) | - | 1 (56 l) |
| frameworks/DiscRecordingUI | 55 | 1 994 | - | 54 (1 942 l) | - | 1 (52 l) |
| frameworks/DiskArbitration (+3 binaire) | 11 | 2 033 | - | - | 6 (1 400 l) | 5 (633 l) |
| frameworks/DrawSprocket | 3 | 262 | - | 1 (0 l) | - | 2 (262 l) |
| frameworks/EventKit | 353 | 12 251 | - | 352 (12 069 l) | - | 1 (182 l) |
| frameworks/ExceptionHandling | 4 | 183 | - | 2 (82 l) | - | 2 (101 l) |
| frameworks/FinderSync | 3 | 170 | - | 1 (37 l) | - | 2 (133 l) |
| frameworks/ForceFeedback | 3 | 220 | - | 2 (195 l) | - | 1 (25 l) |
| frameworks/GLKit | 68 | 4 506 | 4 (1 085 l) | 64 (3 421 l) | - | - |
| frameworks/GLUT | 21 | 1 977 | - | 20 (1 942 l) | - | 1 (35 l) |
| frameworks/GameController | 87 | 3 379 | - | 83 (3 071 l) | - | 4 (308 l) |
| frameworks/GameKit | 3 | 442 | - | 1 (168 l) | - | 2 (274 l) |
| frameworks/ICADevices | 3 | 81 | - | 2 (54 l) | - | 1 (27 l) |
| frameworks/IOBluetooth | 149 | 8 512 | - | 147 (8 359 l) | - | 2 (153 l) |
| frameworks/IOBluetoothUI | 107 | 4 008 | - | 106 (3 934 l) | - | 1 (74 l) |
| frameworks/IOSurface | 15 | 2 559 | 6 (1 865 l) | 9 (694 l) | - | - |
| frameworks/ImageCaptureCore | 80 | 2 956 | - | 77 (2 791 l) | - | 3 (165 l) |
| frameworks/ImageIO | 10 | 651 | - | 3 (106 l) | 3 (225 l) | 4 (320 l) |
| frameworks/InputMethodKit | 425 | 14 937 | - | 424 (14 724 l) | - | 1 (213 l) |
| frameworks/InstantMessage | 33 | 1 180 | - | 31 (1 089 l) | - | 2 (91 l) |
| frameworks/JavaRuntimeSupport | 23 | 1 157 | - | 22 (1 115 l) | - | 1 (42 l) |
| frameworks/JavaVM | 7 | 393 | - | 6 (364 l) | - | 1 (29 l) |
| frameworks/LocalAuthentication | 11 | 305 | - | 8 (246 l) | - | 3 (59 l) |
| frameworks/MapKit | 872 | 30 741 | - | 869 (30 186 l) | - | 3 (555 l) |
| frameworks/MediaAccessibility | 3 | 1 797 | - | 2 (1 771 l) | - | 1 (26 l) |
| frameworks/MediaLibrary | 28 | 1 130 | - | 27 (1 092 l) | - | 1 (38 l) |
| frameworks/MediaPlayer | 3 | 617 | - | 1 (230 l) | - | 2 (387 l) |
| frameworks/MediaToolbox | 61 | 13 932 | - | 60 (13 877 l) | - | 1 (55 l) |
| frameworks/Message | 3 | 85 | - | 2 (58 l) | - | 1 (27 l) |
| frameworks/ModelIO | 164 | 5 726 | - | 162 (5 573 l) | - | 2 (153 l) |
| frameworks/MultipeerConnectivity | 40 | 1 367 | - | 39 (1 323 l) | - | 1 (44 l) |
| frameworks/NetFS | 4 | 483 | - | 3 (456 l) | - | 1 (27 l) |
| frameworks/Network | 192 | 6 996 | 2 (344 l) | 190 (6 652 l) | - | - |
| frameworks/NotificationCenter | 3 | 75 | - | 2 (50 l) | - | 1 (25 l) |
| frameworks/OSAKit | 198 | 7 947 | - | 186 (6 652 l) | - | 12 (1 295 l) |
| frameworks/OpenAL (+7 binaire) | 4 | 289 | - | - | - | 4 (289 l) |
| frameworks/OpenCL | 6 | 1 843 | - | 4 (811 l) | - | 2 (1 032 l) |
| frameworks/OpenDirectory | 55 | 11 962 | - | 22 (1 363 l) | 22 (8 205 l) | 11 (2 394 l) |
| frameworks/OpenGL | 18 | 21 944 | 5 (3 796 l) | 12 (17 795 l) | 1 (353 l) | - |
| frameworks/OpenGLES | 15 | 12 771 | 5 (1 088 l) | 2 (96 l) | 8 (11 587 l) | - |
| frameworks/PDFKit | 351 | 12 397 | - | 347 (12 052 l) | - | 4 (345 l) |
| frameworks/Photos | 575 | 20 671 | - | 574 (20 382 l) | - | 1 (289 l) |
| frameworks/PubSub | 1 | 1 | - | - | - | 1 (1 l) |
| frameworks/QTKit | 422 | 16 592 | - | 420 (15 642 l) | - | 2 (950 l) |
| frameworks/Quartz | 2081 | 74 208 | - | 2074 (72 928 l) | - | 7 (1 280 l) |
| frameworks/QuickLook | 16 | 4 143 | - | 15 (4 107 l) | - | 1 (36 l) |
| frameworks/QuickTime | 3 | 32 280 | - | 2 (32 255 l) | - | 1 (25 l) |
| frameworks/SafariServices | 4 | 147 | - | 2 (74 l) | - | 2 (73 l) |
| frameworks/SceneKit | 601 | 20 657 | - | 600 (20 372 l) | - | 1 (285 l) |
| frameworks/ScreenCaptureKit | 3 | 520 | - | 1 (226 l) | - | 2 (294 l) |
| frameworks/ScreenSaver | 58 | 2 090 | - | 57 (2 040 l) | - | 1 (50 l) |
| frameworks/ScriptingBridge | 8 | 265 | - | 4 (111 l) | - | 4 (154 l) |
| frameworks/SecurityFoundation | 342 | 11 735 | - | 341 (11 548 l) | - | 1 (187 l) |
| frameworks/SecurityInterface | 106 | 3 541 | - | 105 (3 465 l) | - | 1 (76 l) |
| frameworks/ServiceManagement | 7 | 611 | - | 4 (193 l) | - | 3 (418 l) |
| frameworks/ShazamKit | 175 | 6 043 | - | 174 (5 937 l) | - | 1 (106 l) |
| frameworks/Speech | 33 | 1 136 | - | 32 (1 095 l) | - | 1 (41 l) |
| frameworks/SpriteKit | 248 | 9 066 | - | 247 (8 918 l) | - | 1 (148 l) |
| frameworks/StoreKit | 67 | 2 344 | - | 66 (2 285 l) | - | 1 (59 l) |
| frameworks/SyncServices | 216 | 8 844 | - | 215 (8 718 l) | - | 1 (126 l) |
| frameworks/UIKit | 25 | 1 429 | 25 (1 429 l) | - | - | - |
| frameworks/UniformTypeIdentifiers | 24 | 1 831 | - | 20 (1 208 l) | - | 4 (623 l) |
| frameworks/UserNotifications | 97 | 5 172 | 17 (2 006 l) | 80 (3 166 l) | - | - |
| frameworks/UserNotificationsUI | 3 | 75 | - | 2 (50 l) | - | 1 (25 l) |
| frameworks/VideoDecodeAcceleration | 3 | 115 | - | 2 (90 l) | - | 1 (25 l) |
| frameworks/VideoToolbox | 22 | 2 751 | - | 18 (1 095 l) | - | 4 (1 656 l) |
| frameworks/Vision | 644 | 22 825 | - | 642 (22 425 l) | - | 2 (400 l) |
| frameworks/VisionKit | 3 | 75 | - | 2 (50 l) | - | 1 (25 l) |
| frameworks/WebKit | 327 | 20 553 | - | 313 (11 596 l) | - | 14 (8 957 l) |
| frameworks/dev-stubs | 27 | 11 352 | - | 7 (212 l) | - | 20 (11 140 l) |
| frameworks/vmnet | 3 | 278 | - | 1 (139 l) | - | 2 (139 l) |
| private-frameworks/(racine) | 1 | 175 | - | - | - | 1 (175 l) |
| private-frameworks/AOSAccounts | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/AOSKit | 3 | 125 | - | 1 (39 l) | - | 2 (86 l) |
| private-frameworks/AVConference | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/AccessibilitySharedUISupport | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/AccessibilitySupport | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/ActionKit | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/ActionKitUI | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/AdPlatforms | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/AdPlatformsCommon | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/AggregateDictionary | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/AppSSOCore | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/AppStoreUI | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/AppSupport | 3 | 174 | - | 1 (31 l) | - | 2 (143 l) |
| private-frameworks/AppleAccount | 505 | 18 204 | - | 504 (17 938 l) | - | 1 (266 l) |
| private-frameworks/AppleFSCompression | 3 | 231 | - | 1 (62 l) | - | 2 (169 l) |
| private-frameworks/AppleSRP (+3 binaire) | 3 | 154 | - | - | - | 3 (154 l) |
| private-frameworks/AppleSauce | 3 | 252 | - | 1 (80 l) | - | 2 (172 l) |
| private-frameworks/AppleSystemInfo | 5 | 149 | - | 3 (104 l) | - | 2 (45 l) |
| private-frameworks/AssertionServices | 27 | 1 025 | - | 26 (984 l) | - | 1 (41 l) |
| private-frameworks/AssetCacheServices | 13 | 495 | - | 12 (459 l) | - | 1 (36 l) |
| private-frameworks/AssetCacheServicesExtensions | 3 | 112 | - | 1 (36 l) | - | 2 (76 l) |
| private-frameworks/AssistantServices | 589 | 24 175 | - | 588 (23 896 l) | - | 1 (279 l) |
| private-frameworks/AuthKit | 59 | 1 828 | - | 57 (1 747 l) | - | 2 (81 l) |
| private-frameworks/AuthKitUI | 238 | 8 142 | - | 237 (8 016 l) | - | 1 (126 l) |
| private-frameworks/BackBoardServices | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/Bom | 3 | 2 946 | - | 2 (2 918 l) | - | 1 (28 l) |
| private-frameworks/CPAnalytics | 3 | 160 | - | 1 (39 l) | - | 2 (121 l) |
| private-frameworks/Calculate | 3 | 316 | - | 1 (35 l) | - | 2 (281 l) |
| private-frameworks/CardKit | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/ClassroomKit | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/CloudKitCodeProtobuf | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/ConfigurationProfiles | 40 | 1 820 | - | 38 (1 258 l) | - | 2 (562 l) |
| private-frameworks/ConsoleKit | 17 | 705 | - | 8 (175 l) | - | 9 (530 l) |
| private-frameworks/ContactsMetrics | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/CoreAnalytics | 7 | 752 | - | 5 (294 l) | - | 2 (458 l) |
| private-frameworks/CoreCDP | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/CoreFollowUp | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/CoreParsec | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/CoreSimulator | 151 | 5 224 | - | 149 (5 074 l) | - | 2 (150 l) |
| private-frameworks/CoreSymbolication | 6 | 813 | - | 2 (361 l) | - | 4 (452 l) |
| private-frameworks/CoreUI | 303 | 11 308 | - | 302 (11 129 l) | - | 1 (179 l) |
| private-frameworks/CoreUtils | 307 | 20 980 | - | 304 (18 422 l) | 2 (2 397 l) | 1 (161 l) |
| private-frameworks/CrashReporterSupport | 5 | 315 | - | 4 (280 l) | - | 1 (35 l) |
| private-frameworks/DataDetectors | 114 | 3 862 | - | 113 (3 780 l) | - | 1 (82 l) |
| private-frameworks/DataDetectorsCore | 93 | 4 532 | - | 92 (4 457 l) | - | 1 (75 l) |
| private-frameworks/DataDetectorsNaturalLanguage | 49 | 1 647 | - | 48 (1 593 l) | - | 1 (54 l) |
| private-frameworks/DeauthorizationKit | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/DebugSymbols | 4 | 194 | - | 1 (54 l) | - | 3 (140 l) |
| private-frameworks/DeviceIdentity | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/DeviceLink | 3 | 1 682 | - | 2 (1 651 l) | - | 1 (31 l) |
| private-frameworks/DiskImages | 7 | 840 | - | 6 (808 l) | - | 1 (32 l) |
| private-frameworks/DiskManagement | 45 | 1 429 | - | 44 (1 394 l) | - | 1 (35 l) |
| private-frameworks/DisplayServices | 3 | 113 | - | 1 (43 l) | - | 2 (70 l) |
| private-frameworks/DistributedEvaluation | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/Espresso | 156 | 15 821 | - | 155 (15 716 l) | - | 1 (105 l) |
| private-frameworks/FaceTimeTouchBarProtocols | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/FontServices | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/GenerativeAssistantSettings | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/GeoKit | 3 | 107 | - | 1 (26 l) | - | 2 (81 l) |
| private-frameworks/HomeKitFeatures | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/IASUtilities | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/IOPlatformPluginFamily | 3 | 91 | - | 2 (60 l) | - | 1 (31 l) |
| private-frameworks/IconServices | 301 | 10 305 | - | 298 (10 024 l) | - | 3 (281 l) |
| private-frameworks/IdleTimerServices | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/IntentsFoundation | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/InternationalSupport | 8 | 235 | - | 7 (202 l) | - | 1 (33 l) |
| private-frameworks/KerberosHelper | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/LinkServices | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/LocalAuthenticationRecoveryUI | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/LoggingSupport | 121 | 4 440 | - | 120 (4 352 l) | - | 1 (88 l) |
| private-frameworks/Marco | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/MediaExperience | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/MessagesKit | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/MobileAsset | 27 | 1 363 | - | 24 (1 223 l) | - | 3 (140 l) |
| private-frameworks/MobileDevice | 12 | 4 563 | - | 11 (4 528 l) | - | 1 (35 l) |
| private-frameworks/MonitorPanel | 3 | 80 | - | 2 (51 l) | - | 1 (29 l) |
| private-frameworks/NLP | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/NetworkStatistics | 28 | 999 | - | 27 (948 l) | - | 1 (51 l) |
| private-frameworks/NewDeviceOutreachMacUI | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/NewsAnalyticsUpload | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/OSD | 3 | 80 | - | 2 (51 l) | - | 1 (29 l) |
| private-frameworks/OnBoardingKit | 3 | 328 | - | 1 (91 l) | - | 2 (237 l) |
| private-frameworks/PackageKit | 248 | 8 484 | - | 245 (7 923 l) | - | 3 (561 l) |
| private-frameworks/PerformanceAnalysis | 111 | 3 682 | - | 110 (3 647 l) | - | 1 (35 l) |
| private-frameworks/PhoneNumbers | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/PlugInKit | 32 | 1 023 | - | 31 (973 l) | - | 1 (50 l) |
| private-frameworks/PowerLog | 21 | 1 050 | - | 20 (1 010 l) | - | 1 (40 l) |
| private-frameworks/PrintingPrivate | 3 | 89 | - | 2 (60 l) | - | 1 (29 l) |
| private-frameworks/ProtocolBuffer | 33 | 2 158 | - | 29 (1 157 l) | - | 4 (1 001 l) |
| private-frameworks/PubSub | 66 | 2 327 | - | 64 (2 217 l) | - | 2 (110 l) |
| private-frameworks/QueryParser | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/RTTUtilities | 3 | 112 | - | 1 (36 l) | - | 2 (76 l) |
| private-frameworks/RecapPerformanceTesting | 3 | 386 | - | 1 (96 l) | - | 2 (290 l) |
| private-frameworks/RemoteServiceDiscovery | 3 | 90 | - | 1 (27 l) | - | 2 (63 l) |
| private-frameworks/SafeEjectGPU | 3 | 90 | - | 2 (59 l) | - | 1 (31 l) |
| private-frameworks/ServerInformation | 5 | 244 | - | 4 (212 l) | - | 1 (32 l) |
| private-frameworks/ShazamCore | 54 | 1 911 | - | 53 (1 854 l) | - | 1 (57 l) |
| private-frameworks/ShazamEvents | 19 | 633 | - | 18 (595 l) | - | 1 (38 l) |
| private-frameworks/ShazamInsights | 67 | 2 308 | - | 66 (2 246 l) | - | 1 (62 l) |
| private-frameworks/ShazamKitUI | 45 | 1 479 | - | 44 (1 428 l) | - | 1 (51 l) |
| private-frameworks/SkyLight | 40 | 11 337 | - | 39 (11 293 l) | - | 1 (44 l) |
| private-frameworks/SoftLinking | 3 | 93 | - | 1 (29 l) | - | 2 (64 l) |
| private-frameworks/SoftwareUpdate | 3 | 93 | - | 1 (16 l) | - | 2 (77 l) |
| private-frameworks/SpeechDictionary | 3 | 70 | - | 2 (48 l) | - | 1 (22 l) |
| private-frameworks/SpeechObjects | 3 | 70 | - | 2 (48 l) | - | 1 (22 l) |
| private-frameworks/Spotlight | 119 | 3 898 | - | 118 (3 816 l) | - | 1 (82 l) |
| private-frameworks/SpotlightDaemon | 53 | 1 814 | - | 52 (1 760 l) | - | 1 (54 l) |
| private-frameworks/SpotlightIndex | 3 | 1 295 | - | 2 (1 264 l) | - | 1 (31 l) |
| private-frameworks/SpotlightReceiver | 5 | 162 | - | 4 (130 l) | - | 1 (32 l) |
| private-frameworks/SpotlightServerKit | 25 | 1 648 | - | 24 (1 606 l) | - | 1 (42 l) |
| private-frameworks/SpotlightServices | 180 | 6 313 | - | 179 (6 197 l) | - | 1 (116 l) |
| private-frameworks/StocksKit | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/StreamingZip | 13 | 382 | - | 12 (339 l) | - | 1 (43 l) |
| private-frameworks/Suggestions | 3 | 75 | - | 2 (46 l) | - | 1 (29 l) |
| private-frameworks/SyncedDefaults | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/SystemAdministration | 3 | 148 | - | 1 (32 l) | - | 2 (116 l) |
| private-frameworks/SystemUIPlugin | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/TCC | 27 | 1 770 | - | 26 (1 727 l) | - | 1 (43 l) |
| private-frameworks/TextComposer | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/TextInputUI | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/TextToSpeechVoiceBankingUI | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/TimeMachine | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/TimeSync | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/Timeline | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/TrustedPeers | 84 | 3 163 | - | 81 (2 977 l) | - | 3 (186 l) |
| private-frameworks/UIFoundation | 212 | 17 912 | - | 172 (6 186 l) | 24 (7 387 l) | 16 (4 339 l) |
| private-frameworks/UserActivity | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/ViewBridge | 194 | 6 256 | - | 193 (6 144 l) | - | 1 (112 l) |
| private-frameworks/iLifeMediaBrowser | 3 | 109 | - | 2 (74 l) | - | 1 (35 l) |
| private-frameworks/icloudMCCKit | 3 | 79 | - | 2 (50 l) | - | 1 (29 l) |
| private-frameworks/kperf | 3 | 287 | - | 2 (258 l) | - | 1 (29 l) |
| private-frameworks/login | 5 | 510 | - | 3 (246 l) | - | 2 (264 l) |

Total lu en entier : 17 912 lignes. Total catalogué : 22084 fichiers (977 771 lignes). Total exclu : 66 fichiers (31 554 lignes). Total non lu : 630 fichiers (116 957 lignes brutes).

Plus gros dossiers restant à lire (lignes brutes) : CoreServices 35 429 (dont LaunchServices, Carbon Core, AppleEvents, FSEvents, 12 444 lignes de `.plist` de données), dev-stubs 11 140, WebKit 8 957, Carbon 6 232, ApplicationServices 4 822, UIFoundation 4 339, CloudKit 4 215, OpenDirectory 2 394, AVFoundation 1 727, VideoToolbox 1 656, Accelerate 1 531, OSAKit 1 295, Quartz 1 280, Automator 1 107, OpenCL 1 032, CoreImage 1 016.

## Architecture

### Trois sortes de frameworks dans le dépôt

1. Placeholders (largement majoritaires) : ~17 000 classes Objective-C vides ou redirigeant tout message vers un gestionnaire commun, et plusieurs milliers de fonctions C (ex. des milliers dans Accelerate/LAPACK) qui affichent « STUB: nom called » (si `STUB_VERBOSE` est défini) et renvoient une valeur vide. Le gestionnaire est `src/include/darling-stub-forwarding.h` : la signature de méthode est fabriquée à partir du NOMBRE DE « : » du sélecteur (jusqu'à 60 arguments, tous typés objet, résultat objet) ; `forwardInvocation:` journalise « Stub called: sélecteur dans classe » et renvoie zéro. Limite documentée dans le fichier : les résultats et arguments flottants ou structures sont faux (zéro dans le registre entier, arguments jamais lus) : tout sélecteur qui doit utiliser un argument ou rendre une vraie valeur doit être implémenté.
2. Réexportations de bibliothèques externes : `Network` réexporte `libnetwork` (construite depuis `src/external/libnetwork`, issue d'Apple) ; `OpenGL` réexporte libGL/libGLU natifs et n'écrit que CGL.
3. Implémentations réelles écrites par Darling, de petite taille mais soignées, avec une méthode qu'on peut appeler « clean-room par niveaux de preuve » : des commentaires `QUIRK` citent une observation « boîte noire » sur macOS (niveau 2 : version de macOS mentionnée, test nommé dans `tests/src/`) ; les valeurs non observées sont documentées comme « frontière conservatrice » ou laissées à l'erreur. Frameworks lus : UIKit, OpenGLES, IOSurface, CoreVideo, CoreMedia, GLKit, OpenGL, UserNotifications, UTType/LSInfo.

### Dépendance vers l'hôte

- Chargement de bibliothèques hôtes ELF depuis du code Mach-O par la table `_elfcalls` du lanceur (`dlopen`, `dlsym`, `setenv` de la libc de l'hôte) : OpenGLES (libEGL, libGLESv2, libGLESv1_CM), OpenGL (libEGL), IOSurface (libc pour memfd/ioctl). C'est LE pont Mach-O -> hôte du projet.
- Mémoire de pixels partagée : IOSurface = objet mémoire partageable (memfd scellable ou shm) avec en-tête atomique ; transmis par fileport ; exportable en DMA-BUF.
- Entrées/affichage : UIKit repose sur AppKit (UIView est une NSView) : toute la gestion de fenêtres/événements est héritée de la pile Cocotron/AppKit (lot L) et non réimplémentée.

## Structures de données et interfaces clés

- `DarlingStubMethodSignature` / `DarlingStubForwardInvocation` (`src/include/darling-stub-forwarding.h`) : voir ci-dessus.
- `IOSurface` : `SharedHeader` (magic, version, dataOffset, allocSize, surfaceID, pixelFormat, planes, flags, seed et useCount atomiques) ; `MAX_PLANES` = 16 ; objet mémoire partagé par memfd ou shm ; fileport pour la transmission (`IOSurfaceObjC.m`, `dmabuf.c`).
- EAGL : `EAGLContext` (contexte EGL, config, sharegroup, pbuffer 1x1 ou sans surface), table renderbuffer -> couche, deux emplacements de pixels recyclés ; `gles-functions.c` généré : slots + trampolines assembleur arm64/x86_64 + wrappers d'arguments de pile arm64.
- CoreVideo : `CVBuffer` commun (largeur, hauteur, plans, IOSurface/mémoire, verrou, attachments) ; `CVPixelBuffer`, `CVPixelBufferPool`, caches de textures GL/GLES ; `CVDisplayLink` : fil par lien, état compté par références, période issue du mode d'affichage.
- CoreMedia : `CMTime` (value int64, timescale int32, flags, epoch), `CMTimeRange`, `CMFormatDescription`, `CMBlockBuffer`, `CMSampleBuffer` (vrais objets CF).
- UIKit : `UIView` : sous-classe d'`NSView` retournée ; `UIWindow` : crée une `NSWindow` hôte ; `UIApplication` : délégué de `NSApplication`.
- UserNotifications : classes de valeur + connexion XPC unique vers `usernoted`.
- LaunchServices : base SQLite `launchservices.db` (tables bundle, uti, uti_tag, uti_conforms, app_doc*, bundle_url_type*) alimentée par `launchservicesd` ; préférences utilisateur `LSHandlers` (domaine `com.apple.LaunchServices`).

## Flux détaillés

### Lancement d'une application UIKit de Darling
1. `UIApplicationMain(argc, argv, principal, delegate)` crée la `NSApplication` partagée, fait de l'`UIApplication` son délégué, instancie le délégué iOS par nom de classe.
2. `[NSApp run]` démarre ; à `applicationDidFinishLaunching:`, l'`UIApplication` appelle `application:didFinishLaunchingWithOptions:` du délégué iOS (options nulles).
3. Le délégué crée une `UIWindow` (qui crée une `NSWindow` hôte avec elle-même comme contenu), pose un `rootViewController` (sa vue est ajoutée et rattachée), `makeKeyAndVisible` met la fenêtre au premier plan.
4. Le dessin est celui d'AppKit : `UIView.drawRect:` remplit la couleur de fond ; `UILabel.drawRect:` dessine le texte par `NSString drawInRect:`.

### Présentation d'une image OpenGL ES (EAGL)
1. L'app crée un `EAGLContext` (EGL hôte, config RGBA8 avec pbuffer 1x1, sinon contexte sans surface) et rend dans un renderbuffer.
2. `renderbufferStorage:fromDrawable:` dimensionne le renderbuffer à la taille en pixels de la couche (bounds x scale) et mémorise la couche.
3. `presentRenderbuffer:` lit les pixels par glReadPixels (BGRA si l'extension est présente, sinon RGBA) dans un tampon recyclé, construit un `CGImage` (sans copie, libération par rappel) et le pose sur la couche (`setContents:`) sur le fil principal.
4. Les appels GL passent par des trampolines résolus au premier appel vers le GL de l'hôte ; les alias iOS (ex. discard framebuffer) sont traduits vers les noms hôte.

### Création et partage d'une IOSurface
1. `IOSurfaceCreate` : si le service IOKit existe, appel noyau ; sinon allocation en espace utilisateur : plans validés (débordements) et alignés (64 / pages 4096), objet partagé (memfd scellable sinon shm) avec en-tête.
2. `IOSurfaceCreateMachPort` enveloppe le descripteur dans un fileport ; `IOSurfaceLookupFromMachPort` le rouvre dans un autre processus, valide l'en-tête sur une copie privée, utilise seed et useCount en place.
3. `lock` : write-back des contenus GPU, début de l'accès CPU DMA-BUF (`DMA_BUF_IOCTL_SYNC`) ; `unlock` : fin d'accès, seed + 1 si écriture.
4. Le GPU importe le DMA-BUF exporté (`UDMABUF_CREATE`) : texture 2D sans copie (voir OpenGL).

### Cadencement d'un CVDisplayLink
Fil par lien -> période = 1/fréquence de l'écran (60 Hz par défaut) -> attente relative -> rappel avec horodatages (hôte, vidéo en ns) -> échéance suivante recalée (les images manquées sont sautées, pas rattrapées) ; moyenne mobile de la période mesurée.

### Identifiant dynamique de type (UTType)
`UTTypeCreatePreferredIdentifierForTag` : types déclarés portant le tag, sinon identifiant `dyn.` en base 32 d'une chaîne de bits (classe de tag, valeur, éventuel parent) ; forme propre à Darling (hexadécimal) pour ce que l'encodage ne sait pas écrire ; analyse inverse stricte.

### Notification locale (UserNotifications)
Construction du contenu et du déclencheur côté client -> message XPC `ADD` vers `usernoted` (contenu partiel) -> à l'échéance le démon envoie `WILL_PRESENT` ; le délégué choisit les options (réponse unique) ; clic -> `ACTION_INVOKED` -> `didReceiveNotificationResponse:`.

## Cas limites, pièges, choix non évidents

- UIKit de Darling : `viewWillAppear`/`viewDidAppear` sans paramètre `animated:` (écart avec iOS) ; `layoutIfNeeded` jamais appelé automatiquement ; `-window` d'NSView masque l'accessoire UIKit (`-uiWindow`) ; UIApplication ne gère ni scènes ni arrière-plan.
- EAGL : un rendu GL est présenté par LECTURE des pixels (pas de partage de textures) ; l'ABI Apple arm64 range les arguments de pile par taille, l'AAPCS64 hôte à 8 octets : un wrapper corrige seulement ce cas.
- IOSurface : les identifiants de surface utilisateur ne sont uniques que dans le processus ; une surface « volatile » n'est jamais purgée ; un en-tête partagé peut être écrit par n'importe quel détenteur : il est validé sur une copie privée.
- CoreVideo : le pilote GL de l'hôte ne sait pas lier de la mémoire à une texture : chaque appel du cache de textures GLES recopie les pixels ; Metal n'est pas implémenté ; `Unlock` avec des drapeaux différents du `Lock` renvoie une erreur mais déverrouille.
- OpenGL : un contexte ne peut pas être courant dans plusieurs fils sous EGL : états libre/lié/« garé » arbitrés par la run loop principale ; sur Wayland l'intervalle d'échange est géré en logiciel (sinon blocage d'une fenêtre masquée).
- Un contexte core 3.2 annonce GL 4.1 (comportement de macOS observé) ; GL_VENDOR/RENDERER sont ceux de l'hôte.
- CoreMedia : l'arrondi de conversion d'échelle et l'ordre de comparaison de CMTime ont des cas particuliers observés (QUIRK) à ne pas « corriger ».
- Les stubs renvoient zéro : une application qui dépend d'une vraie valeur flottante ou structure d'un stub obtient un résultat faux sans erreur visible (voir limite du gestionnaire de stubs).

## Leçons pour ipart

Analyse personnelle à partir de la lecture ; à valider avec les lots Wine (GDI/dibdrv, lot E) et Cocotron (lot L).

- Le travail de Darling sur UIKit prouve la faisabilité de la surface minimale (UIApplicationMain, UIWindow, UIViewController, UIView, UILabel, UIColor, UIFont, UIScreen) mais en s'appuyant sur AppKit ; ipart, qui n'a pas de toolkit hôte, doit réimplémenter ce même contrat sur un arbre de vues et un rastériseur logiciel propres, et y ajouter ce que Darling n'a pas : couches (CALayer), événements tactiles, gestes, animations, Auto Layout, scènes, cycle de vie.
- OpenGLES/EAGL : modèle pour fournir OpenGL ES : trampolines de résolution paresseuse vers un moteur GL hôte, contexte sans surface, présentation par lecture de pixels vers une image de couche, pont d'ABI arm64 (pile) ; pour ipart avec un CPU arm64 émulé, le pont natif/émulé doit convertir les arguments explicitement.
- IOSurface : modèle de « fenêtre = surface de pixels partagée » : objet mémoire partageable, en-tête atomique (seed), export DMA-BUF optionnel ; lien direct avec la surface de fenêtre de Wine (lot E).
- CVDisplayLink : modèle de CADisplayLink (période d'écran, images manquées sautées, horodatages hôte).
- CoreMedia/CMTime et GLKit : code portable tel quel (arithmétique), avec leurs cas limites.
- Gestionnaire de stubs : permet de faire démarrer des applications dont les frameworks ne sont que partiellement implémentés ; pour ipart, prévoir le même mécanisme (classes placeholder répondant à tout sélecteur avec zéro) avec traces pour mesurer ce qui manque ; attention à la limite flottants/structures.
- Méthode de preuve : reprendre la discipline « QUIRK + niveau de preuve + test nommé » pour les comportements d'iOS non documentés.
- À ne pas reproduire : s'appuyer sur AppKit pour UIKit ; copier les stubs mécaniques à grande échelle sans classification (le dépôt Darling en contient environ 17 000).

## Questions ouvertes

- 630 fichiers de code écrits par Darling restent à lire (voir la colonne « non lu ») : en priorité CoreServices (LaunchServices : LSOpen, LSRegister, launchservicesd, FSEvents, AppleEvents), ApplicationServices (CoreGraphics/HIServices/ColorSync), UIFoundation (hors parties Cocotron), WebKit, Carbon, dev-stubs, CloudKit, AVFoundation, VideoToolbox, Accelerate.
- Les en-têtes publics catalogués ne sont pas lus : on ignore quelles API sont déclarées mais non implémentées (hors stubs).
- `src/usernoted/` (démon de notifications) et `src/external/libnetwork` : hors périmètre de ce lot.
- Les tests cités (`tests/src/uikit_*.m`, `glkit_math.c`, tests CoreMedia/CoreVideo) ne sont pas dans le périmètre : leur contenu n'est pas vérifié.

---

# Annexe : journal de lecture par framework

## frameworks/UIKit (README, CMakeLists.txt, src/*.m, src/UIKitPrivate.h, include/UIKit/*.h : lus en entier)
- Nature : implémentation RÉELLE et originale (licence Darling, démarche « clean-room » indiquée dans le README, spécification = documentation publique d'Apple) d'un sous-ensemble minuscule d'UIKit, construit au-dessus de l'AppKit de Darling (donc d'AppKit/Cocotron, lot L). Installé dans /System/iOSSupport, 64 bits uniquement (`DARLING_LIB_64BIT_ONLY`), compilé en ARC, dépend de Foundation, AppKit, CoreGraphics, objc, system. Les en-têtes déclarent explicitement « surface compatible au niveau source, pas un portage du framework d'Apple » : une classe n'apparaît que lorsqu'elle est implémentée.
- Classes présentes : UIResponder, UIApplication (+ UIApplicationDelegate, UIApplicationMain), UIScreen, UIColor, UIFont, UIView, UIViewController, UIWindow, UILabel, et les valeurs de layout NSCollectionLayoutDimension / Size / Spacing / EdgeSpacing. Rien d'autre : pas d'UIButton, UIImage, UIImageView, UITableView/UICollectionView, UIGestureRecognizer, UITouch/UIEvent, UINavigationController, UIStackView, contraintes Auto Layout, animations (UIView animate), safe area, trait collections, ni scène (UIScene).
- Principe central : UIView EST une NSView (héritage direct de NSView), il n'y a pas de compositeur séparé : l'arbre de vues UIKit est l'arbre de vues du contenu de la fenêtre hôte. Le système de coordonnées est retourné (`isFlipped` = OUI : origine en haut à gauche). Écart assumé avec iOS : `-window` d'NSView existe déjà avec un autre type, donc la fenêtre UIKit hôte est exposée en interne comme `-uiWindow`.
- UIResponder : chaîne de répondeurs minimale : `nextResponder` / `setNextResponder:` (ivar), `canBecomeFirstResponder` renvoie NON par défaut, `becomeFirstResponder` ne réussit que si `canBecomeFirstResponder` ; `resignFirstResponder` renvoie toujours OUI ; aucun traitement d'événements (touches, mouvements) ni d'actions.
- UIApplication : singleton paresseux ; le délégué iOS est stocké dans une variable statique (pas une propriété forte de l'instance : `assign`) ; `applicationState` renvoie toujours Active ; `run` appelle `[NSApp run]`. UIApplication adopte NSApplicationDelegate : `applicationDidFinishLaunching:` appelle `application:didFinishLaunchingWithOptions:` du délégué iOS avec des options nulles (nil), `applicationWillTerminate:` relaie, `applicationShouldTerminate:` renvoie « terminer maintenant » (pas de repli sur la logique « dernière fenêtre fermée » d'AppKit). `UIApplicationMain(argc, argv, principalClassName, delegateClassName)` : ignore argc/argv/principalClassName (comme iOS le fait de la classe principale à peu près), crée NSApplication partagée, fait de l'UIApplication le délégué d'NSApp, instancie le délégué iOS PAR NOM (NSClassFromString) si fourni, puis lance `[NSApp run]` dans un autorelease pool ; ne revient qu'à la fin de l'application ; renvoie 0. Aucun support de storyboard ni d'état de cycle de vie (background/inactive), de scènes, d'URL, de notifications.
- UIScreen : singleton `mainScreen` ; `bounds` = frame de l'NSScreen principal (repli 1024x768 si aucun écran) en origine (0,0) ; `scale` = backingScaleFactor (repli 1.0, > 0 forcé) ; `nativeBounds` = bounds x scale. Pas de brightness, de modes d'écran, ni de rotation.
- UIColor : stocke RVBA (CGFloat) ; constructeurs colorWithRed/White, couleurs nommées (noir, blanc, clair, rouge, vert, bleu), `colorWithAlphaComponent:`, composantes ; `-nsColor` (catégorie privée « DarlingPrivate ») -> NSColor calibré RVB ; `set` et `setFill` appellent ceux de l'NSColor. Pas de colorspace, de couleurs système, de dynamic colors.
- UIFont : stocke taille, nom, gras (booléens) ; `systemFontOfSize:`, `boldSystemFontOfSize:`, `fontWithName:size:` (le nom n'est pas validé) ; `ascender`/`descender` délèguent à l'NSFont correspondant ; `-nsFont` (privé) : NSFont nommée si elle existe, sinon police système (grasse ou non). Pas de styles dynamiques, de tailles Dynamic Type, ni de descripteurs.
- UIView : drapeau `_uiNeedsLayout` (initialement OUI) ; `setBackgroundColor:` redessine (`setNeedsDisplay:YES`) ; `drawRect:` remplit le rectangle avec la couleur de fond (setFill + NSRectFill) ; `addSubview:` (surcharge d'NSView) rattache récursivement la sous-vue à la fenêtre UIKit (`attachToWindow:`) si la vue parente en a une, et marque la mise en page à refaire ; `setNeedsLayout` / `layoutIfNeeded` / `layoutSubviews` (vide) : mise en page paresseuse déclenchée à la demande, mais personne n'appelle `layoutIfNeeded` automatiquement dans le code lu (ni AppKit ni la fenêtre) : il appartient à l'appelant. Pas de layer (CALayer), de hitTest, de transformations, d'animations, de clipping, de tag, d'alpha, de hidden (utilisé via NSView).
- UIWindow : sous-classe d'UIView ; à l'init, crée UNE NSWindow hôte (style Titled, backing Buffered, `defer:NO`, jamais libérée à la fermeture), titre = nom du processus (« les sondes de lancement et le gestionnaire de fenêtres identifient la surface »), `setContentView:self`, masque d'autoredimensionnement largeur/hauteur, frame (0,0,w,h) ; `dealloc` retire le contentView ; `setRootViewController:` : retire l'ancienne vue racine, pose la vue du contrôleur au bounds de la fenêtre, l'ajoute et la rattache (`attachToWindow:`) ; `makeKeyAndVisible` : `setHidden:NO` + `makeKeyAndOrderFront:` sur la NSWindow ; `makeKeyWindow`. Aucune gestion de niveau, de scène, de rotation, de clavier, de barre d'état.
- UIViewController : vue créée paresseusement par `-view` : appelle `loadView` (crée une UIView 0x0), puis `viewDidLoad` ; `viewWillAppear`/`viewDidAppear` : crochets vides SANS arguments `animated:` (écart avec iOS : seuls les noms sans paramètre existent), jamais appelés par le code lu ; `title` copiée. Pas de containment (parent/enfants), de présentation modale, de navigation, de rotation.
- UILabel : propriétés text (copie), textColor, font, textAlignment (NSTextAlignment d'AppKit) ; défauts : noir, police système 17, alignée à gauche ; chaque setter redessine ; `drawRect:` dessine le fond puis le texte via `NSString drawInRect:withAttributes:` (attributs police NSFont + couleur NSColor) ; `sizeThatFits:` mesure via `sizeWithAttributes:` (taille du texte sur une ligne, sans largeur contrainte ni retour à la ligne) ; `(0,0)` si le texte est vide. Pas de numberOfLines, lineBreakMode, adjustsFontSizeToFitWidth, attributedText, intrinsicContentSize.
- UICollectionViewCompositionalLayout.h/.m : seulement les « valeurs de layout » : `NSCollectionLayoutDimension` (types absolu, estimé, fraction de largeur, fraction de hauteur ; valeur finie et non négative exigée, sinon exception NSInvalidArgumentException ; `init` et `new` interdits par exception : on passe par les fabriques), `NSCollectionLayoutSize` (deux dimensions obligatoires de la bonne classe), `NSCollectionLayoutSpacing` (fixe ou flexible ; valeur finie, négative autorisée), `NSCollectionLayoutEdgeSpacing` (4 bords, chacun nul ou un spacing). Tous copiables en retournant `self` (immuables). Politique de validation marquée « frontière conservatrice (échelon 6) » : le comportement exact d'Apple pour entrées invalides n'est pas observé. Items, groupes, sections et le layout lui-même NON implémentés ; aucune valeur de constante devinée (le README précise : « aucun contrat privé d'UIKit, ni valeur de constante devinée »).
- Documentation et tests : le README évoque `tests/src/uikit_layout_values.m` (cherche les classes à l'exécution, charge UIKit depuis le chemin iOSSupport installé) et `tests/src/uikit_hello_window.m` (appli iOS-like : délégué, fenêtre, contrôleur, label ; nécessite un affichage).
- Pour ipart : c'est la preuve de concept la plus proche de l'objectif d'ipart (iOS sur autre hôte) dans Darling : mêmes noms et même schéma délégué/fenêtre/contrôleur/vue, mais l'architecture est « UIKit = habillage d'AppKit », donc l'hôte est un toolkit complet (NSWindow + NSView). Pour ipart (fenêtre hôte réduite à une surface de pixels + entrées), il faut la même surface d'API, mais implémentée sur un arbre de vues/couches propre et un rastériseur logiciel, pas sur AppKit. Les écarts relevés (viewWillAppear sans paramètre, window/uiWindow, pas de CALayer) montrent les pièges de la stratégie « UIView = NSView ».

## frameworks/Network (CMakeLists.txt, src/Network.m lus en entier ; 94 fichiers src/*.m = stubs de classes identiques, catalogués)
- CMake : framework « FAT » (toutes architectures), dépendances system/objc/Foundation ; `reexport(Network libnetwork ...)` réexporte la bibliothèque `libnetwork.dylib` construite depuis `src/external/libnetwork` (donc le vrai code Network.framework vient d'une source externe issue d'Apple, hors périmètre/exclue) : le dossier ne contient que l'habillage et les classes Objective-C d'API privée en stubs.
- Network.m : constructeur qui active la trace des stubs si la variable d'environnement STUB_VERBOSE existe (`verbose`) ; deux VRAIES fonctions : `NWCreateDispatchDataFromNSData` (NSData -> dispatch_data_t par copie via la destruction par défaut ; nil -> NULL) et `NWCreateNSDataFromDispatchData` (dispatch_data_t -> NSData : alloue un tampon d'un seul bloc puis `dispatch_data_apply` y copie chaque région à son offset, NSData prend possession du tampon) ; 28 autres fonctions C sont des stubs (NWMonitorStatusToString, nombreux NWPB*ReadFrom = lecteurs protobuf, updateOSLogPlistFromLevel...) qui renvoient NULL après une trace optionnelle.
- Pour ipart : confirme qu'ipart devra écrire sa propre pile réseau pour `Network.framework` (NWConnection, NWListener, NWPathMonitor...) : Darling n'en fournit pas le comportement, il réexporte une bibliothèque externe.

## frameworks/OpenGLES (CMakeLists.txt, EAGLContext.m, gles-functions.h, gen-gles-functions.py, gen-gles-headers.py lus en entier ; gles-functions.c = généré, catalogué ; en-têtes ES1/ES2/ES3 gl.h, glext.h, gltypes.h = dérivés des en-têtes Khronos, catalogués)
- Rôle : OpenGL ES d'iOS, UNIQUEMENT 64 bits (x86_64 et arm64), implémenté au-dessus de l'EGL et de l'OpenGL ES de l'HÔTE (Mesa sous Linux, pilote du téléphone sous Android). Chargé via IOSSUPPORT (/System/iOSSupport). Dépend de Foundation, CoreGraphics, QuartzCore (CALayer), objc, system, et du répertoire d'inclusion `elfcalls` du lanceur (src/startup/mldr/elfcalls) : c'est la voie par laquelle le code Mach-O appelle dlopen/dlsym de l'hôte ELF (`_elfcalls->dlopen/dlsym`).
- Chargement des bibliothèques hôtes (`egl_load`, une seule fois par dispatch_once) : libEGL.so(.1), libGLESv2.so(.2), libGLESv1_CM.so(.1) ; résout 13 fonctions EGL par dlsym ; choisit un affichage : si l'extension cliente EGL_MESA_platform_surfaceless existe, `eglGetPlatformDisplay(SURFACELESS)` (aucun serveur X nécessaire), sinon `eglGetDisplay(défaut)` ; initialise, lie l'API OpenGL ES ; sinon journalise et échoue.
- Entrées GL : `gles-functions.c` est GÉNÉRÉ (gen-gles-functions.py, depuis les en-têtes Khronos GLES, GLES2, GLES3, jusqu'à gl32) : pour chaque fonction, un « slot » {adresse, nom} et un TRAMPOLINE assembleur (arm64 : adrp/add dans x16 puis branchement au trampoline commun ; x86_64 : lea dans r11 puis saut) qui, au premier appel, sauve tous les registres d'arguments (x0-x8, q0-q7 sur arm64 ; rdi, rsi, rdx, rcx, r8, r9, rax [nombre de registres vectoriels pour les appels variadiques], xmm0-7 sur x86_64), appelle `gles_resolve` pour trouver la fonction de l'hôte, restaure les registres et saute à la fonction (les arguments restent donc dans leurs registres : une seule forme couvre toutes les signatures). EXCEPTION arm64 : si une fonction a des arguments sur la pile, l'ABI d'Apple les range par taille alors que l'AAPCS64 de l'hôte leur donne 8 octets chacun : le générateur calcule les décalages de pile (apple vs aapcs, en comptant 8 registres entiers et 8 flottants) et, quand ils diffèrent, produit un wrapper C qui repasse les arguments de pile en valeurs de 8 octets (`gles_stack_gp`/`gles_stack_fp`). C'est le seul pont d'ABI nécessaire entre le code iOS arm64 et les bibliothèques hôtes AAPCS64 : à connaître pour ipart (émulation arm64 sur hôte x86_64 : les conventions Apple/AAPCS doivent être réconciliées, ici seulement pour la pile).
- `gles_resolve` : cherche d'abord un cas spécial (`glResolveMultisampleFramebufferAPPLE` implémenté localement : blit du framebuffer de lecture entier vers celui de dessin, en lisant largeur/hauteur du renderbuffer lié, au filtre NEAREST), puis `gles_lookup` (dlsym sur GLESv2, puis GLESv1, puis eglGetProcAddress), puis une table d'alias iOS -> hôte (glDiscardFramebufferEXT -> glInvalidateFramebuffer, Apple multisample -> standard/EXT, glFenceSyncAPPLE -> glFenceSync, glMapBufferRangeEXT, glBindVertexArrayOES... etc.), puis le même nom sans suffixe OES/EXT (fonctions devenues cœur) ; si introuvable : journalise et prend `gles_missing` (assembleur : renvoie 0 / 0.0). Adresse publiée par stockage atomique à sémantique release.
- EAGLContext : `initWithAPI:` (1, 2 ou 3) / `initWithAPI:sharegroup:` ; sélectionne une config EGL RGBA8 avec pbuffer (surface 1x1) pour le type de rendu demandé ; si le pbuffer n'existe pas (plateformes sans surface) : contexte SANS surface (KHR_surfaceless_context) ; le « sharegroup » (EAGLSharegroup) mémorise le premier contexte créé du groupe, auquel les suivants se partagent (`eglCreateContext` avec contexte partagé) ; destruction : le contexte « maître » du groupe reste en vie tant que d'autres existent. Contexte courant : clé pthread par thread (setCurrentContext retient le contexte courant comme sur iOS) ; `makeCurrent` sur la pbuffer. `debugLabel`, `multiThreaded` : simple stockage.
- Présentation : comme sur iOS l'application dessine dans un renderbuffer à elle ; `renderbufferStorage:fromDrawable:` (la CAEAGLLayer) dimensionne le renderbuffer lié à la taille en PIXELS de la couche (bounds x contentsScale, floor ; format RGBA8 par défaut, RGB565 ou SRGB8_ALPHA8 [ES3 seulement] selon les propriétés du drawable) et mémorise la couche pour ce renderbuffer (table renderbuffer -> couche). `presentRenderbuffer:` (et les variantes atTime/afterMinimumDuration, qui l'ignorent) : lit les pixels du renderbuffer (par un framebuffer de lecture privé, en sauvegardant/restaurant le framebuffer lié, l'alignement de paquetage, et en ES3 le tampon de paquetage et la longueur de ligne), préfère GL_BGRA_EXT (extension EXT_read_format_bgra : c'est l'ordre natif de la fenêtre, donc la copie est directe) et sinon RGBA ; construit un CGImage (CGDataProvider avec rappel de libération ; masque alpha « NoneSkipFirst/Last » si la couche est opaque, sinon prémultiplié ; ordre d'octets 32Little pour BGRA, 32Big pour RGBA) ; `[layer setContents:image]` sur le thread principal (dispatch_async sinon). Les pixels sont recyclés : deux emplacements de rechange (os_unfair_lock) car une image de frame fait des mégaoctets et la mémoire neuve est mise à zéro page par page.
- Conséquences : le rendu GL passe par une LECTURE des pixels (glReadPixels) puis une image CoreGraphics, pas par un partage de textures : fonctionnellement correct mais coûteux ; les pixels lus sont « bas vers haut » (celle de GL), donc l'inversion verticale relève de la couche (contenu) ou de la matrice de la couche, non gérée ici de façon visible dans ce fichier.
- Pour ipart : modèle direct pour fournir EAGLContext/OpenGLES sans GPU dédié : (1) trampolines de résolution paresseuse vers les fonctions d'un moteur GL hôte (ou d'un rasteriseur logiciel de type llvmpipe/Mesa) ; (2) contexte sans surface + lecture des pixels vers une image de couche ; (3) pont d'ABI de la pile arm64 pour les appels natifs. Si ipart émule le CPU arm64, les appels vers des fonctions hôtes devront passer par un pont (trampoline de transition émulé -> natif) qui convertit explicitement les arguments plutôt que de sauter, car les registres de l'émulateur ne sont pas ceux du CPU hôte.

## frameworks/UserNotifications (CMakeLists.txt + 17 fichiers src/*.m lus en entier ; 25 autres fichiers src/*.m listés dans CMake = stubs de classes identiques, catalogués)
- Nature : implémentation réelle des classes de données de UserNotifications (valeurs immuables/mutables, NSSecureCoding, NSCopying) + `UNUserNotificationCenter` branché sur un DÉMON Darling `usernoted` (dossier `src/usernoted/`, hors périmètre de ce lot) par XPC. Gestion mémoire manuelle (retain/release/autorelease, pas d'ARC). Dépend de system, objc, Foundation ; en-tête privé partagé `usernoted_protocol.h` (clés et opérations de messages).
- Classes de valeur : UNNotificationContent (16 propriétés : title, subtitle, body, badge, sound, categoryIdentifier, threadIdentifier, userInfo, attachments, launchImageName, interruptionLevel [défaut Active], summaryArgument(+Count), targetContentIdentifier, relevanceScore, filterCriteria ; copie, mutableCopy, encodage clé par clé), UNMutableNotificationContent (setters avec copie), UNNotificationRequest (identifier, content, trigger), UNNotification (request + date, par défaut maintenant), UNNotificationResponse (+ identifiants d'action `com.apple.UNNotificationDefaultActionIdentifier` / `...DismissActionIdentifier`) et UNTextInputNotificationResponse (userText), UNNotificationAction/UNTextInputNotificationAction, UNNotificationCategory (identifier, actions, intentIdentifiers, options), UNNotificationAttachment (valide URL non nulle sinon erreur UNErrorDomain code 1 ; identifiant UUID par défaut ; type = extension du fichier), UNNotificationSound (nom, volume, critique), UNNotificationSettings (valeurs par défaut : autorisé, son/badge/alerte/centre/écran verrouillé activés, CarPlay et alertes critiques désactivés, style bannière, aperçus toujours), triggers UNNotificationTrigger / UNTimeIntervalNotificationTrigger (nextTriggerDate = maintenant + intervalle) / UNCalendarNotificationTrigger (nextTriggerDate = date depuis les composantes dans le calendrier courant).
- UNUserNotificationCenter : singleton `currentNotificationCenter` ; connexion XPC unique par processus vers le service Mach `USERNOTED_MACH_SERVICE` (surchargeable par la variable d'environnement `USERNOTED_SERVICE_ENV`) créée paresseusement et dotée d'un gestionnaire d'événements pour les messages entrants du démon ; à l'ouverture, un message « check-in » transmet identifiant de bundle (ou nom de processus), chemin du bundle et de l'exécutable. Opérations : demande d'autorisation (le démon répond ; le résultat renvoyé à l'app est toujours « accordé », sans erreur), `getNotificationSettings` (objet par défaut, sur la file principale), `addNotificationRequest` (sérialise identifiant, titre, sous-titre, corps, catégorie ; niveau d'interruption -> urgence 0 passif / 1 actif / 2 critique pour time-sensitive et critical ; première pièce jointe fichier -> chemin d'image ; son -> nom ou « default » ; actions de la catégorie [identifiant puis titre] et drapeau « custom dismiss » ; déclencheur : type 1 intervalle (+ répétition), 2 calendrier (date d'échéance en secondes epoch), 0 aucun ; `IS_NSUSER` faux), pending/delivered : requêtes `GET_PENDING`, `REMOVE_PENDING`, `REMOVE_ALL_PENDING`, `GET_DELIVERED`, `REMOVE_DELIVERED`, `REMOVE_ALL_DELIVERED` filtrées par bundle ; catégories stockées en ASSOCIATED OBJECT sur le centre, protégé par @synchronized ; `supportsContentExtensions` = NON.
- Messages entrants du démon : WILL_PRESENT (la notification va être présentée) : sur la file principale ; si l'app n'est pas active (NSApp lu par dlsym sans être créé : un outil en ligne de commande n'est pas actif) -> réponse « pas au premier plan, options 0 » ; si le délégué n'implémente pas `willPresentNotification:withCompletionHandler:` -> « premier plan, options 0 » (silence, comme le défaut documenté) ; sinon appelle le délégué et répond une seule fois avec les options choisies (garde `replied`) ; ACTION_INVOKED (l'utilisateur a cliqué) : reconstruit notification et réponse (« default » -> identifiant d'action par défaut) puis appelle `didReceiveNotificationResponse:withCompletionHandler:` du délégué sur la file principale.
- Limites : pas de persistance côté client (tout est dans le démon), contenus partiels transmis au démon (userInfo, badge, thread id, sous-titre de pièces jointes non transmis), `getPendingNotificationRequests` ne reconstruit que des déclencheurs d'intervalle, aucune vérification de l'autorisation réelle.
- Pour ipart : modèle d'architecture (classes de valeur locales + service séparé par IPC pour la livraison) ; sur ipart la livraison hôte (notification de bureau ou aucune) peut être un simple message vers l'hôte ; reprendre les valeurs par défaut du settings (autorisé) évite que les apps bloquent en attente d'autorisation.

## frameworks/IOSurface (CMakeLists.txt, src/IOSurfaceObjC.m, api.m, dmabuf.c, dmabuf.h, linux_dmabuf.h lus en entier ; constants.m et stubs.m = constantes et stubs, catalogués)
- Rôle : surfaces de pixels partageables entre processus et avec le GPU. Dépend de system, objc, Foundation, IOKit ; framework FAT ; dmabuf.c appelle la libc DE L'HÔTE par le chargeur ELF (`_elfcalls->dlopen/dlsym`).
- Deux chemins d'allocation : (1) si le service IOKit `IOSurfaceRoot` existe (`g_surfaceService`, trouvé par IOServiceNameMatching) : sérialisation binaire des propriétés (IOCFSerialize) et appel de méthode `kIOSurfaceMethodCreate`, réponse <= 3500 octets, validée (taille minimale, 1 à 16 plans, adresse non nulle) ; (2) sinon, ou si la réponse est invalide : allocation EN ESPACE UTILISATEUR (`_initWithUserSpaceProperties:`). C'est le chemin utile sous Linux : pas de noyau Darwin.
- Allocation en espace utilisateur : les plans sont décrits par kIOSurfacePlaneInfo (jusqu'à `MAX_PLANES` = 16) ou par largeur/hauteur/octets par élément du niveau supérieur (plan unique, 4 octets par élément par défaut) ; `readPlane` valide chaque plan avec protection contre les débordements 32/64 bits (largeur, hauteur, octets par élément non nuls et <= UINT32_MAX, bytesPerRow >= largeur x élément, offset >= minimum), applique l'alignement Darling (propres contraintes de Darling, pas des valeurs de macOS : lignes et plans sur 64 octets, allocation en pages de 4096 : `IOSurfaceGetPropertyAlignment`/`IOSurfaceAlignProperty`). La mémoire vit dans un objet mémoire PARTAGEABLE : `createSharedObject` essaie d'abord un memfd scellable exportable en DMA-BUF (voir plus bas), sinon `shm_open` unique puis `shm_unlink` immédiat ; l'objet commence par un en-tête `SharedHeader` (432 octets : magic 'ISRF', version 1, dataOffset [une page], allocSize, surfaceID, pixelFormat, planeCount, drapeaux planar / pixel-size-casting / global, 16 plans, puis seed et useCount ATOMIQUES mis à jour en place par tous les processus qui mappent la surface) ; les plans commencent à dataOffset. Sans objet partagé (échec) : mapping anonyme privé (la surface fonctionne mais n'est plus transmissible). Identifiants de surface (`nextUserSpaceID`) uniques seulement DANS LE PROCESSUS.
- Transmission entre processus : `IOSurfaceCreateMachPort` enveloppe le descripteur de l'objet partagé dans un FILEPORT (`fileport_makeport`) ; `IOSurfaceLookupFromMachPort` fait l'inverse (`fileport_makefd`) puis `_initWithSharedObject:` (lit l'en-tête par `pread`, le valide sur une COPIE PRIVÉE car n'importe quel processus tenant l'objet peut l'écrire : magic, version, plans, alignement de page, tailles, débordements ; copie la géométrie ; n'utilise en place que seed et useCount) ; variantes XPC : l'objet XPC porte le port Mach (`xpc_mach_send`). `kIOSurfaceIsGlobal` : registre global par processus (liste chaînée sous mutex, chaque entrée garde son propre descripteur dupliqué et un compteur de références) pour `IOSurfaceLookup(id)` : sans IOSurfaceRoot, seules les surfaces créées dans le processus sont trouvées. `isEqual:` compare les identifiants puis (device, inode) des objets partagés, car deux processus peuvent produire le même identifiant.
- Verrouillage et contenu : `lockWithOptions` fait d'abord `writeBackGPUContents` (rappels GPU enregistrés par `_IOSurfaceSetGPUCallbacks`, jusqu'à 4 API GPU, publiés atomiquement ; garde thread-local contre la récursion), appelle `IOSurfaceRoot` seulement pour les surfaces non utilisateur, puis ouvre une fenêtre d'accès CPU DMA-BUF (`DMA_BUF_IOCTL_SYNC` START, lecture ou lecture-écriture) ; `unlock` la ferme puis, pour un verrou en écriture, incrémente atomiquement le seed (contenu modifié) ; renvoie le seed. Compteurs d'usage : local par objet (`localUseCount`) et global partagé (`useCount` atomique incrémenté à la première utilisation locale, décrémenté à la dernière). Attachments (dictionnaire mutable sous @synchronized ; `IOSurfaceCopyValue` renvoie un objet retenu). Purgeabilité : l'état est enregistré mais le contenu d'une surface volatile n'est JAMAIS supprimé (permis par le contrat). `IOSurfaceGetPlaneCount` renvoie 0 pour une surface non planaire (alors qu'un plan existe en interne).
- DMA-BUF (dmabuf.c) : option de défauts `org.darlinghq.iosurface` / clé `DMABuf` (booléen, vrai par défaut) ; sonde unique : libc.so.6 de l'hôte (memfd_create, fcntl, ioctl, open) et ouverture de `/dev/udmabuf` ; si disponible, les surfaces vivent dans un memfd scellable ; l'export (`_IOSurfaceDMABufExport`) pose le sceau « ne peut pas rétrécir » (F_SEAL_SHRINK) puis `UDMABUF_CREATE` (décalage et taille multiples de la page) : le GPU importe le DMA-BUF, le CPU continue d'utiliser son mapping du memfd, SANS copie. `_IOSurfaceGetDMABuf(surface, plan, out)` renvoie fd, taille, décalage et pas de ligne (une seule exportation par surface, sous mutex). Les valeurs Linux (ioctl, drapeaux) sont écrites à la main dans `linux_dmabuf.h` (les en-têtes Linux ne peuvent pas être inclus dans le SDK Darwin ; ABI noyau stable).
- Pour ipart : modèle direct de « tampon de pixels partagé avec l'hôte » : une surface = un objet mémoire partageable (memfd ou shm) + en-tête atomique (seed, useCount) + export optionnel DMA-BUF pour le GPU ; pour ipart, la fenêtre hôte, réduite à une surface de pixels, peut mapper le même memfd ; le seed sert de signal de « contenu modifié » (équivalent d'un dirty flag cross-process) ; l'alignement (64 / 4096) et les contrôles anti-débordement sont à reprendre.

## frameworks/CoreVideo (CMakeLists.txt, src/CVDisplayLink.mm, CVInternal.h, CVMetalTexture.c, CVOpenGLESTextureCache.c, CVOpenGLTextureCache.c, CVPixelBuffer.c, constants.c lus en entier)
- Dépend de system, Foundation, CoreGraphics, IOSurface, OpenGL, cxx ; version 1.5.0. Les types de buffers sont de VRAIS objets CF (`_CFRuntimeRegisterClass`), donc CFRetain/CFRelease/CFGetTypeID fonctionnent dessus.
- CVBuffer (`CVInternal.h`) : un état commun à tous les buffers d'image (largeur, hauteur, format, jusqu'à 3 plans {largeur, hauteur, octets par ligne, offset}, taille de données, mémoire ou IOSurface retenue, verrou + compteur de verrouillage + drapeaux du premier verrou, pool d'origine retenu, deux dictionnaires d'attachments) placé EN TÊTE des autres classes (textures) pour partager les fonctions d'attachments.
- CVPixelBuffer : formats créables : 32ARGB, BGRA, RGBA, ABGR, 24RGB, 24BG, L008, 8Indexed, RGhA (RGBA 16 bits flottants), 2vuy, yuvs, 420v, 420f (2 plans), y420 (3 plans) avec sous-échantillonnage par plan ; disposition : chaque plan commence sur 64 octets (ou la valeur de `kCVPixelBufferBytesPerRowAlignmentKey`), contrôles de débordement ; le tampon est soit en mémoire (posix_memalign 64, mis à zéro), soit dans une IOSurface : la clé `kCVPixelBufferIOSurfacePropertiesKey` (même avec dictionnaire vide) ou `CVPixelBufferCreateWithIOSurface` (la surface décide taille et format ; l'agencement est relu de la surface) ; `CreateWithBytes` enveloppe les octets de l'appelant (jamais IOSurface, avec callback de libération) ; `CreateWithPlanarBytes` non implémenté (renvoie un format invalide). L'adresse de base n'est disponible que SOUS VERROU : le premier `LockBaseAddress` verrouille l'IOSurface (lecture seule ou non), les suivants ne font que compter, le dernier `Unlock` termine le verrou de surface avec les drapeaux du premier. QUIRK documenté dans le code : un Unlock dont le drapeau lecture seule diffère de celui du premier Lock renvoie une erreur (mais déverrouille quand même) ; preuve : observation boîte noire sur macOS (niveau 2 de la méthode « clean-room » de Darling), sondes et tests nommés dans le code. Attachments : deux dictionnaires (propageant / non propageant), un verrou global, `PropagateAttachments`. Espace colorimétrique à partir des attachments (CGColorSpace attaché, sinon primaires 709/2020, sinon RGB périphérique). Tables de points de code ITU-T H.273 pour primaires, fonction de transfert, matrice YCbCr, avec un QUIRK : un point de code sans constante nommée donne une chaîne synthétisée « Préfixe#nombre » (cache global, durée de vie du processus), 0 et 2 donnent NULL, une chaîne inconnue donne 2. Zone propre : ouverture centrée, décalages. CVPixelBufferPool : sans recyclage : alloue à la demande, compte les tampons encore vivants, applique le seuil d'allocation (`kCVReturnWouldExceedAllocationThreshold`), Flush est sans effet.
- CVOpenGLTextureCache (macOS) : textures GL_TEXTURE_RECTANGLE ; un tampon dans une IOSurface devient le stockage de la texture via `CGLTexImageIOSurface2D` (partage mémoire), un tampon en mémoire est copié ; textures retournées (`IsFlipped` vrai, coordonnées de texture en pixels, ligne 0 = haut de l'image). Formats : BGRA, 32ARGB, RGBA, ABGR, 24RGB, 24BG, L008, RGhA.
- CVOpenGLESTextureCache (iOS-support) : pour contextes EAGL ES2/ES3 (pas ES1) ; OpenGLES n'existe qu'en 64 bits alors que CoreVideo a des tranches 32 bits : CoreVideo trouve donc `/System/iOSSupport/.../OpenGLES.framework`, les fonctions GL et la classe EAGLContext À L'EXÉCUTION (dlopen, dlsym, objc_msgSend). Le pilote GL de l'hôte ne sait pas lier la mémoire du tampon à une texture : CHAQUE `CreateTextureFromImage` COPIE les pixels courants du plan dans la texture (re-téléversement à chaque appel) ; lignes passées à GL sans bourrage (rangées compactes), échange rouge/bleu pour BGRA lu en RGBA ; cache d'entrées (tampon, plan, cible, formats) avec compteur d'usage et âge maximal (défaut 1 s, `kCVOpenGLESTextureCacheMaximumTextureAgeKey`), éviction ; le contexte du cache est rendu courant puis restauré ; cible RENDERBUFFER non supportée ; formats de plans : BGRA/RGBA (4 octets), L008 (1), 420v/420f (plan 0 : 1 octet ; plan 1 : 2 octets).
- CVMetalTexture : non implémenté : toute création de cache ou de texture renvoie `kCVReturnUnsupported` (après contrôle des arguments).
- CVDisplayLink (réellement implémenté) : un fil dédié par lien, une exécution du rappel par période de rafraîchissement de l'écran courant ; état séparé compté par références (le lien peut être détruit pendant que le fil termine ; la libération du dernier lien en marche l'arrête) ; période = 1/fréquence de rafraîchissement du mode d'affichage (60 Hz par défaut si inconnue ou < 1) ; `generation` incrémentée à chaque start/stop pour qu'un fil retardataire sorte ; attente par `pthread_cond_timedwait_relative_np` ; les images manquées sont SAUTÉES (échéance recalée sur un multiple de la période) et non délivrées en rafale ; période mesurée = moyenne mobile 0,9 / 0,1 ; horodatages : hôte (mach_absolute_time) et temps vidéo en nanosecondes (échelle 1e9), `inOutputTime` = échéance + une période ; `stop` attend la fin d'un rappel en cours sauf appel depuis le fil du lien ; `SetCurrentCGDisplayFromOpenGLContext` retrouve l'écran de la fenêtre dont le CGLContext correspond. Création par écrans CG, actifs, masque d'écrans OpenGL.
- Pour ipart : CVDisplayLink et le téléversement par copie sont directement réutilisables comme modèle de cadencement de rendu (CADisplayLink) et de passage d'images caméra/vidéo vers GL ; le choix « copie à chaque appel » est un compromis explicite dû à l'absence de liaison mémoire-texture sur l'hôte.

## frameworks/CoreMedia (CMakeLists.txt, src/CMCore.c, src/CMTime.c, src/CMTimeRange.c lus en entier ; src/CoreMedia.c et un autre fichier = stubs de fonctions, catalogués)
- Implémentation propre (aucun code Apple) des types de base : tous les objets sont de vrais objets CF (`CM_CLASS` / `CM_NEW` autour de `_CFRuntimeRegisterClass` et `_CFRuntimeCreateInstance`). CMFormatDescription : type de média, sous-type, extensions (copie du dictionnaire), dimensions vidéo, AudioStreamBasicDescription, disposition de canaux et « magic cookie » copiés ; égalité = mêmes type, sous-type, extensions et paramètres ; création depuis un CVImageBuffer (extensions = attachements propagés du tampon), `MatchesImageBuffer`, extraction des ensembles de paramètres H.264 depuis un atome avcC (jusqu'à 64, longueur d'en-tête NAL). QUIRK : une disposition ou un cookie avec une taille non nulle et un pointeur NULL n'est pas une erreur (observé sur macOS 10.14.4 et 26.7.3, niveau 2 « boîte noire », test nommé). CMBlockBuffer : un seul bloc mémoire (+ offset et longueur de données), alloué par un allocateur CF ou une source personnalisée (`AllocateBlock`/`FreeBlock`), allocation différée ou immédiate (`kCMBlockBufferAssureMemoryNowFlag`), contrôles de bornes, `CopyDataBytes`, `FillDataBytes`, `GetDataPointer` ; pas de chaînage de blocs. CMSampleBuffer : tampon de données et/ou image CV, description de format, nombre d'échantillons, tableaux de timing et de tailles (1 entrée pour tous ou 1 par échantillon), pièces jointes par échantillon, état « prêt » avec rappel `MakeDataReady` ; durée = durée x nombre d'échantillons si une seule entrée de timing ; `CallForEachSample` découpe en échantillons partageant le bloc parent (source personnalisée qui retient le parent).
- CMTime : arithmétique EXACTE sans entiers 128 bits (type `wide_t` 96/128 bits maison pour la tranche i386) : création (timescale > 0), secondes (NaN => valeur INT64_MIN, arrondie, QUIRK ; infini => infinis ; réduction de l'échelle par divisions par 2 tant que la valeur déborde), conversion d'échelle avec méthodes d'arrondi (demi loin de zéro, vers zéro, loin de zéro, vers +/-infini, « QuickTime » : QUIRK = loin de zéro quand l'échelle augmente, sinon vers zéro, sauf qu'une valeur négative ne devient jamais zéro ; méthode inconnue : vers zéro), addition/soustraction (échelle commune = PPCM jusqu'à `kCMTimeMaxTimescale`, sinon 1e9 ; réduit l'échelle par demi tant que ça déborde ; époques : égales ou une seule non nulle sinon invalide ; infinis, indéfini), multiplication, comparaison (ordre : -inf < nombres [époque puis valeur] < indéfini < +inf < invalide), absolu, min/max. Chaque QUIRK cite l'observation macOS (niveau 2) et le test. CMTimeRange : plages, union, intersection (plages qui se touchent => plage zéro), contenance (QUIRK : une plage vide ne contient pas la plage zéro), clamp.
- Pour ipart : CMTime/CMTimeRange peuvent être portés tels quels (arithmétique pure) ; CMSampleBuffer/CMBlockBuffer sont la base d'AVFoundation (lecture/capture) : prérequis pour toute application iOS qui joue ou capture un média.

## frameworks/GLKit (CMakeLists.txt, src/GLKMatrix.m, include/GLKit/GLKMatrix3.h et GLKMatrix4.h lus en entier ; le reste des en-têtes GLK*.h [vecteurs, quaternions, constantes, API d'effets/maillages] et 24 fichiers src/*.m = déclarations d'API ou classes stub, catalogués)
- GLKit est d'abord une bibliothèque de MATHÉMATIQUES 3D en fonctions inline (`GLK_INLINE`) dans les en-têtes, stockage colonne-majeur (m[colonne*N + ligne]), en simple précision : GLKMatrix3 (construction par éléments, tableau, lignes, colonnes ; échelle, rotations axe/X/Y/Z, depuis un quaternion normalisé ; lignes/colonnes ; transposée ; produit, addition, soustraction ; multiplication de vecteurs et de tableaux de vecteurs) et GLKMatrix4 (en plus : translation, perspective, frustum, ortho, lookAt, projection avec division par w, sous-matrices 3x3 et 2x2). Seules l'inversion, l'inversion-transposition et quelques fonctions quaternion/projection sont hors en-tête dans `GLKMatrix.m`.
- GLKMatrix.m : identités constantes ; `GLKMatrix3Invert` par adjugée avec déterminant (singulière ou non finie => identité + isInvertible faux) ; `GLKMatrix4Invert` par élimination de Gauss-Jordan avec pivot partiel EN DOUBLE PRÉCISION sur [matrice | identité] (singulière => identité) ; `GLKMathProject` (projection objet -> fenêtre avec viewport, z dans [0,1]) et `GLKMathUnproject` (QUIRK : si la matrice combinée est singulière, `success` est faux mais le résultat est quand même calculé avec l'identité comme inverse, pas zéro) ; `GLKQuaternionMakeWithMatrix3/4` (QUIRK : non normalisé ; trace >= 0 passe toujours par w ; matrice nulle => (0,0,0,0.5)) ; rotation de tableaux de vecteurs ; angle et axe (QUIRK : |w| > 1 normalise d'abord ; |w| >= 1 donne l'axe nul ; quaternion nul => axe NaN, angle pi) ; slerp (QUIRK : non renormalisé, arc le plus court par négation si produit scalaire négatif, extrapolation hors [0,1], repli linéaire si presque parallèle à 1e-6). Chaque QUIRK renvoie à une observation boîte noire sur macOS 26.7.3 (niveau 2) et à un test nommé dans `tests/src/glkit_math.c`.
- Pour ipart : reprise directe possible (pure arithmétique), à valider contre les cas limites listés ; la couche effets (GLKBaseEffect, GLKTextureLoader) n'est pas implémentée ici.

## frameworks/OpenGL (CMakeLists.txt, OpenGL.c, drm_formats.h, swap_pacing.h, swap_pacing_test.c lus en entier : drm_formats.h = codes DRM fourcc écrits à la main, swap_pacing.h = pacer logiciel de l'intervalle d'échange [attente = N périodes après le dernier échange, plafonnée à 1 s, un échange en retard repart de maintenant], swap_pacing_test.c = test hôte (période à 75 Hz, plafond exact à 60 périodes, redémarrage après blocage) ; en-têtes OpenGL/gl.h, glext.h, glu.h, gl3.h, glxext.h, khrplatform.h = dérivés de Khronos/SGI, exclus du périmètre « code Darling »)
- Rôle : OpenGL.framework de macOS (API CGL) implémenté sur l'EGL et le GL de l'HÔTE ; `libGL` et `libGLU` natifs sont RÉEXPORTÉS (`-reexport_library`), seul CGL est écrit ici. EGL est chargé À L'EXÉCUTION avec RTLD_LOCAL (`libEGL` hôte) et appelé par une table de pointeurs (16 fonctions) pour ne pas exporter de symboles egl* dans la portée globale de chaque processus (ils masqueraient l'EGL embarqué d'une application). Dépend de system, GL, GLU, CoreFoundation, CoreGraphics, IOSurface, IOKit ; en-têtes elfcalls du lanceur.
- Environnement hôte : (1) cache de shaders Mesa redirigé vers `$DARLING_PREFIX/$HOME/Library/Caches/Mesa` (seulement dans l'environnement de la libc HÔTE, via `setenv` résolu par `_elfcalls`, jamais celui du invité), sauf si l'utilisateur a choisi ; (2) sélection du fournisseur EGL glvnd : lit les JSON de `/etc/glvnd/egl_vendor.d` et `/usr/share/glvnd/egl_vendor.d` (le système de fichiers hôte est visible sous `/Volumes/SystemRoot`), décide d'exclure ou de ne garder que NVIDIA selon l'écran : X11 (extension NV-GLX => NVIDIA seulement ; pas de DRI3 => sans NVIDIA), Wayland (connexion brève au compositeur par le protocole filaire, lit le registre : si ni `zwp_linux_dmabuf_v1` ni `wl_drm` => sans NVIDIA), absence de `/dev/nvidiactl` ou `/dev/nvhost-ctrl` => sans NVIDIA ; positionne `__EGL_VENDOR_LIBRARY_FILENAMES` pendant le chargement seulement pour économiser jusqu'à une centaine de Mo par processus.
- Affichage et configurations : enregistrement d'un affichage natif de fenêtrage (`CGLRegisterNativeDisplay` X11 par défaut ; `...ForPlatform` pour Wayland) validé avant publication ; choix de configuration en trois paliers (RGBA8 + profondeur 24 + stencil 8, puis profondeur 16, puis RVB quelconque) avec préférence pour un intervalle d'échange minimal 0 ; sans affichage enregistré (rendu hors écran) : affichage EGL par défaut ou sans surface (Mesa surfaceless) ; sur Wayland, l'intervalle d'échange est géré EN LOGICIEL (`swap_pacing.h` : période de rafraîchissement, attente `nanosleep` plafonnée à 1 s, recalage si en retard) car l'EGL Wayland bloque sur un `eglSwapBuffers` dont le compositeur n'envoie jamais de callback (fenêtre masquée).
- Contexte (`struct _CGLContextObj`) : compte de références, verrou récursif, contexte EGL, surface atomique, pbuffer de repli 1x1, fenêtre plein écran propre (fenêtre « overlay » de l'écran créée par CGS, `CGLSetFullScreen[OnDisplay]`), intervalle d'échange (EGL n'a pas de lecture), profil (`kCGLOGLPVersion_*` : legacy = contexte de compatibilité ; 3.2 core ; GL4 core = 4.1 ; une demande core n'est jamais dégradée en compatibilité ; contexte partagé incompatible => kCGLBadMatch), états CGLEnable enregistrés seulement. Pixel formats = copie des attributs (CGLChoosePixelFormat ne choisit rien : un seul écran virtuel 0). Contexte courant = clé pthread ; CGLSetCurrentContext lie EGL (surface, sinon sans surface, sinon pbuffer de repli).
- Passage d'un contexte entre fils (long commentaire de conception) : EGL lie un contexte à UN fil ; macOS permet de le rendre courant sur plusieurs fils. Solution : états de liaison LIBRE / LIÉ / « PARKED » ; un fil refusé demande à la boucle d'exécution principale de libérer la liaison (attente bornée 10 s, une fois par demande) ; un observateur de la run loop principale (avant attente et à la sortie) libère la liaison du fil principal pour tous les contextes multi-fils ; dans l'autre sens, le fil principal demande à un fil de rendu de rendre la liaison à son prochain CGLLockContext/Unlock ; reliaison à la prise du verrou si le contexte est courant ; jusqu'à 20 essais. Limite documentée : des appels GL bruts du fil « garé » sans CGLSetCurrentContext/Lock ne trouvent aucun contexte EGL.
- Textures IOSurface (`CGLTexImageIOSurface2D`) : si IOSurface exporte un DMA-BUF et que l'hôte importe (`EGL_EXT_image_dma_buf_import`, avec ou sans modificateurs) : la texture 2D UTILISE la mémoire du plan sans copie (format DRM déduit de (format interne, format, type) : ARGB/XRGB/ABGR/XBGR/BGRA/RGBA 8888, R8, GR88, demi-flottants ; seulement les formats dont le sens GL ne dépend pas du stockage) ; texture RECTANGLE : ne peut pas utiliser la mémoire => une texture « ombre » 2D importée + copie GPU (glCopyImageSubData GL 4.3 / ARB_copy_image, sinon glBlitFramebuffer avec sauvegarde de l'état scissor/sRGB/framebuffers) sauf renderer logiciel (llvmpipe, lavapipe, softpipe, swrast, ou périphérique EGL Mesa software : alors copie CPU plus rapide) ; formats sans alpha exclus pour les ombres (l'octet de bourrage fuirait dans l'alpha) ; repli : copie CPU des pixels du plan (`glTexSubImage2D`, avec ligne par ligne si les lignes ne sont pas multiples de la taille de pixel) ; chaque texture mémorise sa liaison (surface retenue, seed, importé, ombre) ; `refreshRectangleTextures` recopie quand le seed de la surface a changé (au `CGLSetCurrentContext` et `CGLLockContext`) ; `CGLReadbackIOSurface` et le rappel d'écriture GPU enregistré dans IOSurface (`writeBackSurface`) recopient la texture vers la surface avant un verrou ou une création de port, `glFinish` des contextes qui importent la surface.
- Profils rapportés : `glGetString`/`glGetStringi`/`glGetIntegerv` répondent pour le PROFIL (legacy : GL 2.1, GLSL 1.20, liste d'extensions « Mac » filtrée par celles de l'hôte, ~130 noms ; core : GL plafonné à 4.1, GLSL 4.10, liste indexée de ~40 extensions) ; QUIRK : une demande 3.2 core annonce 4.1 (observation macOS 10.14.4 et 26.7.3, niveau 2) ; un contexte legacy n'a ni GL_MAJOR_VERSION ni glGetStringi (erreur) ; GL_VENDOR/GL_RENDERER sont ceux de l'hôte.
- Rendus et infos : `CGLQueryRendererInfo` : 2 « renderers » (l'hôte, décrit par chaînes GL + périphérique EGL + mémoire vidéo du registre IOKit `IOAccelerator` « VRAM,totalMB » sinon NVX_gpu_memory_info ; et un rendu logiciel générique jamais accéléré), identifiants de famille selon le constructeur (NVIDIA/Nouveau, AMD/ATI, Intel, logiciel) ; CGLFlushDrawable (glFinish, pacing si Wayland, `eglSwapBuffers`), `CGLGetVersion` 1.0, paramètres : seul `kCGLCPSwapInterval` géré (280 et 284 ignorés).
- Pour ipart : OpenGL.framework n'est pas utilisé par les applications iOS (elles utilisent OpenGLES), mais ce fichier documente tous les pièges de l'intégration GL/EGL hôte réutilisables pour EAGL : sélection du fournisseur, surfaces sans fenêtre, transmission de contextes entre fils, partage mémoire DMA-BUF, pacing logiciel du vsync.

## frameworks/CoreServices/src/LaunchServices/UTType.m (843 l, lu en entier)
- Types de contenu (UTI) : implémentation de `UTType*` sur une base SQLite (via FMDB : `getDatabaseQueue`) alimentée par le démon `launchservicesd` (schéma `schema.sql`) : tables `uti`, `uti_conforms`, `uti_tag`, `uti_icon`, `bundle`, `app_doc*`. Conformité = fermeture transitive des parents directs (parcours en pile borné à 1024 types visités, insensible à la casse) ; tags (extension de fichier, type MIME, OSType) ; déclaration (`UTTypeCopyDeclaration` reconstruit le dictionnaire : identifiant, description, conformités, tags par classe en ordre de déclaration, fichiers d'icônes) ; bundle déclarant ; `UTTypeCreateAllIdentifiersForTag` : types déclarés portant le tag (filtrés par conformité éventuelle) sinon UN identifiant DYNAMIQUE.
- Identifiants dynamiques (`dyn.…`) : forme BASE 32 (alphabet `abcdefghkmnpqrstuvwxyz0123456789`) d'une chaîne de bits : 7 zéros, [marqueur de conformité + type parent + terminateur], marqueur et code de classe de tag (extension 0100, MIME 1100, OSType 1000), en-tête et caractères 7 bits séparés par des zéros ; tags d'extension et MIME en minuscules ; jetons courts pour 20 types connus (public.data, public.image, public.text, public.url...) ; tout ce qui ne s'écrit pas ainsi (autre classe, non ASCII) prend une forme propre à Darling : `dyn.` + hexadécimal UTF-8 de « classe US tag US parent » (jamais confondue : la forme base 32 commence toujours par « a »). Les identifiants créés ici et sur macOS concordent pour ces classes (d'après le commentaire). Analyse inverse `parseDynamicIdentifier` avec contrôles stricts.
- Icônes : `_LSCopyIconURLForContentType` : icône déclarée par le type, sinon icône du type de document déclaré par l'application choisie par l'utilisateur (puis par rang Owner/Default/Alternate), types d'abord par LSItemContentTypes puis par extensions ; fichiers `.icns` dans `Contents/Resources`.
- Pour ipart : `UTType`/`UniformTypeIdentifiers` est utilisé par les apps iOS (documents, partage, glisser-déposer) ; une table de types embarquée (déclarations, conformités, extensions, MIME) + dynamiques déterministes suffit sans base SQLite.

## frameworks/CoreServices/src/LaunchServices/LSInfo.m (lu en entier)
- Requêtes d'enregistrement d'applications sur la base SQLite `/private/var/db/launchservices.db` ouverte en LECTURE SEULE par FMDB (`getDatabaseQueue`, singleton) : `LSFindApplicationForInfo` (créateur, identifiant de bundle, nom par `like`), `LSCopyApplicationURLsForBundleIdentifier`, `LSGetApplicationForInfo` (type, créateur, extension, masque de rôles ; extension résolue directement ou par les tags des UTI des documents déclarés ; tri Owner < Default < Alternate), `LSCopyDefaultApplicationURLForContentType`, `LSCopyApplicationForMIMEType` (MIME -> UTI -> application). Les enregistrements de bundles supprimés restent dans la base : tous les résultats SAUTENT les bundles absents du disque (`access`). Échappement SQL des apostrophes et OSTypes en chaîne sûre.
- URL : `LSGetApplicationForURL` : les liens web et courrier sont ouverts par le BUREAU HÔTE (`_LSIsHostOpenURL` -> aucune application invitée) ; un schéma non-fichier utilise le gestionnaire du schéma (`LSCopyDefaultHandlerForURLScheme`, préférence utilisateur `LSHandlers` d'abord, puis déclaration `bundle_url_type` en base) ; un fichier passe par son extension. `LSSetDefaultHandlerForURLScheme`, `LSSetDefaultRoleHandlerForContentType`, options de gestionnaire (`LSHandlerOptions`) écrivent dans les préférences utilisateur (domaine `com.apple.LaunchServices`, clé `LSHandlers`, une entrée par schéma ou type, clés de rôle None/Viewer/Editor/Shell/All) puis synchronisent.
- Divers : `LSCopyItemInfoForURL` (drapeaux : lien symbolique, conteneur, paquet [app, bundle, framework], application native, fichier ordinaire, invisible [nom commençant par un point], extension masquée via la propriété de ressource), attributs d'élément (invisible, extension masquée ; quarantaine : jamais stockée => « donnée indisponible » ; autre nom => paramètre invalide ; non modifiables), nom affiché = dernier composant du chemin, chaînes de « genre » (kind) par UTI : « Application », « Folder », description de l'UTI sinon « Document », `LSCanURLAcceptURL` (la cible doit être une application, sans autre contrôle), variantes FSRef qui convertissent vers l'URL. `LSCopyAllRoleHandlersForContentType` est un stub (renvoie NULL). Commentaires `black-box observation` pour les codes d'erreur.
- Pour ipart : modèle pour `UIApplication openURL:` / `canOpenURL:` / gestionnaires de schémas personnalisés : registre local des schémas déclarés (CFBundleURLTypes) + préférence de défaut + délégation à l'hôte pour http/mailto.
