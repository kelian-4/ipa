use crate::native::Nu;

fn rd32(b: &[u8], o: usize) -> u32 { b.get(o..o + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).unwrap_or(0) }

pub fn reply(req: &[u8], retcode: i32, out: &[u8]) -> Vec<u8> {
    let id = rd32(req, 20);
    let local = rd32(req, 12);
    let mut r = Vec::with_capacity(36 + out.len());
    r.extend_from_slice(&0x12u32.to_le_bytes());
    r.extend_from_slice(&((36 + out.len()) as u32).to_le_bytes());
    r.extend_from_slice(&0u32.to_le_bytes());
    r.extend_from_slice(&local.to_le_bytes());
    r.extend_from_slice(&0u32.to_le_bytes());
    r.extend_from_slice(&(id + 100).to_le_bytes());
    r.extend_from_slice(req.get(24..32).unwrap_or(&[0, 0, 0, 0, 1, 0, 0, 0]));
    r.extend_from_slice(&retcode.to_le_bytes());
    r.extend_from_slice(out);
    r
}

fn ints(v: &[u32]) -> Vec<u8> {
    let mut o = Vec::new();
    o.extend_from_slice(&(v.len() as u32).to_le_bytes());
    for x in v { o.extend_from_slice(&x.to_le_bytes()); }
    o
}

pub fn reply_port(req: &[u8], port: u32) -> Vec<u8> {
    let id = rd32(req, 20);
    let local = rd32(req, 12);
    let mut r = Vec::with_capacity(40);
    r.extend_from_slice(&0x8000_0012u32.to_le_bytes());
    r.extend_from_slice(&40u32.to_le_bytes());
    r.extend_from_slice(&0u32.to_le_bytes());
    r.extend_from_slice(&local.to_le_bytes());
    r.extend_from_slice(&0u32.to_le_bytes());
    r.extend_from_slice(&(id + 100).to_le_bytes());
    r.extend_from_slice(&1u32.to_le_bytes());
    r.extend_from_slice(&port.to_le_bytes());
    r.extend_from_slice(&0u32.to_le_bytes());
    r.extend_from_slice(&[0, 0, 17, 0]);
    r
}

const LIMITES_DE_PORT: u32 = 1;
const ARGUMENT_INVALIDE: i32 = 4;

const CREER_UNE_ENTREE_MEMOIRE: u32 = 4817;

pub fn reponse_entree_memoire(req: &[u8], port: u32, taille: u64) -> Vec<u8> {
    let mut r = reply_port(req, port);
    r.truncate(40);
    r.extend_from_slice(req.get(40..48).unwrap_or(&[0, 0, 0, 0, 1, 0, 0, 0]));
    r.extend_from_slice(&taille.to_le_bytes());
    let longueur = r.len() as u32;
    r[4..8].copy_from_slice(&longueur.to_le_bytes());
    r
}

fn creer_une_entree(uc: &mut Nu<'_>, req: &[u8]) -> Vec<u8> {
    let rd64 = |o: usize| req.get(o..o + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap_or_default())).unwrap_or(0);
    let (taille, adresse) = (rd64(48).next_multiple_of(crate::native::PAGE), rd64(56));
    let hote = uc.get_data_mut();
    let port = hote.next_port as u32;
    hote.next_port += 0x100;
    hote.entrees_memoire.insert(port, (adresse, taille));
    reponse_entree_memoire(req, port, taille)
}

const TASK_DYLD_INFO: u32 = 17;

pub fn handle(uc: &mut Nu<'_>, req: &[u8]) -> Vec<u8> {
    let id = rd32(req, 20);
    if id == CREER_UNE_ENTREE_MEMOIRE {
        return creer_une_entree(uc, req);
    }
    if id == 3405 && rd32(req, 32) == TASK_DYLD_INFO {
        let adresse = crate::native::infos_dyld(uc);
        return reply(req, 0, &reponse_dyld_info(adresse));
    }
    if id == 3418 {
        let hote = uc.get_data_mut();
        let port = hote.next_port as u32;
        hote.next_port += 0x100;
        hote.semaphores.insert(port, rd32(req, 36));
        return reply_port(req, port);
    }
    if id == 3419 {
        uc.get_data_mut().semaphores.remove(&rd32(req, 28));
        return reply(req, 0, &[]);
    }
    if id != 4800 && id != 4811 { return pure(req); }
    let (off, size_off, flags_off) = if id == 4811 { (48usize, 56usize, 72usize) } else { (32, 40, 48) };
    let rd64 = |o: usize| req.get(o..o + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap())).unwrap_or(0);
    let (addr, size, flags) = (rd64(off), rd64(size_off), rd32(req, flags_off));
    if uc.get_data().log { eprintln!("[mig] vm id={id} addr={addr:#x} size={size:#x} flags={flags:#x} mask={:#x}", rd64(off + 16)); }
    let hint = if flags & 1 != 0 { 0 } else { addr };
    let partage = if id == 4811 { uc.get_data().entrees_memoire.get(&rd32(req, 28)).map(|&(adresse, _)| adresse + rd64(76)) } else { None };
    let place = crate::kernel::placer_pages(uc, size, hint, rd64(off + 16), u64::from(flags));
    if let (Some(a), Some(source)) = (place, partage) {
        if !crate::native::partager_les_pages(uc, source, a, size) {
            return reply(req, 3, &[]);
        }
    }
    match place {
        Some(a) => reply(req, 0, &a.to_le_bytes()),
        None => reply(req, 3, &[]),
    }
}

