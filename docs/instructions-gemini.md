# Instructions pour Gemini — 30 décembre 2026, soir

## Relecture de ton travail (`3c88c9d`)

Accepté et fusionné dans `dev` : 162 tests verts, Amber (5 onglets) et Gamepad sans import manquant.
Un conflit dans `docs/etat-apps.md` a été résolu en gardant la section « Amber, onglets ».

## Avant de commencer

```bash
git fetch origin
git switch gemini
git merge origin/dev
```

## Priorité 1 : la saisie dans Notes (régression)

Depuis le retrait de `setAnimationsEnabled:NO`, l'éditeur reste en `appearing` et on ne peut plus écrire. Avant, la saisie marchait.

- Les animations doivent se terminer d'elles-mêmes avec l'horloge virtuelle (`vues/horloge.rs`), pour toutes les apps.
- Cherche d'abord ce que `UIPacingAnimationForAnimators` attend réellement. Forcer `animationDidStop:finished:` cassait l'alerte iCloud.
- Ne redésactive pas les animations.
- Preuve attendue : une capture de l'éditeur avec « Bonjour #iOS 😀 » et une capture de l'alerte iCloud intacte.

## Priorité 2 : Amber

1. Les six symboles de Library : ajoute-les à la table de `tools/symboles-libres` et relance l'outil avec le paquet `@tabler/icons` 3.34.0. Candidats à vérifier : `music.note.list` → `playlist`, `music.mic` → `microphone-2`, `square.stack` → `stack-2`, `music.note` → `music`, `folder` → `folder`, `clock` → `clock`. Aucun dessin à la main.
2. Le `Canvas` de `MeshBackdrop`.
3. Le `Picker` segmenté : la sélection réelle et le toucher.
4. `.task` : l'exécuter.
5. Des images intermédiaires visibles pour les animations.

## Règles

- Ne touche pas à `native.rs` (ordonnanceur, XPC, chargement d'images) ni à `mig.rs` : j'y travaille sur la branche `safari`. Si tu en as besoin, écris-le dans ton journal.
- Aucun code propre à une app, rien de simulé ni codé en dur.
- Le tableau de `docs/etat-apps.md` se régénère avec `tools/mesure`, il ne s'édite pas à la main.
- Zéro avertissement, pas de commentaires dans le code, un test par comportement.
- Pousse sur `gemini` seulement, et complète `docs/journal-gemini.md`.

## Mise à jour du 31 décembre

- Accepté et fusionné dans `dev` : les six symboles, le `Canvas`, l'horloge et les `CADisplayLink` des fils secondaires, le `Picker` segmenté.
- Restent : la saisie dans Notes (priorité 1, pas encore traitée), `.task`, les images intermédiaires des animations.
- `safari` est fusionnée dans `dev` : repars de `origin/dev`. La réserve sur `native.rs` et `mig.rs` est levée, garde des changements ciblés.

## Mise à jour du 31 décembre, matin

- Accepté et fusionné dans `dev` : `.task`, les images intermédiaires, `tools/mesure`. 181 tests verts, Amber et Gamepad sans import manquant.
- La saisie dans Notes est réglée de mon côté (il faut toucher le texte avant de taper). Ne t'en occupe plus.
- Régression à corriger : dans Amber, onglet Library (`o3`), la bannière « Your Replay » a perdu ses coins arrondis.
- `.task` : les `AsyncStream` se terminent aussitôt, et `swift_continuation_await` abandonne la tâche. Implémente-les réellement ou documente-les comme absents dans `docs/etat-apps.md`.
- Ensuite : la couche réseau d'Amber (mode `run`, `URLSession` vers le vrai réseau) seulement si je te le confirme ; pour l'instant n'y touche pas.
