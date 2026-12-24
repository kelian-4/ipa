use crate::kernel::{arg, done, fail};
use crate::native::{read_cstr, Nu};
use std::collections::HashMap;
use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::os::unix::fs::{DirEntryExt, FileExt, MetadataExt};
use std::path::{Path, PathBuf};

const AT_FDCWD: i64 = -2;
const PREMIER_FD: u64 = 20;

struct Ouvert {
    fichier: Option<File>,
    chemin: PathBuf,
    guest: String,
    pos: u64,
    entrees: Option<Vec<(String, u8, u64)>>,
    curseur: usize,
    ajout: bool,
}

pub struct Vfs {
    montages: Vec<(String, PathBuf, bool)>,
    ouverts: HashMap<u64, Ouvert>,
    prochain: u64,
    ancetres: PathBuf,
    virtuels: std::collections::HashSet<String>,
    vide: PathBuf,
}

pub fn normaliser(chemin: &str) -> String {
    let mut parts: Vec<&str> = vec![];
    for p in chemin.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            x => parts.push(x),
        }
    }
    format!("/{}", parts.join("/"))
}

fn errno(e: &io::Error) -> u64 {
    match e.raw_os_error() {
        Some(11) => 35,
        Some(39) => 66,
        Some(36) => 63,
        Some(40) => 62,
        Some(95) => 45,
        Some(x) if (1..=34).contains(&x) => x as u64,
        Some(_) | None => match e.kind() {
            io::ErrorKind::NotFound => 2,
            io::ErrorKind::PermissionDenied => 13,
            io::ErrorKind::AlreadyExists => 17,
            _ => 5,
        },
    }
}

impl Vfs {
    pub fn new(app: Option<&Path>) -> Vfs {
        let mut montages = vec![];
        if let Some(dossier) = app.and_then(|e| e.parent()) {
            if let Some(nom) = dossier.file_name().and_then(|n| n.to_str()) {
                montages.push((format!("/Applications/{nom}"), dossier.to_path_buf(), false));
            }
        }
        let donnees = PathBuf::from(std::env::var("IPART_VFS_DATA").unwrap_or_else(|_| "/tmp/ipart-donnees".into()));
        for (guest, hote) in [("/private/var", "private/var"), ("/var", "private/var"), ("/private/tmp", "private/tmp"), ("/tmp", "private/tmp")] {
            montages.push((guest.to_string(), donnees.join(hote), true));
        }
        for sous in ["mobile/Library/Preferences", "mobile/Library/Caches", "mobile/Documents", "mobile/tmp", "tmp", "mobile/Containers/Data/Application/00000000-0000-4000-8000-000000000001/Library/Preferences", "mobile/Containers/Data/Application/00000000-0000-4000-8000-000000000001/Library/Caches", "mobile/Containers/Data/Application/00000000-0000-4000-8000-000000000001/Library/Application Support", "mobile/Containers/Data/Application/00000000-0000-4000-8000-000000000001/Documents", "mobile/Containers/Data/Application/00000000-0000-4000-8000-000000000001/tmp"] {
            std::fs::create_dir_all(donnees.join("private/var").join(sous)).ok();
        }
        std::fs::create_dir_all(donnees.join("private/tmp")).ok();
        let etc = donnees.join("private/etc");
        std::fs::create_dir_all(&etc).ok();
        for (nom, contenu) in [
            ("passwd", "root:*:0:0:System Administrator:/var/root:/bin/sh\nmobile:*:501:501:Mobile User:/var/mobile:/bin/sh\n_mobile:*:501:501:Mobile User:/var/mobile:/bin/sh\n"),
            ("group", "wheel:*:0:root\nmobile:*:501:\nstaff:*:20:root\n"),
        ] {
            if std::fs::read_to_string(etc.join(nom)).map_or(true, |c| c != contenu) {
                std::fs::write(etc.join(nom), contenu).ok();
            }
        }
        for guest in ["/private/etc", "/etc"] {
            montages.push((guest.to_string(), etc.clone(), false));
        }
        montages.push(("/dev".into(), PathBuf::from("/dev"), true));
        if let Ok(racine) = std::env::var("IPART_VFS_ROOT") {
            montages.push(("/".into(), PathBuf::from(racine), false));
        }
        let ancetres = donnees.join(".ancetres");
        std::fs::create_dir_all(&ancetres).ok();
        let vide = donnees.join(".vide");
        std::fs::write(&vide, b"").ok();
        Vfs { montages, ouverts: HashMap::new(), prochain: PREMIER_FD, ancetres, virtuels: Default::default(), vide }
    }