fn informations_de_base() -> [u32; 12] {
    let memoire = crate::profil::actif().memoire;
    [8, 8, 0x8000_0000, 0x0100_000c, 2, 0, 8, 8, 8, 8, memoire as u32, (memoire >> 32) as u32]
}

pub fn pure(req: &[u8]) -> Vec<u8> {
    let id = rd32(req, 20);
    match id {
        200 => {
            let flavor = rd32(req, 32);
            match flavor {
                1 => reply(req, 0, &ints(&informations_de_base())),
                5 => reply(req, 0, &ints(&[80, 80, 80, 31, 0, 0, 0, 127])),
                _ => reply(req, 4, &[]),
            }
        }
        8000 | 8001 | 3410 | 3419 => reply(req, 0, &[]),
        3207 => reply(req, 0, &1u32.to_le_bytes()),
        3218 => reply(req, if rd32(req, 36) == LIMITES_DE_PORT { 0 } else { ARGUMENT_INVALIDE }, &[]),
        3405 => match rd32(req, 32) {
            15 => {
                let mut o = 8u32.to_le_bytes().to_vec();
                for v in [501u32, 501, 20, 501, 20, 100, 100_000, 1] { o.extend_from_slice(&v.to_le_bytes()); }
                reply(req, 0, &o)
            }
            _ => reply(req, 4, &[]),
        },
        3409 => reply_port(req, 0x1003),
        206 => reply_port(req, 0x2b03 + rd32(req, 32) * 0x100),
        3418 => reply_port(req, 0x3303 + rd32(req, 36) * 0x100),
        _ => reply(req, -303, &[]),
    }
}

pub fn msg2(uc: &mut Nu<'_>, data: u64) -> u64 {
    let mut head = [0u8; 40];
    if uc.mem_read(data, &mut head).is_err() { return 0x10000003; }
    let size = rd32(&head, 4) as usize;
    let mut req = vec![0u8; size.clamp(24, 4096)];
    uc.mem_read(data, &mut req).ok();
    let id = rd32(&req, 20);
    if !matches!(id, 200 | 206 | 3207 | 3218 | 3405 | 3409 | 3410 | 3418 | 3419 | 4800 | 4811 | 4817 | 8000 | 8001) {
        if uc.get_data().log { eprintln!("[mig] id {id} taille={size} : service absent, destination invalide"); }
        uc.get_data_mut().mig_unknown.push(id);
        return 0x1000_0003;
    }
    let rep = handle(uc, &req);
    if uc.get_data().log { eprintln!("[mig] id {id} taille={size} -> retcode={} taille réponse={}", rd32(&rep, 32) as i32, rep.len()); }
    uc.get_data_mut().mig_unknown.push(id);
    uc.mem_write(data, &rep).ok();
    0
}

