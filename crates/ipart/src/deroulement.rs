use std::cell::Cell;
use crate::hle::{Action, Handler, Uc};
use unicorn_engine::RegisterARM64 as R;

pub struct Image {
    pub base: u64,
    pub unwind_info: (u64, u64),
    pub eh_frame: (u64, u64),
}

pub trait Memoire {
    fn lire(&self, adresse: u64, octets: &mut [u8]) -> bool;

    fn u8(&self, a: u64) -> Option<u8> {
        let mut b = [0u8; 1];
        self.lire(a, &mut b).then_some(b[0])
    }
    fn u16(&self, a: u64) -> Option<u16> {
        let mut b = [0u8; 2];
        self.lire(a, &mut b).then(|| u16::from_le_bytes(b))
    }
    fn u32(&self, a: u64) -> Option<u32> {
        let mut b = [0u8; 4];
        self.lire(a, &mut b).then(|| u32::from_le_bytes(b))
    }
    fn u64(&self, a: u64) -> Option<u64> {
        let mut b = [0u8; 8];
        self.lire(a, &mut b).then(|| u64::from_le_bytes(b))
    }
}

struct Invite<'a, 'b>(&'a Uc<'b>);

impl Memoire for Invite<'_, '_> {
    fn lire(&self, adresse: u64, octets: &mut [u8]) -> bool {
        self.0.mem_read(adresse, octets).is_ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cadre {
    pub pc: u64,
    pub sp: u64,
    pub x: [u64; 31],
    pub d: [u64; 8],
}

#[derive(Debug, PartialEq)]
pub struct Fonction {
    pub debut: u64,
    pub encodage: u32,
    pub lsda: Option<u64>,
}

const MODE: u32 = 0x0F00_0000;
const SANS_CADRE: u32 = 0x0200_0000;
const DWARF: u32 = 0x0300_0000;
const AVEC_CADRE: u32 = 0x0400_0000;

pub fn trouver<M: Memoire>(m: &M, image: &Image, pc: u64) -> Option<Fonction> {
    let (table, taille) = image.unwind_info;
    if taille == 0 || pc < image.base {
        return None;
    }
    let cible = u32::try_from(pc - image.base).ok()?;
    let commun = table + m.u32(table + 4)? as u64;
    let nb_communs = m.u32(table + 8)?;
    let index = table + m.u32(table + 20)? as u64;
    let nb_index = m.u32(table + 24)? as u64;
    let i = (0..nb_index.saturating_sub(1)).find(|i| {
        let debut = m.u32(index + i * 12);
        let fin = m.u32(index + (i + 1) * 12);
        matches!((debut, fin), (Some(d), Some(f)) if d <= cible && cible < f)
    })?;
    let entree = index + i * 12;
    let premiere = m.u32(entree)?;
    let page = table + m.u32(entree + 4)? as u64;
    let lsda_debut = table + m.u32(entree + 8)? as u64;
    let lsda_fin = table + m.u32(entree + 20)? as u64;
    let genre = m.u32(page)?;
    let entrees = page + m.u16(page + 4)? as u64;
    let nombre = m.u16(page + 6)? as u64;
    let mut choisie = None;
    for k in 0..nombre {
        let (debut, encodage) = if genre == 2 {
            (m.u32(entrees + k * 8)?, m.u32(entrees + k * 8 + 4)?)
        } else {
            let mot = m.u32(entrees + k * 4)?;
            let numero = mot >> 24;
            let encodage = if numero < nb_communs {
                m.u32(commun + numero as u64 * 4)?
            } else {
                let locaux = page + m.u16(page + 8)? as u64;
                m.u32(locaux + (numero - nb_communs) as u64 * 4)?
            };
            (premiere + (mot & 0x00FF_FFFF), encodage)
        };
        if debut > cible {
            break;
        }
        choisie = Some((debut, encodage));
    }
    let (debut, encodage) = choisie?;
    let mut lsda = None;
    let mut a = lsda_debut;
    while a + 8 <= lsda_fin {
        if m.u32(a)? == debut {
            lsda = Some(image.base + m.u32(a + 4)? as u64);
            break;
        }
        a += 8;
    }
    Some(Fonction { debut: image.base + debut as u64, encodage, lsda })
}

pub fn remonter<M: Memoire>(m: &M, image: &Image, f: &Fonction, c: &Cadre) -> Option<Cadre> {
    match f.encodage & MODE {
        AVEC_CADRE => {
            let fp = c.x[29];
            let mut a = fp;
            let mut suivant = *c;
            for (bit, registre) in [(0x1, 19), (0x2, 21), (0x4, 23), (0x8, 25), (0x10, 27)] {
                if f.encodage & bit != 0 {
                    suivant.x[registre] = m.u64(a - 8)?;
                    suivant.x[registre + 1] = m.u64(a - 16)?;
                    a -= 16;
                }
            }
            for (bit, registre) in [(0x100, 0), (0x200, 2), (0x400, 4), (0x800, 6)] {
                if f.encodage & bit != 0 {
                    suivant.d[registre] = m.u64(a - 8)?;
                    suivant.d[registre + 1] = m.u64(a - 16)?;
                    a -= 16;
                }
            }
            suivant.x[29] = m.u64(fp)?;
            suivant.pc = m.u64(fp + 8)?;
            suivant.sp = fp + 16;
            Some(suivant)
        }
        SANS_CADRE => {
            let mut suivant = *c;
            suivant.sp = c.sp + (((f.encodage >> 12) & 0xFFF) as u64) * 16;
            suivant.pc = c.x[30];
            Some(suivant)
        }
        DWARF => dwarf(m, image.eh_frame.0 + (f.encodage & 0x00FF_FFFF) as u64, f.debut, c),
        _ => None,
    }
}

struct Lecteur<'a, M: Memoire> {
    m: &'a M,
    a: u64,
}

impl<M: Memoire> Lecteur<'_, M> {
    fn octet(&mut self) -> Option<u8> {
        let v = self.m.u8(self.a)?;
        self.a += 1;
        Some(v)
    }
    fn fixe(&mut self, n: u64) -> Option<u64> {
        let mut v = 0u64;
        for i in 0..n {
            v |= (self.octet()? as u64) << (8 * i);
        }
        Some(v)
    }
    fn uleb(&mut self) -> Option<u64> {
        let (mut v, mut d) = (0u64, 0);
        loop {
            let o = self.octet()?;
            v |= ((o & 0x7f) as u64) << d;
            d += 7;
            if o & 0x80 == 0 {
                return Some(v);
            }
        }
    }
    fn sleb(&mut self) -> Option<i64> {
        let (mut v, mut d) = (0i64, 0);
        loop {
            let o = self.octet()?;
            v |= ((o & 0x7f) as i64) << d;
            d += 7;
            if o & 0x80 == 0 {
                if d < 64 && o & 0x40 != 0 {
                    v |= -1i64 << d;
                }
                return Some(v);
            }
        }
    }
    fn pointeur(&mut self, codage: u8) -> Option<u64> {
        if codage == 0xff {
            return Some(0);
        }
        let ici = self.a;
        let brut = match codage & 0x0f {
            0x00 | 0x04 | 0x0c => self.fixe(8)?,
            0x01 => self.uleb()?,
            0x02 => self.fixe(2)?,
            0x03 => self.fixe(4)?,
            0x09 => self.sleb()? as u64,
            0x0a => self.fixe(2)? as i16 as u64,
            0x0b => self.fixe(4)? as i32 as u64,
            _ => return None,
        };
        if brut == 0 {
            return Some(0);
        }
        let v = if codage & 0x70 == 0x10 { ici.wrapping_add(brut) } else { brut };
        if codage & 0x80 != 0 {
            self.m.u64(v)
        } else {
            Some(v)
        }
    }
}

