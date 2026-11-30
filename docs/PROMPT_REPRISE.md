# Prompt de reprise : faire tourner au mieux 20 apps iOS

À coller tel quel au début de la session suivante.

---

Réponds en français. Mon shell est fish. Ne mets AUCUN commentaire dans le code. Le code doit compiler avec 0 warning, en debug et en release. Les messages de commit se terminent par les lignes d'attribution que ta session t'indique. Ne me réveille que lorsqu'un résultat concret est obtenu ou qu'une décision m'appartient.

## Contexte

Tu reprends `kelian-4/ipa` (branche `dev`, dépôt `/home/claude/ipa`) : un moteur écrit en Rust qui exécute des apps iOS (Mach-O arm64, non chiffrées) sur Linux, comme Wine ou Darling. Lis d'abord, dans cet ordre : `README.md`, `docs/ARCHITECTURE.md`, `docs/CORRESPONDANCE.md`, `docs/reference/*.md`, `docs/COUVERTURE.md`. Les notes brutes de lecture de Wine et de Darling sont dans `docs/lecture/notes/` ; ne les relis que pour un point précis.

## Objectif

Faire tourner au mieux 20 apps iOS, simples et complexes : elles se lancent, affichent leur interface fidèlement, réagissent à la souris et au clavier, et utilisent le réseau, les fichiers et les données comme sur un iPhone. « Au mieux » se mesure : pour chaque app, un état parmi `ne charge pas`, `charge`, `démarre`, `affiche`, `interactive`, `fidèle`, et la liste des causes bloquantes.

## Règles non négociables

1. Aucun code spécifique à une app : ni nom de bundle, ni chaîne, ni serveur, ni identifiant. Une app qui échoue révèle un comportement général manquant ; tu corriges ce comportement dans la couche où il naît (principe 2 de `docs/ARCHITECTURE.md`).
2. Aucun code Apple, aucun désassemblage de binaires Apple, aucune copie de code externe. Le binaire analysé est celui de l'utilisateur ; tu peux lire ses imports, sa disposition mémoire et ses métadonnées.
3. Jamais d'icône ni de ressource de remplacement dessinée à la main. Ce qui vient de l'app se rend depuis l'app ; ce que le système fournirait et que tu ne peux pas fournir reste absent et est consigné comme manque.
4. Le système hôte est un driver : `host::Driver`, `conn`. Pas de GTK ni de Qt.
5. Un comportement non documenté vit dans une fonction nommée, fixé par un test.
6. Unicorn (GPL-2.0) est provisoire : ne construis rien qui rende son remplacement plus difficile.
7. Vérifie sous Xvfb avant de dire que quelque chose marche (capture de la fenêtre et des événements réellement rejoués).

## Méthode

1. **Corpus.** Demande-moi les 20 `.ipa` (ou récupère ceux de `samples/`). Si je ne les ai pas encore fournis, travaille avec ceux qui existent et construis une grille de capacités (UIKit pur, SwiftUI, Storyboard/nib, Core Data, réseau TCP/UDP/WebSocket/HTTP, médias, notifications, capteurs, WebKit, Metal/OpenGL) pour repérer ce qui manque.
2. **Harnais de mesure.** Écris `tools/mesure` (script ou sous-commande `ipart`) qui, pour chaque `.ipa` d'un dossier : inspecte, exécute avec un délai, relève le premier import non implémenté, le premier crash, la capture d'écran sous Xvfb, et produit un tableau unique (app × état × cause). Ce tableau, versionné dans `docs/etat-apps.md`, est ta boussole.
3. **Boucle.** Choisis la cause bloquante qui touche le plus d'apps, corrige-la dans la bonne couche, relance le harnais, vérifie qu'aucune app n'a régressé, committe. Une correction par commit.
4. **Fidélité.** Une fois qu'une app affiche, compare avec ce qu'elle devrait montrer (ses propres ressources, ses contraintes) et corrige les écarts de disposition, de couleur, de police et de composition.

## Axes de travail, par ordre probable de rendement

1. **Chargement** : arm64e, bibliothèques dynamiques embarquées dans l'app, `__DATA_CONST`, initialiseurs, TLS, `Assets.car`, Info.plist complet (voir `docs/reference/chargeur-demarrage.md`).
2. **Runtimes** : Objective-C complet (catégories, protocoles, KVC/KVO, blocs, `NSInvocation`), Swift (conformances, génériques, `async`, `Codable`).
3. **Foundation et système** : `NSURLSession`, `NSOperationQueue`, GCD, fichiers de l'app (Documents, Library), `NSUserDefaults`, Core Data (contrat observé de `docs/reference/frameworks-darling.md`).
4. **UIKit** : `UIViewController`, cycle de vie, navigation, tables et collections, Auto Layout, nib et storyboards, gestes, clavier.
5. **SwiftUI** : plus larges de vues et de modificateurs, état et environnement.
6. **Rendu** : BGRA prémultiplié, zones sales, clip typé, couches, texte avec repli (`docs/reference/rendu.md`).
7. **Réseau** : UDP, `NWBrowser`, TLS, HTTP/WebSocket (`docs/reference/reseau.md`) ; serveur local de test dans `tools/`.
8. **Hôte** : clavier physique, molette, IME, plusieurs fenêtres, pilote Wayland natif (`docs/reference/pilotes-hote.md`).
9. **Diagnostic** : isoler les sondes `IPART_*` derrière une fonctionnalité Cargo.

## Politique des services absents

Quand une app appelle un service que le moteur ne peut pas fournir (capteurs, caméra, notifications distantes, achats), retourne l'échec documenté par l'API (autorisation refusée, indisponible), jamais un succès simulé. Consigne chaque cas dans `docs/etat-apps.md`.

## Git

Dépôt à historique peu profond : `git fetch --depth=50 origin dev`, puis `git rebase FETCH_HEAD`, puis `git -c push.negotiate=true push origin <local>:dev`. N'utilise ni `reset --hard` ni push forcé sans accord. Pousse après chaque amélioration vérifiée.

## Livrables attendus

- `docs/etat-apps.md` à jour (tableau app × état × cause).
- Un commit par correction, 0 warning, tests `cargo test` verts.
- Un rapport final court : combien d'apps à chaque état, ce qui bloque les autres, la prochaine cause à traiter.
