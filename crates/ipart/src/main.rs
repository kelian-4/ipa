mod erreurs;
mod http;
mod urlsession;
mod cxx;
mod deroulement;
mod emu;
mod foundation;
mod hle;
mod mangling;
mod objc;
mod ipa;
mod ui;
mod uikit;
mod net;
mod flux;
mod fils;
mod ws;
mod conn;
mod host;
mod swiftlib;
mod render;
mod car;
mod res;
mod symboles_libres;
mod orientation;
mod native;
mod ports;
mod boucles;
mod vues;
mod ecran;
mod appareil;
mod vfs;
mod profil;
mod kernel;
mod isa;
mod mig;

use macho::{fmt_version, FixupKind, MachO};
use std::{env, fs, process::exit};

const BUNDLE_ROOT: &str = "/private/var/containers/Bundle/Application/00000000-0000-0000-0000-000000000000";

fn exe_path(ipa: &Option<ipa::Ipa>, path: &str) -> String {
    match ipa {
        Some(i) => format!("{BUNDLE_ROOT}/{}{}", i.app_dir.trim_start_matches("Payload/"), i.exe_name),
        None => {
            let name = std::path::Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or("app");
            format!("{BUNDLE_ROOT}/{name}.app/{name}")
        }
    }
}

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
    if args.get(1).map(|s| s.as_str()) == Some("native") {
        let (Some(cache), Some(image)) = (args.get(2), args.get(3)) else { eprintln!("usage: ipart native <cache-principal> <chemin-image>"); exit(2) };
        if let Err(e) = native::run(std::path::Path::new(cache), image, None) { eprintln!("erreur: {e}"); exit(1) }
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("native-app") {
        let (Some(cache), Some(exe)) = (args.get(2), args.get(3)) else { eprintln!("usage: ipart native-app <cache-principal> <executable>"); exit(2) };
        if let Err(e) = native::run(std::path::Path::new(cache), "/usr/lib/libSystem.B.dylib", Some(std::path::Path::new(exe))) { eprintln!("erreur: {e}"); exit(1) }
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("objc-class") {
        let c = macho::dyldcache::Cache::open(std::path::Path::new(&args[2])).unwrap();
        let hdr = c.read_range(c.base() + 0x1d0, 8).unwrap();
        let opt = c.base() + u64::from_le_bytes(hdr[..8].try_into().unwrap());
        let f = c.read_range(opt + args.get(4).and_then(|x| x.parse().ok()).unwrap_or(32u64), 8).unwrap();
        let taddr = c.base() + u64::from_le_bytes(f[..8].try_into().unwrap());
        let t = macho::objcopt::SelectorTable::open(&c, taddr).unwrap();
        println!("table {taddr:#x} capacité {} charge {:#x}", t.capacity(), t.payload_start());
        match t.lookup_index(&c, args[3].as_bytes()) {
            Some((i, s)) => {
                let e = c.read_range(t.payload_start() + 8 * i as u64, 32).unwrap();
                let v: Vec<u64> = e.chunks(8).map(|x| u64::from_le_bytes(x.try_into().unwrap())).collect();
                println!("idx {i} chaîne {s:#x} entrées {:x?}", v);
            }
            None => println!("introuvable"),
        }
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("native-sym") {
        let (Some(cache), Some(_)) = (args.get(2), args.get(3)) else { exit(2) };
        let c = macho::dyldcache::Cache::open(std::path::Path::new(cache)).unwrap_or_else(|e| { eprintln!("erreur: {e}"); exit(1) });
        if args[3] == "map" {
            let a = u64::from_str_radix(args[4].trim_start_matches("0x"), 16).unwrap_or(0);
            println!("{:?}", c.mapping_at(a));
            return;
        }
        if args[3] == "exports" {
            let img = c.image(&args[4]).unwrap_or_else(|| { eprintln!("image absente"); exit(1) });
            let mut e = c.exports(img.addr).unwrap_or_default();
            e.sort_by_key(|x| x.1);
            for (n, a) in e { println!("{a:#x} {n}"); }
            return;
        }
        if args[3] == "bls" {
            let start = u64::from_str_radix(args[4].trim_start_matches("0x"), 16).unwrap_or(0);
            let len = args.get(5).and_then(|x| x.parse::<usize>().ok()).unwrap_or(256);
            let code = c.read_range(start, len).unwrap_or_default();
            let word = |a: u64| -> u32 { c.read_range(a, 4).map(|b| u32::from_le_bytes(b[..4].try_into().unwrap())).unwrap_or(0) };
            for (i, w) in code.chunks(4).enumerate() {
                let insn = u32::from_le_bytes(w.try_into().unwrap());
                if insn & 0xfc00_0000 != 0x9400_0000 { continue; }
                let off = (((insn & 0x03ff_ffff) as i64) << 38) >> 36;
                let at = start + i as u64 * 4;
                let mut t = (at as i64 + off) as u64;
                let (i0, i1, i2) = (word(t), word(t + 4), word(t + 8));
                if i0 & 0x9f00_0000 == 0x9000_0000 && i1 & 0xffc0_0000 == 0x9100_0000 && i2 == 0xd61f_0200 {
                    let imm = ((((i0 >> 5) & 0x7ffff) << 2 | ((i0 >> 29) & 3)) as i64) << 43 >> 31;
                    t = (((t & !0xfff) as i64 + imm) as u64) + ((i1 >> 10) & 0xfff) as u64;
                }
                println!("{at:#x} -> {t:#x} {:?}", c.symbolicate(t).or_else(|| c.export_near(t)));
            }
            return;
        }
        if args[3] == "locals" {
            let img = c.image(&args[4]).unwrap_or_else(|| { eprintln!("image absente"); exit(1) });
            let filtre = args.get(5).map(|s| s.as_str()).unwrap_or("");
            for (a, n) in c.local_symbols(img.addr).unwrap_or_default().iter() { if n.contains(filtre) { println!("{a:#x} {n}"); } }
            return;
        }
        for a in &args[3..] {
            let v = u64::from_str_radix(a.trim_start_matches("0x"), 16).unwrap_or(0);
            println!("{a} {:?}", c.symbolicate(v));
        }
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("native-dump") {
        let (Some(cache), Some(addr), Some(len)) = (args.get(2), args.get(3), args.get(4)) else { exit(2) };
        let a = u64::from_str_radix(addr.trim_start_matches("0x"), 16).unwrap_or(0);
        if let Err(e) = native::dump(std::path::Path::new(cache), a, len.strip_prefix("0x").map_or_else(|| len.parse().ok(), |h| usize::from_str_radix(h, 16).ok()).unwrap_or(16)) { eprintln!("erreur: {e}"); exit(1) }
        return;
    }
    let (cmd, path) = match (args.get(1), args.get(2)) {
        (Some(c), Some(p)) => (c.as_str(), p.as_str()),
        _ => { eprintln!("usage: ipart <inspect|run> <fichier.ipa|binaire-macho> [--trace]"); exit(2) }
    };
    let trace = args.iter().any(|a| a == "--trace");
    let (ipa, exe) = load(path).unwrap_or_else(|e| { eprintln!("erreur: {e}"); exit(1) });
    let exe_path = exe_path(&ipa, path);
    let symbols = args.iter().position(|a| a == "--symboles").and_then(|p| args.get(p + 1).cloned()).or_else(|| env::var("IPART_SYMBOLES").ok()).filter(|d| !d.is_empty()).map(std::path::PathBuf::from);
    let info = ipa.as_ref().map(|i| i.info.iter().filter_map(|(k, v)| {
        let text = match v {
            plist::Value::String(s) => s.clone(),
            plist::Value::Integer(n) => n.to_string(),
            plist::Value::Boolean(b) => (*b as u8).to_string(),
            _ => return None,
        };
        Some((k.clone(), text))
    }).collect()).unwrap_or_default();
    res::init(ipa.as_ref().and_then(|i| car::parse(&i.assets)).unwrap_or_default(), symbols, info);
    if let Some(i) = &ipa {
        let g = |k: &str| i.info.get(k).and_then(|v| v.as_string()).unwrap_or("?").to_string();
        println!("IPA : {}  id={}  version={}  minOS={}", i.app_dir, g("CFBundleIdentifier"), g("CFBundleShortVersionString"), g("MinimumOSVersion"));
        println!("  exécutable : {}  frameworks embarqués : {:?}  SC_Info (FairPlay) : {}", i.exe_name, i.frameworks, i.has_fairplay_dir);
    }
    let m = MachO::parse(&exe).unwrap_or_else(|e| { eprintln!("Mach-O invalide: {e}"); exit(1) });
    let fws: Vec<MachO> = ipa.as_ref().map(|i| i.framework_bins.iter().filter_map(|b| MachO::parse(b).ok()).collect()).unwrap_or_default();
    match cmd {
        "inspect" => print_macho(&m),
        "assets" => {
            let Some(i) = &ipa else { eprintln!("une archive .ipa est nécessaire"); exit(1) };
            let Some(cat) = car::parse(&i.assets) else { eprintln!("Assets.car absent ou illisible"); exit(1) };
            let out = args.iter().position(|a| a == "--sortie").and_then(|p| args.get(p + 1));
            if let Some(d) = out { fs::create_dir_all(d).ok(); }
            for (n, it) in cat.items.iter().enumerate() {
                let kind = match &it.data {
                    car::Data::Svg(b) => format!("vecteur {} octets", b.len()),
                    car::Data::Bitmap { .. } => "raster".to_string(),
                    car::Data::Absent(why) => format!("non décodé : {why}"),
                };
                println!("{:<40} @{}x {}x{}  {kind}", it.name, it.scale, it.width, it.height);
                if let (Some(d), Some(px)) = (out, car::render_item(it, 256.0, 256.0)) {
                    let safe: String = it.name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
                    car::save_png(&px, &format!("{d}/{n:03}-{safe}.png")).ok();
                }
            }
        }
        "imports" => {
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
            let events: Vec<ui::Event> = args.iter().position(|a| a == "--events").and_then(|i| args.get(i + 1)).map(|v| v.split(';').filter(|e| !e.is_empty()).filter_map(|e| {
                if let Some(r) = e.strip_prefix('t') { r.parse().ok().map(ui::Event::Tap) }
                else if let Some(r) = e.strip_prefix('o') { r.parse().ok().map(ui::Event::Onglet) }
                else if let Some(r) = e.strip_prefix('p') { let (k, v) = r.split_once('=')?; Some(ui::Event::Select(k.parse().ok()?, hle::decoder_hexa(v))) }
                else if let Some(r) = e.strip_prefix(|c| matches!(c, 'b' | 'm' | 'e')) { let ph = match &e[..1] { "b" => 0u8, "m" => 1, _ => 2 }; let (a, b) = r.split_once(',')?; Some(ui::Event::Touch(ph, a.parse().ok()?, b.parse().ok()?)) }
                else if let Some(r) = e.strip_prefix('k') { r.parse().ok().map(ui::Event::Tick) }
                else if let Some(r) = e.strip_prefix('i') { let (k, t) = r.split_once('=')?; Some(ui::Event::Type(k.parse().ok()?, t.to_string())) }
                else { None }
            }).collect()).unwrap_or_default();
            let sys = if args.iter().any(|a| a == "--session") {
                let mut uc = emu::start(&m, &fws, trace, Vec::new(), &exe_path).unwrap_or_else(|e| { eprintln!("erreur d'exécution: {e}"); exit(1) });
                for ev in events {
                    emu::deliver(&mut uc, ev);
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    emu::pump_net(&mut uc);
                }
                std::mem::take(uc.get_data_mut())
            } else {
                emu::run(&m, &fws, trace, events, &exe_path).unwrap_or_else(|e| { eprintln!("erreur d'exécution: {e}"); exit(1) })
            };
            use std::io::Write;
            std::io::stdout().write_all(&sys.stdout).ok();
            std::io::stderr().write_all(&sys.stderr).ok();
            for l in &sys.log { eprintln!("[ipart] {l}"); }
            if std::env::var("IPART_NET").is_ok() { for m in &sys.net_out { eprintln!("[reseau] {m}"); } }
            if !sys.view_log.is_empty() { eprintln!("[arbre de vues]"); for l in &sys.view_log { eprintln!("{l}"); } }
            if std::env::var("IPART_ITEMS").is_ok() { for (d, it) in &sys.ui_items { eprintln!("{}{:?}", " ".repeat(*d), it); } }
            if let Some(pi) = args.iter().position(|a| a == "--png") {
                if let Some(out) = args.get(pi + 1) {
                    let values = std::collections::HashMap::new();
                    match render::render(&sys.ui_items, &sys.nodes, &values, dims(&sys).0, dims(&sys).1, 2.0) {
                        Some(cv) => { render::save_png(&cv, out).ok(); eprintln!("[ipart] rendu écrit : {out}"); }
                        None => eprintln!("[ipart] aucune police système trouvée"),
                    }
                }
            }
            for (i, c) in sys.swiftui_calls.iter().enumerate() { eprintln!("[swiftui #{i}] {c}"); }
            if std::env::var("IPART_UNIMPL").is_ok() { for n in &sys.unimpl { eprintln!("[unimpl] {:?}", n); } }
            eprintln!("[ipart] {} appels HLE, {} imports non implémentés distincts", sys.calls, sys.unimpl.len());
            match sys.exit { Some(c) => exit(c), None => exit(4) }
        }
        "gui" => {
            if m.is_encrypted() { eprintln!("binaire chiffré (FairPlay) : hors périmètre"); exit(3) }
            gui(&m, &fws, &args, &exe_path)
        }
        _ => { eprintln!("commande inconnue"); exit(2) }
    }
}

fn dims(sys: &emu::Host) -> (usize, usize) {
    let [w, h] = orientation::ecran(sys.objc.uik.paysage);
    (w as usize, h as usize)
}

fn keyboard_type(items: &[(usize, ui::UiItem)], field: usize) -> u64 {
    let Some(pos) = items.iter().enumerate().filter(|(_, (_, it))| matches!(it, ui::UiItem::Leaf(n) if n.kind == "TextField")).map(|(i, _)| i).nth(field) else { return 0 };
    let mut depth = items[pos].0;
    for (d, it) in items[..pos].iter().rev() {
        if *d >= depth { continue }
        match it {
            ui::UiItem::Mod(n) => { if let Some(v) = n.strip_prefix("keyboardType=") { return v.parse().unwrap_or(0); } depth = *d; }
            _ => break,
        }
    }
    0
}

fn key_allowed(kb: u64, c: char) -> bool {
    match kb {
        4 | 11 => c.is_ascii_digit(),
        8 => c.is_ascii_digit() || c == '.' || c == ',',
        5 => c.is_ascii_digit() || "+*#,;/-.() ".contains(c),
        2 => !c.is_alphabetic(),
        _ => true,
    }
}

fn ligne_a_signaler(ligne: &str) -> bool {
    ["arrêt CPU", "exception CPU", "[memoire]"].iter().any(|debut| ligne.starts_with(debut))
}

fn gui(m: &macho::MachO, fws: &[macho::MachO], args: &[String], exe_path: &str) {
    use host::{Driver, Input};
    let [l0, h0] = orientation::ecran(orientation::paysage_du_paquet(exe_path));
    let (mut w, mut h) = (l0 as usize, h0 as usize);
    let mut drv = host::X11Driver::new("ipart");
    drv.resize(w, h).unwrap_or_else(|e| { eprintln!("fenêtre impossible: {e}"); exit(1) });
    let mut uc = emu::start(m, fws, false, Vec::new(), exe_path).unwrap_or_else(|e| { eprintln!("erreur d'exécution: {e}"); exit(1) });
    let mut texts: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    let mut focus: Option<usize> = None;
    let mut buf = vec![0u32; w * h];
    let mut hits: Vec<(bool, [f64; 4])> = Vec::new();
    let mut dirty = true;
    let mut dragging = false;
    let mut last_tick = std::time::Instant::now();
    let shot = args.iter().position(|a| a == "--shot").and_then(|i| args.get(i + 1)).cloned();
    let mut frames = 0u32;
    let mut lignes_lues = 0usize;
    loop {
        if dirty {
            let values = std::collections::HashMap::new();
            let (nw, nh) = dims(uc.get_data());
            if (nw, nh) != (w, h) {
                w = nw;
                h = nh;
                drv.resize(w, h).unwrap_or_else(|e| { eprintln!("fenêtre impossible: {e}"); exit(1) });
                buf = vec![0u32; w * h];
            }
            let sys = uc.get_data();
            if let Some((cv, hs)) = render::render_hits(&sys.ui_items, &sys.nodes, &values, w, h, 1.0) {
                for i in 0..w * h {
                    let p = &cv.px[i * 4..i * 4 + 3];
                    buf[i] = ((p[0] as u32) << 16) | ((p[1] as u32) << 8) | p[2] as u32;
                }
                hits = hs;
                if let Some(f) = focus {
                    if let Some((_, r)) = hits.iter().filter(|(b, _)| !*b).nth(f) {
                        let (x0, y0, x1, y1) = (r[0] as i64, r[1] as i64, (r[0] + r[2]) as i64, (r[1] + r[3]) as i64);
                        for t in 0..2i64 {
                            for xx in x0..x1 { for yy in [y0 + t, y1 - 1 - t] { if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h { buf[yy as usize * w + xx as usize] = 0x007AFF; } } }
                            for yy in y0..y1 { for xx in [x0 + t, x1 - 1 - t] { if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h { buf[yy as usize * w + xx as usize] = 0x007AFF; } } }
                        }
                    }
                }
            } else if frames == 0 {
                eprintln!("[ipart] aucune police .ttf trouvée (définir IPART_FONT_DIRS)");
            }
            dirty = false;
        }
        let Some(inputs) = drv.poll() else { break };
        for inp in inputs {
            match inp {
                Input::Down(mx, my) => {
                    let (mut bi, mut fi) = (0usize, 0usize);
                    focus = None;
                    dirty = true;
                    let mut handled = false;
                    let onglets = uc.get_data().ui_items.iter().find_map(|(_, it)| match it { ui::UiItem::Leaf(n) if n.kind == "TabBar" => Some(n.mods.len()), _ => None }).unwrap_or(0);
                    if let Some(rang) = render::zones_onglets(onglets, w, h).iter().position(|r| mx >= r[0] && mx < r[0] + r[2] && my >= r[1] && my <= r[1] + r[3]) {
                        emu::deliver(&mut uc, ui::Event::Onglet(rang));
                        continue;
                    }
                    for (is_btn, r) in &hits {
                        if mx >= r[0] && mx <= r[0] + r[2] && my >= r[1] && my <= r[1] + r[3] {
                            if *is_btn { emu::deliver(&mut uc, ui::Event::Tap(bi)); } else { focus = Some(fi); }
                            handled = true;
                        }
                        if *is_btn { bi += 1 } else { fi += 1 }
                    }
                    if !handled {
                        dragging = true;
                        emu::deliver(&mut uc, ui::Event::Touch(0, mx, my));
                    }
                }
                Input::Move(mx, my) => {
                    if dragging { emu::deliver(&mut uc, ui::Event::Touch(1, mx, my)); dirty = true; }
                }
                Input::Up(mx, my) => {
                    if dragging { emu::deliver(&mut uc, ui::Event::Touch(2, mx, my)); dragging = false; dirty = true; }
                }
                Input::Char(c) => {
                    let Some(f) = focus else { continue };
                    let kb = keyboard_type(&uc.get_data().ui_items, f);
                    if c != '\u{8}' && !key_allowed(kb, c) { continue }
                    let t = texts.entry(f).or_default();
                    if c == '\u{8}' { t.pop(); } else if !c.is_control() { t.push(c); } else { continue }
                    emu::deliver(&mut uc, ui::Event::Type(f, t.clone()));
                    dirty = true;
                }
            }
        }
        let journal = &uc.get_data().log;
        for ligne in journal.iter().skip(lignes_lues).filter(|l| ligne_a_signaler(l)) { eprintln!("[ipart] {ligne}"); }
        lignes_lues = journal.len();
        if emu::pump_net(&mut uc) { dirty = true; }
        uc.get_data_mut().net_out.clear();
        let el = last_tick.elapsed().as_millis() as u64;
        if el >= 16 {
            last_tick = std::time::Instant::now();
            if !uc.get_data().timers.is_empty() || uc.get_data().a_animations_actives() {
                emu::deliver(&mut uc, ui::Event::Tick(el));
                dirty = true;
            }
        }
        drv.present(&buf);
        frames += 1;
        if let Some(p) = &shot { if frames == 3 { let mut cvb = Vec::new(); for v in &buf { cvb.extend_from_slice(&[(v >> 16) as u8, (v >> 8) as u8, *v as u8]); } std::fs::write(p, cvb).ok(); exit(0) } }
    }
}
