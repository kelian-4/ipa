# Serveur et IPC : wineserver et darlingserver → modèle interne d'ipart

Sources : lot A (`docs/lecture/notes/wine-02-server.md`, 55 604 lignes lues en entier) et lot J (`docs/lecture/notes/darling-02-darlingserver.md`, 59 270 lignes hors exclusions). Seuls les principes, structures et cas limites sont retenus ; aucun code n'est repris.

## 1. Pourquoi un serveur existe chez eux, et pas chez ipart

Wine et Darling font tourner plusieurs processus invités qui doivent partager un « noyau » absent de Linux. Un processus serveur unique par préfixe tient cet état commun et chaque client lui parle par IPC.

- **wineserver** : un objet par ressource noyau (`struct object` + vtable de 20 entrées), une table de handles par processus (index << 2, accès rangé avec les attributs), des files de messages, des fichiers/pipes/sockets asynchrones, une mémoire partagée de session écrite en seqlock. Protocole décrit une seule fois dans `protocol.def`, dont dérivent les gabarits de requêtes et de trace.
- **darlingserver** : émule en espace utilisateur les ports Mach, tâches, threads, psynch, kqueue Mach et signaux→exceptions. Une socket Unix DGRAM par thread client (SCM_RIGHTS pour les fds, SCM_CREDENTIALS pour authentifier pid/uid/gid) ; un appel = un datagramme. Wrappers client et serveur générés depuis une liste unique dont l'ordre fige l'ABI.
- Les deux serveurs sont des machines à événements : rien ne bloque le thread principal, une opération longue devient une attente enregistrée (async/IRP côté Wine, micro-thread suspendu côté Darling).

ipart est mono-processus : un espace d'adressage invité, un hôte Rust. Il n'a ni socket de contrôle, ni handles NT, ni protocole client/serveur. Ce qui reste utile, ce sont les **structures et sémantiques** observées, à écrire comme modules Rust internes.

## 2. Ce que les deux serveurs enseignent

### Objets et handles
- Un objet noyau a un type, des opérations (signalé ? satisfait ? attendre), un nom éventuel dans un espace de noms, un compteur de références. Le handle est un index dans une table, jamais un pointeur.
- Un objet nommé : le créateur n'est pas soumis aux droits d'accès, un ouvreur l'est. La suppression d'un objet encore ouvert est différée au dernier handle.

### Files de messages (queue.c)
- Deux listes par file (envoyés, postés), une pile de résultats attendus côté émetteur, une pile de messages reçus en cours de traitement (imbriquables), des minuteurs en attente/expirés, un drapeau « fusionnable » (coalescence, p. ex. mouvements de souris).
- Les entrées matérielles sont stockées par entrée-thread (partagée entre threads rattachés), avec un identifiant unique le temps d'une attente imbriquée.

