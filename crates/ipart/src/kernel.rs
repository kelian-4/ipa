use crate::native::{Nu, HEAP_BASE, PAGE};
use unicorn_engine::unicorn_const::Prot;
use unicorn_engine::RegisterARM64 as R;

pub const PID_DE_L_APP: u64 = 100;

pub const MMAP_BASE: u64 = 0x9_0000_0000;
const ENOSYS: u64 = 78;
const PORT_TASK: u64 = 0x103;
const PORT_THREAD: u64 = 0x203;
const PORT_HOST: u64 = 0x303;

fn base_de_temps() -> [u8; 8] {
    let mut base = [0u8; 8];
    base[..4].copy_from_slice(&125u32.to_le_bytes());
    base[4..].copy_from_slice(&3u32.to_le_bytes());
    base
}

pub fn arg(uc: &Nu<'_>, i: usize) -> u64 {
    let regs = [R::X0, R::X1, R::X2, R::X3, R::X4, R::X5, R::X6, R::X7];
    uc.reg_read(regs[i]).unwrap_or(0)
}

pub fn done(uc: &mut Nu<'_>, v: u64) {
    uc.reg_write(R::X0, v).ok();
    let nzcv = uc.reg_read(R::NZCV).unwrap_or(0) & !(1 << 29);
    uc.reg_write(R::NZCV, nzcv).ok();
}

pub fn fail(uc: &mut Nu<'_>, errno: u64) {
    if uc.get_data().log { eprintln!("[échec] errno={errno} x16={:#x} pc={:#x}", uc.reg_read(R::X16).unwrap_or(0), uc.reg_read(R::PC).unwrap_or(0)); }
    uc.reg_write(R::X0, errno).ok();
    let nzcv = uc.reg_read(R::NZCV).unwrap_or(0) | (1 << 29);
    uc.reg_write(R::NZCV, nzcv).ok();
}

const PARALLELISME_MAXIMAL: u64 = 0x800;

pub fn alloc_pages(uc: &mut Nu<'_>, size: u64, hint: u64) -> Option<u64> {
    alloc_pages_alignes(uc, size, hint, 0, true)
}

fn plage_occupee(uc: &Nu<'_>, debut: u64, taille: u64) -> bool {
    uc.mem_regions().is_ok_and(|rs| rs.iter().any(|r| r.begin < debut + taille && r.end >= debut))
}

const ECRASEMENT: u64 = 0x4000;

fn remplacer_dans_le_cache(uc: &mut Nu<'_>, debut: u64, taille: u64) -> Option<u64> {
    let taille = taille.next_multiple_of(PAGE);
    for page in (debut..debut + taille).step_by(PAGE as usize) {
        uc.get_data().cache.mapping_at(page)?;
        if uc.mem_read(page, &mut [0u8]).is_err() && !crate::native::page_in(uc, page) {
            return None;
        }
    }
    uc.mem_protect(debut, taille, Prot::READ | Prot::WRITE).ok()?;
    uc.mem_write(debut, &vec![0u8; taille as usize]).ok()?;
    Some(debut)
}

pub fn placer_pages(uc: &mut Nu<'_>, size: u64, hint: u64, masque: u64, drapeaux: u64) -> Option<u64> {
    let ecraser = drapeaux & ECRASEMENT != 0;
    let debut = hint & !(PAGE - 1);
    if ecraser && debut != 0 && uc.get_data().cache.mapping_at(debut).is_some() {
        return remplacer_dans_le_cache(uc, debut, size);
    }
    alloc_pages_alignes(uc, size, hint, masque, ecraser)
}

pub fn alloc_pages_alignes(uc: &mut Nu<'_>, size: u64, hint: u64, masque: u64, ecraser: bool) -> Option<u64> {
    let size = size.next_multiple_of(PAGE);
    let hint = hint & !(PAGE - 1);
    if hint != 0 && uc.get_data().log { eprintln!("[alloc_pages] fixe {hint:#x} taille {size:#x}"); }
    if hint != 0 && uc.get_data().cache.mapping_at(hint).is_some() { return None; }
    if hint != 0 && !ecraser && plage_occupee(uc, hint, size) { return None; }
    if hint != 0 { uc.mem_unmap(hint, size).ok(); }
    let at = if hint != 0 && crate::native::map_backed(uc, hint, size, Prot::READ | Prot::WRITE).is_ok() {
        hint
    } else {
        let h = uc.get_data_mut();
        let a = (h.mmap_next + masque) & !masque;
        h.mmap_next = a + size + PAGE;
        crate::native::map_backed(uc, a, size, Prot::READ | Prot::WRITE).ok()?;
        a
    };
    Some(at)
}