#[derive(Clone, Copy)]
struct Regles {
    base: u64,
    decalage: i64,
    sauves: [Option<i64>; 96],
}

struct Cie {
    code: u64,
    donnees: i64,
    retour: u64,
    codage: u8,
    augmentee: bool,
    instructions: (u64, u64),
}

fn lire_cie<M: Memoire>(m: &M, a: u64) -> Option<Cie> {
    let longueur = m.u32(a)? as u64;
    let fin = a + 4 + longueur;
    let mut l = Lecteur { m, a: a + 8 };
    let version = l.octet()?;
    let mut augmentation = Vec::new();
    loop {
        match l.octet()? {
            0 => break,
            c => augmentation.push(c),
        }
    }
    let code = l.uleb()?;
    let donnees = l.sleb()?;
    let retour = if version == 1 { l.octet()? as u64 } else { l.uleb()? };
    let mut codage = 0;
    let augmentee = augmentation.first() == Some(&b'z');
    if augmentee {
        let n = l.uleb()?;
        let suite = l.a + n;
        for c in &augmentation[1..] {
            match c {
                b'R' => codage = l.octet()?,
                b'L' => {
                    l.octet()?;
                }
                b'P' => {
                    let e = l.octet()?;
                    l.pointeur(e)?;
                }
                _ => {}
            }
        }
        l.a = suite;
    }
    Some(Cie { code, donnees, retour, codage, augmentee, instructions: (l.a, fin) })
}

