# Rendu : GDI/dibdrv, Onyx2D, QuartzCore → ipart

Synthèse des lots E (GDI et dibdrv, Wine) et L (Cocotron : Onyx2D, QuartzCore). Sources détaillées : `docs/lecture/notes/wine-06-gdi.md` et `docs/lecture/notes/darling-04-cocotron.md`. Aucun code n'est repris : seuls les principes, les formats et les cas limites sont retenus.

## 1. Ce que font les deux systèmes

### Wine : une chaîne à pilotes empilés

gdi32 → NtGdiXxx → `get_dc_ptr` → calcul du rectangle visible → premier pilote qui implémente l'opération → primitives dibdrv par format de pixel → surface de fenêtre → `flush` vers le pilote hôte.

- Un seul format de description d'image, avec stride signé (hauteur positive = bas-haut, négative = haut-bas).
- Le découpage est fait en amont, par liste de rectangles (régions en bandes y-x coalescées, forme canonique maintenue par toutes les opérations booléennes).
- Chaque opération met à jour une zone sale ; la surface de fenêtre la présente à l'hôte à l'idle, ou après 50 ms, ou à `EndPaint`. La zone est alignée sur 8 pixels en x.
- Le « null driver » ramène toute opération manquante à `GetImage` + `PutImage`, avec négociation de format (`ERROR_BAD_FORMAT`, `ERROR_TRANSFORM_NOT_SUPPORTED`).
- dibdrv est non anti-aliasé et pixel-exact par rapport à Windows (Bresenham, ROP3, palettes). Les pinceaux et crayons sont matérialisés paresseusement en masques and/xor pour un rop2 donné.

### Darling/Cocotron : Onyx2D, un CoreGraphics logiciel

- Surface native BGRA8888 prémultipliée ; couverture 0–256 ; source-over à deux canaux par mot ; chemin flottant (`O2argb32f`) pour les modes rares.
- La peinture est un générateur de spans (couleur, dégradé axial/radial, motif, image) indépendant du rasteriseur de chemins.
- Découpe typée : rectangle d'abord, chemin ensuite (`O2ClipState`) ; pile d'états avec les valeurs par défaut de CoreGraphics.
- Chemins : `VGPath` (aplatissement à pas fixe, drapeaux de sommet pour joins/caps/dashes), `O2Path`/`O2MutablePath`, pointillés par `O2PathDashing`.
- Texte : glyphes FreeType avec cache, positionnement sous-pixel quantifié.
- Images : décodage PNG/JPEG/GIF/TIFF ; les PNG d'iOS sont au format CgBI (deflate brut, BGRA prémultiplié).
- QuartzCore : couches (`CALayer`) avec magasin de pixels, composition par ordre Z.

Limite de l'état de la lecture : `O2Context.m`, `O2Context_builtin.m` et 39 fichiers QuartzCore ont été lus par sous-agent, non revérifiés ligne à ligne (voir `docs/COUVERTURE.md`).

## 2. Où en est ipart

`render.rs` (451 lignes) est un rendu logiciel de l'arbre d'interface décodé :

| Élément ipart | Rôle | Équivalent Wine / Darling |
|---|---|---|
| `Canvas` (`blend`, `rrect`, `poly`, `polyline`, `text`) | tampon de pixels + primitives anti-aliasées par couverture | surface Onyx2D + primitives de span ; pas de dibdrv (non anti-aliasé) |
| `Fonts`, `text_width` | polices via `fontdue` | cache de glyphes Onyx2D / `font_backend_funcs` de Wine |
| `N`, `build` | arbre de nœuds de disposition | arbre de vues / de couches |
| `Layout::measure` / `draw` | mesure puis dessin récursifs | passes layout et display de UIKit (que Darling ne fournit pas pour iOS) |
| `render_hits` | zones de toucher | test de collision du contrat tactile (lot L, leçon 16) |
| `save_png` | sortie de contrôle | sans équivalent |
| `host::Driver::present` | pousse un tampon complet | `window_surface::flush`, sans zone sale |

## 3. Écarts constatés et recommandations

