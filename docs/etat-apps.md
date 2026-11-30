# État des apps

Généré par `tools/mesure`. Les états `interactive` et `fidèle` se constatent à la main sous Xvfb.

| App | État | Cause bloquante | Imports non implémentés | Capture |
|---|---|---|---|---|
| Amber | démarre | import non implémenté : _$s7SwiftUI9LazyStateV12wrappedValueACyxGxyXA_tcfC | `_$s7SwiftUI9LazyStateV12wrappedValueACyxGxyXA_tcfC` | Amber.png |
| Gamepad | affiche | - | - | Gamepad.png |

ne charge pas : 0 · charge : 0 · démarre : 1 · affiche : 1 · interactive : 0 · fidèle : 0

## Services absents

Aucun cas consigné pour l'instant.

## Limites du harnais

- `charge` : l'archive et le Mach-O sont lus ; `démarre` : le code de l'app s'exécute ; `affiche` : la capture sous Xvfb contient plus de quatre couleurs.
- `interactive` et `fidèle` ne sont pas détectés automatiquement : ils se constatent en rejouant des événements (`ipart gui`, `--events`) et en comparant aux ressources de l'app.