const TAILLE_DE_PAGE: u32 = 0x4000;

fn chaine_c(texte: &str) -> Vec<u8> {
    let mut octets = texte.as_bytes().to_vec();
    octets.push(0);
    octets
}

fn valeur_materielle(choix: i32) -> Option<Vec<u8>> {
    match choix {
        1 => Some(chaine_c(crate::profil::actif().identifiant)),
        3 | 25 => Some(crate::profil::actif().processeurs.to_le_bytes().to_vec()),
        6 | 7 | 29 => Some(TAILLE_DE_PAGE.to_le_bytes().to_vec()),
        24 => Some(crate::profil::actif().memoire.to_le_bytes().to_vec()),
        _ => None,
    }
}

#[cfg(test)]
mod tests_materiel {
    use super::valeur_materielle;

    #[test]
    fn sysctl_donne_la_taille_de_page_et_la_memoire_en_octets() {
        assert_eq!(valeur_materielle(7), Some(0x4000u32.to_le_bytes().to_vec()));
        assert_eq!(valeur_materielle(24), Some(crate::profil::actif().memoire.to_le_bytes().to_vec()));
        assert_eq!(valeur_materielle(99), None);
    }
}

pub fn svc(uc: &mut Nu<'_>) {
    let pc = uc.reg_read(R::PC).unwrap_or(0);
    let word = |uc: &Nu<'_>, a: u64| { let mut w = [0u8; 4]; uc.mem_read(a, &mut w).ok(); u32::from_le_bytes(w) };
    for (at, back) in [(pc, 0u64), (pc.wrapping_sub(4), 4)] {
        let insn = word(uc, at);
        if insn & 0xffe0_001f == 0xd400_0001 && (insn >> 5) & 0xffff >= 0x7000 {
            let imm = (insn >> 5) & 0xffff;
            let f = uc.get_data().handlers.get((imm - 0x7000) as usize).map(|h| h.1);
            if let Some(f) = f {
                let _ = back;
                uc.get_data_mut().cur_hook = (imm - 0x7000) as usize;
                let to = f(uc).unwrap_or_else(|| uc.reg_read(R::LR).unwrap_or(0));
                uc.reg_write(R::PC, to).ok();
                return;
            }
        }
    }
    let n = uc.reg_read(R::X16).unwrap_or(0) as u32 as i32 as i64;
    let pc = uc.reg_read(R::PC).unwrap_or(0);
    let log = uc.get_data().log;
    if n < 0 {
        match n {
            -10 => {
                let (target, addr_p, size, flags) = (arg(uc, 0), arg(uc, 1), arg(uc, 2), arg(uc, 3));
                let _ = target;
                let mut b = [0u8; 8];
                uc.mem_read(addr_p, &mut b).ok();
                let hint = if flags & 1 == 0 { u64::from_le_bytes(b) } else { 0 };
                if log { eprintln!("[vm_allocate] addr_in={:#x} size={size:#x} flags={flags:#x}", u64::from_le_bytes(b)); }
                match placer_pages(uc, size, hint, 0, flags) {
                    Some(a) => { uc.mem_write(addr_p, &a.to_le_bytes()).ok(); done(uc, 0) }
                    None => done(uc, 3),
                }
            }
            -15 => {
                let (addr_p, size, flags) = (arg(uc, 1), arg(uc, 2), arg(uc, 4));
                let mut b = [0u8; 8];
                uc.mem_read(addr_p, &mut b).ok();
                let hint = if flags & 1 == 0 { u64::from_le_bytes(b) } else { 0 };
                if log { crate::native::print_stack(uc); }
                if log { eprintln!("[vm_map] regs={:x?} lr={:#x}", (0..6).map(|i| arg(uc, i)).collect::<Vec<_>>(), uc.reg_read(R::LR).unwrap_or(0)); }
                if log { eprintln!("[vm_map] addr_in={:#x} size={size:#x} mask={:#x} flags={flags:#x} prot={:#x}", u64::from_le_bytes(b), arg(uc, 3), arg(uc, 5)); }
                let masque = arg(uc, 3);
                match placer_pages(uc, size.max(1), hint, masque, flags) {
                    Some(a) => { uc.mem_write(addr_p, &a.to_le_bytes()).ok(); done(uc, 0) }
                    None => done(uc, 3),
                }
            }
            -24 => {
                let name_p = arg(uc, 3);
                let n = uc.get_data().next_port;
                uc.get_data_mut().next_port += 0x100;
                uc.get_data_mut().ports.allouer(n as u32);
                uc.mem_write(name_p, &(n as u32).to_le_bytes()).ok();
                done(uc, 0)
            }
            -16 => {
                let name_p = arg(uc, 2);
                let n = uc.get_data().next_port;
                uc.get_data_mut().next_port += 0x100;
                uc.get_data_mut().ports.allouer(n as u32);
                uc.mem_write(name_p, &(n as u32).to_le_bytes()).ok();
                done(uc, 0)
            }
            -47 => {
                if log { eprintln!("[mach_msg2] options={:#x} x2={:#x} x3={:#x} x4={:#x} x5={:#x} x6={:#x} x7={:#x}", arg(uc, 1), arg(uc, 2), arg(uc, 3), arg(uc, 4), arg(uc, 5), arg(uc, 6), arg(uc, 7)); }
                crate::native::mach_msg2(uc);
            }
            -22 => {
                let (membre, ensemble) = (arg(uc, 1) as u32, arg(uc, 2) as u32);
                uc.get_data_mut().ports.inserer(membre, ensemble);
                done(uc, 0)
            }
            -23 => {
                let (membre, ensemble) = (arg(uc, 1) as u32, arg(uc, 2) as u32);
                uc.get_data_mut().ports.extraire(membre, ensemble);
                done(uc, 0)
            }
            -25 => {
                let nom = arg(uc, 1) as u32;
                uc.get_data_mut().ports.detruire(nom);
                done(uc, 0)
            }
            -93 => {
                let (nom, echeance) = (arg(uc, 0) as u32, arg(uc, 1));
                uc.get_data_mut().ports.armer(nom, echeance);
                done(uc, 0)
            }
            -92 | -94 => {
                let nom = arg(uc, 0) as u32;
                uc.get_data_mut().ports.desarmer(nom);
                done(uc, 0)
            }
            -18 | -19 | -21 | -17 => done(uc, 0),
            -12 | -14 => done(uc, 0),
            -3 => {
                let t = uc.get_data().ticks + 1000;
                uc.get_data_mut().ticks = t;
                done(uc, t)
            }
            -26 => done(uc, 0x1003),
            -91 => {
                let n = uc.get_data().next_port;
                uc.get_data_mut().next_port += 0x100;
                uc.get_data_mut().ports.allouer(n as u32);
                done(uc, n)
            }
            -95 => {
                let (nom, echeance) = (arg(uc, 0) as u32, arg(uc, 2));
                uc.get_data_mut().ports.armer(nom, echeance);
                done(uc, 0)
            }
            -89 => {
                let p = arg(uc, 0);
                let _ = uc.mem_write(p, &base_de_temps());
                done(uc, 0)
            }
            -76 => {
                let p = arg(uc, 2);
                let _ = uc.mem_write(p, &0x30000u32.to_le_bytes());
                done(uc, 0)
            }
            -27 => done(uc, crate::native::port_du_fil_courant(uc).unwrap_or(PORT_THREAD)),
            -28 => done(uc, PORT_TASK),
            -29 => done(uc, PORT_HOST),
            -33 => crate::native::semaphore_signal(uc, false),
            -34 => crate::native::semaphore_signal(uc, true),
            -36 => crate::native::semaphore_wait(uc, false),
            -38 => crate::native::semaphore_wait(uc, true),
            -59 | -61 => crate::native::ceder_fil(uc),
            _ => {
                if log { eprintln!("[mach] trap {n} x0={:#x} x1={:#x} x2={:#x} x3={:#x} x4={:#x} x5={:#x} pc={pc:#x}", arg(uc, 0), arg(uc, 1), arg(uc, 2), arg(uc, 3), arg(uc, 4), arg(uc, 5)); }
                uc.get_data_mut().unknown.push((n, pc));
                done(uc, 0)
            }
        }
        return;
    }
    if crate::vfs::appel(uc, n as u64) {
        return;
    }
    match n {
        20 => done(uc, PID_DE_L_APP),
        24 | 25 | 43 | 47 => done(uc, 501),
        75 => {
            let (adresse, longueur, conseil) = (arg(uc, 0), arg(uc, 1), arg(uc, 2));
            if conseil == 11 && longueur <= 1 << 30 {
                uc.mem_write(adresse, &vec![0u8; longueur as usize]).ok();
            }
            done(uc, 0)
        }
        327 => done(uc, 0),
        360 => {
            let (f, a, p, pt, fl) = (arg(uc, 0), arg(uc, 1), arg(uc, 2), arg(uc, 3), arg(uc, 4));
            match crate::native::creer_fil_bsd(uc, f, a, p, pt, fl) {
                Some(res) => done(uc, res),
                None => fail(uc, 35),
            }
        }
        361 => crate::native::terminer_fil_bsd(uc),
        366 => {
            crate::native::enregistrer_demarrage_fil(uc, arg(uc, 0));
            done(uc, 0x4000_007f)
        }
        362 => done(uc, 0x3f0),
        363 | 369 | 374 => done(uc, 0),
        372 => done(uc, crate::native::identifiant_fil_courant(uc)),
        375 => {
            let (boucle, changements, nombre) = (arg(uc, 0), arg(uc, 1), arg(uc, 2));
            done(uc, 0);
            crate::native::kevent_boucle(uc, boucle, changements, nombre);
        }
        367 => done(uc, 0),
        478 if arg(uc, 0) == PARALLELISME_MAXIMAL => done(uc, u64::from(crate::profil::actif().processeurs)),
        368 => {
            let (options, nombre, priorite) = (arg(uc, 0), arg(uc, 2), arg(uc, 3));
            if options & 0x20 != 0 {
                crate::native::demander_fil(uc, nombre, priorite);
            }
            done(uc, 0)
        }
        515 | 544 if crate::native::ulock_wait(uc) => {}
        516 if crate::native::ulock_wake(uc) => {}
        301 => crate::native::psynch_mutexwait(uc),
        302 => crate::native::psynch_mutexdrop(uc),
        303 => crate::native::psynch_cvwake(uc, true),
        304 => crate::native::psynch_cvwake(uc, false),
        305 => crate::native::psynch_cvwait(uc),
        500 => {
            let (addr, len) = (arg(uc, 0), arg(uc, 1));
            if len > 256 { return fail(uc, 22); }
            let mut buf = vec![0u8; len as usize];
            if std::env::var("IPART_NATIVE_DET").is_ok() {
                for (i, b) in buf.iter_mut().enumerate() { *b = (i as u8).wrapping_mul(37).wrapping_add(11); }
            } else if std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut buf)).is_err() { return fail(uc, 5); }
            match uc.mem_write(addr, &buf) { Ok(()) => done(uc, 0), Err(_) => fail(uc, 14) }
        }
        197 => {
            let (addr, len, _prot, flags) = (arg(uc, 0), arg(uc, 1), arg(uc, 2), arg(uc, 3));
            let anon = flags & 0x1000 != 0;
            if !anon { return fail(uc, 9); }
            match alloc_pages(uc, len, if flags & 0x10 != 0 { addr } else { 0 }) {
                Some(a) => done(uc, a),
                None => fail(uc, 12),
            }
        }
        202 => {
            let (name_p, namelen, oldp, oldlen_p) = (arg(uc, 0), arg(uc, 1) as usize, arg(uc, 2), arg(uc, 3));
            let mut mib = vec![0u8; namelen.min(8) * 4];
            uc.mem_read(name_p, &mut mib).ok();
            let ids: Vec<i32> = mib.chunks(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect();
            let value: Option<Vec<u8>> = match ids.as_slice() {
                [6, choix] => valeur_materielle(*choix),
                [1, 59] => Some(crate::native::STACK_TOP.to_le_bytes().to_vec()),
                [1, 24] => Some(1u32.to_le_bytes().to_vec()),
                [1, 14, 1, pid] => { let mut b = vec![0u8; 648]; b[40..44].copy_from_slice(&pid.to_le_bytes()); Some(b) }
                [1, 21] => { let mut b = vec![0u8; 16]; b[..8].copy_from_slice(&1_765_000_000u64.to_le_bytes()); Some(b) }
                [1, 2] => crate::profil::version_active().map(|v| chaine_c(&v.0)),
                [1, 65] => crate::profil::version_active().map(|v| chaine_c(&v.1)),
                _ => None,
            };
            if ids == [0, 3] {
                let mut nm = vec![0u8; (arg(uc, 5) as usize).min(64)];
                uc.mem_read(arg(uc, 4), &mut nm).ok();
                let name = String::from_utf8_lossy(&nm).into_owned();
                let mib: Option<&[i32]> = match name.as_str() {
                    "kern.boottime" => Some(&[1, 21]),
                    "kern.osrelease" => Some(&[1, 2]),
                    "kern.hostname" => Some(&[1, 10]),
                    "kern.osversion" => Some(&[1, 65]),
                    "hw.machine" => Some(&[6, 1]),
                    "hw.model" => Some(&[6, 2]),
                    "hw.ncpu" => Some(&[6, 3]),
                    "hw.pagesize" => Some(&[6, 7]),
                    "hw.memsize" => Some(&[6, 24]),
                    _ => None,
                };
                if let Some(m) = mib {
                    let bytes: Vec<u8> = m.iter().flat_map(|v| v.to_le_bytes()).collect();
                    if oldp != 0 { uc.mem_write(oldp, &bytes).ok(); }
                    if oldlen_p != 0 { uc.mem_write(oldlen_p, &(bytes.len() as u64).to_le_bytes()).ok(); }
                    return done(uc, 0);
                }
            }
            if log && ids == [0, 3] { let mut nm = vec![0u8; (arg(uc, 5) as usize).min(64)]; uc.mem_read(arg(uc, 4), &mut nm).ok(); eprintln!("[sysctl] nom {:?}", String::from_utf8_lossy(&nm)); }
            if log { eprintln!("[sysctl] {ids:?} -> {}", if value.is_some() { "ok" } else { "inconnu" }); }
            match value {
                Some(v) => {
                    if oldp != 0 { uc.mem_write(oldp, &v).ok(); }
                    if oldlen_p != 0 { uc.mem_write(oldlen_p, &(v.len() as u64).to_le_bytes()).ok(); }
                    done(uc, 0)
                }
                None => fail(uc, 2),
            }
        }
        116 => {
            let (tv, tz) = (arg(uc, 0), arg(uc, 1));
            let now = horloge_murale(uc.get_data().ticks);
            if tv != 0 {
                let mut b = [0u8; 16];
                b[..8].copy_from_slice(&now.as_secs().to_le_bytes());
                b[8..12].copy_from_slice(&now.subsec_micros().to_le_bytes());
                uc.mem_write(tv, &b).ok();
            }
            if tz != 0 { uc.mem_write(tz, &[0u8; 8]).ok(); }
            done(uc, now.as_secs());
            uc.reg_write(R::X1, now.subsec_micros() as u64).ok();
        }
        521 | 520 => {
            let (ns, code, strp) = (arg(uc, 0), arg(uc, 1), if n == 521 { arg(uc, 4) } else { arg(uc, 4) });
            let mut buf = [0u8; 256];
            uc.mem_read(strp, &mut buf).ok();
            let msg = String::from_utf8_lossy(buf.split(|b| *b == 0).next().unwrap_or(&[])).to_string();
            eprintln!("[abort] espace={ns} code={code} raison={msg:?}");
            crate::native::print_stack(uc);
            if let Some(i) = msg.find("instance 0x") {
                if let Ok(a) = u64::from_str_radix(msg[i + 11..].split(|c: char| !c.is_ascii_hexdigit()).next().unwrap_or(""), 16) {
                    crate::native::dump_instance(uc, a);
                }
            }
            uc.emu_stop().ok();
        }
        190 | 189 | 220 => fail(uc, 2),
        336 if arg(uc, 0) == 2 && matches!((arg(uc, 2), arg(uc, 5)), (13, 64..) | (17, 56..)) => {
            let (buf, flavor) = (arg(uc, 4), arg(uc, 2));
            let size = if flavor == 13 { 64usize } else { 56 };
            let mut b = vec![0u8; size];
            if flavor == 13 {
                b[..4].copy_from_slice(&(arg(uc, 1) as u32).to_le_bytes());
                b[16..20].copy_from_slice(b"nati");
            } else {
                b[16..24].copy_from_slice(&0x1234u64.to_le_bytes());
                b[0..4].copy_from_slice(&0x5a5a_5a5au32.to_le_bytes());
            }
            uc.mem_write(buf, &b).ok();
            done(uc, size as u64)
        }
        266 | 336 => fail(uc, 1),
        97 => fail(uc, 1),
        4 | 397 if matches!(arg(uc, 0), 1 | 2) => {
            let (fd, buf, n) = (arg(uc, 0), arg(uc, 1), arg(uc, 2) as usize);
            let mut b = vec![0u8; n.min(1 << 16)];
            uc.mem_read(buf, &mut b).ok();
            eprint!("[fd{fd}] {}", String::from_utf8_lossy(&b));
            done(uc, n as u64)
        }
        169 if arg(uc, 1) == 0 && arg(uc, 3) >= 4 => {
            uc.mem_write(arg(uc, 2), &0x0400_0001u32.to_le_bytes()).ok();
            done(uc, 0)
        }
        73 | 74 | 48 => done(uc, 0),
        339 => fail(uc, 9),
        516 => done(uc, (-2i64) as u64),
        381 => done(uc, 0),
        _ => {
            if log { eprintln!("[bsd] syscall {n} x0={:#x} x1={:#x} x2={:#x} x3={:#x} pc={pc:#x} {:?}", arg(uc, 0), arg(uc, 1), arg(uc, 2), arg(uc, 3), uc.get_data().cache.export_near(pc)); }
            uc.get_data_mut().unknown.push((n, pc));
            fail(uc, ENOSYS)
        }
    }
    let _ = HEAP_BASE;
}