fn executer<M: Memoire>(m: &M, cie: &Cie, plage: (u64, u64), debut: u64, pc: u64, regles: &mut Regles, initiales: &Regles) -> Option<()> {
    let mut l = Lecteur { m, a: plage.0 };
    let mut ici = debut;
    let mut pile = Vec::new();
    let poser = |r: &mut Regles, registre: u64, v: Option<i64>| {
        if let Some(c) = r.sauves.get_mut(registre as usize) {
            *c = v;
        }
    };
    while l.a < plage.1 && ici < pc {
        let op = l.octet()?;
        let bas = (op & 0x3f) as u64;
        match op >> 6 {
            1 => ici += bas * cie.code,
            2 => {
                let n = l.uleb()? as i64;
                poser(regles, bas, Some(n * cie.donnees));
            }
            3 => poser(regles, bas, initiales.sauves.get(bas as usize).copied().flatten()),
            _ => match op {
                0x00 | 0x2d => {}
                0x02 => ici += l.fixe(1)? * cie.code,
                0x03 => ici += l.fixe(2)? * cie.code,
                0x04 => ici += l.fixe(4)? * cie.code,
                0x05 => {
                    let r = l.uleb()?;
                    let n = l.uleb()? as i64;
                    poser(regles, r, Some(n * cie.donnees));
                }
                0x06 => {
                    let r = l.uleb()?;
                    poser(regles, r, initiales.sauves.get(r as usize).copied().flatten());
                }
                0x07 | 0x08 => {
                    let r = l.uleb()?;
                    poser(regles, r, None);
                }
                0x0a => pile.push(*regles),
                0x0b => *regles = pile.pop()?,
                0x0c => {
                    regles.base = l.uleb()?;
                    regles.decalage = l.uleb()? as i64;
                }
                0x0d => regles.base = l.uleb()?,
                0x0e => regles.decalage = l.uleb()? as i64,
                0x11 => {
                    let r = l.uleb()?;
                    let n = l.sleb()?;
                    poser(regles, r, Some(n * cie.donnees));
                }
                0x12 => {
                    regles.base = l.uleb()?;
                    regles.decalage = l.sleb()? * cie.donnees;
                }
                0x13 => regles.decalage = l.sleb()? * cie.donnees,
                0x2e => {
                    l.uleb()?;
                }
                _ => return None,
            },
        }
    }
    Some(())
}

