use crate::hle::{alloc, rd_u64, size_of_meta, wr_u64, x, Action, Handler, Uc};
use std::collections::{HashMap, VecDeque};
use unicorn_engine::RegisterARM64 as R;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attente {
    pub contexte: u64,
    pub reprise: u64,
    pub sortie: u64,
    pub sortie_erreur: u64,
}

#[derive(Debug, PartialEq)]
pub enum Livraison {
    Valeur(Vec<u8>),
    Fin,
    Erreur(u64),
}

#[derive(Default)]
pub struct Flux {
    element: u64,
    file: VecDeque<Vec<u8>>,
    termine: bool,
    erreur: u64,
    attente: Option<Attente>,
}

impl Flux {
    fn pret(&mut self) -> Option<Livraison> {
        if let Some(v) = self.file.pop_front() { return Some(Livraison::Valeur(v)); }
        if !self.termine { return None; }
        match std::mem::take(&mut self.erreur) {
            0 => Some(Livraison::Fin),
            e => Some(Livraison::Erreur(e)),
        }
    }

    fn reveiller(&mut self) -> Option<(Attente, Livraison)> {
        self.attente?;
        let l = self.pret()?;
        self.attente.take().map(|a| (a, l))
    }

    pub fn pousser(&mut self, valeur: Vec<u8>) -> Option<(Attente, Livraison)> {
        if self.termine { return None; }
        self.file.push_back(valeur);
        self.reveiller()
    }

    pub fn terminer(&mut self, erreur: u64) -> Option<(Attente, Livraison)> {
        if self.termine { return None; }
        self.termine = true;
        self.erreur = erreur;
        self.reveiller()
    }

    pub fn demander(&mut self, attente: Attente) -> Option<Livraison> {
        let l = self.pret();
        if l.is_none() { self.attente = Some(attente); }
        l
    }
}

#[derive(Default)]
pub struct Etat {
    flux: HashMap<u64, Flux>,
    en_cours: Vec<(Attente, u64, bool)>,
    pub registres: Vec<[u64; 11]>,
    pub a_redessiner: bool,
}

const PRESERVES: [R; 11] = [R::X19, R::X20, R::X21, R::X22, R::X23, R::X24, R::X25, R::X26, R::X27, R::X28, R::X29];

fn livrer(uc: &mut Uc, element: u64, attente: Attente, livraison: Livraison, depuis_producteur: bool) -> Action {
    let mut erreur = 0;
    let vide = match livraison {
        Livraison::Valeur(v) => { uc.mem_write(attente.sortie, &v).ok(); 0 }
        Livraison::Fin => 1,
        Livraison::Erreur(e) => {
            if attente.sortie_erreur > 0x1000 { wr_u64(uc, attente.sortie_erreur, e); }
            erreur = e;
            1
        }
    };
    uc.get_data_mut().flux.en_cours.push((attente, erreur, depuis_producteur));
    let taille = size_of_meta(uc, element);
    let classe = uc.get_data().class_metas.values().any(|m| *m == element);
    if classe {
        if vide == 1 { wr_u64(uc, attente.sortie, 0); }
        return reprendre(uc);
    }
    let table = rd_u64(uc, element.wrapping_sub(8));
    let poser = rd_u64(uc, table.wrapping_add(0x38));
    if poser == 0 {
        uc.mem_write(attente.sortie + taille, &[vide as u8]).ok();
        return reprendre(uc);
    }
    let soi = uc.reg_read(R::X20).unwrap_or(0);
    Action::Call { target: poser, args: [attente.sortie, vide, 1, element, table, 0], x8: 0, x20: soi, then: Some(reprendre) }
}

fn reprendre(uc: &mut Uc) -> Action {
    let Some((attente, erreur, depuis_producteur)) = uc.get_data_mut().flux.en_cours.pop() else { return Action::Void };
    if !depuis_producteur {
        uc.reg_write(R::X22, attente.contexte).ok();
        uc.reg_write(R::X20, erreur).ok();
        return Action::Tail(attente.reprise);
    }
    let mut sauves = [0u64; 11];
    for (case, reg) in sauves.iter_mut().zip(PRESERVES) { *case = uc.reg_read(reg).unwrap_or(0); }
    uc.get_data_mut().flux.registres.push(sauves);
    uc.get_data_mut().flux.a_redessiner = true;
    uc.reg_write(R::X22, attente.contexte).ok();
    Action::Call {
        target: attente.reprise,
        args: [0; 6],
        x8: 0,
        x20: erreur,
        then: Some(|uc| {
            if let Some(sauves) = uc.get_data_mut().flux.registres.pop() {
                for (val, reg) in sauves.into_iter().zip(PRESERVES) { uc.reg_write(reg, val).ok(); }
            }
            Action::Void
        }),
    }
}

