# Cocotron (lot L) : notes de lecture PROVISOIRES

Périmètre du lot : le dépôt `darling-cocotron` (Onyx2D = CoreGraphics logiciel en Objective-C, QuartzCore, CoreGraphics, CoreText, AppKit, plus dossiers annexes). Foundation est absent de ce dépôt. État : **lecture partielle, notes publiées en cours de route** ; l'ordre de lecture diffère volontairement du brief (pile de rendu avant AppKit, car c'est ce qui sert à ipart pour la surface de pixels). Les statuts ci-dessous sont à lire à la lettre : « lu en entier » = chaque ligne lue par moi ; « lu par sous-agent, non revérifié » = notes écrites par un agent avant une coupure, que je n'ai pas relues ; « non lu » = rien lu au-delà de l'inventaire.

## Couverture

| Chemin | Lignes | Statut |
|---|---|---|
| Onyx2D : Surface, Image, argb8u, argb32f, famille Paint (7 fichiers), ClipState/ClipPhase/ClipMask/GraphicsState, BitmapContext, Context_builtin_FT, Context_distill, GlyphStencil | 7 996 | lu en entier |
| Onyx2D : VGPath, Path, MutablePath, PathDashing, Geometry, AffineTransform, Layer | 3 429 | lu en entier |
| Onyx2D : Encoding, DataProvider, DataConsumer, Function, Pattern, Shading | 944 | lu en entier |
| Onyx2D : Color, ColorConversion, ColorICC, ColorSpace | 1 487 | lu en entier |
| Onyx2D : LZW, zlib | 763 | lu en entier |
| Onyx2D : O2Context.m, O2Context_builtin.m | 3 541 | lu par sous-agent, non revérifié |
| Onyx2D : en-têtes `include/Onyx2D/` (106 fichiers) | 6 020 | non lu |
| Onyx2D : polices (8 fichiers), codecs d'image (44), PDF (68), plateformes (14), autres `+PDF`, TIFF, EXIF | environ 34 000 | catalogué (inventaire seulement) |
| QuartzCore : CALayer, animations, CATransaction, CASpringAnimation, CATransition, CATransform3D, CAGradientLayer, CAShapeLayer, etc. (39 fichiers) | 6 361 | lu par sous-agent, non revérifié |
| QuartzCore : 65 fichiers restants (CATextLayer, CATiledLayer, CAContext, CADisplayLink, CAMetal*, filtres CI, en-têtes) | 7 362 | non lu |
| CoreGraphics (131 fichiers) | 20 579 | catalogué |
| CoreText (45 fichiers) | 5 611 | catalogué |
| AppKit (956 fichiers) | environ 184 000 | non lu |
| CoreData, CoreAutoLayout, CollectionViewCore, Cocoa, examples, tests, formatting | non comptés | hors périmètre : catalogués |
| Foundation | 0 | absent du dépôt |

Total de lignes lues en entier par moi : **13 419** (sur environ 276 000 du lot). Aucun fichier exclu pour licence Apple (aucun code Apple trouvé ; le faux positif « CapsLock » contient « apsl »).

**Attention licences** : `O2ColorConversion.m` et `O2ColorICC.m` portent un en-tête GPLv3 (Darling, 2026), différent du reste d'Onyx2D (licence permissive de l'auteur d'origine, code VG dérivé de l'implémentation de référence OpenVG, giflib et stb pour LZW/zlib). Pour ipart (clean-room), ces deux fichiers ne servent que de source de comportements observés, jamais de texte à reprendre.

## Architecture

