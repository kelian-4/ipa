use crate::native::{heap_alloc, interpose, Nu};
use unicorn_engine::RegisterARM64 as R;

const QUARTZ: &str = "/System/Library/Frameworks/QuartzCore.framework/QuartzCore";
const FREQUENCE_TICS: f64 = 24_000_000.0;
const IMAGES_PAR_SECONDE: f64 = 60.0;
const DUREE_IMAGE: f64 = 1.0 / IMAGES_PAR_SECONDE;

#[derive(Clone, Debug)]
struct Lien {
    objet: u64,
    cible: u64,
    selecteur: u64,
    fil: usize,
    boucle: u64,
    mode: u64,
    retenu: bool,
    en_pause: bool,
    dans_boucle: bool,
    valide: bool,
    intervalle: u64,
    cadence: i64,
    compteur: u64,
    horodatage: f64,
    prochain: f64,
    priorite: i64,
    info: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Battement {
    pub objet: u64,
    pub cible: u64,
    pub selecteur: u64,
    pub fil: usize,
    pub boucle: u64,
    pub mode: u64,
}

#[derive(Default)]
pub struct Horloge {
    classe_lien: u64,
    port_source: u64,
    sel_add_port: u64,
    message: u64,
    liens: Vec<Lien>,
}

impl Horloge {
    fn enregistrer(&mut self, objet: u64, cible: u64, selecteur: u64, maintenant: f64) {
        self.liens.push(Lien {
            objet,
            cible,
            selecteur,
            fil: 0,
            boucle: 0,
            mode: 0,
            retenu: false,
            en_pause: false,
            dans_boucle: false,
            valide: true,
            intervalle: 1,
            cadence: 0,
            compteur: 0,
            horodatage: maintenant,
            prochain: maintenant + DUREE_IMAGE,
            priorite: 0,
            info: 0,
        });
    }

    fn lien(&self, objet: u64) -> Option<&Lien> {
        self.liens.iter().find(|l| l.objet == objet)
    }

    fn lien_mut(&mut self, objet: u64) -> Option<&mut Lien> {
        self.liens.iter_mut().find(|l| l.objet == objet)
    }

    fn pas_images(lien: &Lien) -> u64 {
        if lien.cadence > 0 && (lien.cadence as f64) < IMAGES_PAR_SECONDE {
            ((IMAGES_PAR_SECONDE / lien.cadence as f64).round() as u64).max(1)
        } else {
            lien.intervalle.max(1)
        }
    }

