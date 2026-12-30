# Passation : ipart (à lire en entier avant de toucher au code)

Tu reprends pour la journée le moteur `ipart` (dépôt `kelian-4/ipa`), dans un environnement cloud (les commandes ci-dessous sont en bash). Le soir, Claude relit ton travail et peut te donner des instructions, que Kelian te transmettra. Réponds à Kelian en français.

## But

Lancer des apps iOS sur PC comme Wine le fait pour Windows et Darling pour macOS : **Notes** (app système Apple), **Amber** (app SwiftUI + Kotlin/Native) et **Gamepad**, avec l'interface et le comportement d'un vrai iPhone. Appareil de référence : **iPhone 11, iOS 27.3.1 (24C101)**, 414×896 points @2x. Kelian compare les captures avec son téléphone.

## Règles non négociables

1. **Aucun code propre à une app.** Pas de test sur un nom d'app, de classe d'app ou d'écran dans le moteur. Une correction doit valoir pour toute app.
2. **Rien de simulé.** Pas de valeur codée en dur pour faire apparaître un élément, pas d'interface dessinée à la place de l'app, pas de résultat fabriqué. L'app choisit comment elle se lance et ce qu'elle affiche. Kelian fait vérifier ce point par d'autres agents.
3. Un service absent renvoie l'échec documenté et il est noté dans `docs/etat-apps.md`.
4. Pas de commentaires dans le code, 0 warning, un test par comportement ajouté.
5. Icônes et polices : faire comme Darling (puis Wine), pas d'assets dessinés à la main.
6. **Ne commite jamais** la clé privée, le cache dyld, les apps ou les ressources Apple, ni les polices. Le dépôt est **public**.
7. Dis ce que tu as vérifié et ce que tu supposes. Ne déclare pas une chose réparée sans l'avoir vue sur une capture ou un test.
8. Ne supprime pas de travail non commité (`git checkout -- fichier`, `git reset --hard`, `git push --force` interdits).

## Branche

Travaille sur `gemini`, repartie de `dev`. N'utilise pas un clone complet : il pèse environ 2 Go à cause de la branche des données. `--filter=blob:none` évite de les télécharger.

```bash
git clone --filter=blob:none -b dev https://github.com/kelian-4/ipa && cd ipa
git switch -c gemini
git push -u origin gemini
```

Petits commits, pousse souvent. Ne pousse ni sur `dev` ni sur `main`. Ne nettoie pas l'historique : Kelian le demandera lui-même. En fin de journée, écris `docs/journal-gemini.md` : ce qui marche (avec la commande qui le montre), ce qui ne marche pas, les pistes écartées.

## Architecture

- `crates/macho` : lecture Mach-O et cache partagé dyld (`dyldcache.rs`).
- `crates/ipart` :
  - mode `run` / `gui` (`hle.rs`, `ui.rs`, `render.rs`) : Unicorn + réimplémentation de SwiftUI/UIKit (Amber, Gamepad) ;
  - mode `native-app` (`native.rs`, `kernel.rs`, `mig.rs`, `ports.rs`, `vfs.rs`, `vues.rs`, `ecran.rs`, `profil.rs`, `appareil.rs`) : exécute le vrai code Apple du cache et émule noyau, Mach et dyld (Notes).
- Doc : `docs/ARCHITECTURE.md`, `docs/etat-apps.md`.

## Mise en place

Vérifie d'abord la machine : environ 15 Go de disque libre et au moins 8 Go de RAM. Si ce n'est pas le cas, dis-le à Kelian tout de suite au lieu de contourner.

Sous Debian ou Ubuntu (liste non testée, `shell.nix` fait foi) :

```bash
sudo apt-get update
sudo apt-get install -y build-essential cmake pkg-config clang libclang-dev llvm python3 openssl zstd libx11-dev libxcursor-dev libxrandr-dev libxi-dev libxcb1-dev libxkbcommon-dev libwayland-dev fonts-dejavu xvfb
command -v cargo || curl -sSf https://sh.rustup.rs | sh -s -- -y
cargo build --release
cargo test --release
```