    pub fn declarer_virtuels(&mut self, chemins: impl IntoIterator<Item = String>) {
        self.virtuels.extend(chemins);
    }

    pub fn resoudre(&self, guest: &str) -> Option<(PathBuf, bool)> {
        let g = normaliser(guest);
        let mut meilleur: Option<&(String, PathBuf, bool)> = None;
        for m in &self.montages {
            let correspond = m.0 == "/" || g == m.0 || g.starts_with(&format!("{}/", m.0));
            if correspond && meilleur.is_none_or(|b| m.0.len() > b.0.len()) {
                meilleur = Some(m);
            }
        }
        if g != "/" && meilleur.is_none_or(|m| m.0 == "/") && self.montages.iter().any(|m| m.0.starts_with(&format!("{g}/"))) {
            let dossier = self.ancetres.join(g.trim_start_matches('/'));
            std::fs::create_dir_all(&dossier).ok();
            return Some((dossier, false));
        }
        if self.virtuels.contains(&g) && !meilleur.is_some_and(|m| m.1.join(g.get(m.0.len()..).unwrap_or("").trim_start_matches('/')).exists()) {
            return Some((self.vide.clone(), false));
        }
        let m = meilleur?;
        let reste = if m.0 == "/" { &g[1..] } else { g.get(m.0.len()..).unwrap_or("").trim_start_matches('/') };
        Some((if reste.is_empty() { m.1.clone() } else { m.1.join(reste) }, m.2))
    }

    fn absolu(&self, dirfd: i64, chemin: &str) -> String {
        if chemin.starts_with('/') {
            return chemin.to_string();
        }
        match self.ouverts.get(&(dirfd as u64)) {
            Some(o) if dirfd != AT_FDCWD => format!("{}/{}", o.guest, chemin),
            _ => format!("/{chemin}"),
        }
    }
}

fn texte(uc: &mut Nu<'_>, p: u64) -> String {
    String::from_utf8_lossy(&read_cstr(uc, p)).to_string()
}

fn remplir_stat(m: &Metadata) -> [u8; 144] {
    let mut b = [0u8; 144];
    b[0..4].copy_from_slice(&(m.dev() as i32).to_le_bytes());
    b[4..6].copy_from_slice(&(m.mode() as u16).to_le_bytes());
    b[6..8].copy_from_slice(&(m.nlink() as u16).to_le_bytes());
    b[8..16].copy_from_slice(&m.ino().to_le_bytes());
    b[16..20].copy_from_slice(&501u32.to_le_bytes());
    b[20..24].copy_from_slice(&20u32.to_le_bytes());
    for (off, s, ns) in [(32, m.atime(), m.atime_nsec()), (48, m.mtime(), m.mtime_nsec()), (64, m.ctime(), m.ctime_nsec()), (80, m.ctime(), m.ctime_nsec())] {
        b[off..off + 8].copy_from_slice(&s.to_le_bytes());
        b[off + 8..off + 16].copy_from_slice(&ns.to_le_bytes());
    }
    b[96..104].copy_from_slice(&(m.size() as i64).to_le_bytes());
    b[104..112].copy_from_slice(&(m.blocks() as i64).to_le_bytes());
    b[112..116].copy_from_slice(&4096i32.to_le_bytes());
    b
}

