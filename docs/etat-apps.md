# État des apps

Généré par `tools/mesure`. Les états `interactive` et `fidèle` se constatent à la main sous Xvfb.

| App | État | Cause bloquante | Imports non implémentés | Capture |
|---|---|---|---|---|
| Amber | démarre | arrêt CPU : exception 7 pc=0x1000482e4 | - | Amber.png |
| Gamepad | affiche | - | - | Gamepad.png |

ne charge pas : 0 · charge : 0 · démarre : 1 · affiche : 1 · interactive : 0 · fidèle : 0

## Analyse de la cause bloquante d'Amber

L'initialisation de l'`App` s'exécute jusqu'à un piège Swift (`brk #1`) : l'app compare la taille d'un tuple et celle de `LazyState<Optional<…>>`, et les tailles que le moteur fournit pour ces types génériques de SwiftUI sont des bornes supérieures (voir « Limites connues » du README), pas les dispositions réelles. La suite passe par le calcul exact des dispositions des types SwiftUI `@frozen` et par le décodage complet des noms de types à références symboliques.
