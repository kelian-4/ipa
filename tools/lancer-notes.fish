#!/usr/bin/env fish
set -l depot (realpath (dirname (status filename))/..)
set -l donnees (set -q IOS_DIR; and echo $IOS_DIR; or echo $HOME/ios11)
set -l x $donnees/x

if not test -e $x/dyld/dyld_shared_cache_arm64e
    if test (count $argv) -ne 1; or not test -f "$argv[1]"
        echo "usage : fish tools/lancer-notes.fish /chemin/vers/cle-privee.pem" >&2
        exit 2
    end
    mkdir -p $donnees/depot $x; or exit 1
    git -C $donnees/depot init -q; or exit 1
    git -C $donnees/depot fetch --depth=1 https://github.com/kelian-4/ipa donnees-apps-systeme; or exit 1
    git -C $donnees/depot cat-file blob FETCH_HEAD:cle.bin.enc >$donnees/cle.bin.enc; or exit 1
    openssl pkeyutl -decrypt -inkey $argv[1] -pkeyopt rsa_padding_mode:oaep -in $donnees/cle.bin.enc -out $donnees/cle.bin; or exit 1
    for morceau in (git -C $donnees/depot ls-tree -r --name-only FETCH_HEAD | string match '*part*' | sort)
        git -C $donnees/depot cat-file blob FETCH_HEAD:$morceau
    end | openssl enc -d -aes-256-cbc -pbkdf2 -pass file:$donnees/cle.bin | zstd -dc | tar -x -C $x
    set -l codes $pipestatus
    rm -f $donnees/cle.bin $donnees/cle.bin.enc
    if string match -qv 0 $codes
        echo "extraction incomplète : supprime $x et relance" >&2
        exit 1
    end
    rm -rf $donnees/depot
end

cargo build --release --manifest-path $depot/Cargo.toml; or exit 1
mkdir -p $donnees/notes-donnees; or exit 1
set -x IPART_APPAREIL iPhone12,1
set -x IPART_VFS_ROOT $x/os
set -x IPART_VFS_DATA $donnees/notes-donnees
set -x IPART_NATIVE_SECONDES 3600
set -x IPART_NATIVE_FENETRE 1
echo "Démarrage de Notes : la fenêtre met plusieurs minutes à apparaître. Journal : $donnees/notes.log"
$depot/target/release/ipart native-app $x/dyld/dyld_shared_cache_arm64e $x/MobileNotes.app/MobileNotes >$donnees/notes.log 2>&1
