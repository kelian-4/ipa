use std::collections::{HashMap, HashSet, VecDeque};

pub const TAILLE_EVENEMENT: usize = 72;

const FILTRE_BOUCLE: i16 = -17;
const EV_DELETE: u16 = 2;
const NOTE_DEMANDE_FIL: u32 = 1;
const NOTE_ATTENTE: u32 = 4;
const NOTE_REVEIL: u32 = 8;

#[derive(Debug, PartialEq)]
pub enum Effet {
    Aucun,
    Attendre(u64),
    Reveiller(u64),
}

#[derive(Default)]
pub struct Boucles {
    demandes: VecDeque<(u64, [u8; TAILLE_EVENEMENT])>,
    reveils: HashSet<(u64, u64)>,
    attentes: HashMap<u64, u64>,
}

impl Boucles {
    pub fn appliquer(&mut self, boucle: u64, evenement: &[u8; TAILLE_EVENEMENT]) -> Effet {
        let ident = u64::from_le_bytes(evenement[0..8].try_into().unwrap_or_default());
        let filtre = i16::from_le_bytes([evenement[8], evenement[9]]);
        let drapeaux = u16::from_le_bytes([evenement[10], evenement[11]]);
        let notes = u32::from_le_bytes(evenement[24..28].try_into().unwrap_or_default());
        if filtre != FILTRE_BOUCLE {
            return Effet::Aucun;
        }
        if drapeaux & EV_DELETE != 0 && notes & (NOTE_ATTENTE | NOTE_REVEIL) != 0 {
            self.reveils.remove(&(boucle, ident));
            return self.reveiller(boucle, ident);
        }
        if notes & NOTE_REVEIL != 0 {
            self.reveils.insert((boucle, ident));
            return self.reveiller(boucle, ident);
        }
        if notes & NOTE_ATTENTE != 0 {
            if self.reveils.remove(&(boucle, ident)) {
                return Effet::Aucun;
            }
            self.attentes.insert(ident, boucle);
            return Effet::Attendre(ident);
        }
        if notes & NOTE_DEMANDE_FIL != 0 {
            self.demandes.retain(|(b, _)| *b != boucle);
            if drapeaux & EV_DELETE == 0 {
                self.demandes.push_back((boucle, *evenement));
            }
        }
        Effet::Aucun
    }

    fn reveiller(&mut self, boucle: u64, ident: u64) -> Effet {
        if self.attentes.get(&ident).is_some_and(|&b| b != boucle) {
            return Effet::Aucun;
        }
        self.attentes.remove(&ident);
        Effet::Reveiller(ident)
    }

    pub fn consommer_reveil(&mut self, boucle: u64, ident: u64) {
        self.reveils.remove(&(boucle, ident));
    }

    pub fn prochaine(&mut self) -> Option<(u64, [u8; TAILLE_EVENEMENT])> {
        self.demandes.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evenement(ident: u64, drapeaux: u16, notes: u32) -> [u8; TAILLE_EVENEMENT] {
        let mut e = [0u8; TAILLE_EVENEMENT];
        e[0..8].copy_from_slice(&ident.to_le_bytes());
        e[8..10].copy_from_slice(&FILTRE_BOUCLE.to_le_bytes());
        e[10..12].copy_from_slice(&drapeaux.to_le_bytes());
        e[24..28].copy_from_slice(&notes.to_le_bytes());
        e
    }

    #[test]
    fn une_demande_de_fil_est_retenue_une_fois_puis_annulable() {
        let mut b = Boucles::default();
        let e = evenement(7, 5, 0x111);
        b.appliquer(7, &e);
        b.appliquer(7, &e);
        assert_eq!(b.prochaine(), Some((7, e)));
        assert_eq!(b.prochaine(), None);
        b.appliquer(7, &e);
        b.appliquer(7, &evenement(7, 6, 0x21));
        assert_eq!(b.prochaine(), None);
    }

    #[test]
    fn la_suppression_d_un_attendeur_efface_son_reveil() {
        let mut b = Boucles::default();
        b.appliquer(1, &evenement(0x203, 9, 0x88));
        b.appliquer(1, &evenement(0x203, 6, 0x28));
        assert_eq!(b.appliquer(1, &evenement(0x203, 9, 4)), Effet::Attendre(0x203));
    }

    #[test]
    fn un_reveil_arrive_avant_l_attente_ne_bloque_pas() {
        let mut b = Boucles::default();
        assert_eq!(b.appliquer(1, &evenement(0x303, 9, 0x88)), Effet::Reveiller(0x303));
        assert_eq!(b.appliquer(1, &evenement(0x303, 9, 4)), Effet::Aucun);
        assert_eq!(b.appliquer(1, &evenement(0x303, 9, 4)), Effet::Attendre(0x303));
    }

    #[test]
    fn un_reveil_ne_vaut_que_pour_sa_boucle() {
        let mut b = Boucles::default();
        assert_eq!(b.appliquer(1, &evenement(0x403, 9, 4)), Effet::Attendre(0x403));
        assert_eq!(b.appliquer(2, &evenement(0x403, 9, 0x88)), Effet::Aucun);
        assert_eq!(b.appliquer(1, &evenement(0x403, 9, 0x88)), Effet::Reveiller(0x403));
        assert_eq!(b.appliquer(2, &evenement(0x403, 9, 4)), Effet::Aucun);
    }
}