const TICS_INITIAUX: u64 = 0x1000_0000;
const EPOQUE_DETERMINISTE: std::time::Duration = std::time::Duration::new(1_765_100_000, 123_456_000);

fn horloge_murale_depuis(base: std::time::Duration, ticks: u64) -> std::time::Duration {
    let ecoule_ns = (ticks.saturating_sub(TICS_INITIAUX) as u128 * 125 / 3) as u64;
    base + std::time::Duration::from_nanos(ecoule_ns)
}

fn horloge_murale(ticks: u64) -> std::time::Duration {
    static BASE: std::sync::OnceLock<std::time::Duration> = std::sync::OnceLock::new();
    let base = *BASE.get_or_init(|| {
        if std::env::var("IPART_NATIVE_DET").is_ok() {
            EPOQUE_DETERMINISTE
        } else {
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default()
        }
    });
    horloge_murale_depuis(base, ticks)
}

#[cfg(test)]
mod tests {
    use super::{horloge_murale_depuis, EPOQUE_DETERMINISTE, TICS_INITIAUX};

    #[test]
    fn l_horloge_murale_avance_au_rythme_des_tics_mach() {
        assert_eq!(horloge_murale_depuis(EPOQUE_DETERMINISTE, TICS_INITIAUX), EPOQUE_DETERMINISTE);
        let apres = horloge_murale_depuis(EPOQUE_DETERMINISTE, TICS_INITIAUX + 24_000_000);
        assert_eq!(apres - EPOQUE_DETERMINISTE, std::time::Duration::from_secs(1));
    }
}
