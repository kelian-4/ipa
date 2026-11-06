mod emu;
mod hle;
mod ipa;

use macho::{fmt_version, FixupKind, MachO};
use std::{env, fs, process::exit};

fn load(path: &str) -> Result<(Option<ipa::Ipa>, Vec<u8>), Box<dyn std::error::Error>> {
    let bytes = fs::read(path)?;
    if bytes.starts_with(b"PK") {
        let i = ipa::open(&bytes)?;
        let exe = i.exe.clone();
        Ok((Some(i), exe))
    } else {
        Ok((None, bytes))
    }
}

fn print_macho(m: &MachO) {
    println!("Mach-O : {} (sous-type {}), plateforme {}, minos {}, sdk {}",
        if m.is_arm64e() { "arm64e" } else { "arm64" },
        m.cpusubtype, m.platform_name(),
        m.minos.map(fmt_version).unwrap_or_default(), m.sdk.map(fmt_version).unwrap_or_default());
    println!("  chiffré FairPlay : {}", if m.is_encrypted() { "OUI (hors périmètre)" } else { "non" });
    println!("  fixups : {}", match m.fixups {
        FixupKind::Chained => "LC_DYLD_CHAINED_FIXUPS",
        FixupKind::DyldInfo => "LC_DYLD_INFO(_ONLY)",
        FixupKind::None => "aucun" });
    println!("  entrée : {:?}", m.entry_vmaddr().map(|a| format!("{a:#x}")));
    for s in &m.segments {
        println!("  segment {:<12} vm={:#x} +{:#x} file={:#x}+{:#x} prot={}", s.name, s.vmaddr, s.vmsize, s.fileoff, s.filesize, s.initprot);
    }
    println!("  bibliothèques liées ({}) :", m.dylibs.len());
    for d in &m.dylibs { println!("    {d}"); }
    for r in &m.rpaths { println!("  rpath {r}"); }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let (cmd, path) = match (args.get(1), args.get(2)) {
        (Some(c), Some(p)) => (c.as_str(), p.as_str()),
        _ => { eprintln!("usage: ipart <inspect|run> <fichier.ipa|binaire-macho> [--trace]"); exit(2) }
    };
    let trace = args.iter().any(|a| a == "--trace");
    let (ipa, exe) = load(path).unwrap_or_else(|e| { eprintln!("erreur: {e}"); exit(1) });
    if let Some(i) = &ipa {
        let g = |k: &str| i.info.get(k).and_then(|v| v.as_string()).unwrap_or("?").to_string();
        println!("IPA : {}  id={}  version={}  minOS={}", i.app_dir, g("CFBundleIdentifier"), g("CFBundleShortVersionString"), g("MinimumOSVersion"));
        println!("  exécutable : {}  frameworks embarqués : {:?}  SC_Info (FairPlay) : {}", i.exe_name, i.frameworks, i.has_fairplay_dir);
    }
    let m = MachO::parse(&exe).unwrap_or_else(|e| { eprintln!("Mach-O invalide: {e}"); exit(1) });
    match cmd {
        "inspect" => print_macho(&m),
        "imports" => {
            // liste : adresse du slot GOT, bibliothèque, symbole
            let cf = m.chained_fixups().ok().flatten().unwrap_or_else(|| { eprintln!("pas de fixups chaînés"); exit(1) });
            for (loc, f) in &cf.fixups {
                if let macho::Fixup::Bind { import, .. } = f {
                    let i = &cf.imports[*import as usize];
                    let lib = if i.lib_ordinal >= 1 { m.dylibs.get(i.lib_ordinal as usize - 1).map(|s| s.rsplit('/').next().unwrap_or(s)).unwrap_or("?") } else { "-" };
                    println!("{loc:#x}\t{lib}\t{}", i.name);
                }
            }
        }
        "run" => {
            if m.is_encrypted() { eprintln!("binaire chiffré (FairPlay) : hors périmètre"); exit(3) }
            let sys = emu::run(&m, trace).unwrap_or_else(|e| { eprintln!("erreur d'exécution: {e}"); exit(1) });
            use std::io::Write;
            std::io::stdout().write_all(&sys.stdout).ok();
            std::io::stderr().write_all(&sys.stderr).ok();
            for l in &sys.log { eprintln!("[ipart] {l}"); }
            if !sys.view_log.is_empty() { eprintln!("[arbre de vues]"); for l in &sys.view_log { eprintln!("{l}"); } }
            for (i, c) in sys.swiftui_calls.iter().enumerate() { eprintln!("[swiftui #{i}] {c}"); }
            eprintln!("[ipart] {} appels HLE, {} imports non implémentés distincts", sys.calls, sys.unimpl.len());
            match sys.exit { Some(c) => exit(c), None => exit(4) }
        }
        _ => { eprintln!("commande inconnue"); exit(2) }
    }
}
