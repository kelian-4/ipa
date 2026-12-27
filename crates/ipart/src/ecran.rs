use crate::native::{interpose, Nu};
use crate::profil;
use unicorn_engine::unicorn_const::Prot;
use unicorn_engine::RegisterARM64 as R;

const QUARTZ: &str = "/System/Library/Frameworks/QuartzCore.framework/QuartzCore";
const FONDATION: &str = "/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation";

const IMAGES_PAR_SECONDE: f64 = 60.0;

#[derive(Default, Clone, Copy)]
pub struct Ecran {
    pub ecran: u64,
    mode: u64,
    ecrans: u64,
    modes: u64,
    nom: u64,
    appareil: u64,
    orientation: u64,
}

struct Plume {
    base: u64,
    position: u64,
}

impl Plume {
    fn mots(&mut self, uc: &mut Nu<'_>, mots: &[u64]) -> u64 {
        let adresse = self.base + self.position;
        let octets: Vec<u8> = mots.iter().flat_map(|m| m.to_le_bytes()).collect();
        uc.mem_write(adresse, &octets).ok();
        self.position += (octets.len() as u64).next_multiple_of(16);
        adresse
    }

    fn chaine(&mut self, uc: &mut Nu<'_>, classe: u64, texte: &str) -> u64 {
        let octets = self.base + self.position;
        uc.mem_write(octets, texte.as_bytes()).ok();
        self.position += (texte.len() as u64 + 1).next_multiple_of(16);
        self.mots(uc, &[classe, 0x07c8, octets, texte.len() as u64])
    }
}

fn entier(uc: &mut Nu<'_>, v: u64) -> Option<u64> {
    uc.reg_write(R::X0, v).ok();
    None
}

fn nombre(uc: &mut Nu<'_>, v: f64) -> Option<u64> {
    uc.reg_write(R::X0, v as u64).ok();
    uc.reg_write(R::D0, v.to_bits()).ok();
    None
}

fn rectangle(uc: &mut Nu<'_>) -> Option<u64> {
    for (r, v) in [R::D0, R::D1, R::D2, R::D3].into_iter().zip([0, 0, profil::actif().pixels.0, profil::actif().pixels.1]) {
        uc.reg_write(r, (v as f64).to_bits()).ok();
    }
    None
}

fn taille_nulle(uc: &mut Nu<'_>) -> Option<u64> {
    uc.reg_write(R::D0, 0).ok();
    uc.reg_write(R::D1, 0).ok();
    None
}

fn lui_meme(_: &mut Nu<'_>) -> Option<u64> {
    None
}