fn dwarf<M: Memoire>(m: &M, fde: u64, debut: u64, c: &Cadre) -> Option<Cadre> {
    let longueur = m.u32(fde)? as u64;
    let fin = fde + 4 + longueur;
    let cie = lire_cie(m, (fde + 4).checked_sub(m.u32(fde + 4)? as u64)?)?;
    let mut l = Lecteur { m, a: fde + 8 };
    l.pointeur(cie.codage)?;
    l.pointeur(cie.codage & 0x0f)?;
    if cie.augmentee {
        let n = l.uleb()?;
        l.a += n;
    }
    let vide = Regles { base: 31, decalage: 0, sauves: [None; 96] };
    let mut regles = vide;
    executer(m, &cie, cie.instructions, debut, u64::MAX, &mut regles, &vide)?;
    let initiales = regles;
    executer(m, &cie, (l.a, fin), debut, c.pc, &mut regles, &initiales)?;
    let valeur = |r: u64| match r {
        31 => Some(c.sp),
        r => c.x.get(r as usize).copied(),
    };
    let cfa = valeur(regles.base)?.wrapping_add(regles.decalage as u64);
    let mut suivant = *c;
    suivant.sp = cfa;
    for (registre, decalage) in regles.sauves.iter().enumerate() {
        let Some(decalage) = decalage else { continue };
        let v = m.u64(cfa.wrapping_add(*decalage as u64))?;
        match registre {
            0..=30 => suivant.x[registre] = v,
            72..=79 => suivant.d[registre - 72] = v,
            _ => {}
        }
    }
    suivant.pc = suivant.x.get(cie.retour as usize).copied()?;
    Some(suivant)
}

#[derive(Debug, PartialEq)]
pub enum Reception {
    Attrape { reprise: u64, selecteur: i64 },
    Nettoie { reprise: u64 },
}

pub fn recevoir<M: Memoire>(m: &M, lsda: u64, debut: u64, pc: u64, compatible: &dyn Fn(u64) -> bool) -> Option<Reception> {
    let mut l = Lecteur { m, a: lsda };
    let codage_base = l.octet()?;
    let base = if codage_base == 0xff { debut } else { l.pointeur(codage_base)? };
    let codage_types = l.octet()?;
    let types = if codage_types == 0xff { 0 } else { l.uleb()? + l.a };
    let codage_sites = l.octet()?;
    let taille = l.uleb()?;
    let actions = l.a + taille;
    let cible = pc.checked_sub(1)?;
    while l.a < actions {
        let depart = debut + l.pointeur(codage_sites)?;
        let longueur = l.pointeur(codage_sites)?;
        let arrivee = l.pointeur(codage_sites)?;
        let action = l.uleb()?;
        if cible < depart || cible >= depart + longueur {
            continue;
        }
        if arrivee == 0 {
            return None;
        }
        let reprise = base + arrivee;
        if action == 0 {
            return Some(Reception::Nettoie { reprise });
        }
        let mut a = actions + action - 1;
        let mut nettoie = false;
        loop {
            let mut r = Lecteur { m, a };
            let filtre = r.sleb()?;
            let ou = r.a;
            let saut = r.sleb()?;
            if filtre == 0 {
                nettoie = true;
            } else if filtre > 0 {
                let largeur = match codage_types & 0x0f {
                    0x02 | 0x0a => 2,
                    0x03 | 0x0b => 4,
                    _ => 8,
                };
                let mut t = Lecteur { m, a: types - filtre as u64 * largeur };
                let attendu = t.pointeur(codage_types)?;
                if attendu == 0 || compatible(attendu) {
                    return Some(Reception::Attrape { reprise, selecteur: filtre });
                }
            }
            if saut == 0 {
                break;
            }
            a = ou.checked_add_signed(saut)?;
        }
        return nettoie.then_some(Reception::Nettoie { reprise });
    }
    None
}

#[derive(Clone, Copy)]
enum Genre {
    Simple,
    Unique,
    Multiple,
}