fn reponse_dyld_info(adresse: u64) -> Vec<u8> {
    let mut o = 5u32.to_le_bytes().to_vec();
    o.extend_from_slice(&adresse.to_le_bytes());
    o.extend_from_slice(&crate::native::TAILLE_INFOS_DYLD.to_le_bytes());
    o.extend_from_slice(&1u32.to_le_bytes());
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_limite_de_file_d_un_port_est_acceptee_et_les_autres_attributs_refuses() {
        let demande = |saveur: u32| {
            let mut r = vec![0u8; 48];
            r[20..24].copy_from_slice(&3218u32.to_le_bytes());
            r[36..40].copy_from_slice(&saveur.to_le_bytes());
            pure(&r)
        };
        assert_eq!(rd32(&demande(LIMITES_DE_PORT), 32), 0);
        assert_eq!(rd32(&demande(7), 32), ARGUMENT_INVALIDE as u32);
    }

    fn task_info_request(flavor: u32) -> Vec<u8> {
        let mut r = vec![0u8; 40];
        r[4..8].copy_from_slice(&40u32.to_le_bytes());
        r[20..24].copy_from_slice(&3405u32.to_le_bytes());
        r[32..36].copy_from_slice(&flavor.to_le_bytes());
        r
    }

    #[test]
    fn task_info_renvoie_le_jeton_d_audit() {
        let rep = pure(&task_info_request(15));
        assert_eq!(rd32(&rep, 32), 0);
        assert_eq!(rd32(&rep, 36), 8);
        assert_eq!(rd32(&rep, 36 + 4 + 5 * 4), 100);
    }

    #[test]
    fn la_reponse_dyld_info_donne_adresse_taille_et_format_64() {
        let o = reponse_dyld_info(0x1234);
        assert_eq!(rd32(&o, 0), 5);
        assert_eq!(rd32(&o, 4), 0x1234);
        assert_eq!(rd32(&o, 20), 1);
    }

    #[test]
    fn task_info_refuse_les_autres_flavors() {
        assert_eq!(rd32(&pure(&task_info_request(99)), 32), 4);
    }

    fn host_info_request(flavor: u32) -> Vec<u8> {
        let mut r = vec![0u8; 40];
        r[0..4].copy_from_slice(&0x1513u32.to_le_bytes());
        r[4..8].copy_from_slice(&40u32.to_le_bytes());
        r[8..12].copy_from_slice(&0x303u32.to_le_bytes());
        r[12..16].copy_from_slice(&0x1303u32.to_le_bytes());
        r[20..24].copy_from_slice(&200u32.to_le_bytes());
        r[28] = 1;
        r[32..36].copy_from_slice(&flavor.to_le_bytes());
        r[36..40].copy_from_slice(&8u32.to_le_bytes());
        r
    }

    #[test]
    fn a_memory_entry_reply_carries_the_port_then_the_size() {
        let mut req = vec![0u8; 68];
        req[20..24].copy_from_slice(&4817u32.to_le_bytes());
        let rep = super::reponse_entree_memoire(&req, 0x5103, 0x4000);
        assert_eq!((rd32(&rep, 4), rd32(&rep, 20), rd32(&rep, 28)), (56, 4917, 0x5103));
        assert_eq!(rd32(&rep, 48), 0x4000);
    }

    #[test]
    fn host_basic_info_announces_the_physical_memory_in_its_last_two_words() {
        let rep = pure(&host_info_request(1));
        assert_eq!(rd32(&rep, 36), 12);
        let memoire = crate::profil::actif().memoire;
        assert_eq!((rd32(&rep, 80), rd32(&rep, 84)), (memoire as u32, (memoire >> 32) as u32));
    }

    #[test]
    fn host_priority_info_replies_with_eight_priorities() {
        let rep = pure(&host_info_request(5));
        assert_eq!(rd32(&rep, 20), 300);
        assert_eq!(rd32(&rep, 32), 0);
        assert_eq!(rd32(&rep, 36), 8);
        assert_eq!(rd32(&rep, 4) as usize, rep.len());
        assert_eq!(rd32(&rep, 8), 0);
        assert_eq!(rd32(&rep, 12), 0x1303);
    }

    #[test]
    fn a_clock_service_reply_carries_one_port_descriptor() {
        let mut r = host_info_request(0);
        r[20..24].copy_from_slice(&206u32.to_le_bytes());
        r[4..8].copy_from_slice(&36u32.to_le_bytes());
        let rep = pure(&r);
        assert_eq!(rep.len(), 40);
        assert_eq!(rd32(&rep, 4), 40);
        assert!(rd32(&rep, 0) & 0x8000_0000 != 0);
        assert_eq!(rd32(&rep, 24), 1);
        assert_ne!(rd32(&rep, 28), 0);
        assert_eq!(rd32(&rep, 20), 306);
    }

    #[test]
    fn an_unknown_routine_answers_with_the_mig_bad_id_error() {
        let mut r = host_info_request(5);
        r[20..24].copy_from_slice(&9999u32.to_le_bytes());
        let rep = pure(&r);
        assert_eq!(rd32(&rep, 32) as i32, -303);
        assert_eq!(rd32(&rep, 20), 10099);
    }

    #[test]
    fn destruction_de_semaphore_reussit() {
        let mut r = vec![0u8; 40];
        r[20..24].copy_from_slice(&3419u32.to_le_bytes());
        let rep = pure(&r);
        assert_eq!(rd32(&rep, 20), 3519);
        assert_eq!(rd32(&rep, 32), 0);
    }
}