### Entrées/sorties asynchrones
- Une opération sur un fd = une async + un IRP en file ; le pilote répond plus tard par un résultat fusionné avec la demande suivante (économie d'aller-retour). Annulation et fermeture émettent des IRP dédiés ; la suppression du périphérique termine tout avec « fichier supprimé ».
- Pipes nommés : deux extrémités, files de lecture et d'écriture croisées, mode message (une lecture = un message, reliquat → dépassement de tampon) ou mode octets (agrégation). Chemin rapide sans copie pour un message complet. Contre-pression : l'écriture reste en attente tant que le quota du lecteur est atteint. Une variable `ignore_reselect` évite la récursion entre `async_terminate` et `reselect_async`.
- Sockets : nombreuses sémantiques Windows rejouées sur Unix (SO_REUSEADDR ↔ EXCLUSIVEADDRUSE par arbre de ports, IPV6_V6ONLY par défaut, événements « edge » avec `reported_events`).
- Consoles : le serveur ne fait que relayer des ioctl vers un hôte ; ordonnancement des lectures bloquantes.

### Mémoire (mapping.c, darlingserver memory)
- Wine : `mapping` (fichier ou mémoire anonyme, plages « committed » triées et fusionnées), vues par processus, sections PE partagées par identité de fichier, attribution d'adresses de base à partir de listes de plages libres avec décalage aléatoire.
- Darling : aucune MMU simulée ; les hooks agissent sur l'espace réel du client. Entrées nommées = memfd partageables ; remap partagé = réutilisation d'une entrée qui commence à l'adresse source et est au moins aussi longue (course connue : écritures perdues entre copie et remplacement).

### Synchronisation (Darling psynch, Wine events/mutex/semaphores/inproc_sync)
- Tout repose sur une seule primitive attendre/réveiller sur adresse avec comparaison sous verrou et réveil hors verrou. Mutex, condvar (compteur de séquence), rwlock, `dispatch_once` s'y ramènent. Un blocage suspend un micro-thread avec déverrouillage atomique pour éviter les réveils perdus.

### Interruptions, signaux, exceptions
- Un signal Linux interrompt un appel autorisé (EINTR). Les signaux fatals deviennent des exceptions Mach (`exception_triage`) avec reprise ou terminaison. Côté Wine, `ptrace`/`mach`/`procfs` ne sont que trois backends d'une même interface (contexte des registres, lecture/écriture de la mémoire, signal ciblé).

### Mémoire de session partagée
- Blocs écrits en seqlock (numéro impair = écriture en cours), identifiants jamais réutilisés pour invalider les caches, blocs jamais déplacés (croissance par nouvelle région).

## 3. Pièges relevés

- Réponse abandonnée si seule la destination échoue ; ne jamais arrêter le serveur pour cela.
- Descripteurs reçus dans un lot tronqué : à fermer ; EBADF fatal, EAGAIN garde l'ordre.
- `thread_unblock` doit annuler le minuteur d'attente pour éviter un TIMED_OUT parasite ; `block_suspend_gate` protège la course thread_block/thread_unblock.
- Anomalies relevées chez Darling, à NE PAS reproduire : un try_lock qui déverrouille sans avoir verrouillé, un memset de `sizeof(size)`, un `vm_deallocate` qui renvoie `munmap == 0`, un compteur de ports de debug qui renvoie `is_table_hashed`.
- Les blocs `<copied from="xnu://…">` signalent du code Apple recopié : ne jamais les reprendre. `duct-tape/xnu`, `duct-tape/pthread` et `kdebug_private.h` sont exclus (licence APSL).
- Handle fermé par `DuplicateHandle(CLOSE_SOURCE)` même en cas d'échec ; valeurs numériques de handle conservées à l'héritage.

## 4. Correspondance avec ipart

| Wine / Darling | ipart (état) | Recommandation |
|---|---|---|
| table de handles + objets typés | handles typés Rust, `HashMap` d'objets dans `emu.rs`/`foundation.rs` | garder des index opaques pour tout ce que le code invité voit |
| files de messages, minuteurs, coalescence | boucle d'événements `Event` de `ui.rs`, `pump_net` | une file typée par thread invité, coalescer les `Move` |
| async/IRP | complétions de `conn.rs` (voir `reseau.md`) | une seule interface de complétion |
| ports Mach, `mach_msg`, bootstrap | absent | table de ports écrite à neuf, minimale (nommés, sémaphores), sans XNU |
| psynch / futex | absent | primitive unique attendre/réveiller, base de `pthread` et GCD |
| liste d'appels unique générant les deux côtés | tables de `hle.rs` (`lookup`) | générer depuis une description Rust (macro ou `build.rs`) ; ABI figée par ordre |
| hooks hôte (mémoire, horloge, threads) | `host::Driver` | garder l'hôte comme simple pilote |

## 5. Leçons

1. Séparer protocole (parsing borné, sans `unsafe`, fuzzable) et exécution.
2. Une description unique génère les deux côtés d'une interface ; l'ordre fige l'ABI.
3. Valider chaque taille lue d'un tampon invité avant déréférencement ; séparer « droit demandé » de « droit accordé ».
4. Tester en compilant les vraies sources (modules `#[cfg(test)]` et types bouchons).
5. Livraison de réponse en échec : abandonner le destinataire seulement.

## 6. Questions ouvertes

- Flavors de `mach_vm_region` et `thread_info` réellement exigées par les frameworks UIKit ciblés : non établi par la lecture.
- Course du remap partagé : aucune correction dans les sources lues.
- `thread_policy_get` selon macOS 27 : à vérifier si ipart l'expose.

## 7. Couverture

- Lot A : 55 604 lignes lues en entier (55 fichiers). Catalogués non lus : `request_trace.h` (4 676) et `request_handlers.h` (generés depuis `protocol.def`, 7 075 lignes au total) ; 478 lignes de build et pages de manuel.
- Lot J : 59 270 lignes lues hors exclusions (dont tests 7 576). Tests hôte, fuzz et fixtures (6 981 lignes) catalogués, non lus ligne à ligne ; `tests/*.md` (595) lus.