Avec Nix : `nix-shell --run "cargo build --release"`.

## Données iOS

L'archive chiffrée (cache dyld, `MobileNotes.app`, ressources système) est sur la branche `donnees-apps-systeme`. La clé privée `cle-privee.pem` est chez Kelian : demande-lui de te la fournir par le mécanisme de secrets de ton environnement, ou en fichier **hors du dépôt**. Ne l'affiche pas et ne la commite pas.

```bash
CLE=/chemin/hors/depot/cle-privee.pem
mkdir -p ~/ios11/depot ~/ios11/x
git -C ~/ios11/depot init -q
git -C ~/ios11/depot fetch --depth=1 https://github.com/kelian-4/ipa donnees-apps-systeme
git -C ~/ios11/depot cat-file blob FETCH_HEAD:cle.bin.enc > ~/ios11/cle.bin.enc
openssl pkeyutl -decrypt -inkey "$CLE" -pkeyopt rsa_padding_mode:oaep -in ~/ios11/cle.bin.enc -out ~/ios11/cle.bin
for p in $(git -C ~/ios11/depot ls-tree -r --name-only FETCH_HEAD | grep part | sort); do
  git -C ~/ios11/depot cat-file blob "FETCH_HEAD:$p"
done | openssl enc -d -aes-256-cbc -pbkdf2 -pass file:$HOME/ios11/cle.bin | zstd -dc | tar -x -C ~/ios11/x
ls ~/ios11/x
```

On obtient `dyld/`, `os/` et `MobileNotes.app/` sous `~/ios11/x`. Si le disque est juste, supprime `~/ios11/depot` après l'extraction.

Pour régénérer l'archive (workflow de la branche `apps-systeme`, environ 25 à 45 min) :

```bash
gh workflow run apps-systeme.yml -R kelian-4/ipa --ref apps-systeme -f device=iPhone12,1 -f apps="MobileNotes.app" -f avec_cache_dyld=true -f ressources="LEGER [A-Z]*"
```

Tout commit sur `apps-systeme` doit contenir `[skip ci]`, sinon il relance le workflow.

## Gamepad et Amber

Les deux sont dans le dépôt, sous `samples/`.

```bash
IPART_UNIMPL=1 target/release/ipart run samples/Gamepad-unsigned.ipa
IPART_UNIMPL=1 target/release/ipart run samples/Amber.ipa
```

Ces deux commandes servent de test de non-régression : « appels HLE » et aucune ligne `[unimpl]`. `run` ouvre une fenêtre : sans écran, lance d'abord `Xvfb :95 &` puis `export DISPLAY=:95`.

## Lancer Notes

```bash
x=~/ios11/x
IPART_APPAREIL=iPhone12,1 IPART_VFS_ROOT=$x/os IPART_VFS_DATA=$(mktemp -d) IPART_NATIVE_DET=1 IPART_NATIVE_EXC=1 IPART_NATIVE_SECONDES=400 IPART_NATIVE_TOUCHE="207,832;133,509;38,70" IPART_NATIVE_CAPTURE=$PWD/notes target/release/ipart native-app $x/dyld/dyld_shared_cache_arm64e $x/MobileNotes.app/MobileNotes > notes.log 2>&1
```

- Les trois appuis : « Continue » (bienvenue), « Not Now » (iCloud), retour vers « Folders ».
- Captures : `notes.png` puis `notes-appui0.png`, `-appui1`, `-appui2`.
- Un lancement prend 5 à 10 minutes. `IPART_NATIVE_SECONDES` trop petit coupe la connexion de la scène et donne un **écran blanc**.
- Ne lance qu'une ou deux exécutions à la fois (mémoire).

## Diagnostic