fn base_publique<M: Memoire>(m: &M, genre: &dyn Fn(u64) -> Genre, nom: &dyn Fn(u64) -> String, leve: u64, attendu: u64, objet: u64, profondeur: u32) -> Option<u64> {
    if leve == attendu || (!nom(leve).is_empty() && nom(leve) == nom(attendu)) {
        return Some(objet);
    }
    if profondeur == 0 {
        return None;
    }
    let mot = |a: u64| {
        let mut b = [0u8; 8];
        m.lire(a, &mut b).then(|| u64::from_le_bytes(b))
    };
    match genre(leve) {
        Genre::Simple => None,
        Genre::Unique => base_publique(m, genre, nom, mot(leve + 16)?, attendu, objet, profondeur - 1),
        Genre::Multiple => {
            let nombre = (mot(leve + 16)? >> 32).min(64);
            (0..nombre).find_map(|i| {
                let base = mot(leve + 24 + i * 16)?;
                let attributs = mot(leve + 32 + i * 16)? as i64;
                if attributs & 2 == 0 {
                    return None;
                }
                let mut decalage = attributs >> 8;
                if attributs & 1 != 0 {
                    decalage = mot(mot(objet)?.wrapping_add_signed(decalage))? as i64;
                }
                base_publique(m, genre, nom, base, attendu, objet.wrapping_add_signed(decalage), profondeur - 1)
            })
        }
    }
}

fn herite(uc: &Uc, leve: u64, attendu: u64, objet: u64) -> Option<u64> {
    let nom = |t: u64| Invite(uc).u64(t + 8).map(|p| crate::hle::rd_cstr(uc, p & !(1 << 63))).unwrap_or_default();
    let genre = |t: u64| {
        let table = Invite(uc).u64(t).unwrap_or(0).wrapping_sub(16);
        match uc.get_data().data_names.get(&table) {
            Some(n) if n.contains("__si_class_type_info") => Genre::Unique,
            Some(n) if n.contains("__vmi_class_type_info") => Genre::Multiple,
            _ => Genre::Simple,
        }
    };
    base_publique(&Invite(uc), &genre, &nom, leve, attendu, objet, 32)
}

const REGISTRES_D: [R; 8] = [R::D8, R::D9, R::D10, R::D11, R::D12, R::D13, R::D14, R::D15];

fn registre(n: usize) -> i32 {
    match n {
        29 => R::X29 as i32,
        30 => R::X30 as i32,
        n => R::X0 as i32 + n as i32,
    }
}

fn cadre_courant(uc: &Uc) -> Cadre {
    let mut x = [0u64; 31];
    for (n, v) in x.iter_mut().enumerate() {
        *v = uc.reg_read(registre(n)).unwrap_or(0);
    }
    let mut d = [0u64; 8];
    for (v, r) in d.iter_mut().zip(REGISTRES_D) {
        *v = uc.reg_read(r).unwrap_or(0);
    }
    Cadre { pc: x[30], sp: uc.reg_read(R::SP).unwrap_or(0), x, d }
}

fn chercher(uc: &Uc, depart: Cadre, levee: (u64, u64), seulement_attrape: bool, ajuste: &Cell<u64>) -> Option<(Cadre, Reception)> {
    let (typeinfo, objet) = levee;
    let m = Invite(uc);
    let mut c = depart;
    for _ in 0..512 {
        if c.pc == 0 {
            return None;
        }
        let image = uc.get_data().images.iter().filter(|i| i.base <= c.pc).max_by_key(|i| i.base)?;
        let f = trouver(&m, image, c.pc - 1)?;
        if let Some(lsda) = f.lsda {
            let attrape = |t: u64| herite(uc, typeinfo, t, objet).inspect(|a| ajuste.set(*a)).is_some();
            match recevoir(&m, lsda, f.debut, c.pc, &attrape) {
                Some(r @ Reception::Attrape { .. }) => return Some((c, r)),
                Some(r) if !seulement_attrape => return Some((c, r)),
                _ => {}
            }
        }
        c = remonter(&m, image, &f, &c)?;
    }
    None
}