1. **Format de pixel.** `Canvas::blend` prend une couleur RGB et un alpha flottant. À migrer vers BGRA8 prémultiplié (convention d'Onyx2D, de CoreGraphics, de CgBI et de la formule de blend de dibdrv) : un seul format entre images décodées, couches et surface hôte.
2. **Zones sales.** `present` envoie tout. Reprendre le suivi de zone sale par opération (rectangle englobant, alignement sur 8 px) et la règle de flush « à l'idle ou après 50 ms », alignée sur la boucle de rendu (CADisplayLink) plutôt que sur un minuteur. Le tampon à 3 niveaux de `docs/reference/pilotes-hote.md` s'y combine.
3. **Découpe.** Introduire un clip typé : rectangle (cas courant, `UIView.clipsToBounds`, `drawRect:`) puis chemin ou masque. Les régions en bandes de Wine sont un bon modèle si plusieurs clips se combinent.
4. **Courbes.** `rrect` et `polyline` doivent aplatir de façon adaptative en espace périphérique, pas à pas fixe comme `VGPath` ; conserver des drapeaux de sommet pour joins, caps et pointillés.
5. **Peinture.** Séparer « générateur de couleur par pixel » (uni, dégradé, motif, image) du rasteriseur, comme Onyx2D, pour couvrir `CAGradientLayer` et `UIColor(patternImage:)` sans dupliquer les chemins.
6. **Facteur d'échelle.** Le `scale` de `Canvas::new` correspond à `@2x`/`@3x`. Wine propose une `scaled_surface` : rendre en pixels logiques puis étirer la zone sale (halftone / bilinéaire) ; ipart rend directement à l'échelle, ce qui est préférable pour le texte et doit rester ainsi.
7. **Texte.** `fontdue` suffit pour le latin. Pour iOS réel : repli de police par couverture de points de code, crénage GPOS (le seul `kern` est insuffisant), positionnement sous-pixel quantifié, cache plafonné en entrées et en octets.
8. **Images.** Décoder les PNG CgBI dès le chargeur d'IPA ; crates éprouvées (`png`, `zune-jpeg`, `flate2`) ; tester flux tronqués et codes invalides. Question ouverte : décodeur maison pour le deflate brut, ou conversion à l'installation.
9. **Couleur.** Parité colorimétrique à viser à partir des chromaticités publiques et de valeurs mesurées, sans reprendre de code GPL (deux fichiers Onyx2D portent un en-tête GPLv3).
10. **Composition de couches.** Un magasin de pixels par couche, une zone sale par couche, composition de l'arrière vers l'avant avec opacité et masque : le modèle QuartzCore, à placer au-dessus de `Canvas`.

## 4. À ne pas reproduire

- La table des 256 ROP3, les palettes 1/4/8 bits, le tramage de dibdrv.
- L'état global mutable du DC lié au thread et le verrou global de surface : préférer une file de rendu.
- Le rastériseur non anti-aliasé de Windows : iOS dessine anti-aliasé.
- La table de handles à génération de GDI : des handles typés Rust suffisent.

## 5. Cas limites à garder en tête

- Hauteur négative = haut-bas : tout le pipeline doit traiter un stride signé.
- Dernier pixel d'un segment exclu pour que des lignes chaînées en XOR ne s'annulent pas (utile seulement pour les modes de mélange logiques).
- Un pinceau est matérialisé pour un seul mode de mélange ; changer le mode invalide le cache.
- Les chemins sont stockés en coordonnées périphérique : une transformation modifiée après le début du chemin ne les affecte pas, alors que CoreGraphics applique la CTM à l'ajout. Ipart doit suivre CoreGraphics.
- Le texte en 8 bits par pixel ou moins n'est jamais lissé ; non pertinent sur iOS.
- Parité des modes de mélange et du lissage de police avec iOS : à mesurer, non établi par la lecture.

## 6. Questions ouvertes

- Le clip masque est-il appliqué dans le chemin de glyphes d'Onyx2D ?
- Correspondance exacte entre `font_backend_funcs` et CoreText (CTFont, CTLine, CTRun) : à concevoir, la lecture ne la fournit pas.
- Contrat exact entre `window_surface::flush` et le pilote réel (copie, forme, calque alpha) : décrit côté appelant seulement.