pub fn remplir_statfs(monte_sur: &str) -> Vec<u8> {
    let mut b = vec![0u8; 2168];
    b[0..4].copy_from_slice(&4096u32.to_le_bytes());
    b[4..8].copy_from_slice(&1_048_576i32.to_le_bytes());
    for (off, v) in [(8usize, 30_000_000u64), (16, 20_000_000), (24, 20_000_000), (32, 10_000_000), (40, 9_000_000)] {
        b[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }
    b[60..64].copy_from_slice(&24u32.to_le_bytes());
    b[72..76].copy_from_slice(b"apfs");
    let n = monte_sur.len().min(1023);
    b[88..88 + n].copy_from_slice(&monte_sur.as_bytes()[..n]);
    b[1112..1112 + 13].copy_from_slice(b"/dev/disk1s1\0");
    b
}

fn systeme_de_fichiers(uc: &mut Nu<'_>, par_fd: bool) -> bool {
    let tampon = arg(uc, 1);
    let guest = if par_fd {
        let fd = arg(uc, 0);
        match uc.get_data().vfs.ouverts.get(&fd) {
            Some(o) => o.guest.clone(),
            None => return false,
        }
    } else {
        let c = texte(uc, arg(uc, 0));
        uc.get_data().vfs.absolu(AT_FDCWD, &c)
    };
    match uc.get_data().vfs.resoudre(&guest) {
        Some((hote, _)) if hote.exists() => {
            let monte = if guest.starts_with("/private/var") || guest.starts_with("/var") { "/private/var" } else { "/" };
            uc.mem_write(tampon, &remplir_statfs(monte)).ok();
            done(uc, 0);
        }
        _ => fail(uc, 2),
    }
    true
}

fn journal(uc: &Nu<'_>, op: &str, guest: &str, resultat: &str) {
    if uc.get_data().log {
        eprintln!("[vfs] {op} {guest} -> {resultat}");
    }
}

fn ouvrir(uc: &mut Nu<'_>, dirfd: i64, decal: usize) -> bool {
    let (p, flags) = (arg(uc, decal), arg(uc, decal + 1));
    ouvrir_chemin(uc, dirfd, p, flags)
}

fn creer_dossier(uc: &mut Nu<'_>, dirfd: i64, chemin_ptr: u64) -> bool {
    let chemin = texte(uc, chemin_ptr);
    let guest = uc.get_data().vfs.absolu(dirfd, &chemin);
    let Some((hote, inscriptible)) = uc.get_data().vfs.resoudre(&guest) else {
        journal(uc, "mkdir", &guest, "absent");
        fail(uc, 2);
        return true;
    };
    if !inscriptible {
        journal(uc, "mkdir", &guest, "lecture seule");
        fail(uc, 30);
        return true;
    }
    match std::fs::create_dir(&hote) {
        Ok(()) => done(uc, 0),
        Err(e) => fail(uc, e.raw_os_error().unwrap_or(5) as u64),
    }
    true
}

fn ouvrir_chemin(uc: &mut Nu<'_>, dirfd: i64, chemin_ptr: u64, flags: u64) -> bool {
    let chemin = texte(uc, chemin_ptr);
    let guest = uc.get_data().vfs.absolu(dirfd, &chemin);
    let Some((hote, inscriptible)) = uc.get_data().vfs.resoudre(&guest) else {
        journal(uc, "open", &guest, "absent");
        fail(uc, 2);
        return true;
    };
    let acces = flags & 3;
    let veut_ecrire = acces != 0 || flags & 0x600 != 0;
    if veut_ecrire && !inscriptible {
        journal(uc, "open", &guest, "lecture seule");
        fail(uc, 30);
        return true;
    }
    let est_dossier = hote.is_dir();
    if flags & 0x10_0000 != 0 && !est_dossier {
        fail(uc, 20);
        return true;
    }
    let fichier = if est_dossier {
        if veut_ecrire {
            fail(uc, 21);
            return true;
        }
        None
    } else {
        let mut o = OpenOptions::new();
        o.read(acces != 1).write(acces != 0);
        if acces == 0 && flags & 0x200 != 0 && !hote.exists() {
            let mut c = OpenOptions::new();
            c.write(true).create_new(true).open(&hote).ok();
        }
        if acces != 0 {
            if flags & 0x200 != 0 {
                if flags & 0x800 != 0 {
                    o.create_new(true);
                } else {
                    o.create(true);
                }
            }
            if flags & 0x400 != 0 {
                o.truncate(true);
            }
        }
        match o.open(&hote) {
            Ok(f) => Some(f),
            Err(e) => {
                journal(uc, "open", &guest, &format!("erreur {e}"));
                fail(uc, errno(&e));
                return true;
            }
        }
    };
    let vfs = &mut uc.get_data_mut().vfs;
    let fd = vfs.prochain;
    vfs.prochain += 1;
    vfs.ouverts.insert(fd, Ouvert { fichier, chemin: hote, guest: guest.clone(), pos: 0, entrees: None, curseur: 0, ajout: flags & 8 != 0 });
    journal(uc, "open", &guest, &format!("fd {fd}"));
    done(uc, fd);
    true
}

fn fermer(uc: &mut Nu<'_>) -> bool {
    let fd = arg(uc, 0);
    if uc.get_data_mut().vfs.ouverts.remove(&fd).is_some() {
        done(uc, 0);
        return true;
    }
    false
}

fn lire(uc: &mut Nu<'_>, positionnel: bool) -> bool {
    let (fd, buf, n) = (arg(uc, 0), arg(uc, 1), arg(uc, 2) as usize);
    let decalage = arg(uc, 3);
    let resultat = {
        let Some(o) = uc.get_data_mut().vfs.ouverts.get_mut(&fd) else { return false };
        let Some(f) = &o.fichier else {
            fail(uc, 21);
            return true;
        };
        let mut b = vec![0u8; n.min(1 << 24)];
        let pos = if positionnel { decalage } else { o.pos };
        let r = f.read_at(&mut b, pos);
        if let Ok(k) = r {
            if !positionnel {
                o.pos += k as u64;
            }
            b.truncate(k);
        }
        r.map(|_| b)
    };
    match resultat {
        Ok(b) => {
            uc.mem_write(buf, &b).ok();
            done(uc, b.len() as u64);
        }
        Err(e) => fail(uc, errno(&e)),
    }
    true
}

fn ecrire(uc: &mut Nu<'_>, positionnel: bool, garde: usize) -> bool {
    let (fd, buf, n) = (arg(uc, 0), arg(uc, 1 + garde), arg(uc, 2 + garde) as usize);
    let decalage = arg(uc, 3 + garde);
    if !uc.get_data().vfs.ouverts.contains_key(&fd) {
        return false;
    }
    let mut b = vec![0u8; n];
    uc.mem_read(buf, &mut b).ok();
    let resultat = {
        let o = uc.get_data_mut().vfs.ouverts.get_mut(&fd).unwrap();
        let Some(f) = &o.fichier else {
            fail(uc, 21);
            return true;
        };
        let pos = if positionnel {
            decalage
        } else if o.ajout {
            f.metadata().map(|m| m.len()).unwrap_or(0)
        } else {
            o.pos
        };
        let r = f.write_all_at(&b, pos);
        if r.is_ok() && !positionnel {
            o.pos = pos + n as u64;
        }
        r
    };
    match resultat {
        Ok(()) => done(uc, n as u64),
        Err(e) => fail(uc, errno(&e)),
    }
    true
}

fn tronquer(uc: &mut Nu<'_>) -> bool {
    let (fd, taille) = (arg(uc, 0), arg(uc, 1));
    let Some(o) = uc.get_data().vfs.ouverts.get(&fd) else { return false };
    let r = match &o.fichier {
        Some(f) => f.set_len(taille),
        None => Err(io::Error::from_raw_os_error(21)),
    };
    match r {
        Ok(()) => done(uc, 0),
        Err(e) => fail(uc, errno(&e)),
    }
    true
}

fn positionner(uc: &mut Nu<'_>) -> bool {
    let (fd, decal, depuis) = (arg(uc, 0), arg(uc, 1) as i64, arg(uc, 2));
    let r = {
        let Some(o) = uc.get_data_mut().vfs.ouverts.get_mut(&fd) else { return false };
        let base = match depuis {
            0 => 0i64,
            1 => o.pos as i64,
            _ => o.fichier.as_ref().and_then(|f| f.metadata().ok()).map(|m| m.len() as i64).unwrap_or(0),
        };
        let nouveau = base + decal;
        if nouveau < 0 {
            None
        } else {
            o.pos = nouveau as u64;
            Some(nouveau as u64)
        }
    };
    match r {
        Some(p) => done(uc, p),
        None => fail(uc, 22),
    }
    true
}

fn statistique(uc: &mut Nu<'_>, guest: String, tampon: u64, lien: bool) -> bool {
    let Some((hote, _)) = uc.get_data().vfs.resoudre(&guest) else {
        journal(uc, "stat", &guest, "absent");
        fail(uc, 2);
        return true;
    };
    let m = if lien { std::fs::symlink_metadata(&hote) } else { std::fs::metadata(&hote) };
    match m {
        Ok(m) => {
            uc.mem_write(tampon, &remplir_stat(&m)).ok();
            done(uc, 0);
        }
        Err(e) => {
            journal(uc, "stat", &guest, &format!("erreur {e}"));
            fail(uc, errno(&e));
        }
    }
    true
}

fn statistique_fd(uc: &mut Nu<'_>) -> bool {
    let (fd, tampon) = (arg(uc, 0), arg(uc, 1));
    let Some(chemin) = uc.get_data().vfs.ouverts.get(&fd).map(|o| o.chemin.clone()) else { return false };
    match std::fs::metadata(&chemin) {
        Ok(m) => {
            uc.mem_write(tampon, &remplir_stat(&m)).ok();
            done(uc, 0);
        }
        Err(e) => fail(uc, errno(&e)),
    }
    true
}

fn acces(uc: &mut Nu<'_>, guest: String, mode: u64) -> bool {
    match uc.get_data().vfs.resoudre(&guest) {
        Some((hote, inscriptible)) if hote.exists() => {
            if mode & 2 != 0 && !inscriptible {
                fail(uc, 13);
            } else {
                done(uc, 0);
            }
        }
        _ => {
            journal(uc, "access", &guest, "absent");
            fail(uc, 2);
        }
    }
    true
}

fn entrees_dossier(uc: &mut Nu<'_>) -> bool {
    let (fd, buf, taille, base) = (arg(uc, 0), arg(uc, 1), arg(uc, 2) as usize, arg(uc, 3));
    let sortie = {
        let Some(o) = uc.get_data_mut().vfs.ouverts.get_mut(&fd) else { return false };
        if o.entrees.is_none() {
            let ino = std::fs::metadata(&o.chemin).map(|m| m.ino()).unwrap_or(1);
            let mut v = vec![(".".to_string(), 4u8, ino), ("..".to_string(), 4u8, ino)];
            if let Ok(rd) = std::fs::read_dir(&o.chemin) {
                for e in rd.flatten() {
                    let type_ = e.file_type().map(|t| if t.is_dir() { 4 } else if t.is_symlink() { 10 } else { 8 }).unwrap_or(8);
                    v.push((e.file_name().to_string_lossy().to_string(), type_, e.ino()));
                }
            }
            o.entrees = Some(v);
        }
        let liste = o.entrees.as_ref().unwrap();
        let mut sortie: Vec<u8> = vec![];
        while o.curseur < liste.len() {
            let (nom, type_, ino) = &liste[o.curseur];
            let reclen = (21 + nom.len() + 1 + 7) & !7;
            if sortie.len() + reclen > taille {
                break;
            }
            let mut rec = vec![0u8; reclen];
            rec[0..8].copy_from_slice(&ino.to_le_bytes());
            rec[8..16].copy_from_slice(&((o.curseur + 1) as u64).to_le_bytes());
            rec[16..18].copy_from_slice(&(reclen as u16).to_le_bytes());
            rec[18..20].copy_from_slice(&(nom.len() as u16).to_le_bytes());
            rec[20] = *type_;
            rec[21..21 + nom.len()].copy_from_slice(nom.as_bytes());
            sortie.extend_from_slice(&rec);
            o.curseur += 1;
        }
        sortie
    };
    uc.mem_write(buf, &sortie).ok();
    if base != 0 {
        uc.mem_write(base, &0u64.to_le_bytes()).ok();
    }
    done(uc, sortie.len() as u64);
    true
}

const F_GETLK: u64 = 7;
const F_GETPATH: u64 = 50;
const F_GETLKPID: u64 = 66;
const F_OFD_GETLK: u64 = 92;
const FLOCK_TYPE: u64 = 20;
const F_UNLCK: u16 = 2;

fn controle(uc: &mut Nu<'_>) -> bool {
    let (fd, cmd, a) = (arg(uc, 0), arg(uc, 1), arg(uc, 2));
    let Some(guest) = uc.get_data().vfs.ouverts.get(&fd).map(|o| o.guest.clone()) else { return false };
    if cmd == F_GETPATH {
        let mut b = guest.into_bytes();
        b.push(0);
        uc.mem_write(a, &b).ok();
    }
    if matches!(cmd, F_GETLK | F_OFD_GETLK | F_GETLKPID) {
        uc.mem_write(a + FLOCK_TYPE, &F_UNLCK.to_le_bytes()).ok();
    }
    done(uc, 0);
    true
}

fn projeter(uc: &mut Nu<'_>) -> bool {
    let (adresse, longueur, drapeaux, fd, decalage) = (arg(uc, 0), arg(uc, 1), arg(uc, 3), arg(uc, 4), arg(uc, 5));
    if drapeaux & 0x1000 != 0 {
        return false;
    }
    let Some(o) = uc.get_data().vfs.ouverts.get(&fd) else { return false };
    let Some(f) = &o.fichier else { return false };
    let mut b = vec![0u8; longueur as usize];
    let k = f.read_at(&mut b, decalage).unwrap_or(0);
    b.truncate(k);
    match crate::kernel::alloc_pages(uc, longueur, if drapeaux & 0x10 != 0 { adresse } else { 0 }) {
        Some(a) => {
            uc.mem_write(a, &b).ok();
            done(uc, a);
        }
        None => fail(uc, 12),
    }
    true
}

fn lien(uc: &mut Nu<'_>, guest: String, buf: u64, taille: u64) -> bool {
    let Some((hote, _)) = uc.get_data().vfs.resoudre(&guest) else {
        fail(uc, 2);
        return true;
    };
    match std::fs::read_link(&hote) {
        Ok(c) => {
            let b = c.to_string_lossy().as_bytes().to_vec();
            let n = b.len().min(taille as usize);
            uc.mem_write(buf, &b[..n]).ok();
            done(uc, n as u64);
        }
        Err(_) if hote.exists() => fail(uc, 22),
        Err(_) => fail(uc, 2),
    }
    true
}

fn modifier(uc: &mut Nu<'_>, n: u64) -> bool {
    let guest = {
        let c = texte(uc, arg(uc, 0));
        uc.get_data().vfs.absolu(AT_FDCWD, &c)
    };
    let Some((hote, inscriptible)) = uc.get_data().vfs.resoudre(&guest) else {
        fail(uc, 2);
        return true;
    };
    if !inscriptible {
        journal(uc, "ecriture", &guest, "lecture seule");
        fail(uc, 30);
        return true;
    }
    let r = match n {
        136 => std::fs::create_dir(&hote),
        137 => std::fs::remove_dir(&hote),
        10 => std::fs::remove_file(&hote),
        _ => {
            let vers = {
                let c = texte(uc, arg(uc, 1));
                uc.get_data().vfs.absolu(AT_FDCWD, &c)
            };
            match uc.get_data().vfs.resoudre(&vers) {
                Some((h, true)) => std::fs::rename(&hote, h),
                _ => Err(io::Error::from_raw_os_error(30)),
            }
        }
    };
    match r {
        Ok(()) => done(uc, 0),
        Err(e) => fail(uc, errno(&e)),
    }
    true
}

pub fn appel(uc: &mut Nu<'_>, n: u64) -> bool {
    match n {
        5 | 398 => ouvrir(uc, AT_FDCWD, 0),
        463 | 464 => {
            let d = arg(uc, 0) as i32 as i64;
            ouvrir(uc, d, 1)
        }
        475 => {
            let (d, p) = (arg(uc, 0) as i32 as i64, arg(uc, 1));
            creer_dossier(uc, d, p)
        }
        124 => {
            let fd = arg(uc, 0);
            if !uc.get_data().vfs.ouverts.contains_key(&fd) {
                return false;
            }
            done(uc, 0);
            true
        }
        216 => {
            let (p, f) = (arg(uc, 0), arg(uc, 1));
            ouvrir_chemin(uc, AT_FDCWD, p, f)
        }
        6 | 399 | 442 => fermer(uc),
        441 => {
            let (p, f) = (arg(uc, 0), arg(uc, 3));
            ouvrir_chemin(uc, AT_FDCWD, p, f)
        }
        3 | 396 => lire(uc, false),
        153 | 414 => lire(uc, true),
        4 | 397 => ecrire(uc, false, 0),
        154 | 415 => ecrire(uc, true, 0),
        485 => ecrire(uc, false, 1),
        486 => ecrire(uc, true, 1),
        139 | 95 | 187 => {
            let fd = arg(uc, 0);
            if !uc.get_data().vfs.ouverts.contains_key(&fd) {
                return false;
            }
            done(uc, 0);
            true
        }
        201 => tronquer(uc),
        199 => positionner(uc),
        338 | 340 => {
            let c = texte(uc, arg(uc, 0));
            let g = uc.get_data().vfs.absolu(AT_FDCWD, &c);
            let t = arg(uc, 1);
            statistique(uc, g, t, n == 340)
        }
        470 => {
            let c = texte(uc, arg(uc, 1));
            let g = uc.get_data().vfs.absolu(arg(uc, 0) as i32 as i64, &c);
            let (t, lien) = (arg(uc, 2), arg(uc, 3) & 0x20 != 0);
            statistique(uc, g, t, lien)
        }
        339 => statistique_fd(uc),
        345 => systeme_de_fichiers(uc, false),
        346 => systeme_de_fichiers(uc, true),
        33 => {
            let c = texte(uc, arg(uc, 0));
            let g = uc.get_data().vfs.absolu(AT_FDCWD, &c);
            let m = arg(uc, 1);
            acces(uc, g, m)
        }
        466 => {
            let c = texte(uc, arg(uc, 1));
            let g = uc.get_data().vfs.absolu(arg(uc, 0) as i32 as i64, &c);
            let m = arg(uc, 2);
            acces(uc, g, m)
        }
        344 => entrees_dossier(uc),
        92 | 406 => controle(uc),
        197 => projeter(uc),
        58 => {
            let c = texte(uc, arg(uc, 0));
            let g = uc.get_data().vfs.absolu(AT_FDCWD, &c);
            let (b, t) = (arg(uc, 1), arg(uc, 2));
            lien(uc, g, b, t)
        }
        136 | 137 | 10 | 128 => modifier(uc, n),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vfs() -> Vfs {
        Vfs {
            montages: vec![
                ("/Applications/Test.app".into(), PathBuf::from("/h/app"), false),
                ("/var".into(), PathBuf::from("/h/donnees/var"), true),
                ("/".into(), PathBuf::from("/h/racine"), false),
            ],
            ouverts: HashMap::new(),
            prochain: PREMIER_FD,
            ancetres: PathBuf::from("/tmp/ipart-test-ancetres"),
            virtuels: Default::default(),
            vide: PathBuf::from("/tmp/ipart-test-vide"),
        }
    }

    #[test]
    fn normalise_les_points_et_les_doubles_barres() {
        assert_eq!(normaliser("/a//b/./c/../d"), "/a/b/d");
        assert_eq!(normaliser("/../.."), "/");
        assert_eq!(normaliser("relatif/x"), "/relatif/x");
    }

    #[test]
    fn choisit_le_montage_le_plus_precis() {
        let v = vfs();
        assert_eq!(v.resoudre("/Applications/Test.app/Info.plist"), Some((PathBuf::from("/h/app/Info.plist"), false)));
        assert_eq!(v.resoudre("/var/mobile/x"), Some((PathBuf::from("/h/donnees/var/mobile/x"), true)));
        assert_eq!(v.resoudre("/System/Library/x"), Some((PathBuf::from("/h/racine/System/Library/x"), false)));
        assert_eq!(v.resoudre("/Applications/Test.app"), Some((PathBuf::from("/h/app"), false)));
    }

    #[test]
    fn un_prefixe_partiel_ne_correspond_pas() {
        let v = vfs();
        assert_eq!(v.resoudre("/variable/x"), Some((PathBuf::from("/h/racine/variable/x"), false)));
    }

    #[test]
    fn les_chemins_relatifs_partent_de_la_racine() {
        let v = vfs();
        assert_eq!(v.absolu(AT_FDCWD, "var/x"), "/var/x");
        assert_eq!(v.absolu(AT_FDCWD, "/var/x"), "/var/x");
    }

    #[test]
    fn convertit_les_codes_d_erreur_linux_en_codes_darwin() {
        assert_eq!(errno(&io::Error::from_raw_os_error(11)), 35);
        assert_eq!(errno(&io::Error::from_raw_os_error(39)), 66);
        assert_eq!(errno(&io::Error::from_raw_os_error(2)), 2);
    }

    #[test]
    fn la_structure_stat_a_la_taille_de_darwin() {
        let m = std::fs::metadata("/").unwrap();
        let b = remplir_stat(&m);
        assert_eq!(b.len(), 144);
        assert_eq!(u16::from_le_bytes([b[4], b[5]]) & 0o170000, 0o040000);
    }

    #[test]
    fn etc_passwd_et_group_fournis() {
        let v = Vfs::new(None);
        for (guest, attendu) in [("/etc/passwd", "mobile:*:501:501"), ("/private/etc/group", "mobile:*:501:")] {
            let (hote, _) = v.resoudre(guest).unwrap();
            assert!(std::fs::read_to_string(hote).unwrap().contains(attendu));
        }
    }

    #[test]
    fn les_ancetres_des_montages_existent() {
        let v = Vfs::new(None);
        for guest in ["/private", "/private/var/mobile"] {
            let (hote, _) = v.resoudre(guest).unwrap();
            assert!(hote.is_dir(), "{guest}");
        }
    }

    #[test]
    fn statfs_a_la_taille_de_darwin() {
        let b = remplir_statfs("/private/var");
        assert_eq!(b.len(), 2168);
        assert_eq!(&b[72..76], b"apfs");
        assert_eq!(&b[88..100], b"/private/var");
    }

    #[test]
    fn un_binaire_du_cache_existe_sans_fichier() {
        let mut v = vfs();
        v.declarer_virtuels(["/System/Library/PrivateFrameworks/Notes.framework/Notes".to_string()]);
        let (hote, _) = v.resoudre("/System/Library/PrivateFrameworks/Notes.framework/Notes").unwrap();
        assert_eq!(hote, PathBuf::from("/tmp/ipart-test-vide"));
        let (autre, _) = v.resoudre("/System/Library/PrivateFrameworks/Autre.framework/Autre").unwrap();
        assert_eq!(autre, PathBuf::from("/h/racine/System/Library/PrivateFrameworks/Autre.framework/Autre"));
    }
}