    pub fn avancer(&mut self, maintenant: f64) -> Vec<Battement> {
        let mut prets = Vec::new();
        for lien in &mut self.liens {
            if !lien.valide || !lien.dans_boucle || lien.en_pause || lien.cible == 0 || lien.selecteur == 0 {
                continue;
            }
            if lien.fil != 0 && lien.boucle == 0 {
                continue;
            }
            let pas = Self::pas_images(lien);
            lien.compteur += 1;
            if lien.compteur % pas == 0 {
                lien.horodatage = maintenant;
                lien.prochain = maintenant + DUREE_IMAGE * pas as f64;
                prets.push(Battement {
                    objet: lien.objet,
                    cible: lien.cible,
                    selecteur: lien.selecteur,
                    fil: lien.fil,
                    boucle: lien.boucle,
                    mode: lien.mode,
                });
            }
        }
        prets
    }
}

fn temps_courant(uc: &Nu<'_>) -> f64 {
    uc.get_data().ticks as f64 / FREQUENCE_TICS
}

fn creer_lien(uc: &mut Nu<'_>) -> Option<u64> {
    let cible = uc.reg_read(R::X3).unwrap_or(0);
    let selecteur = uc.reg_read(R::X4).unwrap_or(0);
    let classe = uc.get_data().horloge.classe_lien;
    if classe == 0 || cible == 0 || selecteur == 0 {
        uc.reg_write(R::X0, 0).ok();
        return None;
    }
    let objet = heap_alloc(uc, 64);
    uc.mem_write(objet, &classe.to_le_bytes()).ok();
    let maintenant = temps_courant(uc);
    uc.get_data_mut().horloge.enregistrer(objet, cible, selecteur, maintenant);
    uc.reg_write(R::X0, objet).ok();
    None
}

fn ajouter_boucle(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let boucle = uc.reg_read(R::X2).unwrap_or(0);
    let mode = uc.reg_read(R::X3).unwrap_or(0);
    let fil = uc.get_data().courant;
    if let Some(l) = uc.get_data_mut().horloge.lien_mut(objet) {
        if l.valide {
            l.dans_boucle = true;
            l.fil = fil;
            l.boucle = boucle;
            l.mode = mode;
        }
    }
    let h = &uc.get_data().horloge;
    let (port, sel, msg) = (h.port_source, h.sel_add_port, h.message);
    if boucle != 0 && mode != 0 && port != 0 && sel != 0 && msg != 0 {
        uc.reg_write(R::X0, boucle).ok();
        uc.reg_write(R::X1, sel).ok();
        uc.reg_write(R::X2, port).ok();
        uc.reg_write(R::X3, mode).ok();
        return Some(msg);
    }
    None
}

fn retirer_boucle(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    if let Some(l) = uc.get_data_mut().horloge.lien_mut(objet) {
        l.dans_boucle = false;
    }
    None
}

fn invalider(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    if let Some(l) = uc.get_data_mut().horloge.lien_mut(objet) {
        l.valide = false;
        l.dans_boucle = false;
    }
    None
}

fn definir_pause(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let pause = (uc.reg_read(R::X2).unwrap_or(0) & 1) != 0;
    if let Some(l) = uc.get_data_mut().horloge.lien_mut(objet) {
        l.en_pause = pause;
    }
    None
}

fn est_en_pause(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let v = uc.get_data().horloge.lien(objet).map_or(1, |l| u64::from(l.en_pause));
    uc.reg_write(R::X0, v).ok();
    None
}

fn lire_horodatage(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let v = uc.get_data().horloge.lien(objet).map_or_else(|| temps_courant(uc), |l| l.horodatage);
    uc.reg_write(R::D0, v.to_bits()).ok();
    None
}

fn lire_prochain(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let v = uc.get_data().horloge.lien(objet).map_or_else(|| temps_courant(uc) + DUREE_IMAGE, |l| l.prochain);
    uc.reg_write(R::D0, v.to_bits()).ok();
    None
}

fn lire_duree(uc: &mut Nu<'_>) -> Option<u64> {
    uc.reg_write(R::D0, DUREE_IMAGE.to_bits()).ok();
    None
}

fn lire_frequence(uc: &mut Nu<'_>) -> Option<u64> {
    uc.reg_write(R::D0, IMAGES_PAR_SECONDE.to_bits()).ok();
    None
}

fn definir_intervalle(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let n = uc.reg_read(R::X2).unwrap_or(1).max(1);
    if let Some(l) = uc.get_data_mut().horloge.lien_mut(objet) {
        l.intervalle = n;
    }
    None
}

fn lire_intervalle(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let v = uc.get_data().horloge.lien(objet).map_or(1, |l| l.intervalle);
    uc.reg_write(R::X0, v).ok();
    None
}

fn definir_cadence(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let fps = uc.reg_read(R::X2).unwrap_or(0) as i64;
    if let Some(l) = uc.get_data_mut().horloge.lien_mut(objet) {
        l.cadence = fps;
    }
    None
}

fn lire_cadence(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let v = uc.get_data().horloge.lien(objet).map_or(0, |l| l.cadence as u64);
    uc.reg_write(R::X0, v).ok();
    None
}

fn definir_priorite(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let p = uc.reg_read(R::X2).unwrap_or(0) as i64;
    if let Some(l) = uc.get_data_mut().horloge.lien_mut(objet) {
        l.priorite = p;
    }
    None
}

fn lire_priorite(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let v = uc.get_data().horloge.lien(objet).map_or(0, |l| l.priorite as u64);
    uc.reg_write(R::X0, v).ok();
    None
}

fn definir_info(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let info = uc.reg_read(R::X2).unwrap_or(0);
    if let Some(l) = uc.get_data_mut().horloge.lien_mut(objet) {
        l.info = info;
    }
    None
}

fn lire_info(uc: &mut Nu<'_>) -> Option<u64> {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let v = uc.get_data().horloge.lien(objet).map_or(0, |l| l.info);
    uc.reg_write(R::X0, v).ok();
    None
}

fn lire_ecran(uc: &mut Nu<'_>) -> Option<u64> {
    let ecran = uc.get_data().ecran.ecran;
    uc.reg_write(R::X0, ecran).ok();
    None
}

fn lire_plage_cadence(uc: &mut Nu<'_>) -> Option<u64> {
    let f = (IMAGES_PAR_SECONDE as f32).to_bits() as u64;
    uc.reg_write(R::S0, f).ok();
    uc.reg_write(R::S1, f).ok();
    uc.reg_write(R::S2, f).ok();
    None
}

fn rien(_: &mut Nu<'_>) -> Option<u64> {
    None
}

fn zero(uc: &mut Nu<'_>) -> Option<u64> {
    uc.reg_write(R::X0, 0).ok();
    None
}

type Reponse = fn(&mut Nu<'_>) -> Option<u64>;

const METHODES: &[(&str, Reponse)] = &[
    ("+[CADisplayLink(CAOverrideCreation) _displayLinkWithDisplay:target:selector:skipsOverrides:]", creer_lien),
    ("-[CADisplayLink addToRunLoop:forMode:]", ajouter_boucle),
    ("-[CADisplayLink removeFromRunLoop:forMode:]", retirer_boucle),
    ("-[CADisplayLink invalidate]", invalider),
    ("-[CADisplayLink dealloc]", invalider),
    ("-[CADisplayLink setPaused:]", definir_pause),
    ("-[CADisplayLink isPaused]", est_en_pause),
    ("-[CADisplayLink timestamp]", lire_horodatage),
    ("-[CADisplayLink targetTimestamp]", lire_prochain),
    ("-[CADisplayLink duration]", lire_duree),
    ("-[CADisplayLink(CADisplayLinkPrivate) minimumFrameDuration]", lire_duree),
    ("-[CADisplayLink(CADisplayLinkPrivate) heartbeatRate]", lire_frequence),
    ("-[CADisplayLink(CADisplayLinkPrivate) maximumRefreshRate]", lire_frequence),
    ("-[CADisplayLink(CADisplayLinkPrivate) actualFramesPerSecond]", lire_frequence),
    ("-[CADisplayLink setFrameInterval:]", definir_intervalle),
    ("-[CADisplayLink frameInterval]", lire_intervalle),
    ("-[CADisplayLink setPreferredFramesPerSecond:]", definir_cadence),
    ("-[CADisplayLink preferredFramesPerSecond]", lire_cadence),
    ("-[CADisplayLink setPreferredFrameRateRange:]", rien),
    ("-[CADisplayLink preferredFrameRateRange]", lire_plage_cadence),
    ("-[CADisplayLink setPriority:]", definir_priorite),
    ("-[CADisplayLink priority]", lire_priorite),
    ("-[CADisplayLink(CADisplayLinkPrivate) setUserInfo:]", definir_info),
    ("-[CADisplayLink(CADisplayLinkPrivate) userInfo]", lire_info),
    ("-[CADisplayLink(CADisplayLinkPrivate) display]", lire_ecran),
    ("-[CADisplayLink(CADisplayLinkPrivate) setHighFrameRateReason:]", rien),
    ("-[CADisplayLink(CADisplayLinkPrivate) setHighFrameRateReasons:count:]", rien),
    ("-[CADisplayLink(CADisplayLinkPrivate) highFrameRateReason]", zero),
    ("-[CADisplayLink _swapToDisplay:]", rien),
];

pub fn installer(uc: &mut Nu<'_>) {
    let cache = &uc.get_data().cache;
    let classe = cache
        .find_export(QUARTZ, "_OBJC_CLASS_$_CADisplayLink")
        .or_else(|| cache.find_symbol(QUARTZ, "_OBJC_CLASS_$_CADisplayLink"))
        .unwrap_or(0);
    uc.get_data_mut().horloge.classe_lien = classe;
    for &(symbole, reponse) in METHODES {
        interpose(uc, QUARTZ, symbole, reponse);
    }
}

pub(super) fn preparer_source(pont: &super::Pont, uc: &mut Nu<'static>) {
    let classe = pont.classe(uc, "NSMachPort");
    let port = pont.envoyer(uc, classe, "port", &[]);
    if port != 0 {
        pont.envoyer(uc, port, "retain", &[]);
    }
    let texte = pont.texte(uc, "addPort:forMode:");
    let sel = pont.appeler(uc, pont.selecteur, &[texte]);
    let h = &mut uc.get_data_mut().horloge;
    h.port_source = port;
    h.sel_add_port = sel;
    h.message = pont.message;
}

pub(super) fn battre(pont: &super::Pont, uc: &mut Nu<'static>) {
    const FONDATION: &str = "/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation";
    let maintenant = temps_courant(uc);
    let appels = uc.get_data_mut().horloge.avancer(maintenant);
    let reveil = uc.get_data().cache.find_export(FONDATION, "_CFRunLoopWakeUp");
    let mode_commun = uc
        .get_data()
        .cache
        .find_export(FONDATION, "_kCFRunLoopCommonModes")
        .map(|a| crate::native::lire_mot(uc, a))
        .unwrap_or(0);
    for b in appels {
        let etat = uc.get_data().horloge.lien(b.objet).map(|l| (l.valide && l.dans_boucle && !l.en_pause, l.retenu));
        let Some((actif, retenu)) = etat else {
            continue;
        };
        if !actif {
            continue;
        }
        if b.fil == 0 {
            pont.appeler(uc, pont.message, &[b.cible, b.selecteur, b.objet]);
            continue;
        }
        if b.boucle == 0 {
            continue;
        }
        if !retenu {
            pont.envoyer(uc, b.objet, "retain", &[]);
            if let Some(l) = uc.get_data_mut().horloge.lien_mut(b.objet) {
                l.retenu = true;
            }
        }
        let mode = if b.mode != 0 { b.mode } else { mode_commun };
        if mode == 0 {
            continue;
        }
        let tableau = pont.classe(uc, "NSArray");
        let modes = pont.envoyer(uc, tableau, "arrayWithObject:", &[mode]);
        if modes == 0 {
            continue;
        }
        pont.envoyer(uc, b.boucle, "performSelector:target:argument:order:modes:", &[b.selecteur, b.cible, b.objet, 0, modes]);
        let cf = pont.envoyer(uc, b.boucle, "getCFRunLoop", &[]);
        if cf != 0 {
            if let Some(w) = reveil {
                pont.appeler(uc, w, &[cf]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Battement, Horloge, DUREE_IMAGE};

    #[test]
    fn un_lien_actif_bat_selon_sa_cadence_et_s_arrete_en_pause_ou_invalide() {
        let mut h = Horloge::default();
        h.enregistrer(0x100, 0x200, 0x300, 1.0);
        assert!(h.avancer(1.0 + DUREE_IMAGE).is_empty());
        h.lien_mut(0x100).unwrap().dans_boucle = true;
        let attendu = vec![Battement { objet: 0x100, cible: 0x200, selecteur: 0x300, fil: 0, boucle: 0, mode: 0 }];
        assert_eq!(h.avancer(1.0 + DUREE_IMAGE), attendu);
        h.lien_mut(0x100).unwrap().en_pause = true;
        assert!(h.avancer(1.0 + 2.0 * DUREE_IMAGE).is_empty());
        h.lien_mut(0x100).unwrap().en_pause = false;
        h.lien_mut(0x100).unwrap().intervalle = 2;
        assert_eq!(h.avancer(1.0 + 3.0 * DUREE_IMAGE), attendu);
        assert!(h.avancer(1.0 + 4.0 * DUREE_IMAGE).is_empty());
        assert_eq!(h.avancer(1.0 + 5.0 * DUREE_IMAGE), attendu);
        h.lien_mut(0x100).unwrap().valide = false;
        assert!(h.avancer(1.0 + 6.0 * DUREE_IMAGE).is_empty());
    }

    #[test]
    fn un_lien_de_fil_secondaire_bat_sur_sa_boucle_et_pas_sans_boucle() {
        let mut h = Horloge::default();
        h.enregistrer(0x10, 0x20, 0x30, 1.0);
        let l = h.lien_mut(0x10).unwrap();
        l.dans_boucle = true;
        l.fil = 2;
        assert!(h.avancer(1.0 + DUREE_IMAGE).is_empty());
        let l = h.lien_mut(0x10).unwrap();
        l.boucle = 0x40;
        l.mode = 0x50;
        assert_eq!(
            h.avancer(1.0 + 2.0 * DUREE_IMAGE),
            vec![Battement { objet: 0x10, cible: 0x20, selecteur: 0x30, fil: 2, boucle: 0x40, mode: 0x50 }]
        );
    }

    #[test]
    fn les_horodatages_avancent_d_une_image() {
        let mut h = Horloge::default();
        h.enregistrer(0x10, 0x20, 0x30, 5.0);
        h.lien_mut(0x10).unwrap().dans_boucle = true;
        h.avancer(5.5);
        let l = h.lien(0x10).unwrap();
        assert!((l.horodatage - 5.5).abs() < 1e-9);
        assert!((l.prochain - (5.5 + DUREE_IMAGE)).abs() < 1e-9);
    }
}