- **Onyx2D** reproduit CoreGraphics en Objective-C pur. Un contexte (`O2Context`) tient une pile d'états graphiques (`O2GraphicsState`), un état de découpe typé et une surface de pixels. Le rendu logiciel (`O2Context_builtin`) tesselle les chemins (VGPath) en arêtes, calcule une couverture par scanline, puis combine des « spans » générés par une peinture (couleur, motif, dégradé axial/radial, image) avec une fonction de mélange.
- Pixels prémultipliés ; couverture de 0 à 256 ; deux chemins : 8 bits par canal (arithmétique SWAR sur deux canaux) et flottant 32 bits (tous les modes de mélange). Les formats de surface passent par une table de fonctions d'écriture ; les images lisent via des pointeurs de fonction par format et des échantillonneurs (point, bilinéaire, bicubique, chemins rapides de translation).
- Glyphes : bitmaps FreeType mélangés par couverture, positionnement sous-pixel ; un contexte « distill » sert à extraire du texte.
- Chemins : O2Path immuable (opérateurs + points), O2MutablePath (transformation appliquée à l'insertion), dashing séparé, tessellation fixe à 256 pas par courbe.
- Couleurs : objet couleur (composantes + alpha), espaces nommés avec profils synthétiques et conversion via XYZ D50.
- QuartzCore : modèle CALayer (modèle/présentation, transactions, animations) : voir l'annexe agent (non revérifiée).

## Structures de données et interfaces clés

- Sommet de tessellation : position, tangente, longueur cumulée, drapeaux de début/fin de segment et de sous-chemin, fermeture explicite ou implicite.
- Peinture : deux pointeurs de fonction (8 bits prémultiplié, flottant prémultiplié) remplissant un span, retour négatif = « ignorer ».
- Surface : tampon + format + table d'écriture par format ; image : lecteurs par format.
- État de découpe : none/rect/chemin/combinaisons + liste de phases.
- Profil colorimétrique : matrices vers/depuis XYZ, courbe de transfert, drapeaux gris et étendu.

## Flux détaillés

Voir l'annexe (notes par fichier, rubriques « Algorithmes et flux »). Flux principal : appel de dessin → état graphique (CTM, découpe, mélange) → tessellation → couverture par scanline → span de peinture → mélange → écriture surface.

## Cas limites, pièges, choix non évidents

- Tessellation à 256 segments par courbe quel que soit le zoom ; un sous-diviseur adaptatif existe mais est désactivé (insensible à la CTM, plantait sur NaN).
- `O2AffineTransformInvert` renvoie la matrice inchangée si singulière ; Rotate/Scale/Translate pré-multiplient.
- `isEqualToColorSpace` ne compare que le modèle (sRGB = Display P3) ; la variante Indexed caste le mauvais objet (comportement indéfini).
- `O2PathGetCurrentPoint` est faux après un Close ; `O2ArcToPoint` sans cas dégénérés.
- zlib en mémoire : octets manquants lus comme zéro, pas de contrôle Adler-32, des assertions qui disparaissent en release.
- Conversions de couleur « quirks macOS » mesurées en boîte noire : Generic RGB gamma 1,8 ; ITU-R 709/2020 en puissance 2,4 ; luminance des gris prise en D50 (0,2225 pour le rouge sRGB).
- Quirk CGBitmapContext (callback de libération) : voir annexe O2BitmapContext.

## Leçons pour ipart

1. Surface native BGRA8888 prémultipliée, couverture 0–256, source-over en SIMD/SWAR deux canaux ; chemin flottant seulement pour les modes rares.
2. Peinture = trait « générateur de span » indépendant du rasteriseur (couleur, dégradé, motif, image).
3. Découpe typée (rectangle d'abord, chemin ensuite) et pile d'états avec valeurs par défaut CoreGraphics.
4. Aplatir les courbes de façon adaptative en espace périphérique (pas 256 fixe) ; garder les drapeaux de sommet pour joins/caps/dashes.
5. Cache de glyphes clé (police, taille, index sous-pixel).
6. Parité colorimétrique : s'appuyer sur les chromaticités publiques et les valeurs observées, sans reprendre le code GPL.
7. Utiliser des crates éprouvées pour zlib/LZW/JPEG/PNG ; tester flux tronqués et codes invalides.

## Questions ouvertes

- AppKit et ses backends X11/Wayland : non lus ; à lire pour la pile fenêtre → surface.
- CoreGraphics (CGS, backends) et CoreText non lus : décisions sur l'intégration police/texte restent ouvertes.
- Notes QuartzCore et O2Context*/Context_builtin à revérifier ligne à ligne.
- Parité exacte des modes de mélange et du lissage de police avec iOS à mesurer.

---

# Annexe A : notes brutes Onyx2D (par fichier)

# Notes de lecture Onyx2D (cœur) — Cocotron / darling-cocotron
(Fichiers 0 octet confirmés par `wc -c` : `O2ClipMask.m`, `include/Onyx2D/O2Blending.h` — rien à lire. Mini-headers `O2Defines_*.h` (5 lignes `#define *_PRESENT 1`), `O2zlib.h` (1 proto stbi_zlib_decode_malloc) et `O2ClipMask.h` (sous-classe vide de O2Surface avec _x/_y) lus en entier via cat.)

## BRUT : O2Context.m (1627 lignes, lu en entier)
### Rôle
- Classe de base **abstraite** du contexte CoreGraphics ("O2Context" = CGContext). Elle porte : pile d'états graphiques, chemin courant, matrice de texte, flags d'antialiasing/fonte, et toute l'API C `O2ContextXxx` qui ne fait que **déléguer** à des méthodes ObjC surchargées par la sous-classe (`O2Context_builtin` = rasteriseur logiciel). Beaucoup de méthodes sont des stubs `O2InvalidAbstractInvocation()` : `drawPath:`, `drawShading:`, `drawImage:inRect:`, `drawLayer:inRect:`, `clipToState:`, `copyBitsInRect:`, `captureBitmapInRect:`, `showGlyphs:advances:count:`.
### Structures et invariants
- Ivars utilisés : `_stateStack` (NSMutableArray de `O2GState`), `_currentState` (cache du sommet), `_layerStack`, `_path` (O2MutablePath **stocké en espace « base »**), `_userToDeviceTransform` (copié de `state->_deviceSpaceTransform` à l'init : sert de base pour `SetCTM`), `_textMatrix`, `_textLineMatrix`, fonctions pointeur `_showTextFunction`/`_showGlyphsFunction` (IMP résolu une fois).
- Défauts : AA autorisé, font smoothing autorisé, positionnement sous-pixel des glyphes + quantification (quart de pixel) activés.
- **Invariant clé du modèle de chemin** : les points sont transformés par la matrice utilisateur (`O2GStateUserSpaceTransform`, = CTM utilisateur seul) **au moment où ils sont ajoutés** (`O2ContextMoveToPoint`, `AddLineToPoint`, `AddCurveToPoint`, `AddArc`, `AddEllipseInRect`, `AddPath`...). Le chemin courant vit donc dans un espace « base » (1er quadrant, sans CTM) ; un changement de CTM après construction n'affecte pas le chemin (comportement CG réel). Le backend le convertit ensuite en espace appareil. Au `Clip`, le chemin est ré-exprimé : `inverse(userSpaceTransform)` puis `deviceSpaceTransform` — c.-à-d. base → user → device.
- Deux transformées par état : `_userSpaceTransform` (CTM cumulée utilisateur) et `_deviceSpaceTransform` (user × base→device, flip Y etc.). `SetCTM` recalcule le device = matrix · `_userToDeviceTransform`.
### Algorithmes et flux
- `SaveGState` : copie de l'état courant (`O2GStateCopyWithZone`) empilée. `RestoreGState` : pop, marque `_fontIsDirty` et `_fillColorIsDirty` (invalidation de caches côté backend), puis **ré-émet le clip** via `clipToState:` (le backend doit se resynchroniser sur le ClipState du nouvel état). Pas de garde contre un pop sur pile vide.
- Clip : `Clip`/`EOClip` transforment le chemin, appellent `O2GStateAddClipToPath` / `AddEvenOddClipToPath`, vident le chemin, puis `clipToState:`. `ClipToRect(s)` = reset du chemin + AddRect + Clip (donc **détruit le chemin courant**). `ClipToMask` → `O2GStateAddClipToMask`. `ResetClip` privée.
- Remplissages dérivés : `FillRect(s)`, `FillEllipseInRect`, `StrokeRect`, `StrokeLineSegments` = Begin/Add/Draw (écrasent le chemin courant). `StrokeRectWithWidth` encadre par Save/Restore. `ClearRect` = Save, blend `Copy`, fill gris alpha 0, FillRect, Restore (le chemin est réinitialisé, couleur d'état intacte).
- Couleurs : toutes les setters RGB/Gray/CMYK fabriquent un `O2Color` dans le colorspace Device correspondant, avec alpha explicite en dernier composant. `SetFillColor(components)` réutilise le colorspace de la couleur courante. `SetFillColorSpace` met les composantes à 0 et alpha 1. `setAlpha:` écrit l'alpha global d'état ; si le backend ne supporte pas l'alpha global (`supportsGlobalAlpha`) l'alpha est poussé dans les couleurs.
- **QUIRK documenté** (commentaire du fork, tier 2 observé sur macOS) : une couleur NULL passée à `SetFillColorWithColor`/`SetStrokeColorWithColor` sélectionne **noir opaque** (gris 0, alpha 1), pas un no-op.
- Texte : `ShowText` → `O2ContextDefaultShowText` : encodage → glyphes (`O2EncodingGetGlyphsForBytes`, 2 octets/glyphe pour CID) ; si pas de largeurs PDF et pas de character spacing → `showGlyphs` sans avances ; sinon avances = largeurs PDF × taille de point, ou avances par défaut de la fonte (`O2ContextGetDefaultAdvances` : unités fonte × nativeSize/unitsPerEm, par blocs de 256, 0 si unitsPerEm invalide) + `characterSpacing`. `ConcatAdvancesToTextMatrix` : somme des avances passées par la matrice texte, ajoutées à tx/ty. `GetTextRenderingMatrix` = Tm × deviceTransform.
- `DrawPDFPage` : Save, réinitialise l'état aux valeurs initiales PDF (noir, largeur 1, butt, miter 10, pas de dash, alpha 1, Normal, paramètres de texte), dessine, remet matrices texte à l'identité, puis dépile tout ce que la page a laissé (q sans Q).
- `PathContainsPoint` : transforme par la device CTM, **evenOdd non implémenté** (FIX en commentaire, toujours NO).
- Notes: l'AA du masque de clip est figé **au moment du fill** (commentaire "Notes: OSX generates a clip mask at fill time...") : on peut alterner AA on/off entre deux clips, et les bords de chaque clip gardent leur propre régime.
### Pièges et choix non évidents
- `O2ContextCopyPath` renvoie le chemin en espace base (copie), pas en user space.
- `createCompatibleContextWithSize` fait `[[self class] alloc] initWithSize:context:` (retourne +1 non autoreleasé ; convention "Create").
- `isBitmapContext` retourne YES par défaut ; `supportsGlobalAlpha` YES.
- `drawPath:` documenté « reset path in subclass » : c'est le backend qui doit vider `_path`.
- Les fonctions C testent `self == nil` partout (sémantique CG : no-op tolérant NULL).
### Pertinence pour ipart
- Reprendre **exactement** le découpage : `CGContext` = état + chemin ; backend rasteriseur = trait/objet séparé avec ~6 opérations (drawPath, drawShading, drawImage, drawLayer, clipToState, showGlyphs). En Rust : struct `Context { gstate_stack: Vec<GState>, path: Path(base space), text_matrix, ... }` + `trait Backend`.
- Garder la convention « chemin stocké après application de la CTM au moment de l'ajout » : c'est la sémantique CG observable (et un piège pour les implémentations naïves).
- Restore = ré-émission du clip (clip stocké immuable/partageable dans l'état, pas recalculé incrémentalement).
- Reproduire la quirk NULL-color=noir, ClearRect via Copy+alpha 0, ClipToRect qui détruit le chemin, et les valeurs initiales PDF de `DrawPDFPage` (utile si ipart rend des PDF/UIGraphicsPDFRenderer).

## BRUT : O2Context_builtin.m (1914 lignes, lu en entier)
### Rôle
- Backend de rendu **logiciel** concret de `O2Context` : implémente `drawPath:`, `drawShading:`, `drawImage:inRect:`, `drawLayer:inRect:`, `clipToState:`, couches de transparence et la rasterisation par scanline avec couverture multi-échantillons. C'est le cœur du pipeline (dérivé de l'implémentation de référence OpenVG de Khronos, cf. licence en tête et `RI_*`/`VGPath`). `showGlyphs:advances:count:` est ici un **stub vide** (le texte est fait par la sous-classe `O2Context_builtin_FT`).
### Structures et invariants
- État rasteriseur : `_vpx/_vpy/_vpwidth/_vpheight` (viewport entier = boîte de clip rectangulaire), `_clipMask` (O2Surface gris 8 bits de la taille **de la surface**, 0xFF=tout visible), `_paint` (source courante), tableau d'`Edge*` (`_edges`, `_edgeCount`, capacité doublée), `_sortCache` (tampon de tri), `_winding` (int[width*MAX_SAMPLES+1], calloc, +1 pour écrire l'entrée suivante sans test de bornes), `_increase` (int[width] initialisé INT_MAX = « aucune entrée »), paramètres d'échantillonnage (`numSamples`, `sampleSizeShift`, `samplesX[]`, `samplesInitialY`, `samplesDeltaY`, `samplesWeight`, `alias`).
- `MAX_SAMPLES = COVERAGE_MULTIPLIER` (couverture finale exprimée sur 0..256 : `coverage *= samplesWeight`, `samplesWeight = MAX_SAMPLES/numSamples`).
- `Edge` : v0 (bas en y), v1 (haut), `direction` ±1 (sens original), champs AET : `vdxwl` (dx/dy), `isVertical`, `bminx/bmaxx`, `sxPre/exPre` (x de l'arête aux scanlines y-1 et y+1 → fenêtre conservatrice), `minx` (1er pixel affecté, borné au viewport), `samples[]` (par échantillon : valeur précalculée de la fonction de côté), `minSample/maxSample`, `isFullCoverage` (arête verticale traversant toute la scanline).
- Surface de dessin = surface de la **couche** au sommet de `_layerStack` si présente, sinon `_surface`.
### Algorithmes et flux
- **Rasterisation (cœur)** `O2DContextFillEdgesOnSurface` :
  1. `O2DContextAddEdge` : ignore arêtes horizontales et celles entièrement hors [vpy, vpy+vpheight) ; normalise v0.y<v1.y et mémorise le signe en `direction`. Les chemins sont déjà **aplatis en segments** par `VGPath` avant d'arriver ici (le rasteriseur ne connaît que des segments, device space).
  2. Tri des arêtes par y min (tri fusion bas-haut maison, `sortEdgesByMinY`).
  3. Balayage de `scany=vpy..vpy+vpheight` avec une **liste d'arêtes actives (AET)** : incrément (`incrementEdgeForAET`), retrait quand `v1.y <= scany`, ajout quand `v0.y < scany+1` (`initEdgeForAET` alloue `samples[]` et précalcule, pour chacun des N échantillons du pixel, la valeur `sy*ny - sx*nx` avec la normale de l'arête).
  4. **Modèle d'échantillonnage** : N = puissance de 2 ≥ qualité (qualité clampée [1, MAX_SAMPLES], `O2RasterizerSetShouldAntialias`). L'échantillon i est à la sous-ligne y=(i+0.5)/N et à x=`radicalInverseBase2(i)` (suite de van der Corput/Hammersley : 0, .5, .25, .75, …) → motif quasi-aléatoire bien réparti, N échantillons par pixel (pas de sur-échantillonnage N×N).
  5. Pour chaque arête active et chaque pixel x à partir de `edge->minx` vers la droite jusqu'à la limite du viewport : `pcxnormal` (test de côté du coin du pixel, incrémenté de `normalX` par pixel) est comparé à `samples[idx]` ; si l'échantillon est « à droite » de l'arête, on ajoute `direction` au compteur de winding de **cet échantillon pour ce pixel**. L'étendue verticale de l'arête dans la scanline est calculée en nombres d'échantillons (`belowY` = échantillons sous v0.y, `aboveY` = jusqu'à v1.y, demi-ouvert). Winding stocké **en différences sur l'indice d'échantillon** (`w[i]+=d; w[i+1]-=d`, avec « annulation » si on déborde sur le pixel suivant). Dès que tout le pixel est à droite de l'arête (`pcxnormal <= minSample`) : si l'arête couvre toute la scanline (belowY==0 && aboveY==N) on écrit **un seul incrément dans `_increase[scanx]`** (somme courante applicable à tous les pixels à droite) et on sort de la boucle → O(1) par arête « pleine ».
  5. Balayage des pixels : on saute de run en run via `_increase` (INT_MAX = pas de changement) ; `accum` = winding de base issu des incréments ; pour chaque run on somme les différences sur les N échantillons (`total += w[k]`) et on compte les échantillons « dedans » : **non-zéro** `total != 0`, **pair-impair** `total & 1` (fillRuleMask==1 ⇒ even-odd, sinon non-zero) ; remet à zéro au passage. `coverage = comptage × samplesWeight` (0..256) ou 256 si `alias` ; un `CoverageNode{scanx, coverage, length}` par run de pixels de même couverture → **rendu par spans** (un appel d'écriture par run).
  6. Raccourci : si aucune arête n'a changé depuis la ligne précédente et que toutes les arêtes actives sont verticales pleines, on **réémet la liste de spans précédente** sans recalcul.
- **Écriture d'un span** (`writeCoverage`) : lit la destination en `argb8u` prémultiplié (pointeur direct si la surface a ce format natif, sinon tampon + `WriteSpan` en retour), demande à la paint un span source prémultiplié **par morceaux** (`O2PaintReadSpan_argb8u_PRE` renvoie une longueur >0 = pixels générés, <0 = pixels à sauter, p.ex. dégradé sans extension) ; trois variantes : `_Normal` (`O2argb8u_sover_by_coverage`), `_Copy` (`O2argb8u_copy_by_coverage`), générique 8888 (blend span puis `ApplyCoverage[AndMask]ToSpan`), et variante flottante `ffff` pour les modes sans version 8 bits. Les raccourcis Normal/Copy **ignorent le masque de clip** (FIXME) : quand un `_clipMask` existe et que des versions 8888 existent, le contexte passe par la variante générique 8888 qui multiplie par le masque (`O2Image_read_a8u`).
- **Sélection du blend** `O2ContextSetupPaintAndBlendMode` : table mode → fonctions de blend span (`_blend_argb8u_PRE` pour Normal, Clear, Copy, SourceIn, XOR, PlusLighter ; **tous** les 28 modes ont une version `argb32f`). Heuristique : **paint opaque + Normal ⇒ Copy** (pas de lecture du fond au sens du blend, seulement lerp par couverture). Si une variante 8 bits `writeCoverage` existe → chemin rapide, sinon 8888 générique, sinon float.
- **`drawPath:`** : règle l'AA (gState `shouldAntialias`, `antialiasingQuality`) ; remet le chemin (base space) en **user space** via inverse(userSpaceTransform), le convertit en `VGPath` ; fill : `VGPathFill(vgPath, userToDevice, self)` (aplatit + transforme + `AddEdge`) puis `ClipAndFillEdges` avec NON_ZERO pour Fill/FillStroke, EVEN_ODD pour EOFill/EOFillStroke ; stroke (seulement si lineWidth>0) : `VGPathStroke(..., dash, phase, width, cap, join, max(miter,1))` produit un polygone d'arêtes rempli NON_ZERO ; FillStroke = 2 passes séparées (fill puis stroke, chacune compositée). Fin : paint=nil, arêtes libérées, chemin vidé.
  - Raison de conception notée en commentaire : les points du chemin sont en base space mais le **stylo du stroke subit la CTM courante** ; on dé-transforme donc par la CTM utilisateur pour tesseller en espace utilisateur puis projeter par la matrice device → pour un CTM non uniforme, le stylo est elliptique comme dans CG.
- **`paintFromColor`** : couleur → `O2Paint` ; si l'espace couleur de la source diffère (par nom) de celui de la surface et que les deux ont un profil ICC, conversion par `O2ColorCreateCopyByMatchingToColorSpace` ; **pattern** : rend la cellule dans une surface de la taille de `pattern.bounds` (à l'échelle 1, nouveau contexte de la même classe, `ClearRect` puis `drawInContext:`) puis `O2Paint_pattern` (tuilage avec `phase` du gState) ; couleur à 2 comp. = gris+alpha, 4 comp. = RGBA, sinon noir. `surfaceToPaintMatrix` = inverse(device transform) (les paints sont définies en espace utilisateur).
- **`drawShading:`** : crée `O2Paint_axialGradient`/`O2Paint_radialGradient` (avec deviceTransform) ; la « forme » remplie est : le chemin de clip s'il n'y a qu'un chemin (ClipState OnePath/OneRectOnePath, identité) ; sinon deux arêtes verticales couvrant toute la surface (gauche et droite) et le viewport/masque font le reste (NON_ZERO). Note : avec OnePath, le masque AA du clip s'applique en plus → bord de clip appliqué deux fois.
- **`drawImage:inRect:`** : `imageToSurface` = (flip vertical de l'image, translation vers rect.origin, mise à l'échelle rect/pixels) · deviceTransform. (a) **Raccourci pixel-à-pixel** `drawImagePixelForPixel` : si échelle=1 (±1e-4), pas de rotation/cisaillement, translation **entière**, flip Y éventuel, surface 32 bits BGRA little-endian prémultipliée/skip-first, image 8 bits/comp RGB 32 bpp au même ordre (ou RGBA→échange R/B), sans mask/decode/clipMask/couche, alpha global 1, blend Normal/Copy → boucle de copie/`memcpy`/source-over prémultiplié 2 canaux à la fois (trucs de masquage `0x00FF00FF`) restreinte au viewport. (b) Général : les 4 coins transformés = 4 arêtes, **remplissage even-odd** du quad (donc les bords de l'image sont antialiasés) avec un `O2Paint_image` (échantillonnage sur `surfaceToImage`, `softMask` éventuel + `surfaceToMask`, qualité d'interpolation : `Default` ⇒ `Low`) ; la couleur de remplissage est passée comme `paint` interne pour les images-masque (stencil) ; l'alpha global du gState est posé sur la paint image (`setAlpha:`).
- **Clip** `clipToState:` : **reconstruit tout depuis zéro à chaque appel** (donc aussi à chaque `RestoreGState`) : reset viewport = surface entière, jette `_clipMask`, puis rejoue chaque `O2ClipPhase` (NonZeroPath, EOPath, Mask). Pour un chemin : `O2PathIsRect` ⇒ seulement réduction du viewport à la **boîte englobante entière (arrondie vers l'extérieur)** → **pas d'AA sur les rectangles de clip** (divergence avec CG pour les rects fractionnaires) ; sinon réduit aussi le viewport à la bbox entière, crée au besoin le `_clipMask` (gris 8 bits, plein), met à 0 hors bbox, **rasterise le chemin avec un sous-contexte de même classe** (remplissage blanc dans une surface gris de la taille de la bbox, chemin translaté de -x0,-y0) puis multiplie le masque par la couverture `(a*b+127)/255`. Clip par **masque image** : pour chaque pixel du périmètre transformé, inverse-mappe le centre du pixel vers l'image (échantillonnage **plus proche voisin** par floor, pas de filtrage), couverture = alpha (images avec alpha), 255−r (image-masque), moyenne RGB (sinon) ; hors image = 0 ; multiplie dans le masque.
- **Couches de transparence** : `beginTransparencyLayerWithInfo:` crée un `O2Layer` plein format (taille du contexte, pixels device) empilé, fait `SaveGState` puis force blend=Normal, ombre coupée, alpha=1 (conforme à la doc Cocoa) ; `endTransparencyLayer` : retire la couche, `RestoreGState` (réapplique alpha/blend/ombre de l'extérieur), recompose la couche en **supprimant le CTM utilisateur** (matrice = inverse(user)·device), avec, si noyau d'ombre : `O2SurfaceGaussianBlur(shadowSurface, layerSurface, kernel, color)` puis dessin décalé de `shadowOffset` (en pixels device) avant le dessin de la couche elle-même.
- `setWidth:height:reallocateOnlyIfRequired:` réalloue surface + tampons winding/increase, remet le viewport et la CTM device à `{1,0,0,-1,0,h}` (flip Y : user y vers le haut, pixels y vers le bas).
### Pièges et choix non évidents
- Les paramètres de l'AA : `alias = !antialias || quality==1` ; en mode alias avec qualité > 1, N échantillons sont quand même évalués mais la couverture est forcée à 256 dès qu'un seul échantillon est dedans (bords « épaissis »). Avec qualité 1 le seul échantillon est à (x=0, y=0.5) (coin gauche du pixel, pas le centre).
- Coût : une allocation `malloc` par arête et par entrée en AET (`samples[]`), allocations de `CoverageNode` ; complexité O(arêtes partielles × largeur) par scanline car l'arête continue à écrire jusqu'à xlimit tant qu'elle n'est pas « pleine ».
- Clip incrémental absent : chaque `Clip` ou `Restore` rasterise à nouveau tous les chemins (plus allocation d'un contexte). Un coût de masque = surface entière (`memset` hors bbox) à chaque phase.
- `FillStroke` n'est **pas** un groupe : la zone commune fill/stroke est composée deux fois (visible avec alpha < 1).
- Le `drawLayer` repasse par `drawImage` (clip appliqué une seconde fois à la composition) ; le raccourci pixel-à-pixel est désactivé dès qu'une couche est active car il écrit dans la surface de base.
- Ombres (`setShadow`) : **seulement honorées à la fin d'une couche de transparence**, pas pour un fill/stroke/image direct.
- Le stencil de glyphes/la couleur de remplissage d'un masque image passent par la paint.
### Pertinence pour ipart
- Excellent **modèle de référence** pour une rastérisation CG-fidèle : 1) chemin → segments device (après aplatissement) ; 2) tri par y ; 3) AET ; 4) winding par sous-échantillon ; 5) spans de couverture 0..256 ; 6) paint = générateur de spans prémultipliés ; 7) blend + couverture. En Rust, ipart peut remplacer le motif Hammersley par une approche à **aire signée exacte** (type font-rs/stb_truetype accumulation buffer) pour nonzero seulement, mais l'even-odd et la fidélité à CG (échantillons) rendent l'approche multi-échantillons de Onyx intéressante pour reproduire les bords. Conserver la sémantique : couverture finale 0..256 (ou 0..255), non-zero/even-odd via comptage d'échantillons.
- Conserver l'optimisation « incréments à droite » (`_increase`) et les runs de couverture identique ; allouer les arêtes dans un `Vec<Edge>` contigu (pas de malloc par arête).
- Les décisions CG à reproduire : paint opaque+Normal ⇒ copie pondérée par la couverture ; couches de transparence = surface device plein format composée sans CTM ; clip = (rectangle entier) + (masque 8 bits cumulatif multiplié) ; images = quad AA + sampler inverse-mappé + fast path blit entier.
- À faire mieux : clip rects fractionnaires avec AA, ombres directes, clip incrémental (stack de masques mis en cache plutôt que reconstruction), FillStroke atomique si l'alpha < 1.

## BRUT : Onyx2D/O2Surface.m (1066 lignes, lu en entier par moi)
### Rôle
- Sous-classe d'`O2Image` qui est la surface de destination de tout le rendu logiciel : un tampon de pixels modifiable (`_pixelBytes`) avec des fonctions d'écriture de spans choisies une fois à la création selon le format. Dérive de l'implémentation de référence OpenVG 1.0.1 (licence Khronos permissive, en tête de fichier).
- Fournit aussi un flou gaussien séparable (`O2SurfaceGaussianBlur`) utilisé pour les ombres.