fn creer(uc: &mut Uc) -> Action {
    let (construire, capture, element, sortie) = (x(uc, 2), x(uc, 3), x(uc, 4), uc.reg_read(R::X8).unwrap_or(0));
    let cle = alloc(uc, 32, 16);
    wr_u64(uc, sortie, cle);
    uc.get_data_mut().flux.flux.insert(cle, Flux { element, ..Flux::default() });
    let continuation = alloc(uc, 64, 16);
    wr_u64(uc, continuation, cle);
    Action::Call { target: construire, args: [continuation, 0, 0, 0, 0, 0], x8: 0, x20: capture, then: Some(|_| Action::Void) }
}

fn iterateur(uc: &mut Uc) -> Action {
    let (soi, sortie) = (uc.reg_read(R::X20).unwrap_or(0), uc.reg_read(R::X8).unwrap_or(0));
    let cle = rd_u64(uc, soi);
    wr_u64(uc, sortie, cle);
    Action::Void
}

fn suivant(uc: &mut Uc) -> Action {
    let contexte = x(uc, 22);
    let attente = Attente { contexte, reprise: rd_u64(uc, contexte + 8), sortie: x(uc, 0), sortie_erreur: x(uc, 4) };
    let cle = rd_u64(uc, x(uc, 20));
    let Some(f) = uc.get_data_mut().flux.flux.get_mut(&cle) else { return Action::Tail(crate::emu::STUB_BASE) };
    let element = f.element;
    match f.demander(attente) {
        Some(l) => livrer(uc, element, attente, l, false),
        None => Action::Tail(crate::emu::STUB_BASE),
    }
}

fn produire(uc: &mut Uc) -> Action {
    let (valeur, resultat, cle) = (x(uc, 0), uc.reg_read(R::X8).unwrap_or(0), rd_u64(uc, x(uc, 20)));
    if resultat > 0x1000 { uc.mem_write(resultat, &[0u8; 9]).ok(); }
    let Some(element) = uc.get_data().flux.flux.get(&cle).map(|f| f.element) else { return Action::Void };
    let mut octets = vec![0u8; size_of_meta(uc, element) as usize];
    uc.mem_read(valeur, &mut octets).ok();
    match uc.get_data_mut().flux.flux.get_mut(&cle).and_then(|f| f.pousser(octets)) {
        Some((a, l)) => livrer(uc, element, a, l, true),
        None => Action::Void,
    }
}

fn finir(uc: &mut Uc) -> Action {
    let (erreur, cle) = (x(uc, 0), rd_u64(uc, x(uc, 20)));
    let erreur = if erreur > 0x1000 { rd_u64(uc, erreur) } else { 0 };
    let Some(element) = uc.get_data().flux.flux.get(&cle).map(|f| f.element) else { return Action::Void };
    match uc.get_data_mut().flux.flux.get_mut(&cle).and_then(|f| f.terminer(erreur)) {
        Some((a, l)) => livrer(uc, element, a, l, true),
        None => Action::Void,
    }
}

pub fn lookup(nom: &str) -> Option<Handler> {
    Some(match nom {
        n if n.starts_with("_$sScs_15bufferingPolicy_") => creer,
        "_$sScs17makeAsyncIteratorScs0C0Vyxq__GyF" => iterateur,
        n if n.starts_with("_$sScs8IteratorV4next9isolation") => suivant,
        n if n.starts_with("_$sScs12ContinuationV5yield") => produire,
        n if n.starts_with("_$sScs12ContinuationV6finish8throwing") => finir,
        n if n.starts_with("_$sScs12ContinuationV13onTermination") => |_| Action::Void,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ATTENTE: Attente = Attente { contexte: 1, reprise: 2, sortie: 3, sortie_erreur: 4 };

    #[test]
    fn values_pushed_before_the_first_read_come_out_in_order() {
        let mut f = Flux::default();
        assert!(f.pousser(vec![1]).is_none());
        assert!(f.pousser(vec![2]).is_none());
        assert!(f.terminer(0).is_none());
        assert_eq!(f.demander(ATTENTE), Some(Livraison::Valeur(vec![1])));
        assert_eq!(f.demander(ATTENTE), Some(Livraison::Valeur(vec![2])));
        assert_eq!(f.demander(ATTENTE), Some(Livraison::Fin));
    }

    #[test]
    fn a_reader_of_an_empty_stream_waits_for_the_next_value() {
        let mut f = Flux::default();
        assert_eq!(f.demander(ATTENTE), None);
        assert_eq!(f.pousser(vec![7]), Some((ATTENTE, Livraison::Valeur(vec![7]))));
        assert!(f.pousser(vec![8]).is_none());
    }

    #[test]
    fn a_failure_is_delivered_once_then_the_stream_is_over() {
        let mut f = Flux::default();
        assert_eq!(f.demander(ATTENTE), None);
        assert_eq!(f.terminer(0x55), Some((ATTENTE, Livraison::Erreur(0x55))));
        assert!(f.pousser(vec![1]).is_none());
        assert_eq!(f.demander(ATTENTE), Some(Livraison::Fin));
    }
}
