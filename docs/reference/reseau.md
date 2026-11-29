# Réseau : Winsock, WinHTTP, DNS et interfaces (Wine) → NWConnection, URLSession, NWBrowser (ipart)

Source : lot G (`dlls/ws2_32`, `mswsock`, `iphlpapi`, `dnsapi`, `winhttp`), notes détaillées dans `docs/lecture/notes/wine-08-reseau.md`. Couverture : 49 095 lignes lues en entier ; les tests restants (protocol, winhttp, iphlpapi, dnsapi) et la base `services` sont catalogués, non lus. Aucun code n'est repris : seuls les principes le sont.

## 1. Ce que fait Wine

Les DLL réseau de Wine contiennent très peu de logique de protocole.
- **ws2_32 est un client mince.** Chaque appel Winsock (connect, send, recv, bind, options) est converti en une requête d'E/S vers un pseudo-périphérique (AFD). L'état réel des sockets vit dans le serveur et le noyau hôte. Trois modes d'achèvement : synchrone, recouvrant avec événement, recouvrant avec routine ou port de complétion.
- **La résolution de noms est une frontière** : getaddrinfo et consorts passent par la libc hôte (conversion de constantes, de familles, d'erreurs ; tampons « taille requise puis réessai »).
- **iphlpapi** n'a plus de logique propre : tout passe par un magasin d'énumération (NSI), avec la boucle « demander la taille, allouer, réessayer ».
- **winhttp** est une vraie pile applicative au-dessus des sockets : session → connexion → requête (et WebSocket), file de tâches par requête, flux en couches (brut, fragmenté, décompressé), pool de connexions, proxy et PAC, authentification, redirections, cookies.

## 2. Mécanismes à retenir

- **Table unique de traduction d'erreurs** (statut noyau → erreur Winsock, errno → WSAE*), testée par balayage.
- **Table de handles par index** (handle = index + 1) : un handle périmé est détecté sans accès mémoire illégal.
- **Sélection d'événements** : select et WSAPoll deviennent un seul appel de sondage ; WSAEventSelect/WSAAsyncSelect abonnent un événement ou une fenêtre aux événements FD_*.
- **Requête HTTP** : drainer le corps non lu → ajouter en-têtes et cookies → connexion du pool ou nouvelle (TLS) → ligne de statut et en-têtes → flux (chunked, décompression) → redirections (301, 302, 307, 308 ; 10 au plus) et authentification (401/407) en boucle.
- **WebSocket** : la requête reçoit 101 puis le WebSocket reprend la connexion ; trames masquées côté client ; fermeture en deux temps.
- **Proxy** : liste de contournement, configuration système, détection automatique, script PAC mis en cache 60 s.

## 3. Pièges notés dans le code (à ne pas reproduire tels quels)

- Cookies : correspondance de domaine par sous-chaîne (`example.com` accepte `notexample.com`).
- Une seule adresse résolue essayée ; PAC : seul le premier `PROXY` retenu.
- WebSocket sans validation UTF-8 ni taille maximale de message.
- DNS dynamique : « succès menteur » ; nombreuses fonctions de modification d'interfaces sont des stubs.
- Complétions : RST pendant une lecture ⇒ erreur « nom réseau supprimé » ; fermeture ⇒ « opération annulée » ; handle dupliqué reconnu par certaines fonctions seulement.

## 4. Correspondance avec ipart

| Wine | iOS visé | Module ipart | État / action |
|---|---|---|---|
| ws2_32 (sockets TCP/UDP) | `NWConnection` TCP/UDP | `conn.rs` (`open_tcp`, `open_udp`), `net.rs` (symboles `nw_*`) | TCP et UDP présents ; généraliser les états `waiting`/`failed`/`cancelled` et le rapport d'erreurs |
| table erreurs errno → WSAE* | errno → `NWError` / `URLError` | `net.rs` (`nw_report`) | créer UNE table testée ; ne jamais laisser filtrer un errno brut |
| winhttp WebSocket | `URLSessionWebSocketTask` / WebSocket `NWConnection` | `ws.rs` (`Ws`, `Link`, trames masquées) | ajouter validation UTF-8, taille maximale, fermeture en deux temps avec code et raison |
| winhttp requêtes, redirections, cookies, pool | `URLSession` | `net.rs` (URL), à compléter | plafond de redirections, politique HTTPS→HTTP, keep-alive, cookies par session |
| dnsapi / getaddrinfo | résolution de noms hôte | `conn.rs` | tri d'adresses, bouclage, tampons bornés |
| (aucun équivalent Wine) | `NWBrowser` (Bonjour) | à créer | client mDNS conforme RFC 6762/6763 dans un module séparé |
| iphlpapi | `NWPathMonitor`, `getifaddrs` | à créer | petit jeu de tables (interfaces, adresses, routes, DNS) |

## 5. Leçons pour ipart

1. **Une seule interface de complétion** : chaque connexion est un objet avec une file sérielle de rappels (équivalent DispatchQueue), pas les trois modes Winsock.
2. **Erreurs** : une table centrale hôte → API Apple (`notConnectedToInternet`, `timedOut`, `networkConnectionLost`, `cannotConnectToHost`, `cannotFindHost`).
3. **URLSession** : reproduire les défauts qu'elle applique implicitement (pool avec keep-alive, plafond de redirections, authentification, cookies par session, proxy système).
4. **WebSocket** : machine à états explicite (messages complets, fermeture en deux temps) avec les validations que Wine omet.
5. **Handles par index** pour tout objet exposé à l'app.
6. **Diagnostic** : les sondes `IPART_NET` doivent rester isolées (fonctionnalité Cargo).
7. **Pas d'application particulière** : un échec réseau d'une app se corrige dans la couche générale (états de connexion, erreurs), jamais par un cas spécial.

## 6. Questions ouvertes

- Granularité de la file de complétion : par connexion, par scène ou globale.
- Politique TLS : pile hôte (rustls/OpenSSL) avec l'API de défis d'authentification d'URLSession ; le SSPI de Wine n'a pas été lu dans ce lot.
- Représentation des adresses locales pour Bonjour et l'autorisation de réseau local.
- Comportements natifs de la résolution, de HTTP et des tables d'interfaces : tests non lus (catalogués).
