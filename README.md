# ipa — lancer des .ipa (arm64, non chiffrées) sur Linux, en Rust

Moteur de compatibilité indépendant : on lit ce que l'app demande (Mach-O, imports, syscalls) et on le fournit côté Linux.

## État
- `crates/macho` : parseur Mach-O arm64 écrit de zéro (fat/thin, segments, LC_MAIN, dylibs, plateforme, FairPlay, type de fixups).
- `crates/ipart` : `ipart inspect|run <app.ipa | binaire>`. `run` charge le Mach-O, mappe les segments (pages 16 KB), intercepte `svc #0x80` (syscall Darwin dans x16).
- Backend CPU provisoire : Unicorn (GPL-2.0), à remplacer par un moteur maison derrière un trait.

## Essayer
    cargo run -p ipart -- inspect tests/fixtures/hello_arm64_ios
    cargo run -p ipart -- run tests/fixtures/hello_arm64_ios

`tests/fixtures/hello.S` : source du binaire de test, produit avec
`clang --target=arm64-apple-ios14.0 -c hello.S && ld64.lld-18 -arch arm64 -platform_version ios 14.0 14.0 -e _main -o hello hello.o`.