### Structures et invariants
- Deux pointeurs de fonction par surface, `_writeargb32f` (span en flottants) et `_writeargb8u` (span en octets), fixés par `initFunctionsForParameters` d'après (bits par composante, bits par pixel, modèle de couleur, `bitmapInfo`). Le repli par défaut convertit les flottants en octets puis délègue à `_writeargb8u` (`O2SurfaceWrite_argb32f_to_argb8u_to_ANY`).
- Formats gérés : gris 8 bits (G8), gris+alpha 16 bits (GA88), RGBA 8888 dans les quatre ordres mémoire (RGBA « big », ABGR little, BGRA, ARGB, XRGB avec alpha forcé à 255), flottant 32 bits ×4 (little ou big endian), 4444 (deux ordres), 2222, CMYK 8888 (écriture : complément RGB, noir à 0). Formats non gérés renvoient NO et la surface journalise une erreur (les écritures tombent sur le repli).
- L'ordre d'octets par défaut dépend de la position de l'alpha : alpha en dernier ⇒ R,G,B,A en mémoire ; alpha en premier ⇒ A,R,G,B. Les ordres « little » 16/32 bits inversent (ABGR ou BGRA).
- Taille de pixel déduite par `bitsPerPixelForParameters` : 8 pour gris sans alpha, 16 pour gris avec alpha dernier (prémultiplié ou ignoré), 32 sinon.
- Ligne de base : si le tampon appartient à l'appelant, `bytesPerRow` doit couvrir la largeur ; sinon il est relevé au minimum ; le tampon alloué est mis à zéro. Contrôles de débordement entiers sur largeur×bits, hauteur×ligne, aussi à `setWidth:height:reallocateOnlyIfRequired:` (qui n'agit que si la surface possède ses données et n'alloue que si la taille grossit, ou si elle change quand le réemploi n'est pas demandé).
- Un mutex par surface (`O2SurfaceLock/Unlock`), initialisé avant tout chemin pouvant libérer l'objet.
- `_clampExternalPixels` est à NON : n'est vrai que pour des pixels prémultipliés fournis de l'extérieur.

### Algorithmes et flux
- Conversion RGB → gris : dégamma sRGB de chaque composante, pondération par la ligne de luminance des primaires sRGB adaptées D50 (0,2225 / 0,7169 / 0,0606), regamma sRGB ; un pixel déjà gris reste inchangé. En prémultiplié, le gris est calculé sur la couleur divisée par l'alpha puis re-multiplié. Choix délibéré documenté : reproduit des valeurs observées sur macOS (rouge sRGB → 130 en gris 8 bits) au lieu d'une pondération sur les valeurs encodées (qui donnerait 54).
- Flou gaussien : noyau séparable X et Y dont la taille couvre 99 % de la masse gaussienne, normalisé par la somme réelle des poids (la définition mathématique n'est pas utilisée car le support est tronqué) ; écart-type maximum 128. Passage 1 : lecture de l'image source en flottants, application de la couleur d'ombre (alpha de la couleur × alpha de l'image, composantes prémultipliées), passage horizontal puis vertical, bords traités comme transparents, écriture pixel par pixel dans la surface via la fonction de span.
- `O2SurfaceCreateImage` copie les octets de la surface dans un nouveau fournisseur de données (instantané, pas de partage).

### Pièges et choix non évidents
- Le gris 8 bits d'un contexte bitmap est volontairement non linéaire par rapport à la formule « évidente » (alignement sur le comportement mesuré de macOS).
- Le cas RGBA2222 écrit l'alpha à trois endroits et pas le rouge ni le vert : bug probable dans un format jamais utilisé.
- Le flou lit la source avec un tampon intermédiaire en flottants de la taille de la source (mémoire O(w·h·16 octets)) : coûteux pour de grandes ombres.
- Les formats sans fonction `_writeargb8u` dédiée passent par flottants : lent.

### Pertinence pour ipart
- Modèle direct de la surface de rendu ipart : un tampon d'octets avec enum de formats et une écriture de span spécialisée par format ; ipart peut se limiter aux formats iOS réellement utilisés (BGRA8888 prémultiplié little endian est le format natif d'UIKit/CALayer, plus gris 8 bits et RGBA flottant pour le travail intermédiaire).
- Choix à reprendre : décider du format une seule fois à la création, par table de fonctions, plutôt que de brancher par pixel.
- Un flou gaussien séparable à noyau tronqué sert pour `CALayer.shadow*` ; en Rust, préférer un passage en octets prémultipliés et des tampons de ligne plutôt qu'un tampon flottant plein format.
- À éviter : verrou par surface si le rendu est mono-thread par contexte ; repli par conversion silencieuse pour les formats non gérés (échouer explicitement).