type Reponse = fn(&mut Nu<'_>) -> Option<u64>;

const METHODES: &[(&str, Reponse)] = &[
    ("+[CADisplay mainDisplay]", |uc| { let v = uc.get_data().ecran.ecran; entier(uc, v) }),
    ("+[CADisplay displays]", |uc| { let v = uc.get_data().ecran.ecrans; entier(uc, v) }),
    ("-[CADisplay immutableCopy]", lui_meme),
    ("-[CADisplay dealloc]", lui_meme),
    ("-[CADisplay currentMode]", |uc| { let v = uc.get_data().ecran.mode; entier(uc, v) }),
    ("-[CADisplay preferredMode]", |uc| { let v = uc.get_data().ecran.mode; entier(uc, v) }),
    ("-[CADisplay availableModes]", |uc| { let v = uc.get_data().ecran.modes; entier(uc, v) }),
    ("-[CADisplay name]", |uc| { let v = uc.get_data().ecran.nom; entier(uc, v) }),
    ("-[CADisplay uniqueId]", |uc| { let v = uc.get_data().ecran.nom; entier(uc, v) }),
    ("-[CADisplay deviceName]", |uc| { let v = uc.get_data().ecran.appareil; entier(uc, v) }),
    ("-[CADisplay nativeOrientation]", |uc| { let v = uc.get_data().ecran.orientation; entier(uc, v) }),
    ("-[CADisplay currentOrientation]", |uc| { let v = uc.get_data().ecran.orientation; entier(uc, v) }),
    ("-[CADisplay displayId]", |uc| entier(uc, 1)),
    ("-[CADisplay seed]", |uc| entier(uc, 1)),
    ("-[CADisplay connectionSeed]", |uc| entier(uc, 1)),
    ("-[CADisplay isExternal]", |uc| entier(uc, 0)),
    ("-[CADisplay processId]", |uc| entier(uc, 0)),
    ("-[CADisplay tag]", |uc| entier(uc, 0)),
    ("-[CADisplay displayType]", |uc| entier(uc, 0)),
    ("-[CADisplay isCloningSupported]", |uc| entier(uc, 0)),
    ("-[CADisplay isOverscanned]", |uc| entier(uc, 0)),
    ("-[CADisplay overscanAdjustment]", |uc| entier(uc, 0)),
    ("-[CADisplay overscanAmounts]", taille_nulle),
    ("-[CADisplay supportsExtendedColors]", |uc| entier(uc, 1)),
    ("-[CADisplay bounds]", rectangle),
    ("-[CADisplay frame]", rectangle),
    ("-[CADisplay pointScale]", |uc| nombre(uc, profil::actif().echelle)),
    ("-[CADisplay pixelsPerInch]", |uc| nombre(uc, profil::actif().points_par_pouce as f64)),
    ("-[CADisplay refreshRate]", |uc| nombre(uc, IMAGES_PAR_SECONDE)),
    ("-[CADisplay latency]", |uc| nombre(uc, 0.0)),
    ("-[CADisplay isCloned]", |uc| entier(uc, 0)),
    ("-[CADisplay isCloning]", |uc| entier(uc, 0)),
    ("-[CADisplay isReference]", |uc| entier(uc, 0)),
    ("-[CADisplay isReferenceLimited]", |uc| entier(uc, 0)),
    ("-[CADisplay isSupported]", |uc| entier(uc, 1)),
    ("-[CADisplay allowsVirtualModes]", |uc| entier(uc, 0)),
    ("-[CADisplay supportsVariableFrameDuration]", |uc| entier(uc, 0)),
    ("-[CADisplay isForceFixedRateLinksEnabled]", |uc| entier(uc, 0)),
    ("-[CADisplay preferredModeWithCriteria:]", |uc| { let v = uc.get_data().ecran.mode; entier(uc, v) }),
    ("-[CADisplay minimumLogicalScale]", |uc| nombre(uc, profil::actif().echelle)),
    ("-[CADisplay maximumLogicalScale]", |uc| nombre(uc, profil::actif().echelle)),
    ("-[CADisplay hardwareRefreshRate]", |uc| nombre(uc, IMAGES_PAR_SECONDE)),
    ("-[CADisplay heartbeatRate]", |uc| nombre(uc, IMAGES_PAR_SECONDE)),
    ("-[CADisplay minimumFrameDuration]", |uc| nombre(uc, 1.0 / IMAGES_PAR_SECONDE)),
    ("-[CADisplay safeBounds]", rectangle),
    ("-[CADisplayMode _setPreferredUIScale:]", lui_meme),
    ("-[CADynamicFrameRateSource setPaused:]", lui_meme),
    ("-[CADynamicFrameRateSource isPaused]", |uc| entier(uc, 1)),
    ("-[CADynamicFrameRateSource setPreferredFrameRateRange:]", lui_meme),
    ("-[CADynamicFrameRateSource setHighFrameRateReasons:count:]", lui_meme),
    ("-[CADynamicFrameRateSource commitDeadline]", |uc| nombre(uc, 0.0)),
    ("-[CADynamicFrameRateSource commitDeadlineAfterTimestamp:]", lui_meme),
    ("-[CADynamicFrameRateSource shiftFramePhaseBy:]", lui_meme),
    ("-[CADisplayMode width]", |uc| entier(uc, profil::actif().pixels.0)),
    ("-[CADisplayMode height]", |uc| entier(uc, profil::actif().pixels.1)),
    ("-[CADisplayMode refreshRate]", |uc| nombre(uc, IMAGES_PAR_SECONDE)),
    ("-[CADisplayMode preferredScale]", |uc| nombre(uc, profil::actif().echelle)),
    ("-[CADisplayMode colorGamut]", |uc| entier(uc, 0)),
    ("-[CADisplayMode hdrMode]", |uc| entier(uc, 0)),
    ("-[CADisplayMode isVirtual]", |uc| entier(uc, 0)),
    ("-[CADisplayMode isVRR]", |uc| entier(uc, 0)),
    ("-[CADisplayMode pixelAspectRatio]", |uc| nombre(uc, 1.0)),
];

fn contexte_local(uc: &mut Nu<'_>) -> Option<u64> {
    let cache = &uc.get_data().cache;
    cache.find_symbol(QUARTZ, "+[CAContext localContextWithOptions:]")
}

fn aucune_horloge(uc: &mut Nu<'_>) -> Option<u64> {
    uc.reg_write(R::X0, 0).ok();
    None
}

pub fn installer(uc: &mut Nu<'_>) {
    interpose(uc, QUARTZ, "+[CAContext remoteContextWithOptions:]", contexte_local);
    interpose(uc, QUARTZ, "+[CADisplayLink(CAOverrideCreation) _displayLinkWithDisplay:target:selector:skipsOverrides:]", aucune_horloge);
    let classes = [
        (QUARTZ, "_OBJC_CLASS_$_CADisplay"),
        (QUARTZ, "_OBJC_CLASS_$_CADisplayMode"),
        (FONDATION, "_OBJC_CLASS_$_NSConstantArray"),
        (FONDATION, "___CFConstantStringClassReference"),
    ]
    .map(|(image, symbole)| {
        let cache = &uc.get_data().cache;
        cache.find_export(image, symbole).or_else(|| cache.find_symbol(image, symbole))
    });
    let [Some(ecran), Some(mode), Some(tableau), Some(chaine)] = classes else {
        eprintln!("[écran] classes d'affichage absentes du cache");
        return;
    };
    let Some(base) = crate::kernel::alloc_pages(uc, 0x4000, 0) else { return };
    uc.mem_protect(base, 0x4000, Prot::READ | Prot::WRITE).ok();
    let mut p = Plume { base, position: 0 };
    let ecran = p.mots(uc, &[ecran, 0, 0, 0, 0, 0, 0, 0]);
    let mode = p.mots(uc, &[mode, 0, 0, 0, 0, 0, 0, 0]);
    let liste_ecrans = p.mots(uc, &[ecran]);
    let liste_modes = p.mots(uc, &[mode]);
    let ecrans = p.mots(uc, &[tableau, 1, liste_ecrans]);
    let modes = p.mots(uc, &[tableau, 1, liste_modes]);
    let nom = p.chaine(uc, chaine, "LCD");
    let appareil = p.chaine(uc, chaine, "primary");
    let orientation = p.chaine(uc, chaine, "rot:0");
    uc.get_data_mut().ecran = Ecran { ecran, mode, ecrans, modes, nom, appareil, orientation };
    for &(symbole, reponse) in METHODES {
        interpose(uc, QUARTZ, symbole, reponse);
    }
}

#[cfg(test)]
mod tests {
    use super::METHODES;
    use std::collections::HashSet;

    #[test]
    fn les_methodes_d_ecran_sont_uniques_et_couvrent_la_cadence_fixe() {
        let noms: Vec<&str> = METHODES.iter().map(|(n, _)| *n).collect();
        let uniques: HashSet<&str> = noms.iter().copied().collect();
        assert_eq!(noms.len(), uniques.len());
        assert!(uniques.contains("-[CADisplay isForceFixedRateLinksEnabled]"));
    }
}