fn derouler(uc: &mut Uc, objet: u64) -> Action {
    let typeinfo = uc.get_data().exceptions.get(&objet).copied().unwrap_or(0);
    let depart = cadre_courant(uc);
    let ajuste = Cell::new(objet);
    if chercher(uc, depart, (typeinfo, objet), true, &ajuste).is_none() {
        return abandonner(uc, typeinfo, "aucun gestionnaire pour l'exception");
    }
    ajuste.set(objet);
    let Some((c, reception)) = chercher(uc, depart, (typeinfo, objet), false, &ajuste) else {
        return abandonner(uc, typeinfo, "déroulement interrompu");
    };
    let (reprise, selecteur) = match reception {
        Reception::Attrape { reprise, selecteur } => (reprise, selecteur as u64),
        Reception::Nettoie { reprise } => (reprise, 0),
    };
    uc.get_data_mut().ajustees.insert(objet, ajuste.get());
    for n in 19..30 {
        uc.reg_write(registre(n), c.x[n]).ok();
    }
    for (v, r) in c.d.iter().zip(REGISTRES_D) {
        uc.reg_write(r, *v).ok();
    }
    uc.reg_write(R::SP, c.sp).ok();
    uc.reg_write(R::X0, objet).ok();
    uc.reg_write(R::X1, selecteur).ok();
    Action::Tail(reprise)
}

fn abandonner(uc: &mut Uc, typeinfo: u64, raison: &str) -> Action {
    let nom = Invite(uc).u64(typeinfo + 8).map(|p| crate::hle::rd_cstr(uc, p & !(1 << 63))).unwrap_or_default();
    let h = uc.get_data_mut();
    h.log.push(format!("{raison} {nom}"));
    h.exit = Some(134);
    uc.emu_stop().ok();
    Action::Void
}

