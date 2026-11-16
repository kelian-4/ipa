# Brief commun : lecture complète de Wine et Darling pour le projet ipart

## Contexte
ipart est un moteur Rust, clean-room, qui exécute des applications iOS (Mach-O arm64, SwiftUI/UIKit) sur Linux, à la manière de Wine pour Windows et de Darling pour macOS : émulation CPU, chargement Mach-O, réimplémentation des frameworks iOS (UIKit, SwiftUI, Foundation, Network, CoreGraphics, Dispatch...) côté hôte, fenêtre hôte = simple surface de pixels + entrées. Règles du projet : aucune application ciblée en particulier, aucun code Apple, aucune copie de code externe.

## Ta mission
Lire EN ENTIER, ligne à ligne, les fichiers de ton périmètre (listés dans ta tâche) et en tirer une documentation fidèle. Tu n'as pas le droit de te contenter de survoler, de lire les 100 premières lignes ou de deviner d'après les noms : si tu cites un fichier comme « lu », tu l'as lu en entier (utilise Read avec offset/limit par tranches de 1500-2000 lignes, ou Grep ciblé uniquement pour les fichiers que tu classes explicitement « catalogué »). Les sources sont dans /tmp/claude-0/-home-claude/247dbfaf-e85c-50c2-9283-eae1240d5afe/scratchpad/ref/ (sous-dossiers wine/src, darling/src, darling-docs/src, darlingserver/src, darling-cocotron/src). Elles sont en lecture seule : ne modifie rien là-bas ni dans /home/claude/ipa.

## Règles strictes
- Ne copie aucun code ni aucun commentaire : paraphrase, décris les structures de données, les invariants, les flux, les raisons de conception, avec références `fichier:fonction` (pas de longs extraits).
- Si un fichier porte une licence Apple (APSL, « Apple Public Source License », « Copyright Apple Inc. » avec code Apple importé), n'en lis pas l'implémentation : note-le dans « exclus » avec le chemin. Le projet ipart est clean-room et ne doit pas être contaminé par du code Apple.
- N'écris rien dans /home/claude/ipa. Ton unique sortie est le fichier de notes indiqué dans ta tâche, dans le dossier de notes ci-dessous. Écris-le au fur et à mesure (une section par sous-système) pour ne rien perdre si ton contexte est compacté.
- Réponds en français. Pas de commentaires de code dans ce que tu écris, c'est de la documentation.

## Format du fichier de notes (markdown)
1. `# <Titre>` et un paragraphe de portée.
2. `## Couverture` : tableau `chemin | lignes | statut` avec statut ∈ lu en entier / catalogué (rôle en une ligne, non lu) / exclu (raison). Chaque fichier ou groupe de fichiers de ton périmètre doit y figurer. Le total des lignes lues en entier doit être indiqué.
3. `## Architecture` : comment le sous-système est organisé, ses acteurs, ses invariants, ses flux principaux (avec un schéma ASCII quand utile).
4. `## Structures de données et interfaces clés` : tables, objets, protocoles, ABI, noms de fonctions importants et leur rôle.
5. `## Flux détaillés` : séquences pas à pas pour les opérations importantes (par ex. création de fenêtre, dispatch d'un message, envoi d'un paquet, chargement d'un binaire).
6. `## Cas limites, pièges, choix non évidents` rencontrés dans le code.
7. `## Leçons pour ipart` : concrètes, ce que notre moteur iOS devrait reproduire comme architecture ou comportement, ce qu'il ne faut pas faire, et quelles fonctionnalités iOS correspondantes sont concernées (par ex. NWConnection, NWBrowser, UIView, UITextField, UITouch, CALayer, dispatch).
8. `## Questions ouvertes` : ce que tu n'as pas pu comprendre.

Sois exhaustif et précis : ces notes serviront de base à la documentation du dépôt. Termine par un résumé de 10 lignes dans ta réponse finale (le fichier fait foi).
