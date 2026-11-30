# Sécurité : jetons, ACL, signature de code, magasin de confiance → ipart

Sources : `wine-02-server.md` (token.c 1 645 lignes, security.h 185, lus en entier), `darling-02-darlingserver.md` (src/codesign 1 349 lignes lues en entier, tests catalogués), `darling-01-docs-et-demarrage.md`.

## 1. Wine : le modèle de jeton NT

- Un jeton porte : identifiant unique et identifiant de modification (nouveau à chaque changement), privilèges (activé / activé par défaut), groupes (SID + attributs), utilisateur, propriétaire, groupe primaire, niveau d'imitation, session, DACL par défaut.
- Identités fixes (monde, système local, administrateurs, utilisateurs authentifiés…). Correspondance uid Unix → SID minimale : l'uid du serveur = utilisateur local, tout autre = anonyme. Tout processus reçoit le même jeton par défaut (8 groupes, 21 privilèges).
- `token_duplicate` : contrôle du niveau d'imitation ; groupes filtrés → « deny only » ; privilèges filtrés retirés.
- `token_access_check` : droits génériques non mappés refusés ; SD sans propriétaire/groupe refusé ; sans DACL tout est accordé ; ACCESS_SYSTEM_SECURITY exige un privilège ; la DACL est parcourue dans l'ordre (refus avant autorisation, ACE héritées).
- `check_object_access` : jeton du thread, sinon du processus ; point d'entrée unique pour handles et objets.
- Validation d'entrée stricte : `acl_is_valid`, `sd_is_valid` bornent chaque taille ; étiquettes d'intégrité isolées du reste de la SACL.
- Débogueur : un événement en vol par processus, processus suspendu jusqu'à continuation ; attachement refusé dans plusieurs cas (même processus, initialisation inachevée…).

## 2. Darling : signature de code et confiance

- Validation de signature bornée : parseur C isolé, fuzzé, dont les sorties restent dans l'entrée.
- Vérification d'image à l'exec, drapeaux `CS_*` selon la politique off / warn / enforce ; bibliothèques validées par team ID + clé. Sous off/warn, une image illisible est acceptée (différence volontaire).
- Magasin de confiance signé Ed25519 (« DTC1 ») ; `csr_active_config` ne peut que se durcir ; chemins de configuration confinés au préfixe, clés modifiables par l'utilisateur du serveur ignorées.
- `task_for_pid` : hook `task_port_allowed`, règles par flavor, utilisateur, entitlements, hardened runtime, binaire plateforme. Modes Root / Rootless.
- Fichiers hors chemin canonique et valeurs de configuration jamais pris tels quels.

## 3. Correspondance avec ipart

| Wine / Darling | ipart | Recommandation |
|---|---|---|
| jetons, ACL, SID | sans équivalent iOS | **ne pas reproduire** ; seuls comptent entitlements et bac à sable |
| `check_object_access` | accès fichiers/réseau d'une app dans `conn.rs`, `hle.rs` | un point d'entrée unique qui sépare « demandé » et « accordé » |
| validation de tailles | lecture des tampons invités | vérifier chaque taille avant déréférencement |
| entitlements, signature | `macho::MachO::is_encrypted`, version SDK, `platform_name` | lire les entitlements de la signature du Mach-O pour exposer le bac à sable (réseau, groupes, accès clavier) |
| trust store Ed25519 | sans objet | ipart n'a pas à valider la chaîne Apple ; l'IPA est celle de l'utilisateur |
| débogueur | sondes `IPART_*` | file d'événements où l'émetteur reste suspendu jusqu'à réponse : modèle seulement |

## 4. Leçons

1. Seule la politique du bac à sable iOS compte : conteneur de l'app (Documents, Library, tmp, groupes), droits déclarés par les entitlements, jamais d'accès hors conteneur.
2. Tout parseur d'un format binaire (signature, Mach-O, plist, `.car`) borné, sans `unsafe`, fuzzable.
3. Durcir seulement : une configuration ne peut pas desserrer une politique.
4. Ne pas exposer à l'app un chemin qui sort du conteneur.
5. Journaliser les refus (ressource, droit demandé) pour découvrir les entitlements manquants sans les contourner.

## 5. Questions ouvertes

- Sémantique exacte de `cs_register_image` côté serveur : connue par la documentation et le client seulement.
- Entitlements réellement lus par les frameworks ciblés (UIKit, Network) : non établi.
- Le décodage d'une signature de code d'IPA n'est pas dans `macho` aujourd'hui : à ajouter si les entitlements doivent piloter le bac à sable.

## 6. Couverture

`token.c` et `security.h` lus en entier ; `src/codesign` lu en entier ; tests de darlingserver catalogués, non lus ligne à ligne ; `duct-tape/xnu` exclu (APSL).