pub fn lookup(name: &str) -> Option<Handler> {
    Some(match name {
        "___cxa_allocate_exception" => |uc| {
            let taille = crate::hle::x(uc, 0).min(1 << 20);
            Action::Ret(crate::hle::alloc(uc, taille.max(16), 16))
        },
        "___cxa_throw" => |uc| {
            let (objet, typeinfo) = (crate::hle::x(uc, 0), crate::hle::x(uc, 1));
            uc.get_data_mut().exceptions.insert(objet, typeinfo);
            derouler(uc, objet)
        },
        "__Unwind_Resume" => |uc| {
            let objet = crate::hle::x(uc, 0);
            derouler(uc, objet)
        },
        "___cxa_begin_catch" => |uc| {
            let objet = crate::hle::x(uc, 0);
            Action::Ret(uc.get_data().ajustees.get(&objet).copied().unwrap_or(objet))
        },
        "___cxa_end_catch" | "___cxa_free_exception" => |_| Action::Void,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_base_d_un_heritage_multiple_est_attrapee_avec_son_decalage() {
        let mut m = Faux(vec![0; 256]);
        mot(&mut m, 16, 2 << 32, 8);
        mot(&mut m, 24, 64, 8);
        mot(&mut m, 32, 2, 8);
        mot(&mut m, 40, 96, 8);
        mot(&mut m, 48, (16 << 8) | 2, 8);
        let genre = |t: u64| if t == 0 { Genre::Multiple } else { Genre::Simple };
        let nom = |_: u64| String::new();
        assert_eq!(base_publique(&m, &genre, &nom, 0, 64, 1000, 8), Some(1000));
        assert_eq!(base_publique(&m, &genre, &nom, 0, 96, 1000, 8), Some(1016));
        assert_eq!(base_publique(&m, &genre, &nom, 0, 128, 1000, 8), None);
    }

    struct Faux(Vec<u8>);

    impl Memoire for Faux {
        fn lire(&self, adresse: u64, octets: &mut [u8]) -> bool {
            let a = adresse as usize;
            match self.0.get(a..a + octets.len()) {
                Some(s) => {
                    octets.copy_from_slice(s);
                    true
                }
                None => false,
            }
        }
    }

    fn mot(m: &mut Faux, a: usize, v: u64, n: usize) {
        m.0[a..a + n].copy_from_slice(&v.to_le_bytes()[..n]);
    }

    fn cadre() -> Cadre {
        Cadre { pc: 0x1010, sp: 0x100, x: [0; 31], d: [0; 8] }
    }

    #[test]
    fn un_cadre_compact_rend_les_registres_sauves_et_l_appelant() {
        let mut m = Faux(vec![0; 0x400]);
        mot(&mut m, 0x200, 0x300, 8);
        mot(&mut m, 0x208, 0x2222, 8);
        mot(&mut m, 0x1f8, 19, 8);
        mot(&mut m, 0x1f0, 20, 8);
        let image = Image { base: 0, unwind_info: (0, 0), eh_frame: (0, 0) };
        let f = Fonction { debut: 0x1000, encodage: AVEC_CADRE | 1, lsda: None };
        let mut c = cadre();
        c.x[29] = 0x200;
        let s = remonter(&m, &image, &f, &c).unwrap();
        assert_eq!((s.pc, s.sp, s.x[29], s.x[19], s.x[20]), (0x2222, 0x210, 0x300, 19, 20));
    }

    #[test]
    fn un_cadre_dwarf_suit_les_instructions_jusqu_au_point_d_appel() {
        let mut m = Faux(vec![0; 0x400]);
        let cie = [16u8, 0, 0, 0, 0, 0, 0, 0, 1, b'z', b'R', 0, 1, 0x78, 30, 1, 0x10, 0x0c, 31, 0];
        m.0[0x10..0x10 + cie.len()].copy_from_slice(&cie);
        mot(&mut m, 0x40, 24, 4);
        mot(&mut m, 0x44, 0x34, 4);
        mot(&mut m, 0x48, 0x1000 - 0x48, 8);
        mot(&mut m, 0x50, 0x100, 8);
        m.0[0x58] = 0;
        let instructions = [0x44, 0x0c, 29, 16, 0x9e, 1, 0x9d, 2];
        mot(&mut m, 0x40, (0x59 - 0x44 + instructions.len()) as u64, 4);
        m.0[0x59..0x59 + instructions.len()].copy_from_slice(&instructions);
        mot(&mut m, 0x200, 0x300, 8);
        mot(&mut m, 0x208, 0x2222, 8);
        let mut c = cadre();
        c.x[29] = 0x200;
        let s = dwarf(&m, 0x40, 0x1000, &c).unwrap();
        assert_eq!((s.pc, s.sp, s.x[29]), (0x2222, 0x210, 0x300));
    }

    fn table_de_sites(action: u8) -> Faux {
        let mut m = Faux(vec![0; 0x200]);
        let octets = [0xff, 0x9b, 0x15, 0x01, 8, 0x00, 0x20, 0x40, action, 0x20, 0x10, 0x00, 0x00, 1, 0, 0, 0];
        m.0[..octets.len()].copy_from_slice(&octets);
        mot(&mut m, 20, 0x100 - 20, 4);
        mot(&mut m, 0x100, 0xAAAA, 8);
        m
    }

    #[test]
    fn un_site_avec_type_compatible_attrape_et_sinon_laisse_passer() {
        let m = table_de_sites(1);
        let attrape = recevoir(&m, 0, 0x1000, 0x1010, &|t| t == 0xAAAA);
        assert_eq!(attrape, Some(Reception::Attrape { reprise: 0x1040, selecteur: 1 }));
        assert_eq!(recevoir(&m, 0, 0x1000, 0x1010, &|_| false), None);
    }

    #[test]
    fn un_site_sans_action_ne_fait_que_nettoyer() {
        let m = table_de_sites(0);
        assert_eq!(recevoir(&m, 0, 0x1000, 0x1010, &|_| true), Some(Reception::Nettoie { reprise: 0x1040 }));
        assert_eq!(recevoir(&m, 0, 0x1000, 0x1028, &|_| true), None);
    }
}