## BRUT : Onyx2D/O2Image.m (2012 lignes, lu en entier par moi)
### Rôle
- Image immuable (CGImage) : métadonnées (largeur, hauteur, bits par composante/pixel, octets par ligne, espace colorimétrique, `bitmapInfo`, tableau decode, interpolation, intention de rendu, masque optionnel, « headroom » de contenu) et fournisseur de données. Sert aussi de masque (gris sans alpha, drapeau `_isMask`).
- Contient les lecteurs de pixels (conversion de chaque format vers `argb8u` ou `argb32f`) et tous les échantillonneurs géométriques (plus proche voisin, bilinéaire, bicubique, translations optimisées, motifs répétés).
- Dérivé de la référence OpenVG 1.0.1 (licence Khronos, avec ajouts de l'auteur de Cocotron).

### Structures et invariants
- Chaque image porte des pointeurs de fonction de lecture : `_read_argb8u`, `_read_argb32f`, `_read_a8u`, `_read_a32f`, choisis à l'init par `initFunctionsForParameters` selon le modèle de couleur (gris, RGB, CMYK, indexé). Les lecteurs flottants et alpha par défaut passent par `_read_argb8u` (conversion octet → flottant). Si aucune combinaison ne convient, l'init journalise et renvoie nil.
- Normalisation de l'ordre d'octets quand il est « par défaut » : alpha en dernier ⇒ R,G,B,A (big endian 32) ; alpha en premier avec 8 bits/32 bits ⇒ A,R,G,B (big 32) ; sinon ordre natif de l'hôte. Les appelants qui ont des données BGRA le disent avec l'ordre « little ».
- Contrat des lecteurs : renvoient NULL quand ils ont rempli le span fourni, ou un pointeur direct vers les pixels quand le format mémoire coïncide avec `argb8u` (cas BGRA little endian : retour direct de la ligne, sans copie). L'appelant doit tester le retour. Une ligne hors du tampon renvoie NULL sans écrire (donc span non initialisé).
- Formats lus : G1 (bit par pixel), G8, GA88 (gris puis alpha), RGB888 (trois octets R,G,B quelle que soit la valeur d'ordre d'octets : correctif pour des images PDF DeviceRGB), RGBA8888, ABGR8888, BGRA8888, BGRX, XRGB (le premier octet est l'alpha sauf pour les variantes « NoneSkip » où il est forcé à 255), RGB 5-5-5 petit boutiste, 4444 (deux ordres), 2222, CMYK 8888, indexé 8 bits (palette RGB, indice borné à `hival` car données externes), flottant 32 bits (deux endianness).
- Les formats « alpha dernier non prémultiplié » sont prémultipliés à la lecture (arrondi à l'octet avec +127/255). Tous les lecteurs produisent donc du prémultiplié.
- `_clampExternalPixels` : si vrai, `O2Image_read_argb32f` borne r,g,b par alpha pour imposer la cohérence du prémultiplié ; faux pour les surfaces internes.
- Les octets sont chargés paresseusement (`directBytes`) : accès direct au fournisseur s'il le permet, sinon copie ; `releaseDirectDataIfPossible` libère la copie. `scanlineAtY` renvoie NULL si la ligne dépasse la longueur disponible.
- `O2ImageCreateWithImageInRect` : intersection avec les bornes après arrondi à l'entier extérieur, refus si non fini ou vide, refus si le pixel de départ n'est pas aligné sur un octet (formats sous-octet), copie ligne à ligne vers une nouvelle image ; conserve le headroom.
- Plusieurs initialiseurs sont des stubs qui lèvent « non implémenté » : création depuis JPEG/PNG directement, copie avec espace colorimétrique, avec masque, avec couleurs de masquage. Le décodage passe donc par le module de décodeurs (hors de ce fichier).

### Algorithmes et flux
- Lecture d'un bord : `ReadTileSpanExtendEdge` (8 bits et flottant) prolonge les bords en répétant le pixel de bord (clamp des coordonnées), choix délibéré pour que bilinéaire/bicubique donnent de bonnes valeurs aux bords au lieu du noir. Les motifs (patterns) utilisent à la place la répétition modulo (`TileRepeat`).
- Échantillonneurs : tous prennent une transformation surface→image, évaluent le centre de pixel (x+0,5, y+0,5) transformé puis décalé de 0,5, et avancent incrémentalement par les colonnes `a` et `b` de la matrice.
  - Plus proche voisin : plancher des coordonnées.
  - Bilinéaire 8 bits : coordonnées pré-multipliées par 256 (virgule fixe), fractions sur 8 bits, deux lignes de deux texels, mélange par `MultiplyByCoverageAdd` ; version flottante équivalente.
  - Bilinéaire à translation flottante : une seule fraction pour tout le span, deux lignes lues d'un coup sur longueur+1 (cas translation ou translation avec retournement).
  - Translation entière : lecture directe d'un span décalé.
  - Bicubique : noyau cubique à quatre points par dimension (formule avec coefficients p, q), 4 lignes lues, bornage à [0,255] ou [0,1].
- Répétition de motif : sélection du mode selon le type de distorsion du pattern (pas de distorsion ⇒ plus proche voisin ; espacement constant ⇒ bilinéaire en flottant, plus proche voisin en 8 bits).

### Pièges et choix non évidents
- Bicubique 8 bits : les canaux vert et bleu sont croisés à l'écriture (le résultat `g` est calculé à partir des entrées `b` et réciproquement), probable bug réel (à ne pas reproduire) ; la version flottante est correcte.
- CMYK : conversion « poor results » assumée, alpha mis à 1 (et non 255) : image presque transparente si le résultat est lu en octets.
- RGBA2222 : décodage non symétrique à l'écriture de `O2Surface` (voir cette note) ; formats 1, 2 et 4 bits peu soutenus.
- BGRA little endian : retour d'un pointeur vers les octets de la ligne sans copie, valable seulement si `O2argb8u` a la même disposition mémoire sur l'hôte (hypothèse implicite).
- Lectures de span avec x > 0 pour G1 : l'indexation binaire parcourt `largeur - x` éléments quel que soit `length` (risque de débordement si `length` est plus petit).
- Les données externes ne sont jamais fiables : indice de palette borné, ligne hors tampon, rect non fini.

### Pertinence pour ipart
- Cible directe pour `CGImage` : conserver le principe « une image = descripteur + lecteurs spécialisés par format », avec le contrat « prémultiplié à la lecture » ; en Rust, un enum de formats et un trait ou une table de fonctions, retour sous forme de slice empruntée quand le format est natif (BGRA8888 prémultiplié) pour éviter la copie.
- Les modes de rééchantillonnage correspondent à `CALayer.minificationFilter/magnificationFilter` (linéaire, plus proche voisin) et à `CGContextSetInterpolationQuality` ; ipart peut commencer par plus proche voisin et bilinéaire 8 bits en virgule fixe (rapide, assez fidèle).
- Étendre le bord plutôt que mettre à zéro est la bonne politique pour les images, à l'inverse des motifs.
- Image rect (`CGImageCreateWithImageInRect`) : prévoir le cas des formats sous-octet et la copie en une seule allocation.
- À ne pas faire : initialiseurs « non implémentés » qui paniquent à l'exécution ; retours directs de pointeurs sans contrat de durée de vie (en Rust, durées de vie explicites).

## BRUT : Onyx2D/O2argb8u.m (360 lignes) et O2argb32f.m (651 lignes), lus en entier par moi
### Rôle
- Bibliothèques de fusion (blending) de spans de pixels : `O2argb8u.m` en octets prémultipliés (chemin rapide), `O2argb32f.m` en flottants prémultipliés (chemin complet, tous les modes). Entrées : un span source et un span destination ; la sortie est écrite DANS le span source (convention : le résultat remplace la source, la destination n'est pas modifiée par ces fonctions). Les en-têtes `O2argb8u.h`/`O2argb32f.h` (non encore lus) fournissent les petits utilitaires (multiplication par couverture, addition, `inverseCoverage`).
- `O2argb32f.m` reprend dans son en-tête de fichier les formules de fusion prémultipliées de la référence OpenVG (source, source-over, destination-over, source-in, destination-in, multiply, screen, darken, lighten, additive).

### Structures et invariants
- Convention de couverture : entier 0..256 (`COVERAGE_MULTIPLIER` = 256, valeur 256 = couverture pleine), `inverseCoverage` = 256 − couverture. La multiplication « SWAR » traite deux canaux par mot de 32 bits (masque 0x00FF00FF) avec un décalage de 8 bits (division par 256 approximant celle par 255).
- Fonctions 8 bits : `O2argb8u_sover_by_coverage` (source-over avec couverture, avec un chemin rapide à couverture pleine : alpha 255 copie, alpha 0 ne fait rien, sinon fusion SWAR), `O2argb8u_copy_by_coverage` (interpolation source/destination selon la couverture), `O2ApplyCoverageToSpan_*` et `O2ApplyCoverageAndMaskToSpan_*` (mélange destination/source selon couverture, avec masque 8 bits par pixel multiplié à la couverture), et les modes `O2BlendSpan{Normal,Clear,Copy,SourceIn,XOR,PlusLighter}_8888`. Seuls ces six modes existent en octets.
- Fonctions flottantes : Normal, Multiply, Screen, Overlay, Darken, Lighten, ColorDodge, ColorBurn, HardLight, SoftLight, Difference, Exclusion, Hue, Saturation, Color, Luminosity (modes de mélange « séparables » et non séparables), plus les opérateurs de Porter-Duff : Clear, Copy, SourceIn, SourceOut, SourceAtop, DestinationOver, DestinationIn, DestinationOut, DestinationAtop, XOR, PlusDarker, PlusLighter.

### Algorithmes et flux
- Source-over prémultipliée : résultat = source + destination × (1 − alpha source), appliqué à tous les canaux, alpha compris. Multiply : s×(1 − αd + d) + d×(1 − αs). Screen : s + d − s×d. Darken/Lighten : min/max des deux expressions « source par-dessus » et « destination par-dessus ». Difference et Exclusion exprimées en prémultiplié. XOR : s×(1 − αd) + d×(1 − αs).
- Lighten calcule aussi l'alpha par les deux côtés et prend le maximum, car le max sur les couleurs peut faire dépasser l'alpha par imprécision flottante.
- Hue et Saturation convertissent source et destination en HSL (formules classiques par secteurs de 60°) et recombinent teinte/saturation/luminance, mais sans tenir compte de la prémultiplication.

### Pièges et choix non évidents
- Marquages d'état laissés par l'auteur dans les commentaires : plusieurs fonctions sont déclarées « broken » (Overlay, ColorDodge, ColorBurn, HardLight, SoftLight, Hue, Saturation, Color, Luminosity, PlusDarker) et celles qui « passent le test visuel » sont les autres. SoftLight, Color et Luminosity ne font rien de plus que recopier la destination (stubs). PlusDarker applique la formule documentée mais est marqué comme ne fonctionnant pas.
- La variante 8 bits n'a que six modes : un mode non couvert en octets doit forcément passer par le chemin flottant (le chemin d'appel est dans `O2Context_builtin.m`, déjà noté).
- Les deux variantes de `sover_by_coverage` (SWAR et version naïve) sont conservées dans le fichier : la version SWAR est active.
- Approximation par 256 au lieu de 255 : un pixel opaque blanc peut ne pas rester exactement à 255 après plusieurs fusions ; Cocotron borne explicitement les sommes à 255.

### Pertinence pour ipart
- Référence directe pour implémenter `CGBlendMode` : les 12 modes séparables + les 4 non séparables + les 11 opérateurs de composition (Clear, Copy, SourceIn/Out/Atop, DestinationOver/In/Out/Atop, XOR, PlusDarker, PlusLighter) forment exactement l'énumération de `CGContextSetBlendMode`. Les formules prémultipliées sont une base fiable pour les modes marqués corrects ; pour les modes « broken » et les stubs, ipart doit s'appuyer sur la spécification (W3C compositing) et non sur ce code.
- Chemin chaud iOS : source-over prémultiplié 8 bits avec couverture ; reprendre l'idée SWAR (deux canaux par mot) ou, en Rust, laisser l'auto-vectorisation sur des tableaux de `u8` ou `std::simd`.
- Le contrat « le résultat est écrit dans le tampon source » évite une allocation mais rend le code difficile à raisonner ; préférer en Rust une signature `fn blend(src: &[Px], dst: &mut [Px])` explicite.

## BRUT : Onyx2D/O2Paint.m (49), O2Paint_color.m (98), O2Paint_pattern.m (85), O2Paint_axialGradient.m (189), O2Paint_radialGradient.m (169), O2Paint_ramp.m (296), O2Paint_image.m (394) : 1 280 lignes, lus en entier par moi
### Rôle
- Famille de « peintures » : un objet peinture est un générateur de spans de pixels prémultipliés pour la ligne y à partir de x. Le rasteriseur ne connaît que l'interface commune (deux pointeurs de fonction, `_paint_largb8u_PRE` et `_paint_largb32f_PRE`, qui remplissent un span et renvoient une longueur) et reste ignorant du type de remplissage. Ce sont les remplissages de `CGContext` : couleur unie, motif (pattern), dégradé axial, dégradé radial, image.

### Structures et invariants
- Base `O2Paint` : matrice surface→peinture (`m_surfaceToPaintMatrix`) et drapeau `isOpaque` (vrai dès que tous les pixels générés ont alpha 1, ce qui autorise des chemins rapides de copie).
- Valeur de retour des fonctions de span : longueur positive = span valide de cette longueur ; négative = le span est entièrement « sauté » (hors du gradient non étendu), l'appelant ne doit rien dessiner pour ces pixels. Les gradients renvoient le nombre de pixels contigus jusqu'au premier changement d'état sauter/dessiner (le rasteriseur rappelle pour la suite).
- Couleur unie : couleur bornée puis prémultipliée, converties une fois en octets ; chaque span répète la valeur.
- Rampe de couleurs (`O2Paint_ramp`) : base commune aux gradients ; échantillonne la fonction de dégradé (`O2Function`) en N arrêts uniformément espacés sur [0,1] (N = longueur du gradient en pixels de périphérique borné à [2, 8192] pour l'axial ; 1024 pour le radial), convertit gris/RGB/CMYK en RGBA, prémultiplie, garde les versions flottante et octet. `isOpaque` est faux si un arrêt a un alpha < 1. Hypothèse documentée : le domaine de la fonction est supposé 0..1 sans projection sur le domaine réel.
- Gradient axial : vecteur u = fin − début, `oou` = 1/|u|², `rho` = taille du filtre en unités de gradient (norme du gradient de g par pixel, dérivée par la matrice) ; cas dégénéré (début = fin) : g = 1 partout. Paramètre g = produit scalaire (point − début, u) × oou. Chemin octet : accélérateur « fast ramp » qui prend simplement l'arrêt le plus proche (sans interpolation ni filtre), par commodité de vitesse ; chemin flottant : `O2PaintColorRamp` filtre l'intervalle [g − rho/2, g + rho/2].
- Gradient radial : résolution d'une équation quadratique (formes cercle de départ / cercle d'arrivée, rayons R et r, focale = point de départ relativement au centre d'arrivée) ; choisit la racine « extérieure » si elle est visible (selon extension début/fin et signe de l'inclinaison), sinon l'intérieure ; si le rayon résultant est négatif, g = NaN (⇒ pixel sauté). `rho` fixé à 0,01 avec un TODO.
- Motif : image répétée par modulo ; le chemin octet échantillonne au plus proche voisin sans distorsion ; le chemin flottant renvoie ROUGE opaque (placeholder de debug) : le motif n'est donc supporté qu'en octets.
- Image : `O2Paint_image` choisit à l'init la fonction de span selon (a) le mode (multiplier avec une autre peinture, pochoir, normal), (b) la qualité d'interpolation (haute et basse ⇒ bilinéaire ; aucune ⇒ plus proche voisin), (c) la matrice surface→image : translation entière pure (échelle 1, pas de rotation, retournement vertical autorisé, décalage entier) ⇒ copie directe ; translation flottante pure ⇒ bilinéaire à fraction constante ; sinon bilinéaire/ponctuel général. Un masque optionnel (image) est échantillonné avec sa propre matrice puis multiplié au span ; un alpha global (`setAlpha:`) multiplie le résultat (ignoré si ≥ 0,999).

### Algorithmes et flux
- Filtrage du dégradé : intégration exacte de la rampe linéaire par morceaux sur [gmin, gmax] (moyenne des couleurs d'arrêts interpolés aux bornes, trapèzes entre arrêts, divisée par rho), plus les contributions hors de [0,1] si le gradient est étendu (couleur du premier/dernier arrêt multipliée par la longueur dépassante). Si rho = 0, interpolation simple entre deux arrêts voisins. C'est un antialiasing du gradient, mais commenté dans le code comme excessif vu l'échantillonnage déjà dense.
- Modes d'image « multiplier » (peinture × image, canal par canal) et « pochoir » (peinture × image avec alpha de la peinture propagé) viennent d'OpenVG et servent peu pour CoreGraphics.

### Pièges et choix non évidents
- Le chemin octet des gradients axiaux ne filtre pas et prend l'arrêt par plancher : artefacts « en escalier » aux mêmes angles que Quartz, signalés comme tels par l'auteur.
- Le chemin flottant du motif est un stub rouge ; le bilinéaire 8 bits du motif n'existe pas.
- Plusieurs variantes bicubiques sont désactivées (`#if 0`, « lent et buggé ») : l'interpolation « haute » est donc bilinéaire.
- Le retour négatif pour « sauter » est un protocole implicite entre peinture et rasteriseur, fragile si l'appelant l'oublie.
- La conversion CMYK du gradient ignore l'espace réel (formule naïve) et la dimension d'alpha est lue à l'indice 4.

### Pertinence pour ipart
- Modèle de pipeline de remplissage très transposable : l'interface « générateur de span prémultiplié + drapeau opaque » découple les remplissages du rasteriseur. En Rust : un trait `Paint { fn span(&self, x, y, out: &mut [Px]) -> SpanResult }` avec une variante `Skip(n)` explicite plutôt qu'un signe.
- Fonctions CoreGraphics concernées : `CGContextSetFillColor`, `CGShading`/`CGGradient` (axial et radial, avec options « étendre avant/après »), `CGPattern`, dessin d'`CGImage` (avec `CGContextSetInterpolationQuality`, `CGContextSetAlpha`), `CGContextClipToMask`. UIKit/SwiftUI s'appuient fortement sur les dégradés linéaires (`CAGradientLayer`, `LinearGradient`) et radiaux : l'échantillonnage en rampe de N arrêts (table de couleurs précalculée) est la technique à retenir ; échantillonner avec interpolation linéaire dans la table plutôt que par plancher.
- Les chemins rapides par classification de la matrice (translation entière, translation flottante) valent une généralisation en Rust : ils couvrent la quasi-totalité des blits UIKit (vues non transformées, positions fractionnaires).
- À ne pas copier : pochoir/multiplier OpenVG (inutiles), stub rouge, retour négatif implicite, filtre par intégration quand une table dense suffit.

## BRUT : Onyx2D/O2ClipState.m (149), O2ClipPhase.m (49), O2ClipMask.m (0 ligne : fichier vide), O2GraphicsState.m (496) : lus en entier par moi
### Rôle
- `O2ClipState` : représentation du découpage courant, qui s'accumule par intersections successives. `O2ClipPhase` : une étape de découpage (chemin non zéro, chemin pair-impair, ou masque image avec rectangle et transformation). `O2GState` : pile d'états graphiques de `CGContext` (tout ce qu'un `CGContextSaveGState` doit capturer).
- `O2ClipMask.m` est vide dans ce dépôt (l'en-tête existe, l'implémentation du masque 8 bits est ailleurs, dans `O2Context_builtin.m`, déjà noté).

### Structures et invariants
- Le découpage est classé par type pour permettre aux contextes de choisir un chemin rapide : aucun, un rectangle, un chemin, un rectangle + un chemin, rectangle + plusieurs chemins, plusieurs chemins, plusieurs chemins et masques. Transitions à l'ajout : rectangle + rectangle = intersection de rectangles (reste « un rectangle ») ; un chemin non rectangulaire fait monter le type d'un cran ; à partir de « plusieurs » plus rien ne change. En parallèle, chaque ajout est TOUJOURS journalisé comme phase dans un tableau (`_phases`), donc un contexte peut rejouer toute la séquence quand le type agrégé ne suffit pas. Ajouter un masque force le type « plusieurs chemins et masques ».
- Détection de chemin rectangulaire par `O2PathIsRect` ; copie du chemin à l'ajout (valeur immuable).
- Limitations notées dans le code (FIXME) : l'agrégation des chemins pair-impair est fausse (la fusion devrait se faire séparément) ; la journalisation systématique des phases est temporaire.
- `O2GState` contient : matrice périphérique (`_deviceSpaceTransform`, initialisable avec un retournement vertical = origine en haut), matrice utilisateur séparée (`_userSpaceTransform`), état de découpage, couleurs de trait et de remplissage (avec drapeau « sale » pour reconstruire la peinture), police + taille + encodage + largeurs PDF (avec drapeau « police sale »), phase de motif, épaisseur de ligne (1), limite de biseau (10), extrémités/jointures, pointillés (copiés à la sauvegarde), mode de fusion (normal), qualité d'interpolation, antialiasing (activé, qualité 64), lissage des polices (activé, style 0x30, valeur relevée sur macOS 26.7.3 pour un contexte bitmap), alpha global (1), aplatissement, intention de rendu, ombre (décalage, flou, couleur, noyau gaussien précalculé), et paramètres de texte (espacement de caractères et de mots, interligne, élévation, échelle horizontale, mode de dessin).
- La copie d'état (équivalent de la sauvegarde) copie par valeur les scalaires, duplique le découpage, les couleurs et les pointillés, partage police/encodage/noyau d'ombre par comptage de références.
- Le CTM est stocké deux fois : appliquer une transformation concatène à la matrice périphérique ET à la matrice utilisateur ; toute modification marque la police comme sale (la taille effective des glyphes en dépend).

### Algorithmes et flux
- Ombre : `setShadowOffset:blur:color:` construit immédiatement le noyau gaussien pour l'écart-type donné (voir `O2Surface.m`) ; sans couleur, aucun noyau (pas d'ombre) ; l'ombre par défaut est noire à un tiers d'opacité.
- Conversions de points et de tailles utilisateur ↔ périphérique par la matrice (ou son inverse) ; conversions de rectangles : « non implémenté » (lèvent une exception) ; `clipBoundingBox` aussi.

### Pièges et choix non évidents
- Le découpage « un rectangle » ne conserve que des rectangles alignés sur les axes dans l'espace où ils ont été ajoutés ; une rotation de CTM entre deux découpages rectangulaires fausserait l'intersection si la matrice n'était pas déjà appliquée aux chemins (le chemin est ajouté dans un espace déjà transformé par l'appelant, voir `O2Context.m`).
- Un fichier vide (`O2ClipMask.m`) peut tromper un lecteur : l'implémentation du masque est dans le contexte.

### Pertinence pour ipart
- `CGContextSaveGState/RestoreGState` : pile d'un `struct GState` cloné (en Rust : `#[derive(Clone)]` + `Vec<GState>`), avec les mêmes valeurs par défaut que ci-dessus (épaisseur 1, miter 10, antialiasing actif, alpha 1) : ce sont aussi celles de CoreGraphics.
- Le découpage typé (rectangle seul, chemin seul, combinaison) est une optimisation pertinente : la quasi-totalité des clips UIKit sont un rectangle (`clipsToBounds`) ou un rectangle arrondi (`cornerRadius` + `masksToBounds`) ; prévoir `Clip::Rect(IRect)` en premier et ne recourir à un masque 8 bits que pour les chemins arbitraires.
- Garder le CTM séparé « utilisateur » et « périphérique » seulement si nécessaire (pour le texte) ; sinon une seule matrice suffit.
- Retournement vertical : UIKit a l'origine en haut à gauche ; CoreGraphics en bas à gauche ; le contexte de dessin d'une vue UIKit est créé avec un retournement d'axe Y de la hauteur : reprendre `initFlippedWithDeviceHeight`.

## BRUT : Onyx2D/O2BitmapContext.m (223), O2Context_builtin_FT.m (351), O2Context_distill.m (107), O2GlyphStencil.m (52) : lus en entier par moi (affichage filtré : bannières de licence et lignes de commentaire seules omises, tout le code lu)
### Rôle
- `O2BitmapContext` : contexte de dessin dont la destination est une `O2Surface` (équivalent de `CGBitmapContextCreate`) ; il crée la surface, fixe la matrice périphérique initiale et expose l'API d'accès (données, dimensions, ligne, espace colorimétrique, infos alpha/bitmap, création d'image).
- `O2Context_builtin_FT` : sous-classe du contexte logiciel intégré qui dessine le texte avec FreeType (rastérisation de glyphes en bitmap de couverture, puis fusion dans la surface). Le fabricant de contexte bitmap (`+createWithBytes:...`) instancie cette classe : c'est donc la classe réellement utilisée.
- `O2Context_distill` : contexte « qui ne dessine rien » (toutes les opérations de dessin sont vides) et qui sert à extraire le texte positionné : il calcule pour chaque chaîne les glyphes, le Unicode et les rectangles de chaque glyphe, et les envoie à un délégué.
- `O2GlyphStencil` : petite structure de couverture 8 bits d'un glyphe (largeur, hauteur, left, top, octets copiés ligne à ligne sans la foulée).

### Structures et invariants
- `O2BitmapContext` : la matrice périphérique initiale retourne l'axe Y de la hauteur de la surface (origine en bas à gauche comme CoreGraphics) sauf si le contexte est demandé déjà « flipped ». Si la création de la surface échoue (ligne trop courte, taille non représentable, format non supporté), le callback de libération est quand même appelé avec les données de l'appelant avant de renvoyer nil (comportement relevé sur macOS, non documenté). À la destruction, le callback reçoit le tampon de pixels (propre ou fourni) tant qu'il est valide, puis la surface est libérée.
- `bitsPerPixel` d'un contexte est recalculé depuis composantes × nombre de composantes de l'espace + une composante si l'alpha est présent (premultiplié ou non, premier ou dernier) ; « NoneSkip » n'ajoute pas de composante mais compte un octet de remplissage dans la surface (incohérence apparente avec `O2Surface`, qui lui force 32 bits).
- Texte FreeType : verrou de surface pris pour tout le run, verrou de police (`@synchronized`) pour toute la rastérisation (la face FreeType et son emplacement de glyphe sont partagés) ; la taille de police est la taille de point multipliée par la composante d'échelle du « text rendering matrix » (Trm) ; cuisson de la rotation et du cisaillement dans une matrice 16.16 appliquée aux contours des glyphes, avec choix du signe du retournement vertical d'après `Trm.d`/`Trm.b` ; le décalage fractionnaire de l'origine est quantifié en N sous-pixels (indice passé au cache de glyphes) si le positionnement sous-pixel est autorisé, sinon l'origine est arrondie à l'entier.
- Réglages lus pour le texte : antialiasing du contexte ET de l'état graphique ; « lissage de police » seulement si l'antialiasing est actif et autorisé ; niveau de lissage lu dans la préférence utilisateur `AppleFontSmoothing` (valeur par défaut 2, bornée à 3 ; 0 désactive) via les préférences CoreFoundation.

### Algorithmes et flux
- `showGlyphs` : construire une peinture unie depuis la couleur de remplissage → fixer la taille FreeType (72 ppp, taille en 1/64) → pour chaque glyphe : calculer origine (entière + indice sous-pixel), demander au police un glyphe en cache (`rasterizeGlyph` : bitmap de couverture, left/top) → fusionner le bitmap dans la surface → avancer le point d'écriture de l'avance (matricée par Trm) ; à la fin concaténer les avances à la matrice de texte pour que des appels successifs s'enchaînent sans dérive.
- Fusion d'un bitmap (`renderFreeTypeBitmap`) : découper par le rectangle de vue (viewport) → pour chaque ligne : lire la destination (accès direct si le format le permet, sinon tampon temporaire), demander à la peinture un span source, fusionner avec le mode de fusion courant (source-over par défaut), puis interpoler destination/source avec la couverture du glyphe (octet par pixel), et réécrire dans la surface si le tampon était temporaire. Une longueur de span négative de la peinture signifie « sauter ces pixels ». Le bitmap peut avoir une foulée négative (lignes de bas en haut).
- Distillation : décode les octets du texte en glyphes et Unicode via l'encodage de l'état, calcule les avances (largeurs PDF × taille de police, ou avances par défaut de la police), ajoute l'espacement de caractères, génère un rectangle par glyphe (origine décalée de la descente de la police, largeur = avance matricée, hauteur = taille matricée), met à jour la matrice de texte, appelle le délégué.

### Pièges et choix non évidents
- Marqueur FIXME : la distillation utilise Trm qui contient la matrice périphérique (identité ici), alors qu'il faudrait seulement le CTM pour obtenir des coordonnées en espace utilisateur par défaut.
- Le chemin FreeType n'applique ni le découpage par masque ni le découpage par chemin au texte : seul le rectangle de vue limite l'écriture (donc un clip arrondi ne s'applique pas au texte dans cette fonction).
- Lecture des préférences par appel à `showGlyphs` (pas de cache) : coût inutile ; sur ipart ce réglage doit être une constante ou un paramètre du moteur.
- `O2BitmapContextGetBitsPerPixel` renvoie une valeur différente de la taille de pixel réelle de la surface pour les formats « skip » : ne pas s'y fier pour l'accès mémoire.

### Pertinence pour ipart
- `CGBitmapContextCreate` : la cible du rendu logiciel d'ipart ; reprendre le contrat « le callback de libération est appelé sur tous les chemins, y compris l'échec de création » (vérifié sur macOS), utile pour des apps qui gèrent leur mémoire par ce callback.
- Texte : la chaîne « glyphes → bitmap de couverture en cache (par police, taille, sous-pixel, matrice) → fusion par couverture » est exactement ce qu'il faut pour `CTFont`/`CTLine` et UILabel ; ipart peut utiliser FreeType (ou `fontdue`/`ab_glyph` en Rust) avec un cache de glyphes par (police, taille, indice sous-pixel). Le positionnement sous-pixel quantifié à quelques pas est un bon compromis qualité/cache.
- Le contexte « distill » correspond à l'extraction de texte positionné (accessibilité, VoiceOver, recherche de texte dans les PDF) : une idée à garder pour l'arbre d'accessibilité d'ipart, qui n'a pas besoin de dessiner pour obtenir les rectangles de texte.
- À éviter : verrous de police par run (préférer des polices immuables partagées et un cache par thread), lecture de préférences à chaque appel, hypothèse que le découpage ne s'applique pas au texte.

## BRUT : Onyx2D/VGPath.m (1713 lignes, lu en entier par moi)
**Rôle** : tessellation d'un O2Path en polyligne de sommets annotés, puis génération de la géométrie de trait (stroke) et de remplissage vers le rasteriseur. Dérivé du code de référence OpenVG 1.0.1.
**Structures et invariants**
- Un sommet porte : position utilisateur, tangente unitaire, longueur cumulée le long du chemin, masque de drapeaux. Drapeaux : début/fin de sous-chemin, début/fin de segment, fermeture explicite, fermeture implicite (provoquée par un MoveTo ou la fin du chemin).
- Table `_segmentToVertex` : par élément du chemin, indices du premier et du dernier sommet. Segment de longueur nulle : début = fin = dernier sommet courant (ignoré).
- Boîte englobante utilisateur mise à jour à chaque ajout de sommet ; boîte transformée = transformation des 4 coins de la boîte utilisateur (donc conservatrice, pas serrée, sous rotation).
- Les sommets sont en cache : `VGPathTessellateIfNeeded` ne fait rien si le nombre de sommets est > 0 (un chemin sans aucun sommet est donc re-tessellé à chaque appel).
**Algorithmes**
- Les segments de milieu de chemin partagent leurs extrémités ; la longueur cumulée n'augmente pas pour les arêtes de fermeture implicite.
- Droite : rejet si points égaux. Quadratique et cubique : découpage fixe en 256 pas uniformes (pas d'adaptation à la CTM) ; tangentes par dérivée analytique, repli sur la tangente précédente si nulle ; tangentes d'entrée/sortie dégénérées recalculées depuis les points de contrôle voisins. Un sous-diviseur adaptatif (méthode de Feng Yuan) existe sous `#if 0` : abandonné car insensible à la CTM et plantait sur NaN.
- Fermeture : si le sous-chemin n'a pas de géométrie, deux arêtes factices (aller/retour) pour qu'un point nu soit tracé avec caps ; sinon arête vers le point de départ, tangente reprise du dernier segment si longueur nulle.
- Trait en pointillés : machine à états avec `inDash`, index dans le motif, prochaine borne ; sur chaque segment on boucle sur les événements de tirets jusqu'au prochain sommet ; les tirets de longueur nulle touchant le sommet sont inclus pour générer une jointure ; un tiret en cours en fin de segment reste ouvert (pas de cap) pour être joint au suivant. Garde-fou : message de log si plus de 10000 motifs par segment. À la fermeture du sous-chemin : jointure début/fin si les deux sont dans un tiret, sinon caps séparés.
- Requêtes : longueur de chemin, point et tangente à une distance donnée (recherche linéaire du segment puis interpolation linéaire des positions et des tangentes, sans renormaliser).
**Pièges**
- 256 segments par courbe quel que soit le zoom : coût et faible qualité aux grands rendus.
- Sommets stockés avec NSZone realloc doublant la capacité ; la capacité initiale ne doit jamais être 0.
- Longueurs plafonnées à FLT_MAX pour coordonnées extrêmes.
- Fichier en encodage hérité (non UTF-8) ; commentaire de la méthode cubique mentionne un plantage avec NaN.
**Pertinence pour ipart** : modèle de référence pour un tessellateur de chemins en Rust ; mieux vaut aplatir de façon adaptative avec tolérance en espace périphérique, et garder le principe des drapeaux de sommet pour joins/caps/dashes corrects.

## BRUT : Onyx2D/O2Path.m (716 lignes, lu en entier par moi)
**Rôle** : chemin immuable : deux tableaux (opérateurs en octets, points) copiés à la construction ; copie = simple retain (immuabilité). Fournit requêtes (vide, rectangle, boîte, point contenu, applicateur) et conversion trait → contour via FreeType.
**Structures et invariants**
- Types d'éléments : MoveTo (1 point), LineTo (1), QuadTo (2), CurveTo (3), Close (0). Table de tailles {1,1,2,3,0}.
- Allocation minimale de 1 octet/point pour éviter un malloc de 0.
**Algorithmes**
- Point contenu : test rapide par boîte englobante, puis comptage de croisements (pair-impair) ou nombre d'enroulement (non nul), algorithme classique de softsurfer ; courbes subdivisées récursivement par de Casteljau jusqu'à un critère de planéité (seuil 0,6 sur une borne de distance), quadratiques élevées en cubiques.
- Boîte englobante : calculée sur tous les points, contrôle compris (donc surestimée pour les courbes).
- Test rectangle : exactement 5 éléments (Move, 3 Line, Close) avec côtés alignés ; ordre des coordonnées signalé comme douteux dans le code (FIXME).
- Trait vers contour (FreeType présent) : validation stricte (largeur finie > 0, limite de mitre entre 1 et 32768, cap et join 0..2, transformation finie) ; coordonnées relatives au premier point, mises à l'échelle en virgule fixe (échelle 65536 réduite par moitiés pour rester sous 2^26 environ, car FreeType suppose du 32 bits) ; sous-chemins dégénérés (tous les points égaux) : un cap rond produit un disque, les autres un rien ; un sous-chemin dont tous les points s'arrondissent au même point fixe est refusé (retour nil) ; résultat exporté puis décomposé en chemin avec fermeture de contours ; tout non-fini → nil.
**Pièges**
- Point courant faux après un Close (commentaire du code).
- Le résultat d'échec est nil, sans distinction de cause.
- Le trait FreeType ne gère pas les pointillés ici (voir O2PathDashing).
**Pertinence pour ipart** : bon modèle d'API de chemin immuable ; la validation d'entrées non finies est à reprendre ; envisager un stroker Rust natif plutôt qu'une dépendance FreeType, en gardant ces garde-fous.

## BRUT : Onyx2D/O2MutablePath.m (525 lignes, lu en entier par moi)
**Rôle** : construction incrémentale de chemins ; chaque primitive applique optionnellement une matrice aux points à l'insertion (les points stockés sont donc déjà transformés).
**Structures** : mêmes tableaux que O2Path plus capacités ; croissance par doublement à partir de 1 ; Close n'ajoute aucun point ; `copyWithZone` d'un chemin mutable renvoie un O2Path immuable distinct.
**Algorithmes**
- Ellipse : 4 courbes cubiques avec constante magique 0,5518 (légèrement différente de 0,5523), départ à gauche, 13 points.
- Arc : angles réduits modulo 2π, découpage par quarts de tour, courbes calculées depuis un modèle normalisé puis tournées ; sens horaire = inversion des points. Premier point : MoveTo si chemin vide, sinon LineTo (ligne de liaison).
- Arc relatif (variante plus récente, écrite par la maintenance de ce fork) : validation de finitude, pas de ceil avec tolérance, poignée de Bézier 4/3·tan(balayage/4) — plus propre que AddArc.
- ArcToPoint : calcul trigonométrique par la loi des sinus (acos des vecteurs), back-transformation du point de départ par l'inverse de la matrice ; pas de gestion de rayon nul ni de points colinéaires (division par zéro possible) ; `#if 0` d'un repli en coin vif.
- AddRect : ordre min→max horizontal puis vertical, « conforme à la documentation ».
- AddPath : concaténation avec matrice optionnelle.
**Pièges** : AddArc avec tableau de taille variable sur la pile ; ArcToPoint dépend d'une hypothèse non vérifiée sur la matrice ; fmod peut donner un angle négatif et l'écart revient à ajouter 2π une seule fois.
**Pertinence pour ipart** : implémenter l'arc relatif (version propre) comme référence, ajouter les cas dégénérés absents de ArcToPoint.

## BRUT : Onyx2D/O2PathDashing.m (265 lignes, lu en entier par moi)
**Rôle** : produit un chemin ouvert fait des tronçons « allumés » du motif de pointillés (alternative à la logique de VGPathStroke dashed).
**Structures** : DashSegment = droite ou cubique (quadratiques élevées en cubiques par le facteur 2/3) avec longueur et table d'arc de 257 entrées ; Dasher = motif, index, reste de l'élément, indicateur de tiret ouvert.
**Algorithmes** : motif impair doublé pour inverser les rôles ; valeurs absolues ; phase ramenée par fmod dans le cycle ; longueur de courbe par échantillonnage 256 pas ; paramètre à une distance par recherche dichotomique dans la table + interpolation ; sous-cubique par deux subdivisions de Casteljau ; un tiret traverse les segments sans MoveTo supplémentaire ; Close ajoute le segment de retour s'il est non nul ; motif total 0 → chemin vide ; pas de motif → copie transformée.
**Pièges** : phase réinitialisée à chaque sous-chemin (conforme à la spec CG) ; un tiret qui se termine exactement à la fin d'un segment avec longueur suivante nulle sort de la boucle ; aucun cap/join géré ici (déléguée au stroker).
**Pertinence pour ipart** : algorithme simple et robuste à reprendre tel quel (arc-length table + dichotomie).

## BRUT : Onyx2D/O2Geometry.m (24 lignes), O2AffineTransform.m (118), O2Layer.m (68) (lus en entier par moi)
- O2Geometry.m : trois constantes (rect, point, taille nuls).
- O2AffineTransform.m : matrice 2x3 (a b c d tx ty) en convention ligne-vecteur ; Concat(x, y) = appliquer x puis y ; Rotate/Scale/Translate PRÉ-multiplient la nouvelle transformation (comme CoreGraphics : la nouvelle op est appliquée en premier) ; Invert : déterminant nul → retourne la matrice inchangée (piège : pas d'erreur) ; rotation avec sin/cos double ; la taille ignore la translation.
- O2Layer.m : O2Layer = contexte compatible créé depuis un contexte parent + taille + dictionnaire non utilisé ; la surface retenue est celle du contexte PARENT (et non celle du nouveau contexte) : piège potentiel (O2LayerGetSurface lit en fait celle du contexte de la couche via _context, mais le champ _surface reste celui du parent).
- Pertinence ipart : reproduire la sémantique de pré-multiplication de CGAffineTransform ; décider d'un comportement explicite (Option) pour l'inversion singulière.

## BRUT : Onyx2D/O2Encoding.m (203), O2DataProvider.m (202), O2DataConsumer.m (139), O2Function.m (130), O2Pattern.m (115), O2Shading.m (155) (lus en entier par moi)
- **O2Encoding.m** : table 256 entrées octet → (glyphe, unicode) ; variante CID : taille en glyphes = octets/2 ; carte CID→GID optionnelle en big-endian 16 bits, CID hors carte → glyphe 0 (.notdef) ; Unicode d'un CID = 0 (ToUnicode CMap non lue) ; tables MacRoman et WinAnsi complètes de 256 entrées (WinAnsi : cinq cases réservées à 0 dans 0x80–0x9F) ; « MacExpert » renvoie en fait MacRoman (placeholder). Copie immuable = retain, mutable = nouvelle copie. Mutateur borne l'index avec un log.
- **O2DataProvider.m** : deux modes : accès direct (octets en mémoire, `NSData` conservé) ou fichier (flux d'entrée, lecture par décalage via la propriété d'offset du flux) ; `CreateWithData` enveloppe sans copie et appelle le callback de libération au dealloc ; fichier illisible ou URL non chargeable → nil ; `getBytes:range:` en mode mémoire tronque à la fin (retourne la longueur réduite, -1 si départ hors données), en mode fichier fait seek+read (non thread-safe) ; `CopyData` copie toujours. Le flux d'entrée est ouvert même en mode direct (inutile).
- **O2DataConsumer.m** : abstraction d'écriture par callbacks (put, release) ; variantes NSMutableData (append) et fichier (création du fichier tronque l'existant ; FileHandle ; erreur d'écriture loguée et retourne 0) ; seulement les URL de fichier.
- **O2Function.m** : fonction 1-D → n-D par callback ; domaine et plage stockés par paires (min,max) ; valeurs par défaut [0,1] ; entrée bornée au domaine, sorties bornées à la plage ; `isLinear` toujours NO.
- **O2Pattern.m** : motif de tuile : callback de dessin, bornes, matrice, pas x/y, mode de tiling, colorié ou non ; `GetImage` renvoie en fait le pointeur info (nom trompeur) ; pas de rendu de tuiles dans ce fichier (le rasteriseur le fait ailleurs).
- **O2Shading.m** : dégradé axial ou radial (point/rayon de départ et fin, fonction, extension avant/après) ; domaine fixé à [0,1] ; retient espace colorimétrique et fonction.
- Pertinence ipart : représenter dégradés comme (fonction de couleur échantillonnée en table, extension) ; copier le clamp domaine/plage ; DataProvider = trait de lecture avec accès direct ou par plage.

## BRUT : Onyx2D/O2Color.m (419 lignes, lu en entier par moi)
**Rôle** : objet couleur = espace + composantes (alpha toujours en dernier, donc N+1 valeurs) + motif optionnel. Conversion vers RGB périphérique et vers un autre espace.
**Algorithmes**
- Génériques (gris/RGB) créés dans les espaces nommés « Generic » ; repli sur espace périphérique si introuvable ; CMYK générique = périphérique.
- Conversion vers RGB périphérique : gris → réplique ; RGB → identité ; CMYK → via CMY (chaque canal = canal×(1−K)+K puis complément à 1) ; DeviceN : une seule composante supportée, évaluation du transform de teinte puis conversion de l'espace alternatif ; Lab, Indexed, Pattern : non implémentés (log + noir opaque + code retour 0).
- Conversion entre espaces : si les deux ont un profil colorimétrique → par XYZ (module ColorConversion) ; sinon même modèle → copie brute des composantes ; sinon passe par RGB périphérique ; vers gris : poids de luma Rec.709 ; vers CMYK : génération totale de noir (K = 1 − max RGB).
**Pièges** : la conversion « copie brute » entre deux espaces RGB sans profil ignore toute différence ; copie d'une couleur = retain ; EqualToColor compare l'espace puis les composantes à égalité stricte flottante ; tableau variable sur pile dans CopyWithAlpha.
**Pertinence ipart** : le chemin chaud n'a besoin que de sRGB/ P3 → BGRA8 ; implémenter conversions via XYZ seulement pour les espaces non périphériques.

## BRUT : Onyx2D/O2ColorConversion.m (287 lignes, lu en entier par moi) — ATTENTION LICENCE
- **Licence de l'en-tête : GPLv3 (Darling, 2026), pas la licence permissive du reste de Onyx2D.** Non Apple donc non exclu, mais c'est du code copyleft : ipart (clean-room) ne doit s'en servir que comme source de comportements observés, sans recopie.
- **Rôle** : profils colorimétriques synthétiques (matrices primaires→XYZ D50 et inverse, courbe de transfert, drapeaux gris/étendu) et conversion source→destination via XYZ.
- **Données** : primaires (chromaticités) pour sRGB, Display P3, BT.2020, Adobe RGB 1998, Generic RGB (et linéaire). Point blanc D65 ; adaptation Bradford vers D50 (espace de connexion de profil), matrice calculée en inversant la matrice des primaires normalisée au blanc.
- **Particularités documentées comme « quirks macOS »** (observés par sondes en boîte noire) : Generic RGB = gamma 1,8 avec primaires propres ; ITUR_709 et ITUR_2020 = puissance pure 2,4 (pas la courbe par morceaux) ; les espaces gris « gamma 2.2 » et « Extended Gray » utilisent la courbe sRGB, Generic Gray est une puissance 1,8, les gris linéaires sont linéaires ; luminance des conversions vers gris prise dans le PCS D50 (Y du rouge sRGB = 0,2225 et non 0,2126) ; écarts observés inférieurs à 0,015. Espaces sans profil : DCI-P3, ROMM, ITU-R 2100.
- **Algorithme** : nom `kCGColorSpace<Suffixe>` (préfixe « Extended » = plage non bornée) → profil ; décodage (sRGB par morceaux seuil 0,04045, puissance, ou 709) en conservant le signe ; matrice vers XYZ ; matrice inverse du profil cible ; ré-encodage ; bornage 0–1 sauf extended. Source grise : axe neutre = blanc × luminance décodée.
- **Pertinence ipart** : source de valeurs de vérité pour la parité CoreGraphics (primaires, gammas, luminance gris) ; à réimplémenter à partir des chromaticités publiques et de ces observations.

## BRUT : Onyx2D/O2ColorICC.m (280 lignes, lu en entier par moi) — LICENCE GPLv3 (Darling, 2026)
- **Rôle** : synthétise un profil ICC (v2.1 ou v4.0) à partir d'un O2ColorProfile : en-tête de 128 octets, table de tags, tags desc/cprt/wtpt, rXYZ/gXYZ/bXYZ + courbes TRC (une seule courbe partagée par les trois canaux via des entrées de table pointant le même offset) ou kTRC pour le gris.
- **Détails** : tampon d'octets croissant (doublement) ; big-endian explicite ; nombres s15Fixed16 ; alignement 4 octets ; courbe sRGB = courbe paramétrique de type 3 (constantes IEC 61966-2-1) ; gamma représentable en u8Fixed8 → courbe `curv` à 1 entrée (v2), sinon courbe paramétrique de type 0 en v4 ; v4 utilise des chaînes mluc UTF-16BE (« enUS »), v2 des chaînes desc/text ASCII ; point blanc = somme des colonnes de la matrice (D50) ; date de création fixe (1/1/2026), illuminant D50, ID de profil nul → sortie déterministe (comparable octet à octet) ; profil ITU709 (courbe par morceaux) refusé (retour NULL).
- **Piège/choix** : `CreateWithICCData` reconnaît un profil entrant en le comparant octet à octet aux profils synthétisés de chaque nom connu : un profil réel d'un fabricant identique en pratique mais différent en octets devient un espace anonyme sans profil colorimétrique.
- **Pertinence ipart** : seulement si des apps appellent CGColorSpaceCopyICCData ; sinon à ignorer.

## BRUT : Onyx2D/O2ColorSpace.m (501 lignes, lu en entier par moi)
- **Rôle** : espaces colorimétriques ; modèles Monochrome, RGB, CMYK, Lab, DeviceN, Indexed, Pattern. Les espaces nommés (sRGB, P3, génériques, Adobe, ITU) sont représentés comme RGB/gris périphériques portant un NOM ; la conversion exacte passe par le profil retrouvé par nom (O2ColorSpaceGetColorProfile) ; autres noms (DCI-P3, ROMM, ACES, XYZ, Lab, CMYK générique) → NULL.
- **Pièges** : (1) `isEqualToColorSpace` de la base ne compare que le modèle : sRGB et Display P3 sont « égaux » ; (2) la version Indexed caste `other` avec lui-même au lieu du paramètre (variable non initialisée) → comportement indéfini ; (3) `initWithPlatformRGB` met le drapeau à NO comme les autres ; (4) Pattern et Indexed : nombre de composantes 0 ou 1 ; (5) palette Indexed copiée par octet avec malloc ; DeviceN copie les noms ; (6) CreateWithICCData : vérifie la taille déclarée = longueur, la signature 'acsp' au décalage 36 et la signature d'espace de données au décalage 16 ; moins de 132 octets → NULL.
- **Pertinence ipart** : modéliser les espaces comme enum + profil optionnel ; comparer par identité de profil, pas par modèle seul.

## BRUT : Onyx2D/O2LZW.m (302 lignes) et O2zlib.m (461 lignes) (lus en entier par moi)
- **O2LZW.m** (dérivé de giflib, licence MIT-like) : décodeur LZW de type GIF utilisé pour les images TIFF/PDF : codes de 9 à 12 bits, tampon à décalage, tables préfixe/suffixe de 4096 entrées, pile de sortie ; codes Clear (256) et EOF (257) ; cas spécial « code courant = code en cours de construction » ; garde-fous contre les boucles (limite 4095 itérations) ; erreurs → code d'erreur et log ; octets écrits UN PAR UN dans un O2DataConsumer ; entrée lue octet par octet via un flux ; pas d'inversion de l'ordre des bits (GIF, bits de poids faible d'abord alors que TIFF les lit poids fort d'abord : à vérifier) ; l'appel unique `LZWDecodeWithExpectedResultLength` décode une longueur attendue et ignore l'erreur éventuelle (log seulement).
- **O2zlib.m** (dérivé de stb_image 0.57, domaine public) : inflate complet en mémoire : en-tête zlib (vérifie modulo 31, refuse dictionnaire, exige méthode 8), blocs stockés/fixes/dynamiques, table Huffman rapide 9 bits + recherche lente style JPEG, tampon de sortie doublant ; octets d'entrée manquants lus comme 0 (pas d'erreur d'EOF → boucle potentiellement longue sur flux tronqué) ; pas de vérification Adler-32 ; certaines erreurs sont des `assert` (désactivés en release) : codes de longueur invalides non rejetés ; distance > position rejetée.
- **Pertinence ipart** : utiliser des crates Rust éprouvées (flate2/miniz_oxide, weezl) plutôt que de porter ; retenir les modes d'échec à tester (flux tronqué, longueurs Huffman sur-souscrites, distances invalides).

---

# Annexe B : notes brutes QuartzCore (sous-agent, non revérifiées)

# Notes de lecture QuartzCore (darling-cocotron) pour ipart
Avertissement global : ce QuartzCore est une réécriture partielle récente (commentaires « QUIRK / Evidence: black-box macOS 26.7.3 / Test: tests/... »), pas le Cocotron historique. Stockage d'état via macro NS_EXTRA(CALayer, self)-> (struct d'ivars allouée à part, cf. CALayerInternal.h). Le rendu est branché sur un « CALayerContext » (timer + CARenderer GL), pas sur un moteur logiciel.

## BRUT : QuartzCore/CALayer.m (1396 lignes, lu en entier)
### Rôle
Implémentation de CALayer : arbre de couches, géométrie, propriétés d'apparence, display/layout, animations ajoutées par clé, résolution des « actions » (animations implicites), archivage (NSCoding). Aucune notion de modelLayer/presentationLayer dans ce fichier (à vérifier dans CARenderer/CAKeyedCoding).
### Structures et invariants
- Défauts (`_setDefaults`, partagé par `-init` et `-initWithLayer:`) : anchorPoint (0.5,0.5), position/bounds nuls, opacity 1, contentsScale 1, contentsCenter et contentsRect = (0,0,1,1), doubleSided YES, rasterizationScale 1, contentsGravity "resize", cornerCurve circular, allowsGroupOpacity YES, shadowColor noir opaque, shadowOpacity 0, shadowRadius 3, shadowOffset (0,-3), transform et sublayerTransform identité, filtres min/mag "linear", `_animations` = NSMutableDictionary vide, `_sublayers` = tableau vide (jamais nil).
- `initWithLayer:` ne copie RIEN (état par défaut, argument ignoré, pas d'exception) ; commentaire dit que c'est le comportement macOS observé et que la copie de présentation est remplie par le système, pas par cette méthode. Les sous-classes copient elles-mêmes.
- `_superlayer` est une référence non retenue (faible) ; `_sublayers` est un NSArray immuable remplacé en bloc (copie) à chaque modification : `setSublayers:` est le seul point de mutation (insert/remove/replace font mutableCopy -> modif -> setSublayers:).
- Contexte : `_context` (CALayerContext*) propagé récursivement aux sublayers et au mask par `_setContext:`. Changer de contexte supprime la texture GPU associée (`deleteTextureId:`) et vide `_textureId`.
- Champs de cache de rendu portés par la couche : `_textureId`, `_textureContents`, `_textureSeed` (accesseurs `_textureId/_setTextureId:` etc.). Hooks `_drawsOwnContent`, `_drawLayerContents:opacity:`, `_contentsForRendering:` (par défaut contents) que les sous-classes (shape, gradient, text, metal...) surchargent.
### Algorithmes et flux
- Insertion : `insertSublayer:atIndex:` valide (nil -> exception, index > count -> NSRangeException, cycle -> exception en remontant les ancêtres), retient la couche, la retire d'abord de son ancien parent (évite les doublons en déplacement intra-parent), insère dans copie, setSublayers:, startTimerIfNeeded. `insertSublayer:above:/below:` -> `_insertSublayer:nextTo:above:` : retire d'abord la couche si elle est déjà fille, cherche l'index du frère APRÈS retrait (index cohérent), exception si frère absent. `replaceSublayer:with:` no-op si l'ancienne n'est pas fille ; with nil = remove.
- `setSublayers:` : copie le tableau ; les nouvelles filles encore rattachées à un autre parent en sont retirées ; les anciennes filles non conservées perdent superlayer et contexte ; puis pose superlayer+contexte sur toutes les nouvelles ; `setNeedsLayout`.
- `removeFromSuperlayer` : appelle `_removeSublayer:` du parent (qui refait un setSublayers:), annule superlayer, contexte nil.
- Setters d'animation implicite : seuls position, bounds, opacity (trois propriétés !) consultent `animationForKey:`; si aucune animation de même clé ET `![CATransaction disableActions]`, appellent `actionForKey:` puis `runActionForKey:object:arguments:nil` AVANT d'affecter la valeur (donc l'action peut lire l'ancienne valeur = fromValue). Toutes les autres propriétés (transform, couleurs, cornerRadius...) n'ont pas d'action implicite ici ; elles appellent seulement `[context startTimerIfNeeded]` pour provoquer une nouvelle frame.
- `actionForKey:` : ordre de résolution = delegate `actionForLayer:forKey:` -> dictionnaire `actions` -> chaîne `style` (dictionnaires imbriqués via clé "style", clé "actions") -> `+defaultActionForKey:` (nil par défaut). NSNull => nil (extension NSNull implémente `runActionForKey:` vide). Sinon, si `_context == nil` retourne nil (pas d'animation implicite hors arbre hébergé par fenêtre : comportement macOS observé) ; sinon fabrique un CABasicAnimation(keyPath: key) avec fromValue = `valueForKey:key`. NB : l'animation créée n'est pas ajoutée à la couche ici : `runActionForKey:` de CAAnimation devra le faire (voir CAAnimation.m).
- `valueForKey:` spécial pour "bounds" et "frame" (NSValue rect) car KVC « cassé pour les structs » (FIXME) ; sinon super.
- `frame` = dérivé : size = bounds.size ; origin = position - size*anchorPoint (ignore la transform). `setFrame:` -> setPosition: (position = origin + size*anchor) puis setBounds: (garde l'origine de bounds, change la taille).
- `setBounds:` : si la TAILLE change -> `setNeedsLayout` et, si needsDisplayOnBoundsChange, `setNeedsDisplay`. Un changement d'origine seule ne déclenche rien.
- `display` : si la couche ne dessine pas elle-même (`_drawsOwnContent`) ET que le delegate répond à `displayLayer:`, le delegate pose contents et on sort. Sinon : bitmap de taille ceil(bounds.size) (pas de contentsScale ! à 1x), RGBA premultiplié first, ordre 32 host, efface, si `contentsAreFlipped` applique translate(0,h)+scale(1,-1), puis translate(-bounds.origin), `drawInContext:` (qui délègue à `drawLayer:inContext:`), crée CGImage et `setContents:`. Taille nulle -> contents nil. Pas de clip aux dirty rects : `setNeedsDisplayInRect:` = `setNeedsDisplay`.
- `contentsAreFlipped` = XOR de geometryFlipped sur toute la chaîne de superlayers (alors que macOS n'a pas cette définition ; ici c'est une approximation interne).
- `displayIfNeeded` : flag needsDisplay -> display. `layoutIfNeeded` : si needsLayout, clear puis `layoutSublayers` ; puis récursion sur copie des filles (parent d'abord). `layoutSublayers` : delegate `layoutSublayersOfLayer:` sinon layoutManager ; pas d'autoresizing ni de constraints appliqués ici (`autoresizingMask` stocké seulement).
- Archivage : writer/reader maison (CAArchiveWriter/Reader de CAKeyedCoding.m) ; n'écrit que les valeurs non défaut (sauf 4 clés toujours écrites : allowsEdgeAntialiasing, allowsGroupOpacity, contentsFormat, cornerCurve) ; couleur de bord/ombre noire opaque considérée défaut. Au décodage, les scalaires sont assignés directement (pas de setters => pas d'action implicite/pas de notification), les copies sans contexte.
### Pièges et choix non évidents
- Presque tout setter d'apparence se contente de réveiller le timer du contexte : le modèle est « frame complète rerendue » à chaque tick, pas de dirty tracking par couche/rect.
- setContents: aussi réveille le timer ; setSublayers: ne le fait pas mais setNeedsLayout oui.
- `setAnchorPoint:` ne compense PAS la position et ne déclenche rien ; `setPosition:`/`setOpacity:` appliquent l'action AVANT de stocker.
- `isHidden`, `opacity`, `masksToBounds`, `mask`, `shadow*`, `cornerRadius` ne sont que stockés : leur sémantique de rendu est dans CARenderer.
- Pas de presentationLayer / modelLayer / convertPoint:fromLayer: / hitTest: / containsPoint: dans ce .m (lecture des en-têtes à confirmer).
- Dealloc : annule superlayer des filles sans les couper du contexte.
### Pertinence pour ipart
- Reprendre le modèle d'arbre (superlayer faible, sublayers copie-sur-écriture, détection de cycle, détach avant insertion) mais séparer clairement modèle et présentation (absent ici).
- Les trois propriétés « animables implicitement » ne suffisent pas : sur iOS, toutes les propriétés animables (transform, backgroundColor, cornerRadius, shadow*, contentsRect, sublayerTransform, zPosition...) créent des actions implicites dans UIView/CATransaction ; ipart doit généraliser et lire l'ancienne valeur avant affectation.
- Notion « pas d'animation implicite si la couche n'est pas dans un arbre hébergé » : à reproduire (UIView hors fenêtre ne s'anime pas).
- display() à contentsScale 1 : ipart doit dimensionner le backing store à bounds*contentsScale et gérer les dirty rects réellement.

## BRUT : include/QuartzCore/CALayer.h + CALayerInternal.h (303 + 73 lignes, lus en entier)
### Rôle
Interface publique de CALayer et catégorie interne. Les en-têtes documentent en commentaires ce que CARenderer NE fait PAS encore : très utile comme liste d'écarts.
### Structures et invariants
- Ivars via NS_LEGACY_IVAR_PAD(40) + NS_EXTRA_IVARS_BEGIN : étiquette de compat de layout d'objet (voir LegacyIvarLayout.h) ; une grosse struct supplémentaire contient tout (context, superlayer, sublayers, delegate, anchorPoint, position, bounds, opacity, opaque, contents, contentsScale/Center/Rect/Format/Gravity, cornerCurve, allowsGroupOpacity, shadowPath/Color/Opacity/Radius/Offset, needsLayout, needsDisplay, transform, sublayerTransform, filtres min/mag + bias, animations, textureId/textureContents/textureSeed, backgroundColor, borderColor/Width, cornerRadius, masksToBounds, mask, filters, compositingFilter, backgroundFilters, hidden, name, layoutManager, constraints, geometryFlipped, autoresizingMask, zPosition, anchorPointZ, doubleSided, shouldRasterize, rasterizationScale, drawsAsynchronously, actions, style).
- Types : CAEdgeAntialiasingMask (4 bits), CAAutoresizingMask (6 bits : MinX/Width/MaxX/MinY/Height/MaxY), gravités (resize, resizeAspect, resizeAspectFill, center, top... 9 positions), filtres linear/nearest/trilinear, cornerCurve circular/continuous, formats RGBA8/RGBAh/Gray8/Automatic, dynamicRange, toneMap.
- Protocoles : CALayerDelegate (displayLayer:, drawLayer:inContext:, layerWillDraw:, layoutSublayersOfLayer:, actionForLayer:forKey:), CALayoutManager (preferredSizeOfLayer:, invalidateLayoutOfLayer:, layoutSublayersOfLayer:), CAAction (via NSNull category).
### Écarts documentés dans les commentaires d'en-tête (CARenderer actuel)
- contentsScale / contentsCenter : stockés, mais « CARenderer dessine contents sans mise à l'échelle ni étirement (9-slice) ».
- Fond et bordure : dessinés en rounded rect avec cornerRadius ; contents entre les deux, non clippé aux coins.
- masksToBounds stocké mais sous-couches non clippées ; mask, filters, compositingFilter, backgroundFilters, ombres floutées : retenus mais non appliqués ; allowsEdgeAntialiasing non appliqué ; doubleSided/shouldRasterize/rasterizationScale/drawsAsynchronously : stockés, rendu « à plat, de face, non rastérisé, sur le thread appelant » ; style : stocké, valeurs par défaut non cherchées dedans ; HDR non géré.
- geometryFlipped : « les images posées comme contents s'affichent pareil dans les deux cas ».
- CALayerInternal.h : en-tête de licence GPLv3 Darling (copyright 2022) -> contamination de licence potentielle à signaler : ce fichier n'est PAS Cocotron-permissif. Catégorie interne : `_drawLayerTree:width:height:topRowFirst:` sur le contexte (rendu dans le framebuffer GL courant, option « topRowFirst » pour lecture inversée), `_setClearsToTransparent:` et `_setBackdropImage:` sur CARenderer (frame recomposée ailleurs, image de fond), hooks `_drawLayerContents:opacity:` (CAMetalLayer), `_contentsForRendering:` (CALayerHost), `_drawsOwnContent` (shape), `_encodeAttributes:/_decodeAttributes:`.
### Pertinence pour ipart
- Excellente checklist de ce qu'il faut implémenter en rendu logiciel, car les écarts listés (clip aux coins, masksToBounds, mask, ombres floutées, shouldRasterize, 9-slice contentsCenter, contentsGravity, contentsScale, group opacity) sont précisément ce que les apps UIKit utilisent massivement.
- Prévoir une API interne « draw tree into pixel buffer, option flipped » pour séparer rendu et fenêtre hôte.

## BRUT : CAAnimation.m, CAAnimationGroup.m, CABase.m, CABasicAnimation.m, CAPropertyAnimation.m, CAMediaTiming.m, CAValueFunction.m (183+15+21+35+43+25+39 = 361 lignes, lus en entier)
### Rôle
Modèle de données (quasi pur stockage) des animations : classes CAAnimation, CAPropertyAnimation, CABasicAnimation, CAAnimationGroup, constantes de fill mode / transition / calcul-mode / rotation, horloge CACurrentMediaTime, noms de CAValueFunction. L'ÉVALUATION (interpolation, progression temporelle) n'est PAS ici : elle doit être dans CARenderer.m / CALayerContext.m (à lire).
### Structures et invariants
- CAAnimation : ivars duration, timingFunction, delegate (RETENU, contrairement à Apple), removedOnCompletion, autoreverses, beginTime, fillMode, repeatCount, repeatDuration, speed, timeOffset. `-init` ne fait PAS `[super init]` et n'initialise que duration (= `[CATransaction animationDuration]`) et timingFunction (= `[CATransaction animationTimingFunction]`, retenu) : les autres champs valent 0/nil (zero-fill par la macro d'extra-ivars supposée). Conséquences à noter : speed par défaut 0 (pas 1) -> l'évaluateur doit le traiter, removedOnCompletion par défaut NO (Apple : YES), fillMode nil (Apple : "removed").
- `+animation` = alloc/init/autorelease. `copyWithZone:` = NSUnimplementedMethod (donc `addAnimation:` ne copie pas : la même instance est stockée, contrairement à Apple qui copie).
- `runActionForKey:object:arguments:` sur CAAnimation : si l'objet est un CALayer, `addAnimation:forKey:` avec la clé d'événement (= nom de propriété). C'est le pont CAAction -> animation implicite.
- CAPropertyAnimation : keyPath (copié), additive, cumulative (NO). `animationWithKeyPath:` ; son `initWithKeyPath:` appelle `[super init]` sans réassigner self.
- CABasicAnimation : fromValue/toValue/byValue retenus ; aucun calcul.
- CAAnimationGroup : tableau `animations` (copié) seulement.
- CAKeyframeAnimation (défini à la fin de CAAnimation.m) : CLASSE STUB. Toute méthode appelée passe par `methodSignatureForSelector:` (retourne signature "v@:" pour tout) et `forwardInvocation:` qui logge « Stub called ». Donc values/keyTimes/path/calculationMode... n'existent pas : aucun comportement keyframe (à confirmer dans le .h).
- Constantes : transitions (fade, moveIn, push, reveal ; fromLeft/Right/Top/Bottom), calculationModes (linear, discrete, paced, cubic, cubicPaced), rotation (auto, autoReverse), fill modes (forwards, backwards, both, removed), CAValueFunction : noms translate/scale/rotateX/Y/Z (objet avec seulement un nom, pas de fonction de calcul).
- CACurrentMediaTime : mach_absolute_time × timebase (numer/denom) × 1e-9 ; recalcule `mach_timebase_info` à chaque appel (inefficace, et le log d'erreur lit une variable `error` non initialisée). Horloge monotone en secondes.
### Algorithmes et flux
- Création d'une animation => duration capturée depuis la transaction courante au `init` (pas au moment de l'ajout à la couche). Une animation créée dans un bloc `CATransaction setAnimationDuration:` hérite de cette durée.
- Flux implicite : setter (position/bounds/opacity) -> `actionForKey:` -> CABasicAnimation(keyPath) avec fromValue seulement -> `runActionForKey:` -> `addAnimation:forKey:` -> timer du contexte démarre.
### Pièges et choix non évidents
- Le toValue d'une animation implicite est nil : l'évaluateur doit utiliser la valeur modèle courante (déjà écrite après l'action) comme cible.
- Pas de beginTime relatif à la transaction ni de « conversion de temps » (convertTime:fromLayer:) ici ; pas de notion de CACurrentMediaTime figé par transaction.
- Fichiers CAAnimation.m / CAMediaTiming.m / CABase.m portent licence GPLv3 Darling (Lubos Dolezel 2019) : à ne pas copier ; paraphrase seulement.
### Pertinence pour ipart
- Il faudra écrire intégralement : copie de l'animation à l'ajout, speed=1 par défaut, removedOnCompletion=YES par défaut, fillMode, beginTime/timeOffset/repeat/autoreverse (formule de temps local CAMediaTiming), delegate non retenu mais avec animationDidStart/Stop:finished:, CAKeyframeAnimation complet, CAAnimationGroup, CASpringAnimation, CATransition, valueFunction (rotation/translate/scale pour keyPath transform.*).
- Horloge d'animation : CACurrentMediaTime monotone ; ipart devrait injecter une horloge pilotable (tests déterministes, frame time unique par tick comme CADisplayLink).

## BRUT : en-têtes include/QuartzCore/{CAAnimation,CAAnimationGroup,CAAction,CABase,CAMediaTiming,CAValueFunction,CAMediaTimingFunction,CATransaction,CASpringAnimation,CATransition}.h + CATransactionGroup.h (96+15+12+12+30+30+36+32+43+19+24 = 349 lignes, lus en entier)
### Rôle
Surface publique des animations/transactions.
### Structures et invariants
- CAAnimation <NSCopying, CAMediaTiming, CAAction> expose seulement delegate (retain), removedOnCompletion, timingFunction ; les propriétés CAMediaTiming (beginTime...) viennent du protocole. Delegate informel via catégorie NSObject : `animationDidStart:` et `animationDidStop:finished:`.
- CAKeyframeAnimation : interface VIDE (sous-classe de CAPropertyAnimation sans propriété) ; confirmé stub.
- CASpringAnimation (: CABasicAnimation, licence Darling) : mass (déf. 1, <=0 -> 1), stiffness (déf. 100, <=0 -> 100), damping (déf. 10, négatif -> 10), initialVelocity (déf. 0, en « distances from->to par seconde »), `settlingDuration` (FLT_MAX si non amorti). Commentaire : le temps est en secondes depuis le début, on met duration = settlingDuration pour laisser le ressort au repos.
- CATransition : type, subtype, startProgress, endProgress (aucun rendu déduit des en-têtes).
- CAMediaTimingFunction : 4 floats de points de contrôle (c1x,c1y,c2x,c2y), noms linear/easeIn/easeOut/easeInEaseOut/default ; `getControlPointAtIndex:values:`. (Le prototype d'init est mal formé dans l'en-tête : paramètres étiquetés de façon incohérente.)
- CATransaction : API 100 % méthodes de classe : disableActions, animationDuration, animationTimingFunction, completionBlock, valueForKey:/setValue:forKey:, begin/commit/flush, lock/unlock ; clés kCATransactionAnimationDuration/DisableActions/AnimationTimingFunction/CompletionBlock.
- CATransactionGroup : conteneur `_values` (dict) + `_implicit` (créé par CATransaction lui-même, pas par +begin ; commité depuis la run loop) + `_commitWhenUnnested` (commit d'un groupe implicite demandé alors que des transactions explicites sont encore imbriquées).
### Pertinence pour ipart
- Confirme le modèle Apple : transaction implicite par run loop + pile de transactions explicites ; completionBlock par transaction. Le schéma de CATransactionGroup (implicite, commit différé tant qu'imbriqué) est à reprendre.

## BRUT : CATransaction.m, CATransactionGroup.m, private-include/QuartzCore/CATransactionPrivate.h, CAMediaTimingFunction.m (285+52+40+145 = 522 lignes, lus en entier)
### Rôle
Pile de transactions par thread (implicite + explicites), valeurs par défaut (durée 0,25 s, actions actives), commit handlers par phase (SPI WebKit/Chromium), completion blocks ; courbe d'accélération bézier cubique.
### Structures et invariants
- Pile `CATransactionStack` stockée dans le dictionnaire partagé du thread (NSCurrentThread sharedDictionary) : un NSMutableArray de CATransactionGroup ; la pile possède les groupes.
- Chaque CATransactionGroup a un dictionnaire de valeurs initialisé : durée 0,25 ; disableActions NO ; timingFunction nil ; completionBlock nil. `setValue:nil` retire la clé. IMPORTANT : une transaction imbriquée NE HÉRITE PAS des valeurs du parent (nouveau groupe aux défauts), sauf que `+begin` n'est pas implicite.
- Transaction implicite : créée paresseusement par tout accès de classe (valueForKey:/setValue:forKey:, donc aussi `disableActions` et `animationDuration`, donc aussi `CAAnimation init`) si la pile est vide ; planifie `_commitImplicitTransaction` sur la run loop courante (mode default, ordre 0) via performSelector:target:... 
- Commit handlers : 3 phases (PreLayout, PreCommit, PostCommit), tableau de tableaux par thread ; appartiennent au commit de la transaction la plus externe.
- Completion blocks : accumulés dans une liste par thread.
### Algorithmes et flux
- `+begin` : empile un groupe explicite (non implicite). Notez : `begin` ne crée pas la transaction implicite sous-jacente si la pile est vide ; le premier groupe explicite devient donc le « bottom ».
- `+commit` : si pile vide, no-op. Lit le completionBlock du groupe courant et l'ajoute à la liste en attente (même pour une transaction imbriquée : le bloc attend le commit externe). Si la pile a > 1 groupes : dépile le dernier ; si le bas est implicite et `commitWhenUnnested`, recommit. Sinon (outermost) : retient, exécute handlers PreLayout puis PreCommit, retire le groupe de la pile (un handler peut avoir ouvert un nouveau groupe laissé ouvert), exécute PostCommit, puis `scheduleCompletionBlocks`.
- Les handlers sont extraits (copie) avant exécution ; un handler ajouté pendant la phase est reporté au prochain commit ; ajouter un handler ne démarre pas de transaction implicite (il attend un commit futur).
- Completion blocks : exécutés via CFRunLoopPerformBlock sur la run loop PRINCIPALE (modes communs) après le retour de commit, après tous les PostCommit. COMMENTAIRE IMPORTANT : « Nothing here tracks animations » — le bloc ne se déclenche PAS à la fin des animations ajoutées dans la transaction, seulement un tour de run loop après le commit. (Apple : après fin de toutes les animations de la transaction.)
- `_commitImplicitTransaction` : si le bas de pile est implicite et seul -> commit ; s'il y a des transactions explicites ouvertes, marque `commitWhenUnnested` (le commit aura lieu à la fermeture de la dernière explicite). `flush` = `_commitImplicitTransaction`. `lock`/`unlock` : no-op.
- CAMediaTimingFunction : stocke c1,c2 ; points 0 et 3 implicites (0,0) et (1,1). Noms : linear (0,0,1,1) ; easeIn (0.42,0,1,1) ; easeOut (0,0,0.58,1) ; easeInEaseOut (0.42,0,0.58,1) ; default (0.25,0.1,0.25,1). Nom inconnu -> exception « CAMediaTimingFunctionInvalid ». `_solveForInput:` : borne l'entrée à [0,1], résout x(s)=t par Newton (8 itérations, tolérance 1e-9, abandon si pente < 1e-6 ou s hors [0,1]) puis REPLI par bissection (64 itérations) ; renvoie y(s). Bézier de x : 3u²s·a + 3us²·b + s³ (forme à contrôle (0,a,b,1)). Pas de cache.
### Pièges et choix non évidents
- Toute lecture de CATransaction (même `disableActions`) crée une transaction implicite et planifie un commit : le moteur d'ipart doit s'attendre à ce qu'un simple setter de propriété ouvre une transaction.
- `[CATransaction animationDuration]` par défaut 0,25 ; mais pour UIView.animate, c'est UIKit qui pose la durée/timing function via CATransaction (ou crée directement les animations) : à vérifier côté UIKit de Cocotron/ipart.
- Handler/commit n'effectuent aucun layout/display de l'arbre : ce commit n'a donc aucun travail réel (pas de layoutIfNeeded, displayIfNeeded récursifs). Le « commit » Apple (layout -> display -> envoi au render server) est absent ici ; dans ce code le flux est piloté par le timer du CALayerContext.
- Licence : CATransactionPrivate.h = GPLv3 Darling 2026.
### Pertinence pour ipart
- Reprendre : pile par thread + transaction implicite fermée en fin de tour de run loop (observer BeforeWaiting) ; phases PreLayout/PreCommit/PostCommit servant de point d'ancrage pour layout -> display -> composition ; completion block = après la fin des animations (à implémenter correctement : compter les animations créées pendant la transaction).
- Le nested/inheritance des valeurs : sur Apple, les transactions imbriquées héritent de la durée du parent ? (non vérifié ici : cette implémentation n'hérite pas). À valider ailleurs avant de s'y fier.
- Courbe d'accélération : algorithme x->s (Newton + bissection) correct et à reproduire (les courbes UIKit easeInOut/default sont les valeurs ci-dessus ; spring séparée).

## BRUT : CASpringAnimation.m, CATransition.m (169 + 41 lignes, lus en entier)
### Rôle
Seul véritable algorithme d'animation présent dans le périmètre hors timing function : le ressort amorti. CATransition = simple conteneur.
### Structures et invariants
- Spring : valeurs par défaut mass 1, stiffness 100, damping 10, initialVelocity 0 ; setters corrigent silencieusement (mass<=0, stiffness<=0 -> défaut ; damping<0 -> défaut ; damping 0 accepté) (comportement macOS observé, annoté QUIRK).
- Constantes : seuil de repos 0,001 (fraction de la distance from->to), pas d'échantillonnage 1/240 s.
### Algorithmes et flux
- Modèle : équation m x'' + c x' + k x = 0 avec x(0) = -1 (déplacement depuis toValue, normalisé par la distance from->to), x'(0) = v0 (initialVelocity en distances/s). ω0 = sqrt(k/m), ζ = c / (2 sqrt(k m)).
  - Sous-amorti (ζ<1) : ωd = ω0 sqrt(1-ζ²), b = (v0 - ζ ω0)/ωd ; x(t) = e^(-ζω0 t) (-cos ωd t + b sin ωd t).
  - Critique (ζ==1, comparaison exacte flottante) : x(t) = e^(-ω0 t)(-1 + b t) avec b = v0 - ω0.
  - Sur-amorti : racines r1,r2 = -ζω0 ± ω0 sqrt(ζ²-1) ; x = c1 e^(r1 t)+c2 e^(r2 t), c2 = (v0 + r1)/(r2 - r1), c1 = -1 - c2.
- `_springProgressAtTime:` = 1 + x(t) (progression 0->1, peut dépasser 1). Recalcule la structure à chaque appel (pas de cache).
- `settlingDuration` : FLT_MAX si damping==0 ; sinon borne de repos analytique (enveloppe décroissante : log(sqrt(1+b²)/seuil)/(ζω0) pour sous-amorti, via |c1|+|c2| pour sur-amorti, recherche itérative pour critique), puis balayage par pas de 1/240 s jusqu'à la borne pour trouver le dernier instant où |x| >= seuil ; renvoie dernier + pas.
- Note : `_springProgressAtTime:` est une méthode privée ; AUCUN fichier lu jusqu'ici ne l'appelle encore (à chercher dans CARenderer.m/CALayerContext.m).
- CATransition : getters/setters seulement.
### Pièges et choix non évidents
- La durée du spring n'est pas calculée automatiquement : `duration` hérité de la transaction (0,25 s) tronquerait le ressort ; Apple (iOS 9+) ne fournit pas duration = settlingDuration non plus (l'app le fait). UIView springWithDamping utilise damping ratio -> conversion nécessaire côté UIKit.
- Licence : CASpringAnimation.m est GPLv3 (Lubos Dolezel 2021) : algorithme mathématique standard (ressort amorti), à re-dériver indépendamment, pas à copier.
### Pertinence pour ipart
- UIView.animate(withDuration:delay:usingSpringWithDamping:initialSpringVelocity:) et SwiftUI .spring reposent sur CASpringAnimation : reprendre les trois régimes de solution analytique ; ajouter échantillonnage avec temps réel du tick (pas de pas fixe) ; settlingDuration utile pour calculer la durée d'animation et décider de la fin d'animation.

## BRUT : CAReplicatorLayer.m, CAScrollLayer.m, CATransformLayer.m, CAFrameRateRange.m, CAEmitterCell.m, CAEmitterLayer.m (23+28+23+16+38+94 = 222 lignes, lus en entier)
### Rôle
Sous-classes de CALayer spécialisées : en pratique des coquilles vides ou stockages de propriétés.
### Structures et invariants / algorithmes
- CAReplicatorLayer, CATransformLayer : `@implementation` vide (aucune réplication, aucun rendu 3D séparé). CAScrollLayer : constantes kCAScrollNone/Vertically/Horizontally/Both seulement ; AUCUNE méthode scrollToPoint:/scrollToRect: (à confirmer dans le .h).
- CAFrameRateRange : constante par défaut {0,0,0} ; Make stocke tel quel sans valider l'ordre ; IsEqualToRange compare les trois champs. Pas de lien avec un DisplayLink dans ce fichier.
- CAEmitterCell : stub complet (methodSignatureForSelector -> "v@:" , forwardInvocation -> log « Stub called »). Toute propriété appelée est ignorée en silence (retour void/0).
- CAEmitterLayer : propriétés stockées par macros NS_EXTRA_SYNTHESIZE_COPY/ASSIGN (emitterCells, birthRate 1, lifetime 1, velocity 1, scale 1, spin 1, emitterShape point, emitterMode volume, renderMode unordered, position/zPosition/size/depth, preservesDepth, seed) ; init et initWithLayer: posent les défauts ; AUCUNE simulation de particules.
### Pièges
- initWithLayer: de CAEmitterLayer rappelle les défauts du super (qui ne copie rien) : cohérent avec la doc d'en-tête.
### Pertinence pour ipart
- À implémenter selon besoin des apps cibles : CATransformLayer (3D sans aplatissement), CAReplicatorLayer (instanceCount/instanceTransform/instanceColor...), CAEmitterLayer (particules : seed/birthRate/lifetime), CAScrollLayer (scrollToPoint) : UIScrollView sur iOS n'utilise PAS CAScrollLayer (il bouge bounds.origin de sa layer), donc prioritaire ni l'un ni l'autre ; le bounds.origin comme offset de sous-couches est ESSENTIEL et vient du compositing (translation de -bounds.origin).

## BRUT : en-têtes CAReplicatorLayer.h, CAScrollLayer.h, CATransformLayer.h, CAFrameRateRange.h, CAEmitterCell.h, CAEmitterLayer.h, CATransform3D.h, CAGradientLayer.h, CAShapeLayer.h (23+28+25+20+28+84+57+47+68 = 380 lignes, lus en entier)
### Rôle / invariants
- CAReplicatorLayer.h, CAScrollLayer.h : interfaces VIDES (pas de instanceCount ni scrollToPoint:). CATransformLayer.h : commentaire de contrat « groupe seulement ses sous-couches ; ses propres contents, fond et bordure ne sont pas dessinés ».
- CAFrameRateRange : struct (minimum, maximum, preferred) en fps ; défaut {0,0,0} = pas de préférence.
- CAEmitterCell : conformité NSCoding + CAMediaTiming déclarée mais aucune propriété (stub).
- CATransform3D (struct 4x4 de CGFloat m11..m44) : convention « vecteur-ligne » v' = v·M, translation en m41..m43, Concat(a,b) applique a PUIS b ; MakeRotation par axe arbitraire non unitaire (axe nul => identité) ; Invert renvoie t inchangé si non inversible ; Translate/Scale/Rotate appliquent l'opération AVANT t (pré-multiplication) ; Make/GetAffineTransform : partie linéaire 2x2 dans m11,m12,m21,m22 et translation m41,m42. Catégorie NSValue (valueWithCATransform3D:, CATransform3DValue : identité si valeur autre).
- CAGradientLayer : colors (CGColorRef), locations (optionnel, sinon réparties uniformément), startPoint défaut (0.5,0), endPoint défaut (0.5,1), type axial (défaut) / radial / conic (constantes seulement).
- CAShapeLayer : path, fillColor (défaut noir opaque, NULL = pas de remplissage), fillRule (non-zero par défaut / even-odd), strokeColor (défaut NULL), strokeStart/End, lineWidth 1, miterLimit 10, lineCap butt, lineJoin miter, lineDashPhase, lineDashPattern. Commentaires : « dessine un chemin avec remplissage/contour optionnels dans les contents de la couche ».
### Pertinence pour ipart
- Convention matricielle CATransform3D (vecteur-ligne, translation en m4x) : attention aux conversions avec les matrices colonnes de bibliothèques Rust ; documenter l'ordre de concaténation.
- Les valeurs par défaut CAGradientLayer/CAShapeLayer sont celles d'Apple (à reprendre telles quelles). Les types radial/conic n'ont pas d'implémentation connue encore.

## BRUT : CATransform3D.m (214 lignes, lu en entier)
### Rôle
Algèbre 4x4 des transformations 3D de CALayer.
### Structures et invariants
- Struct de 16 CGFloat contigus (assertion statique) vue comme tableau [4][4] row-major par memcpy ; m(i+1)(j+1) = [i][j]. Identité constante.
- Convention vecteur-ligne : translation en m41,m42,m43 ; scale diagonale.
### Algorithmes et flux
- MakeRotation : normalise l'axe (longueur nulle => identité), Rodrigues transposé pour vecteur-ligne ; un angle positif autour de +z envoie (1,0,0) vers (0,1,0) (aligné sur CGAffineTransformMakeRotation : m11=cos, m12=sin, m21=-sin, m22=cos).
- Concat(a,b) = produit a×b (a appliqué avant b). Translate/Scale/Rotate(t, ...) = Concat(Make..., t), donc l'opération est appliquée AVANT t (cohérent avec CGAffineTransformTranslate).
- Invert : formule par mineurs 2x2 complémentaires (haut : s0..s5 ; bas : c0..c5), det = s0c5 - s1c4 + s2c3 + s3c2 - s4c1 + s5c0 ; si det == 0 EXACT retourne l'entrée (pas de tolérance, volontairement, pour coller à Apple) ; sinon cofacteurs/det.
- EqualToTransform : égalité exacte élément par élément ; IsIdentity = égal à l'identité.
- Make/GetAffineTransform : seuls m11,m12,m21,m22,m41,m42 (les autres ignorés, constaté sur macOS même avec m13,m33,m14 non nuls).
- NSValue (CATransform3DAdditions) : valueWithBytes/objCType ; lecture d'une NSValue d'un autre type => identité sans exception.
### Pièges
- Pas de CATransform3DMakeRotation « vers un quaternion » ; pas d'interpolation de matrices (décomposition) : la fonction d'interpolation de transforms pour animations n'est pas ici (à chercher dans CARenderer ; Apple interpole par décomposition ou via valueFunction).
- Pas de perspective helper (m34) : l'utilisateur écrit m34 = -1/d lui-même.
### Pertinence pour ipart
- Reprendre exactement la convention (row-vector) car les apps iOS écrivent m34 et rotations 3D (cartes qui basculent, UIView transitions flip). Prévoir le rendu logiciel d'une transformation 3D projetée (homographie) pour le bitmap d'une couche, et le test de visibilité doubleSided (normal . vue).
- Invert exact sans tolérance : reprendre cette règle pour hitTest/convertPoint (retourne l'original si singulier).

## BRUT : CAGradientLayer.m (162 lignes, lu en entier)
### Rôle
Couche dessinant un dégradé axial via CoreGraphics dans `drawInContext:` ; les contents sont produits par le chemin standard `display` de CALayer.
### Structures et invariants
- Défauts : startPoint (0.5,0), endPoint (0.5,1), type axial ; colors/locations nil. `_drawsOwnContent` = YES (un delegate displayLayer: ne remplace pas).
- Les setters (colors, locations, startPoint, endPoint, type) appellent `setNeedsDisplay` ; `initWithLayer:` copie colors/locations/points/type si l'argument est un CAGradientLayer (donc copie de présentation OK pour ce type, pas pour les autres propriétés de base).
### Algorithmes et flux
- `drawInContext:` : appelle super (donc le delegate), sort si aucune couleur ou type != axial (radial/conic non dessinés). Locations : si `locations` a le même nombre d'éléments que colors, les utilise, sinon répartition uniforme i/(n-1) (0 si n==1). Crée CGGradient (espace DeviceRGB) depuis le tableau CGColor, calcule start/end = bounds.origin + point * bounds.size (en coordonnées de la couche, sans retourner Y), clippe au rect des bounds, `CGContextDrawLinearGradient` avec options « avant début » et « après fin » (étend les couleurs extrêmes).
### Pièges
- Les couleurs/locations ne sont pas interpolées individuellement par les animations (copie de tableau) ; le gradient est rastérisé dans le backing store à chaque setNeedsDisplay (pas de GPU). Convention Y : startPoint (0.5,0) = haut sur iOS ; ici le mapping se fait via flip du display() (contentsAreFlipped) donc dépend de geometryFlipped : sur iOS (origine haut-gauche au niveau UIView) cohérent par construction.
- Autre piège : une seule couleur : locations[0]=0 ; Apple accepte.
### Pertinence pour ipart
- UIKit/SwiftUI utilisent beaucoup les gradients ; l'implémentation pivot passe par CGContextDrawLinearGradient d'Onyx2D ; radial/conic à ajouter ; le coût d'un redraw complet à chaque changement est acceptable en logiciel si cache par couche.

## BRUT : CAShapeLayer.m (338 lignes, lu en entier)
### Rôle
Couche dessinant un CGPath rempli/contourné dans son backing store via `drawInContext:`.
### Structures et invariants
- Défauts : fillColor noir opaque (CGColorCreateGenericRGB), fillRule non-zero, strokeEnd 1, lineWidth 1, miterLimit 10, cap butt, join miter ; `_needsDisplay` forcé à YES dès l'init (premier affichage garanti). `_drawsOwnContent` = YES.
- Chaque setter marque needsDisplay ; path copié (CGPathCreateCopy). `initWithLayer:` ne copie PAS les propriétés shape (seulement défauts) -> la copie de présentation de Apple n'est pas reproduite ici.
- Archivage : clés écrites seulement si différentes des défauts (fillColor noir exclu).
### Algorithmes et flux
- `drawInContext:` : après super, si path NULL sortie ; save GState ; FILL d'abord (même si path est ouvert, comportement CG) en non-zero ou even-odd (CGContextEOFillPath) ; puis STROKE si strokeColor != NULL, lineWidth > 0 et strokeEnd(borné 1) > strokeStart(borné 0) ; mappe cap/join, miterLimit, dash (pattern converti en doubles, phase) ; stroke ; restore.
- Trim strokeStart/strokeEnd NON implémenté (seulement : plage vide => rien) alors que c'est l'animation iOS la plus courante ("stroke draw-on").
- Le path est en coordonnées de la couche ; pas de translation par bounds.origin supplémentaire (display() translate déjà par -bounds.origin).
### Pièges
- Pas d'animation de `path` (interpolation de chemins) ni de strokeEnd par la présentation : chaque valeur provoque un re-display complet.
- Anti-aliasing du contour dépend d'Onyx2D.
### Pertinence pour ipart
- Impératif pour SwiftUI (Shape, Circle, Capsule, RoundedRectangle sont souvent des CAShapeLayer ou dessin direct) : implémenter le trim de chemin (longueur d'arc, avec CGPath flattening) et l'animation de strokeEnd/path.