| Outil | Usage |
|---|---|
| `IPART_NATIVE_BP=0x…,0x…` | trace les blocs atteints (adresses de début de bloc), avec registres |
| `IPART_NATIVE_BP_PILE=1` | ajoute la pile |
| `IPART_NATIVE_VALEURS=a.b,c` | lit des propriétés sur les contrôleurs |
| `IPART_NATIVE_METHODES=Classe` | liste les méthodes d'une classe |
| `IPART_NATIVE_LOG=1`, `IPART_NATIVE_ATTENTES=1`, `IPART_NATIVE_WATCH=0x…` | appels noyau, attentes, écritures mémoire |
| `ipart native-sym <cache> addr 0x…` | adresse vers symbole |
| `ipart native-sym <cache> locals <image>` | tous les symboles d'une image |
| `IPART_DYLD_CACHE=… python3 tools/analyse/cache.py 0x… 0x200` | appels, messages ObjC et branchements d'une fonction du cache |

## Où on en est (30 décembre 2026, au matin)

- **Gamepad** : 563 appels HLE, 0 import manquant. Le passage à l'écran manette (paysage) n'est pas vérifié, faute d'appairage.
- **Amber** (`run --session --events "o<n>" --png x.png`) :

| Onglet | n | État |
|---|---|---|
| Home | 0 | squelettes de chargement, 0 import manquant |
| New | 1 | grille de squelettes, 0 import manquant |
| Podcasts | 2 | écran vide avec icône, titre, texte, « Sign In » ; 0 import manquant |
| Library | 3 | s'affiche, 22 imports manquants |
| Search | 4 | non traité |

- **Notes** (mode natif, iPhone 11) : bienvenue, alerte iCloud, « Folders », liste et éditeur de note s'affichent ; on peut écrire du texte. `tools/lancer-notes.fish` ouvre une fenêtre cliquable, très lente (environ 9 minutes au démarrage, plusieurs minutes par clic).

Le code source d'Amber n'est pas dans ce dépôt ; tu n'en as pas besoin, l'IPA fait foi.

## Tâches, dans l'ordre

Une correction n'est finie que vérifiée sur une capture, avec Gamepad et les onglets 0 à 2 inchangés.

1. **`.buttonStyle` sans effet (Amber).** `buttonStyle(.bordered)` sur « Sign In » et `.plain` sur la bannière « Your Replay » ne changent rien : le texte reste bleu, sans fond. Établi : le nœud `buttonStyle=bordered` est bien créé dans le registre de sortie `x8` (`IPART_EV=1`, lignes `[add_mod-node]`), mais le parcours lit ensuite une valeur dont le premier mot est encore le nœud `Button` (`[qomq]`). Exemple d'appel à `0x1001103c0`, suivi à `0x1001103ec` d'un padding de 6. Pas établi : pourquoi la sortie n'arrive pas dans la valeur lue. Piste : la taille de la métadonnée du type opaque dans notre émulation, qui décide de ce que l'app copie. La même cause peut toucher d'autres modificateurs.
2. **Library** : les 22 imports manquants (`IPART_UNIMPL=1`, lignes `NON IMPLÉMENTÉ`), dont `Divider`, `Material.thin`, `Canvas`, `StrokeStyle`, `Color(hue:…)`, `ScaledMetric`, `Calendar`, `Date.timeIntervalSince`, `asyncAfter`, `withAnimation`. Le bandeau gris avec un carré au-dessus du titre est une icône ou une image mal rendue, à identifier.
3. **Search** : `trimmingCharacters`, `CharacterSet.whitespacesAndNewlines`, `Picker` segmenté, puis ce qui suit.
4. **Animations**, pour toutes les apps. En mode HLE, `withAnimation` et `Animation.*` sont acceptés et ne font rien. En mode natif, `vues.rs` appelle `setAnimationsEnabled:NO` : c'est une entorse au comportement de l'app, à retirer en faisant avancer l'horloge d'affichage (`vues/horloge.rs`). Vérifie que Notes finit toujours ses écrans.
5. **Mise en page Amber** : titres de navigation non dessinés, `foregroundStyle(.white)` et autres couleurs explicites ignorées sur le texte, dégradés et fonds (bannière Replay), Liquid Glass.
6. **Notes** : bouton « Continue » invisible sur l'écran de bienvenue (cliquable en bas au centre), clavier à l'écran absent, emoji non affichés, lenteur. Sur iOS, seule la coche de l'éditeur est jaune : vérifie les autres boutons.
