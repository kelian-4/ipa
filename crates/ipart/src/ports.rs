use std::collections::{HashMap, HashSet, VecDeque};

const FILE_MAX: usize = 64;

#[derive(Default)]
pub struct Ports {
    locaux: HashSet<u32>,
    ensembles: HashMap<u32, Vec<u32>>,
    files: HashMap<u32, VecDeque<Vec<u8>>>,
    minuteries: HashMap<u32, u64>,
}

impl Ports {
    pub fn allouer(&mut self, nom: u32) {
        self.locaux.insert(nom);
    }

    pub fn detruire(&mut self, nom: u32) {
        self.locaux.remove(&nom);
        self.ensembles.remove(&nom);
        self.files.remove(&nom);
        self.minuteries.remove(&nom);
        for membres in self.ensembles.values_mut() {
            membres.retain(|m| *m != nom);
        }
    }

    pub fn inserer(&mut self, membre: u32, ensemble: u32) {
        let membres = self.ensembles.entry(ensemble).or_default();
        if !membres.contains(&membre) {
            membres.push(membre);
        }
    }

    pub fn extraire(&mut self, membre: u32, ensemble: u32) {
        if let Some(membres) = self.ensembles.get_mut(&ensemble) {
            membres.retain(|m| *m != membre);
        }
    }

    pub fn est_local(&self, nom: u32) -> bool {
        self.locaux.contains(&nom)
    }

    pub fn poster(&mut self, destination: u32, message: Vec<u8>) -> bool {
        if !self.est_local(destination) {
            return false;
        }
        let file = self.files.entry(destination).or_default();
        if file.len() < FILE_MAX {
            file.push_back(message);
        }
        true
    }

    pub fn a_un_message(&self, nom: u32) -> bool {
        match self.ensembles.get(&nom) {
            Some(membres) => membres.iter().any(|port| self.files.get(port).is_some_and(|f| !f.is_empty())),
            None => self.files.get(&nom).is_some_and(|f| !f.is_empty()),
        }
    }

    pub fn prendre(&mut self, nom: u32) -> Option<(u32, Vec<u8>)> {
        let candidats = match self.ensembles.get(&nom) {
            Some(membres) => membres.clone(),
            None => vec![nom],
        };
        candidats.into_iter().find_map(|port| self.files.get_mut(&port).and_then(VecDeque::pop_front).map(|m| (port, m)))
    }

    pub fn armer(&mut self, nom: u32, echeance: u64) {
        self.minuteries.insert(nom, echeance);
    }

    pub fn desarmer(&mut self, nom: u32) {
        self.minuteries.remove(&nom);
    }

    pub fn sonner(&mut self, maintenant: u64) -> bool {
        let echues: Vec<u32> = self.minuteries.iter().filter(|(_, &echeance)| echeance <= maintenant).map(|(&nom, _)| nom).collect();
        let mut livre = false;
        for nom in echues {
            self.minuteries.remove(&nom);
            let mut message = vec![0u8; TAILLE_SONNERIE];
            message[..24].copy_from_slice(&entete_recu(COPIE_EMISSION, TAILLE_SONNERIE as u32, 0, nom, 0, 0));
            livre |= self.poster(nom, message);
        }
        livre
    }

    pub fn minuteries_armees(&self) -> usize {
        self.minuteries.len()
    }
}

const TAILLE_SONNERIE: usize = 48;
const COPIE_EMISSION: u32 = 19;

pub fn entete_recu(bits: u32, taille: u32, reponse: u32, port: u32, bon: u32, id: u32) -> [u8; 24] {
    let recus = (bits & 0x8000_0000) | ((bits >> 8) & 0xff) | ((bits & 0xff) << 8);
    let mut entete = [0u8; 24];
    for (i, mot) in [recus, taille, reponse, port, bon, id].into_iter().enumerate() {
        entete[i * 4..i * 4 + 4].copy_from_slice(&mot.to_le_bytes());
    }
    entete
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_message_poste_sur_un_membre_est_recu_par_l_ensemble() {
        let mut p = Ports::default();
        p.allouer(0x1603);
        p.inserer(0x1603, 0x1a03);
        assert!(p.poster(0x1603, vec![1]));
        assert_eq!(p.prendre(0x1a03), Some((0x1603, vec![1])));
        assert_eq!(p.prendre(0x1a03), None);
    }

    #[test]
    fn une_minuterie_sonne_une_fois_a_son_echeance() {
        let mut p = Ports::default();
        p.allouer(0x1603);
        p.armer(0x1603, 100);
        assert!(!p.sonner(99));
        assert!(p.sonner(100));
        assert!(!p.sonner(101));
        let (port, message) = p.prendre(0x1603).unwrap();
        assert_eq!((port, message.len()), (0x1603, 48));
        assert_eq!(u32::from_le_bytes(message[12..16].try_into().unwrap()), 0x1603);
    }

    #[test]
    fn un_port_distant_refuse_le_message() {
        let mut p = Ports::default();
        assert!(!p.poster(0x303, vec![1]));
    }

    #[test]
    fn un_port_extrait_ou_detruit_ne_livre_plus_a_l_ensemble() {
        let mut p = Ports::default();
        p.allouer(1);
        p.allouer(2);
        p.inserer(1, 9);
        p.inserer(2, 9);
        p.poster(1, vec![1]);
        p.poster(2, vec![2]);
        p.extraire(1, 9);
        p.detruire(2);
        assert_eq!(p.prendre(9), None);
        assert_eq!(p.prendre(1), Some((1, vec![1])));
    }

    #[test]
    fn l_entete_recu_echange_les_dispositions() {
        let e = entete_recu(0x0013, 24, 0, 0x1603, 0, 7);
        assert_eq!(u32::from_le_bytes(e[0..4].try_into().unwrap()), 0x1300);
        assert_eq!(u32::from_le_bytes(e[12..16].try_into().unwrap()), 0x1603);
    }

    #[test]
    fn un_port_ou_ensemble_signale_ses_messages_en_attente() {
        let mut p = Ports::default();
        p.allouer(1);
        p.allouer(2);
        p.inserer(2, 9);
        assert!(!p.a_un_message(1));
        assert!(!p.a_un_message(9));
        p.poster(1, vec![1]);
        assert!(p.a_un_message(1));
        assert!(!p.a_un_message(9));
        p.poster(2, vec![2]);
        assert!(p.a_un_message(9));
        assert!(p.prendre(9).is_some());
        assert!(!p.a_un_message(9));
    }
}
