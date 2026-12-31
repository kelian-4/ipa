mod composition;
pub mod horloge;

use crate::native::Nu;
use unicorn_engine::RegisterARM64 as R;

const NOEUDS_MAX: usize = 600;
const PROFONDEUR_MAX: usize = 24;

struct Pont {
    message: u64,
    selecteur: u64,
    classe: u64,
    nom_classe: u64,
    classe_de: u64,
    tampon: u64,
    retour: u64,
}

impl Pont {
    fn ouvrir(uc: &mut Nu<'static>) -> Option<Pont> {
        const OBJC: &str = "/usr/lib/libobjc.A.dylib";
        let symbole = |uc: &Nu<'static>, image: &str, nom: &str| uc.get_data().cache.find_export(image, nom);
        Some(Pont {
            message: symbole(uc, "/usr/lib/objc/libobjcMsgSend.dylib", "_objc_msgSend")?,
            selecteur: symbole(uc, OBJC, "_sel_registerName")?,
            classe: symbole(uc, OBJC, "_objc_getClass")?,
            nom_classe: symbole(uc, OBJC, "_class_getName")?,
            classe_de: symbole(uc, OBJC, "_object_getClass")?,
            tampon: crate::native::heap_alloc(uc, 256),
            retour: crate::native::adresse_ret(uc),
        })
    }

    fn appeler(&self, uc: &mut Nu<'static>, fonction: u64, arguments: &[u64]) -> u64 {
        crate::native::revenir_au_principal(uc);
        let sp_avant = uc.reg_read(R::SP).unwrap_or(0);
        let fp_avant = uc.reg_read(R::X29).unwrap_or(0);
        for (registre, valeur) in [R::X0, R::X1, R::X2, R::X3, R::X4, R::X5, R::X6, R::X7].into_iter().zip(arguments) {
            uc.reg_write(registre, *valeur).ok();
        }
        uc.reg_write(R::LR, self.retour).ok();
        let secondes = std::env::var("IPART_NATIVE_SECONDES").ok().and_then(|v| v.parse().ok()).unwrap_or(600u64);
        uc.emu_start(fonction, self.retour, secondes * 1_000_000, 0).ok();
        let arret = uc.reg_read(R::PC).unwrap_or(0);
        if arret != self.retour {
            println!("[vues] appel interrompu en {arret:#x}");
            let exception = std::mem::take(&mut uc.get_data_mut().exception_en_attente);
            if exception != 0 {
                crate::native::decrire_exception(uc, exception, self.retour, 0);
            } else {
                crate::native::print_stack(uc);
            }
            crate::native::revenir_au_principal(uc);
            uc.reg_write(R::SP, sp_avant).ok();
            uc.reg_write(R::X29, fp_avant).ok();
            return 0;
        }
        uc.reg_read(R::X0).unwrap_or(0)
    }

    fn texte(&self, uc: &mut Nu<'static>, texte: &str) -> u64 {
        uc.mem_write(self.tampon, format!("{texte}\0").as_bytes()).ok();
        self.tampon
    }

    fn chaine_ns(&self, uc: &mut Nu<'static>, texte: &str) -> u64 {
        let octets = crate::native::heap_alloc(uc, texte.len() as u64 + 1);
        uc.mem_write(octets, format!("{texte}\0").as_bytes()).ok();
        let classe = self.classe(uc, "NSString");
        self.envoyer(uc, classe, "stringWithUTF8String:", &[octets])
    }

    fn envoyer(&self, uc: &mut Nu<'static>, cible: u64, nom: &str, arguments: &[u64]) -> u64 {
        if cible == 0 {
            return 0;
        }
        let pointeur = self.texte(uc, nom);
        let selecteur = self.appeler(uc, self.selecteur, &[pointeur]);
        let mut tous = vec![cible, selecteur];
        tous.extend_from_slice(arguments);
        self.appeler(uc, self.message, &tous)
    }

    fn poser_quatre_reels(&self, uc: &mut Nu<'static>, cible: u64, message: &str, valeurs: [f64; 4]) {
        let pointeur = self.texte(uc, message);
        let selecteur = self.appeler(uc, self.selecteur, &[pointeur]);
        for (registre, valeur) in [R::D0, R::D1, R::D2, R::D3].into_iter().zip(valeurs) {
            uc.reg_write(registre, valeur.to_bits()).ok();
        }
        self.appeler(uc, self.message, &[cible, selecteur]);
    }

    fn envoyer_reel(&self, uc: &mut Nu<'static>, cible: u64, message: &str, valeur: f64) -> u64 {
        self.envoyer_reel_args(uc, cible, message, valeur, &[])
    }

    fn envoyer_reel_args(&self, uc: &mut Nu<'static>, cible: u64, message: &str, valeur: f64, arguments: &[u64]) -> u64 {
        if cible == 0 {
            return 0;
        }
        let pointeur = self.texte(uc, message);
        let selecteur = self.appeler(uc, self.selecteur, &[pointeur]);
        uc.reg_write(R::D0, valeur.to_bits()).ok();
        let mut tous = vec![cible, selecteur];
        tous.extend_from_slice(arguments);
        self.appeler(uc, self.message, &tous)
    }

    fn envoyer_point(&self, uc: &mut Nu<'static>, cible: u64, message: &str, x: f64, y: f64, arguments: &[u64]) -> u64 {
        if cible == 0 {
            return 0;
        }
        let pointeur = self.texte(uc, message);
        let selecteur = self.appeler(uc, self.selecteur, &[pointeur]);
        uc.reg_write(R::D0, x.to_bits()).ok();
        uc.reg_write(R::D1, y.to_bits()).ok();
        let mut tous = vec![cible, selecteur];
        tous.extend_from_slice(arguments);
        self.appeler(uc, self.message, &tous)
    }

    fn repond(&self, uc: &mut Nu<'static>, cible: u64, nom: &str) -> bool {
        let pointeur = self.texte(uc, nom);
        let selecteur = self.appeler(uc, self.selecteur, &[pointeur]);
        self.envoyer(uc, cible, "respondsToSelector:", &[selecteur]) & 1 != 0
    }

    fn classe(&self, uc: &mut Nu<'static>, nom: &str) -> u64 {
        let pointeur = self.texte(uc, nom);
        self.appeler(uc, self.classe, &[pointeur])
    }

    fn nom_de(&self, uc: &mut Nu<'static>, objet: u64) -> String {
        if objet == 0 {
            return "nil".into();
        }
        let classe = self.appeler(uc, self.classe_de, &[objet]);
        let nom = self.appeler(uc, self.nom_classe, &[classe]);
        crate::native::lire_texte(uc, nom).iter().map(|&c| c as char).collect()
    }

    fn rectangle(&self, uc: &mut Nu<'static>, cible: u64, nom: &str) -> [f64; 4] {
        self.envoyer(uc, cible, nom, &[]);
        [R::D0, R::D1, R::D2, R::D3].map(|r| f64::from_bits(uc.reg_read(r).unwrap_or(0)))
    }

    fn reel(&self, uc: &mut Nu<'static>, cible: u64, nom: &str) -> f64 {
        self.envoyer(uc, cible, nom, &[]);
        f64::from_bits(uc.reg_read(R::D0).unwrap_or(0))
    }

    fn visible(&self, uc: &mut Nu<'static>, fenetre: u64) -> bool {
        self.envoyer(uc, fenetre, "isHidden", &[]) & 1 == 0 && self.reel(uc, fenetre, "alpha") > 0.0
    }

    fn chaine(&self, uc: &mut Nu<'static>, objet: u64) -> Option<String> {
        let longueur = self.envoyer(uc, objet, "length", &[]);
        let brut = self.envoyer(uc, objet, "UTF8String", &[]);
        (brut != 0).then(|| String::from_utf8_lossy(&crate::native::lire_octets(uc, brut, longueur.min(20_000))).into_owned())
    }

    fn elements(&self, uc: &mut Nu<'static>, liste: u64) -> Vec<u64> {
        let nombre = self.envoyer(uc, liste, "count", &[]).min(256);
        (0..nombre).map(|i| self.envoyer(uc, liste, "objectAtIndex:", &[i])).collect()
    }
}

fn bloc_vide(pont: &Pont, uc: &mut Nu<'static>) -> Option<u64> {
    let isa = uc.get_data().cache.find_export("/usr/lib/system/libsystem_blocks.dylib", "__NSConcreteGlobalBlock")?;
    let bloc = crate::native::heap_alloc(uc, 64);
    let descripteur = bloc + 32;
    for (decalage, valeur) in [(0, isa), (8, 0x5000_0000), (16, pont.retour), (24, descripteur), (32, 0), (40, 32)] {
        uc.mem_write(bloc + decalage, &u64::to_le_bytes(valeur)).ok();
    }
    Some(bloc)
}

fn declarer_processus(pont: &Pont, uc: &mut Nu<'static>) {
    let classe = pont.classe(uc, "NSBundle");
    let paquet = pont.envoyer(uc, classe, "mainBundle", &[]);
    let identifiant = pont.envoyer(uc, paquet, "bundleIdentifier", &[]);
    let classe = pont.classe(uc, "RBSProcessIdentity");
    let identite = pont.envoyer(uc, classe, "identityForEmbeddedApplicationIdentifier:", &[identifiant]);
    let classe = pont.classe(uc, "RBSProcessHandle");
    let poignee = pont.envoyer(uc, classe, "alloc", &[]);
    let hote = uc.get_data_mut();
    hote.identite_processus = identite;
    hote.poignee_processus = poignee;
}

fn decrire_appareil(pont: &Pont, uc: &mut Nu<'static>) {
    let classe = pont.classe(uc, "UIDevice");
    let appareil = pont.envoyer(uc, classe, "currentDevice", &[]);
    let idiome = pont.envoyer(uc, appareil, "userInterfaceIdiom", &[]) as i64;
    let modele = pont.envoyer(uc, appareil, "model", &[]);
    let modele = pont.chaine(uc, modele).unwrap_or_default();
    let classe = pont.classe(uc, "UIScreen");
    let ecran = pont.envoyer(uc, classe, "mainScreen", &[]);
    let cadre = pont.rectangle(uc, ecran, "bounds");
    println!("[vues] appareil « {modele} », idiome {idiome}, écran {ecran:#x} {cadre:?}");
}

fn regler_scene(pont: &Pont, uc: &mut Nu<'static>, scene: u64) {
    let classe = pont.classe(uc, "UIScreen");
    let ecran = pont.envoyer(uc, classe, "mainScreen", &[]);
    let configuration = pont.envoyer(uc, ecran, "displayConfiguration", &[]);
    let cadre = pont.rectangle(uc, ecran, "bounds");
    let actuels = pont.envoyer(uc, scene, "settings", &[]);
    let reglages = pont.envoyer(uc, actuels, "mutableCopy", &[]);
    let nom = pont.nom_de(uc, reglages);
    println!("[vues] réglages de scène {nom}, configuration {configuration:#x}");
    pont.envoyer(uc, reglages, "setDisplayConfiguration:", &[configuration]);
    pont.poser_quatre_reels(uc, reglages, "setFrame:", cadre);
    if pont.repond(uc, reglages, "setSafeAreaInsetsPortrait:") {
        pont.poser_quatre_reels(uc, reglages, "setSafeAreaInsetsPortrait:", crate::profil::actif().marges_sures);
    } else {
        println!("[vues] marges sûres non acceptées par les réglages de scène");
    }
    let hauteur_barre = crate::profil::actif().marges_sures[0];
    if pont.repond(uc, reglages, "setDefaultStatusBarHeight:forOrientation:") {
        pont.envoyer_reel_args(uc, reglages, "setDefaultStatusBarHeight:forOrientation:", hauteur_barre, &[1]);
    }
    if pont.repond(uc, reglages, "setStatusBarHeight:") {
        pont.envoyer_reel(uc, reglages, "setStatusBarHeight:", hauteur_barre);
    }
    if pont.repond(uc, reglages, "setStatusBarDisabled:") {
        pont.envoyer(uc, reglages, "setStatusBarDisabled:", &[0]);
    }
    for (message, valeur) in [("setForeground:", 1), ("setInterfaceOrientation:", 1), ("setDeviceOrientation:", 1), ("setUserInterfaceStyle:", 1)] {
        if pont.repond(uc, reglages, message) {
            pont.envoyer(uc, reglages, message, &[valeur]);
        }
    }
    let cle = pont.chaine_ns(uc, "lock_settings");
    let figes = pont.envoyer(uc, reglages, "copy", &[]);
    pont.envoyer(uc, scene, "setValue:forKey:", &[figes, cle]);
}

fn connecter_scene(pont: &Pont, uc: &mut Nu<'static>, application: u64) {
    let identifiant = pont.chaine_ns(uc, "scene-principale");
    let classe = pont.classe(uc, "UIApplicationSceneSpecification");
    let specification = pont.envoyer(uc, classe, "specification", &[]);
    let classe = pont.classe(uc, "FBSScene");
    let scene = pont.envoyer(uc, classe, "pseudoSceneWithIdentifier:specification:", &[identifiant, specification]);
    let classe = pont.classe(uc, "UIApplicationSceneTransitionContext");
    let contexte = pont.envoyer(uc, classe, "new", &[]);
    let espace = pont.envoyer(uc, application, "_workspace", &[]);
    println!("[vues] scène FrontBoard {scene:#x}, contexte {contexte:#x}");
    let Some(bloc) = bloc_vide(pont, uc) else {
        return;
    };
    if scene != 0 {
        regler_scene(pont, uc, scene);
        pont.envoyer(uc, application, "workspace:didCreateScene:withTransitionContext:completion:", &[espace, scene, contexte, bloc]);
    }
}

fn parcourir(pont: &Pont, uc: &mut Nu<'static>, vue: u64, profondeur: usize, restants: &mut usize) {
    if vue == 0 || profondeur > PROFONDEUR_MAX || *restants == 0 {
        return;
    }
    *restants -= 1;
    let nom = pont.nom_de(uc, vue);
    let cadre = pont.rectangle(uc, vue, "frame");
    let cachee = pont.envoyer(uc, vue, "isHidden", &[]) & 1 != 0;
    let texte = if pont.repond(uc, vue, "text") {
        let t = pont.envoyer(uc, vue, "text", &[]);
        pont.chaine(uc, t)
    } else {
        None
    };
    let opacite = pont.reel(uc, vue, "alpha");
    let fond = pont.envoyer(uc, vue, "backgroundColor", &[]);
    let fond = if fond == 0 {
        String::new()
    } else {
        let texte = pont.envoyer(uc, fond, "description", &[]);
        format!(" fond {}", pont.chaine(uc, texte).unwrap_or_default())
    };
    println!("[vue] {}{nom} {cadre:?} alpha={opacite}{fond}{}{}", "  ".repeat(profondeur), if cachee { " cachée" } else { "" }, texte.map(|t| format!(" « {t} »")).unwrap_or_default());
    let enfants = pont.envoyer(uc, vue, "subviews", &[]);
    for enfant in pont.elements(uc, enfants) {
        parcourir(pont, uc, enfant, profondeur + 1, restants);
    }
}

fn decrire_calque(pont: &Pont, uc: &mut Nu<'static>, calque: u64, profondeur: usize, restants: &mut usize) {
    if calque == 0 || profondeur > PROFONDEUR_MAX || *restants == 0 {
        return;
    }
    *restants -= 1;
    let nom = pont.nom_de(uc, calque);
    let cadre = pont.rectangle(uc, calque, "frame");
    let mut traits = String::new();
    if pont.envoyer(uc, calque, "isHidden", &[]) & 1 != 0 {
        traits.push_str(" caché");
    }
    if pont.envoyer(uc, calque, "masksToBounds", &[]) & 1 != 0 {
        traits.push_str(" découpe");
    }
    for selecteur in ["backgroundColor", "contents", "mask"] {
        if pont.envoyer(uc, calque, selecteur, &[]) != 0 {
            traits.push(' ');
            traits.push_str(selecteur);
        }
    }
    for selecteur in ["filters", "compositingFilter", "backgroundFilters"] {
        let valeur = pont.envoyer(uc, calque, selecteur, &[]);
        if valeur != 0 {
            let texte = pont.envoyer(uc, valeur, "description", &[]);
            let texte = pont.chaine(uc, texte).unwrap_or_default().replace('\n', " ");
            traits.push_str(&format!(" {selecteur}={texte}"));
        }
    }
    let opacite = f32::from_bits(pont.reel(uc, calque, "opacity").to_bits() as u32);
    let rayon = pont.reel(uc, calque, "cornerRadius");
    let couleur = pont.envoyer(uc, calque, "backgroundColor", &[]);
    if let Some((rvb, alpha)) = composition::teinte(pont, uc, couleur) {
        traits.push_str(&format!(" couleur={rvb:?}/{alpha}"));
    }
    let cles = pont.envoyer(uc, calque, "animationKeys", &[]);
    if cles != 0 {
        let texte = pont.envoyer(uc, cles, "description", &[]);
        let texte = pont.chaine(uc, texte).unwrap_or_default().replace('\n', " ");
        traits.push_str(&format!(" animations={texte}"));
    }
    let profond = pont.reel(uc, calque, "zPosition");
    if profond != 0.0 {
        traits.push_str(&format!(" z={profond}"));
    }
    if nom.contains("SDF") && pont.repond(uc, calque, "effect") {
        let effet = pont.envoyer(uc, calque, "effect", &[]);
        if effet != 0 {
            traits.push_str(&format!(" effet={}", pont.nom_de(uc, effet)));
            if pont.repond(uc, effet, "color") {
                let couleur = pont.envoyer(uc, effet, "color", &[]);
                traits.push_str(&format!(" couleur-effet={:?}", composition::teinte(pont, uc, couleur)));
            }
        }
    }
    println!("[calque] {}{nom} {cadre:?} opacité={opacite} rayon={rayon}{traits}", "  ".repeat(profondeur));
    let enfants = pont.envoyer(uc, calque, "sublayers", &[]);
    for enfant in pont.elements(uc, enfants) {
        decrire_calque(pont, uc, enfant, profondeur + 1, restants);
    }
}

const CALQUES_MAX: usize = 4000;
const RVBA_PREMULTIPLIE: u64 = 0x4001;

fn dessiner_calques(pont: &Pont, uc: &mut Nu<'static>, calque: u64, restants: &mut usize) {
    if calque == 0 || *restants == 0 {
        return;
    }
    *restants -= 1;
    pont.envoyer(uc, calque, "layoutIfNeeded", &[]);
    pont.envoyer(uc, calque, "displayIfNeeded", &[]);
    let enfants = pont.envoyer(uc, calque, "sublayers", &[]);
    for enfant in pont.elements(uc, enfants) {
        dessiner_calques(pont, uc, enfant, restants);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BatterieHote {
    capacite: i64,
    etat: i64,
}

fn lire_batterie_dans(dossier: &std::path::Path) -> Option<BatterieHote> {
    let entrees = std::fs::read_dir(dossier).ok()?;
    for entree in entrees.flatten() {
        let chemin = entree.path();
        let genre = std::fs::read_to_string(chemin.join("type")).unwrap_or_default();
        if genre.trim() != "Battery" {
            continue;
        }
        let capacite: i64 = std::fs::read_to_string(chemin.join("capacity")).ok()?.trim().parse().ok()?;
        let statut = std::fs::read_to_string(chemin.join("status")).unwrap_or_default();
        let etat = match statut.trim() {
            "Charging" => 1,
            "Full" => 2,
            _ => 0,
        };
        return Some(BatterieHote { capacite: capacite.clamp(0, 100), etat });
    }
    None
}

fn lire_wifi_dans(dossier_net: &std::path::Path, proc_wireless: &std::path::Path) -> Option<i64> {
    let entrees = std::fs::read_dir(dossier_net).ok()?;
    let mut interface = None;
    for entree in entrees.flatten() {
        let chemin = entree.path();
        if chemin.join("wireless").exists() {
            let etat = std::fs::read_to_string(chemin.join("operstate")).unwrap_or_default();
            if etat.trim() == "up" {
                interface = entree.file_name().into_string().ok();
                break;
            }
        }
    }
    let interface = interface?;
    let barres = std::fs::read_to_string(proc_wireless)
        .ok()
        .and_then(|contenu| {
            contenu.lines().find_map(|ligne| {
                let (nom, reste) = ligne.split_once(':')?;
                if nom.trim() != interface {
                    return None;
                }
                let qualite: f64 = reste.split_whitespace().nth(1)?.trim_end_matches('.').parse().ok()?;
                Some(((qualite / 70.0 * 3.0).round() as i64).clamp(1, 3))
            })
        })
        .unwrap_or(3);
    Some(barres)
}

fn style_barre_d_etat(style_ui: i64, sombre: bool) -> u64 {
    match style_ui {
        1 => 1,
        3 => 2,
        _ if sombre => 1,
        _ => 2,
    }
}

fn regler_echelle_calques(pont: &Pont, uc: &mut Nu<'static>, calque: u64, echelle: f64, restants: &mut usize) {
    if calque == 0 || *restants == 0 {
        return;
    }
    *restants -= 1;
    pont.envoyer_reel(uc, calque, "setContentsScale:", echelle);
    let enfants = pont.envoyer(uc, calque, "sublayers", &[]);
    for enfant in pont.elements(uc, enfants) {
        regler_echelle_calques(pont, uc, enfant, echelle, restants);
    }
}

struct BarreDEtat {
    vue: u64,
    formateur: u64,
}

impl BarreDEtat {
    fn creer(pont: &Pont, uc: &mut Nu<'static>) -> Option<BarreDEtat> {
        let classe = pont.classe(uc, "_UIStatusBar");
        if classe == 0 {
            return None;
        }
        let allouee = pont.envoyer(uc, classe, "alloc", &[]);
        let vue = pont.envoyer(uc, allouee, "initWithStyle:", &[2]);
        if vue == 0 {
            return None;
        }
        let profil = crate::profil::actif();
        let largeur = profil.pixels.0 as f64 / profil.echelle;
        let hauteur = profil.marges_sures[0];
        pont.poser_quatre_reels(uc, vue, "setFrame:", [0.0, 0.0, largeur, hauteur]);
        pont.envoyer(uc, vue, "setOrientation:", &[1]);
        pont.envoyer_reel(uc, vue, "setContentScaleFactor:", profil.echelle);
        let cls_fmt = pont.classe(uc, "NSDateFormatter");
        let formateur = pont.envoyer(uc, cls_fmt, "new", &[]);
        if formateur != 0 {
            pont.envoyer(uc, formateur, "setDateStyle:", &[0]);
            pont.envoyer(uc, formateur, "setTimeStyle:", &[1]);
        }
        Some(BarreDEtat { vue, formateur })
    }

    fn donnees(&self, pont: &Pont, uc: &mut Nu<'static>) -> u64 {
        let cls_data = pont.classe(uc, "_UIStatusBarData");
        let donnees = pont.envoyer(uc, cls_data, "new", &[]);
        if donnees == 0 {
            return 0;
        }
        if self.formateur != 0 {
            let cls_date = pont.classe(uc, "NSDate");
            let date = pont.envoyer(uc, cls_date, "date", &[]);
            let texte = pont.envoyer(uc, self.formateur, "stringFromDate:", &[date]);
            let cls_str = pont.classe(uc, "_UIStatusBarDataStringEntry");
            let entree_heure = pont.envoyer(uc, cls_str, "entryWithStringValue:", &[texte]);
            pont.envoyer(uc, donnees, "setTimeEntry:", &[entree_heure]);
            pont.envoyer(uc, donnees, "setShortTimeEntry:", &[entree_heure]);
        }
        let cls_cell = pont.classe(uc, "_UIStatusBarDataCellularEntry");
        if cls_cell != 0 {
            let cell_off = pont.envoyer(uc, cls_cell, "disabledEntry", &[]);
            pont.envoyer(uc, donnees, "setCellularEntry:", &[cell_off]);
            pont.envoyer(uc, donnees, "setSecondaryCellularEntry:", &[cell_off]);
        }
        let cls_wifi = pont.classe(uc, "_UIStatusBarDataWifiEntry");
        if cls_wifi != 0 {
            if let Some(barres) = lire_wifi_dans(std::path::Path::new("/sys/class/net"), std::path::Path::new("/proc/net/wireless")) {
                let wifi = pont.envoyer(uc, cls_wifi, "entry", &[]);
                pont.envoyer(uc, wifi, "setStatus:", &[5]);
                pont.envoyer(uc, wifi, "setType:", &[0]);
                pont.envoyer(uc, wifi, "setDisplayValue:", &[barres as u64]);
                pont.envoyer(uc, donnees, "setWifiEntry:", &[wifi]);
            } else {
                let wifi_off = pont.envoyer(uc, cls_wifi, "disabledEntry", &[]);
                pont.envoyer(uc, donnees, "setWifiEntry:", &[wifi_off]);
            }
        }
        let cls_bat = pont.classe(uc, "_UIStatusBarDataBatteryEntry");
        if cls_bat != 0 {
            if let Some(batterie) = lire_batterie_dans(std::path::Path::new("/sys/class/power_supply")) {
                let bat = pont.envoyer(uc, cls_bat, "entry", &[]);
                pont.envoyer(uc, bat, "setCapacity:", &[batterie.capacite as u64]);
                pont.envoyer(uc, bat, "setState:", &[batterie.etat as u64]);
                pont.envoyer(uc, donnees, "setMainBatteryEntry:", &[bat]);
            } else {
                let bat_off = pont.envoyer(uc, cls_bat, "disabledEntry", &[]);
                pont.envoyer(uc, donnees, "setMainBatteryEntry:", &[bat_off]);
            }
        }
        donnees
    }

    fn preparer(&self, pont: &Pont, uc: &mut Nu<'static>, fenetres: &[u64]) -> Option<u64> {
        let profil = crate::profil::actif();
        let mut cadre = [0.0, 0.0, profil.pixels.0 as f64 / profil.echelle, profil.marges_sures[0]];
        let mut style_ui = 0i64;
        let mut sombre = false;
        for &fenetre in fenetres.iter().rev() {
            let scene = pont.envoyer(uc, fenetre, "windowScene", &[]);
            if scene == 0 {
                continue;
            }
            let traits = pont.envoyer(uc, fenetre, "traitCollection", &[]);
            if traits != 0 && pont.repond(uc, traits, "userInterfaceStyle") {
                sombre = pont.envoyer(uc, traits, "userInterfaceStyle", &[]) == 2;
            }
            let gestionnaire = if pont.repond(uc, scene, "statusBarManager") {
                pont.envoyer(uc, scene, "statusBarManager", &[])
            } else if pont.repond(uc, scene, "_statusBarManager") {
                pont.envoyer(uc, scene, "_statusBarManager", &[])
            } else {
                0
            };
            if gestionnaire != 0 {
                if pont.envoyer(uc, gestionnaire, "statusBarHidden", &[]) & 1 != 0 {
                    return None;
                }
                style_ui = if pont.repond(uc, gestionnaire, "statusBarResolvedStyle") {
                    pont.envoyer(uc, gestionnaire, "statusBarResolvedStyle", &[]) as i64
                } else {
                    pont.envoyer(uc, gestionnaire, "statusBarStyle", &[]) as i64
                };
                let c = pont.rectangle(uc, gestionnaire, "statusBarFrame");
                if c[2] > 0.0 && c[3] > 0.0 && c.iter().all(|v| v.is_finite()) {
                    cadre = c;
                }
                break;
            }
        }
        let style = style_barre_d_etat(style_ui, sombre);
        pont.envoyer(uc, self.vue, "setStyle:", &[style]);
        pont.poser_quatre_reels(uc, self.vue, "setFrame:", cadre);
        pont.envoyer(uc, self.vue, "setOrientation:", &[1]);
        let donnees = self.donnees(pont, uc);
        if donnees != 0 {
            pont.envoyer(uc, self.vue, "updateWithData:", &[donnees]);
        }
        pont.envoyer(uc, self.vue, "setNeedsLayout", &[]);
        pont.envoyer(uc, self.vue, "layoutIfNeeded", &[]);
        let calque = pont.envoyer(uc, self.vue, "layer", &[]);
        let mut restants = CALQUES_MAX;
        regler_echelle_calques(pont, uc, calque, profil.echelle, &mut restants);
        (calque != 0).then_some(calque)
    }
}

struct Graphiques {
    contexte: u64,
    pixels: u64,
    taille: u64,
    hors_champ: Option<Box<Graphiques>>,
}

impl Graphiques {
    fn ouvrir(pont: &Pont, uc: &mut Nu<'static>) -> Option<Graphiques> {
        let mut ecran = Graphiques::creer(pont, uc)?;
        ecran.hors_champ = Some(Box::new(Graphiques::creer(pont, uc)?));
        Some(ecran)
    }

    fn creer(pont: &Pont, uc: &mut Nu<'static>) -> Option<Graphiques> {
        const COREGRAPHICS: &str = "/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
        let [Some(espace), Some(creer), Some(translater), Some(mettre_a_l_echelle)] = ["_CGColorSpaceCreateDeviceRGB", "_CGBitmapContextCreate", "_CGContextTranslateCTM", "_CGContextScaleCTM"].map(|nom| uc.get_data().cache.find_export(COREGRAPHICS, nom)) else {
            println!("[vues] CoreGraphics absent, pas de rendu");
            return None;
        };
        let (largeur, hauteur) = crate::profil::actif().pixels;
        let taille = largeur * hauteur * 4;
        let pixels = crate::kernel::alloc_pages(uc, taille, 0)?;
        let couleurs = pont.appeler(uc, espace, &[]);
        let contexte = pont.appeler(uc, creer, &[pixels, largeur, hauteur, 8, largeur * 4, couleurs, RVBA_PREMULTIPLIE]);
        if contexte == 0 {
            println!("[vues] contexte graphique refusé, pas de rendu");
            return None;
        }
        for (fonction, x, y) in [(translater, 0.0, hauteur as f64), (mettre_a_l_echelle, crate::profil::actif().echelle, -crate::profil::actif().echelle)] {
            uc.reg_write(R::D0, x.to_bits()).ok();
            uc.reg_write(R::D1, f64::to_bits(y)).ok();
            pont.appeler(uc, fonction, &[contexte]);
        }
        Some(Graphiques { contexte, pixels, taille, hors_champ: None })
    }

    fn rendre(&self, pont: &Pont, uc: &mut Nu<'static>, fenetres: &[u64], barre: Option<&BarreDEtat>) -> Option<crate::render::Canvas> {
        uc.mem_write(self.pixels, &vec![0u8; self.taille as usize]).ok();
        for &fenetre in fenetres {
            if !pont.visible(uc, fenetre) {
                continue;
            }
            let calque = pont.envoyer(uc, fenetre, "layer", &[]);
            let mut restants = CALQUES_MAX;
            dessiner_calques(pont, uc, calque, &mut restants);
            if std::env::var_os("IPART_NATIVE_CALQUES").is_some() {
                let mut restants = CALQUES_MAX;
                decrire_calque(pont, uc, calque, 0, &mut restants);
            }
            composition::composer(pont, uc, self, self.hors_champ.as_deref()?, calque)?;
        }
        if let Some(calque) = barre.and_then(|b| b.preparer(pont, uc, fenetres)) {
            let mut restants = CALQUES_MAX;
            dessiner_calques(pont, uc, calque, &mut restants);
            if std::env::var_os("IPART_NATIVE_CALQUES").is_some() {
                let mut restants = CALQUES_MAX;
                decrire_calque(pont, uc, calque, 0, &mut restants);
            }
            composition::composer(pont, uc, self, self.hors_champ.as_deref()?, calque)?;
        }
        self.lire(uc)
    }

    fn lire(&self, uc: &mut Nu<'static>) -> Option<crate::render::Canvas> {
        let mut px = vec![0u8; self.taille as usize];
        uc.mem_read(self.pixels, &mut px).ok()?;
        let (w, h) = (crate::profil::actif().pixels.0 as usize, crate::profil::actif().pixels.1 as usize);
        Some(crate::render::Canvas { w, h, px, scale: crate::profil::actif().echelle as f32, clip: None })
    }

    fn capturer(&self, pont: &Pont, uc: &mut Nu<'static>, fenetres: &[u64], barre: Option<&BarreDEtat>, chemin: &str) {
        let Some(toile) = self.rendre(pont, uc, fenetres, barre) else {
            return;
        };
        let fichier = format!("{chemin}.png");
        match crate::render::save_png(&toile, &fichier) {
            Ok(()) => println!("[vues] capture écrite : {fichier}"),
            Err(erreur) => println!("[vues] capture impossible : {erreur}"),
        }
    }
}

fn reduire(rvba: &[u8], largeur: usize, hauteur: usize, facteur: usize) -> Vec<u32> {
    let mut sortie = Vec::with_capacity((largeur / facteur) * (hauteur / facteur));
    for y in 0..hauteur / facteur {
        for x in 0..largeur / facteur {
            let mut sommes = [0u32; 3];
            for dy in 0..facteur {
                for dx in 0..facteur {
                    let i = ((y * facteur + dy) * largeur + x * facteur + dx) * 4;
                    for (somme, &octet) in sommes.iter_mut().zip(&rvba[i..i + 3]) {
                        *somme += u32::from(octet);
                    }
                }
            }
            let n = (facteur * facteur) as u32;
            sortie.push((sommes[0] / n) << 16 | (sommes[1] / n) << 8 | (sommes[2] / n));
        }
    }
    sortie
}

#[derive(Debug, PartialEq, Eq)]
enum ActionClavier {
    Effacer,
    Inserer(String),
}

fn action_clavier(c: char) -> Option<ActionClavier> {
    match c {
        '\u{8}' | '\u{7f}' => Some(ActionClavier::Effacer),
        '\r' | '\n' => Some(ActionClavier::Inserer("\n".into())),
        _ if !c.is_control() => Some(ActionClavier::Inserer(c.to_string())),
        _ => None,
    }
}

fn repondeurs(pont: &Pont, uc: &mut Nu<'static>, application: u64) -> Vec<u64> {
    let mut trouves = Vec::new();
    for fenetre in toutes_les_fenetres(pont, uc, application).into_iter().rev() {
        for selecteur in ["firstResponder", "_firstResponder"] {
            if pont.repond(uc, fenetre, selecteur) {
                let repondeur = pont.envoyer(uc, fenetre, selecteur, &[]);
                if repondeur != 0 && repondeur != fenetre && !trouves.contains(&repondeur) {
                    trouves.push(repondeur);
                }
            }
        }
    }
    trouves
}

fn choisir_cible_clavier(candidats: &[u64], mut repond: impl FnMut(u64) -> bool) -> u64 {
    candidats.iter().copied().find(|&o| o != 0 && repond(o)).unwrap_or(0)
}

fn saisir_caractere(pont: &Pont, uc: &mut Nu<'static>, application: u64, c: char) -> bool {
    let Some(action) = action_clavier(c) else {
        return false;
    };
    let mut candidats = repondeurs(pont, uc, application);
    let classe_clavier = pont.classe(uc, "UIKeyboardImpl");
    let clavier = if classe_clavier != 0 && pont.repond(uc, classe_clavier, "activeInstance") {
        pont.envoyer(uc, classe_clavier, "activeInstance", &[])
    } else {
        0
    };
    let delegue = if clavier != 0 && pont.repond(uc, clavier, "delegate") {
        pont.envoyer(uc, clavier, "delegate", &[])
    } else {
        0
    };
    candidats.push(delegue);
    let cible_pour = |uc: &mut Nu<'static>, sel: &str| {
        choisir_cible_clavier(&candidats, |o| pont.repond(uc, o, sel))
    };
    match action {
        ActionClavier::Effacer => {
            let cible = cible_pour(uc, "deleteBackward");
            if cible != 0 {
                println!("[clavier] effacer -> {}", pont.nom_de(uc, cible));
                pont.envoyer(uc, cible, "deleteBackward", &[]);
                return true;
            }
            if clavier != 0 && pont.repond(uc, clavier, "deleteBackward") {
                println!("[clavier] effacer -> UIKeyboardImpl");
                pont.envoyer(uc, clavier, "deleteBackward", &[]);
                return true;
            }
            false
        }
        ActionClavier::Inserer(texte) => {
            let chaine = pont.chaine_ns(uc, &texte);
            let cible = cible_pour(uc, "insertText:");
            if cible != 0 {
                println!("[clavier] {texte:?} -> {}", pont.nom_de(uc, cible));
                pont.envoyer(uc, cible, "insertText:", &[chaine]);
                return true;
            }
            if clavier != 0 && pont.repond(uc, clavier, "addInputString:") {
                println!("[clavier] {texte:?} -> UIKeyboardImpl");
                pont.envoyer(uc, clavier, "addInputString:", &[chaine]);
                return true;
            }
            let noms: Vec<String> = candidats.iter().filter(|&&o| o != 0).map(|&o| pont.nom_de(uc, o)).collect();
            println!("[clavier] {texte:?} : aucun répondeur n'accepte le texte ({noms:?}, clavier={clavier:#x})");
            false
        }
    }
}

fn fenetre_en_direct(pont: &Pont, uc: &mut Nu<'static>, application: u64, graphiques: &Graphiques, barre: Option<&BarreDEtat>, capture: Option<&str>) {
    use crate::host::{Driver, Input};
    let facteur = crate::profil::actif().echelle as usize;
    let (largeur, hauteur) = (crate::profil::actif().pixels.0 as usize, crate::profil::actif().pixels.1 as usize);
    let mut ecran = crate::host::X11Driver::new("ipart");
    if let Err(erreur) = ecran.resize(largeur / facteur, hauteur / facteur) {
        println!("[vues] fenêtre impossible : {erreur}");
        return;
    }
    let mut image = None;
    let mut en_cours: Option<Toucher> = None;
    loop {
        if image.is_none() {
            let fenetres = fenetres_affichees(pont, uc, application);
            image = graphiques.rendre(pont, uc, &fenetres, barre).map(|t| reduire(&t.px, t.w, t.h, facteur));
            if en_cours.is_none() {
                use std::io::Write;
                let repondeur = repondeurs(pont, uc, application).first().copied().unwrap_or(0);
                println!("[direct] prêt fenêtres={} répondeur={}", fenetres.len(), pont.nom_de(uc, repondeur));
                std::io::stdout().flush().ok();
            }
        }
        let Some(tampon) = image.as_deref() else {
            return;
        };
        ecran.present(tampon);
        let Some(entrees) = ecran.poll() else {
            if let Some(chemin) = capture {
                let affichees = fenetres_affichees(pont, uc, application);
                graphiques.capturer(pont, uc, &affichees, barre, &format!("{chemin}-direct"));
            }
            return;
        };
        for entree in entrees {
            match entree {
                Input::Down(x, y) => {
                    let fenetres = fenetres_affichees(pont, uc, application);
                    en_cours = Toucher::commencer(pont, uc, application, &fenetres, x, y);
                    if en_cours.is_none() {
                        println!("[appui] ({x}, {y}) : aucune vue sous ce point");
                    } else {
                        let toutes = toutes_les_fenetres(pont, uc, application);
                        laisser_tourner_n(pont, uc, &toutes, TOURS_ENTRE_PHASES);
                        image = None;
                    }
                }
                Input::Move(x, y) => {
                    if let Some(toucher) = &en_cours {
                        toucher.deplacer(pont, uc, application, x, y);
                        let toutes = toutes_les_fenetres(pont, uc, application);
                        laisser_tourner_n(pont, uc, &toutes, 1);
                        image = None;
                    }
                }
                Input::Up(x, y) => {
                    if let Some(toucher) = en_cours.take() {
                        toucher.terminer(pont, uc, application, x, y);
                        let toutes = toutes_les_fenetres(pont, uc, application);
                        laisser_tourner(pont, uc, &toutes);
                        image = None;
                    }
                }
                Input::Char(c) => {
                    if saisir_caractere(pont, uc, application, c) {
                        let toutes = toutes_les_fenetres(pont, uc, application);
                        laisser_tourner_n(pont, uc, &toutes, 6);
                        image = None;
                    }
                }
            }
        }
    }
}

const PHASE_DEBUT: u64 = 0;
const PHASE_DEPLACEMENT: u64 = 1;
const PHASE_FIN: u64 = 3;
const TOURS_ENTRE_PHASES: usize = 2;
const TOURS_APRES_APPUI: usize = 12;
const IMAGES_PAR_TOUR: u64 = 5;
const TICS_PAR_IMAGE: u64 = 400_000;

fn lire_points(texte: &str) -> Vec<(f64, f64)> {
    texte.split(';').filter_map(|p| p.split_once(',')).filter_map(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?))).collect()
}

fn point_dans_fenetre(cadre: [f64; 4], x: f64, y: f64) -> Option<(f64, f64)> {
    let dans_x = x >= cadre[0] && x <= cadre[0] + cadre[2];
    let dans_y = y >= cadre[1] && y <= cadre[1] + cadre[3];
    (dans_x && dans_y).then_some((x - cadre[0], y - cadre[1]))
}

fn point_local(cadre: [f64; 4], x: f64, y: f64) -> (f64, f64) {
    (x - cadre[0], y - cadre[1])
}

fn viser(pont: &Pont, uc: &mut Nu<'static>, fenetre: u64, x: f64, y: f64) -> u64 {
    pont.envoyer_point(uc, fenetre, "hitTest:withEvent:", x, y, &[0])
}

fn horodatage(pont: &Pont, uc: &mut Nu<'static>) -> f64 {
    let classe = pont.classe(uc, "NSProcessInfo");
    let info = pont.envoyer(uc, classe, "processInfo", &[]);
    pont.reel(uc, info, "systemUptime")
}

fn laisser_tourner(pont: &Pont, uc: &mut Nu<'static>, fenetres: &[u64]) {
    laisser_tourner_n(pont, uc, fenetres, TOURS_APRES_APPUI);
}

fn laisser_tourner_n(pont: &Pont, uc: &mut Nu<'static>, fenetres: &[u64], tours: usize) {
    const FONDATION: &str = "/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation";
    let lancer = uc.get_data().cache.find_export(FONDATION, "_CFRunLoopRunInMode");
    let mode = uc.get_data().cache.find_export(FONDATION, "_kCFRunLoopDefaultMode");
    let (Some(lancer), Some(mode)) = (lancer, mode) else {
        return;
    };
    let mode = crate::native::lire_mot(uc, mode);
    let transaction = pont.classe(uc, "CATransaction");
    for _ in 0..tours {
        uc.get_data_mut().ticks += TICS_PAR_IMAGE * IMAGES_PAR_TOUR;
        crate::native::sonner_les_minuteries(uc);
        horloge::battre(pont, uc);
        pont.envoyer(uc, transaction, "flush", &[]);
        uc.reg_write(R::D0, 0f64.to_bits()).ok();
        pont.appeler(uc, lancer, &[mode, 0]);
        for &fenetre in fenetres {
            pont.envoyer(uc, fenetre, "layoutIfNeeded", &[]);
        }
    }
}

struct Toucher {
    cadre: [f64; 4],
    objet: u64,
    evenement: u64,
}

impl Toucher {
    fn commencer(pont: &Pont, uc: &mut Nu<'static>, application: u64, fenetres: &[u64], x: f64, y: f64) -> Option<Toucher> {
        let mut trouve = None;
        for &fenetre in fenetres.iter().rev() {
            let cadre = pont.rectangle(uc, fenetre, "frame");
            let Some((lx, ly)) = point_dans_fenetre(cadre, x, y) else {
                continue;
            };
            let vue = viser(pont, uc, fenetre, lx, ly);
            if vue != 0 {
                trouve = Some((fenetre, cadre, lx, ly, vue));
                break;
            }
        }
        let (fenetre, cadre, lx, ly, vue) = trouve?;
        let nom = pont.nom_de(uc, vue);
        println!("[appui] ({x}, {y}) fenêtre {fenetre:#x} vue {nom}");
        let mut evenement = if pont.repond(uc, application, "_touchesEventForWindow:") {
            pont.envoyer(uc, application, "_touchesEventForWindow:", &[fenetre])
        } else {
            0
        };
        if evenement == 0 {
            let classe = pont.classe(uc, "UITouchesEvent");
            let alloue = pont.envoyer(uc, classe, "alloc", &[]);
            evenement = pont.envoyer(uc, alloue, "_init", &[]);
        }
        if evenement == 0 {
            return None;
        }
        let classe = pont.classe(uc, "UITouch");
        let alloue = pont.envoyer(uc, classe, "alloc", &[]);
        let objet = pont.envoyer(uc, alloue, "init", &[]);
        if objet == 0 {
            return None;
        }
        let instant = horodatage(pont, uc);
        pont.envoyer(uc, objet, "setWindow:", &[fenetre]);
        if pont.repond(uc, objet, "_setWindowServerHitTestWindow:") {
            pont.envoyer(uc, objet, "_setWindowServerHitTestWindow:", &[fenetre]);
        }
        pont.envoyer(uc, objet, "setView:", &[vue]);
        if pont.repond(uc, objet, "_setResponder:") && pont.envoyer(uc, objet, "_responder", &[]) == 0 {
            pont.envoyer(uc, objet, "_setResponder:", &[vue]);
        }
        pont.envoyer_point(uc, objet, "_setLocationInWindow:resetPrevious:", lx, ly, &[1]);
        pont.envoyer(uc, objet, "setTapCount:", &[1]);
        pont.envoyer_reel(uc, objet, "setTimestamp:", instant);
        if pont.repond(uc, objet, "setInitialTouchTimestamp:") {
            pont.envoyer_reel(uc, objet, "setInitialTouchTimestamp:", instant);
        }
        for (message, valeur) in [("_setPathIndex:", 1), ("_setPathIdentity:", 1), ("_setType:", 0), ("_setIsFirstTouchForView:", 1)] {
            if pont.repond(uc, objet, message) {
                pont.envoyer(uc, objet, message, &[valeur]);
            }
        }
        pont.envoyer(uc, objet, "setPhase:", &[PHASE_DEBUT]);
        if pont.repond(uc, evenement, "_clearTouches") {
            pont.envoyer(uc, evenement, "_clearTouches", &[]);
        }
        if pont.repond(uc, evenement, "_setTimestamp:") {
            pont.envoyer_reel(uc, evenement, "_setTimestamp:", instant);
        }
        if pont.repond(uc, evenement, "_addGestureRecognizersFromContainer:toTouch:") {
            pont.envoyer(uc, evenement, "_addGestureRecognizersFromContainer:toTouch:", &[vue, objet]);
        }
        pont.envoyer(uc, evenement, "_addTouch:forDelayedDelivery:", &[objet, 0]);
        pont.envoyer(uc, application, "sendEvent:", &[evenement]);
        Some(Toucher { cadre, objet, evenement })
    }

    fn envoyer_phase(&self, pont: &Pont, uc: &mut Nu<'static>, application: u64, phase: u64, x: f64, y: f64) {
        uc.get_data_mut().ticks += TICS_PAR_IMAGE;
        let instant = horodatage(pont, uc);
        let (lx, ly) = point_local(self.cadre, x, y);
        pont.envoyer_point(uc, self.objet, "_setLocationInWindow:resetPrevious:", lx, ly, &[0]);
        pont.envoyer_reel(uc, self.objet, "setTimestamp:", instant);
        pont.envoyer(uc, self.objet, "setPhase:", &[phase]);
        if pont.repond(uc, self.evenement, "_setTimestamp:") {
            pont.envoyer_reel(uc, self.evenement, "_setTimestamp:", instant);
        }
        pont.envoyer(uc, application, "sendEvent:", &[self.evenement]);
    }

    fn deplacer(&self, pont: &Pont, uc: &mut Nu<'static>, application: u64, x: f64, y: f64) {
        self.envoyer_phase(pont, uc, application, PHASE_DEPLACEMENT, x, y);
    }

    fn terminer(self, pont: &Pont, uc: &mut Nu<'static>, application: u64, x: f64, y: f64) {
        self.envoyer_phase(pont, uc, application, PHASE_FIN, x, y);
        if pont.repond(uc, self.evenement, "_clearTouches") {
            pont.envoyer(uc, self.evenement, "_clearTouches", &[]);
        }
    }
}

fn appuyer(pont: &Pont, uc: &mut Nu<'static>, application: u64, fenetres: &[u64], x: f64, y: f64) -> bool {
    let Some(toucher) = Toucher::commencer(pont, uc, application, fenetres, x, y) else {
        return false;
    };
    laisser_tourner_n(pont, uc, fenetres, TOURS_ENTRE_PHASES);
    toucher.terminer(pont, uc, application, x, y);
    true
}

fn toutes_les_fenetres(pont: &Pont, uc: &mut Nu<'static>, application: u64) -> Vec<u64> {
    let fenetres = pont.envoyer(uc, application, "windows", &[]);
    pont.elements(uc, fenetres)
}

fn ordre_d_affichage(mut fenetres: Vec<(u64, f64)>) -> Vec<u64> {
    fenetres.sort_by(|a, b| a.1.total_cmp(&b.1));
    fenetres.into_iter().map(|(fenetre, _)| fenetre).collect()
}

fn fenetres_affichees(pont: &Pont, uc: &mut Nu<'static>, application: u64) -> Vec<u64> {
    let mut affichees = Vec::new();
    for fenetre in toutes_les_fenetres(pont, uc, application) {
        if pont.visible(uc, fenetre) {
            affichees.push((fenetre, pont.reel(uc, fenetre, "windowLevel")));
        }
    }
    ordre_d_affichage(affichees)
}

fn decrire_barres(pont: &Pont, uc: &mut Nu<'static>, controleur: u64, profondeur: usize) {
    if controleur == 0 || profondeur > PROFONDEUR_MAX {
        return;
    }
    let nom = pont.nom_de(uc, controleur);
    let element = pont.envoyer(uc, controleur, "navigationItem", &[]);
    for propriete in ["leadingItemGroups", "trailingItemGroups", "leftBarButtonItems", "rightBarButtonItems", "additionalOverflowItems", "pinnedTrailingGroup", "overflowPresentationSource"] {
        let valeur = pont.envoyer(uc, element, propriete, &[]);
        let texte = pont.envoyer(uc, valeur, "description", &[]);
        if let Some(texte) = pont.chaine(uc, texte) {
            println!("[barres] {nom} {propriete} {texte}");
        }
    }
    let valeur = pont.envoyer(uc, controleur, "toolbarItems", &[]);
    let texte = pont.envoyer(uc, valeur, "description", &[]);
    if let Some(texte) = pont.chaine(uc, texte) {
        println!("[barres] {nom} toolbarItems {texte}");
    }
    for message in std::env::var("IPART_NATIVE_VALEURS").unwrap_or_default().split(',').filter(|m| !m.is_empty()) {
        let mut objet = controleur;
        for etape in message.split('.') {
            if objet == 0 || !pont.repond(uc, objet, etape) {
                objet = 0;
                break;
            }
            objet = pont.envoyer(uc, objet, etape, &[]);
        }
        if pont.repond(uc, controleur, message.split('.').next().unwrap_or(message)) {
            let classe = pont.nom_de(uc, objet);
            let texte = pont.envoyer(uc, objet, "description", &[]);
            let texte: String = pont.chaine(uc, texte).unwrap_or_default().chars().take(600).collect();
            println!("[valeur] {nom} {message} = {objet:#x} {classe} {texte}");
        }
    }
    if std::env::var("IPART_NATIVE_METHODES").is_ok_and(|classe| nom == classe) {
        let texte = pont.envoyer(uc, controleur, "_methodDescription", &[]);
        println!("[methodes] {}", pont.chaine(uc, texte).unwrap_or_default());
    }
    let enfants = pont.envoyer(uc, controleur, "childViewControllers", &[]);
    for enfant in pont.elements(uc, enfants) {
        decrire_barres(pont, uc, enfant, profondeur + 1);
    }
}

pub fn inspecter(uc: &mut Nu<'static>) {
    crate::native::reprendre_principal(uc);
    let Some(pont) = Pont::ouvrir(uc) else {
        return;
    };
    let classe = pont.classe(uc, "UIApplication");
    let application = pont.envoyer(uc, classe, "sharedApplication", &[]);
    let delegue = pont.envoyer(uc, application, "delegate", &[]);
    let nom = pont.nom_de(uc, delegue);
    println!("[vues] application {application:#x}, délégué {nom}");
    if let Ok(chemins) = std::env::var("IPART_NATIVE_IVARS") {
        for chemin in chemins.split(',') {
            let mut objet = application;
            for message in chemin.split('.').filter(|m| !m.is_empty()) {
                objet = pont.envoyer(uc, objet, message, &[]);
            }
            let texte = pont.envoyer(uc, objet, "_ivarDescription", &[]);
            let texte = pont.chaine(uc, texte).unwrap_or_default();
            println!("[ivars] {chemin} = {objet:#x}\n{texte}");
        }
    }
    declarer_processus(&pont, uc);
    decrire_appareil(&pont, uc);
    horloge::preparer_source(&pont, uc);
    connecter_scene(&pont, uc, application);
    let ouvertes = toutes_les_fenetres(&pont, uc, application);
    laisser_tourner(&pont, uc, &ouvertes);
    let ensemble = pont.envoyer(uc, application, "connectedScenes", &[]);
    let scenes = pont.envoyer(uc, ensemble, "allObjects", &[]);
    for scene in pont.elements(uc, scenes) {
        let nom = pont.nom_de(uc, scene);
        println!("[vues] scène {nom}");
    }
    let fenetres = toutes_les_fenetres(&pont, uc, application);
    println!("[vues] {} fenêtre(s)", fenetres.len());
    let mut restants = NOEUDS_MAX;
    for &fenetre in &fenetres {
        pont.envoyer(uc, fenetre, "layoutIfNeeded", &[]);
        let racine = pont.envoyer(uc, fenetre, "rootViewController", &[]);
        let hierarchie = pont.envoyer(uc, racine, "_printHierarchy", &[]);
        println!("[vues] contrôleurs :\n{}", pont.chaine(uc, hierarchie).unwrap_or_default());
        parcourir(&pont, uc, fenetre, 0, &mut restants);
        if std::env::var_os("IPART_NATIVE_BARRES").is_some() {
            decrire_barres(&pont, uc, racine, 0);
        }
    }
    for &fenetre in &fenetres {
        let cachee = pont.envoyer(uc, fenetre, "isHidden", &[]) & 1;
        let cle = pont.envoyer(uc, fenetre, "isKeyWindow", &[]) & 1;
        let scene = pont.envoyer(uc, fenetre, "windowScene", &[]);
        let niveau = pont.reel(uc, fenetre, "windowLevel");
        println!("[vues] fenêtre {fenetre:#x} cachée={cachee} clé={cle} niveau={niveau} scène={scene:#x}");
    }
    let capture = std::env::var("IPART_NATIVE_CAPTURE").ok();
    let points = std::env::var("IPART_NATIVE_TOUCHE").map(|t| lire_points(&t)).unwrap_or_default();
    let en_direct = std::env::var_os("IPART_NATIVE_FENETRE").is_some();
    let a_texte = std::env::var_os("IPART_NATIVE_TEXTE").is_some();
    if capture.is_none() && points.is_empty() && !en_direct && !a_texte {
        return;
    }
    let Some(graphiques) = Graphiques::ouvrir(&pont, uc) else {
        return;
    };
    let barre = BarreDEtat::creer(&pont, uc);
    if let Some(chemin) = &capture {
        let affichees = fenetres_affichees(&pont, uc, application);
        graphiques.capturer(&pont, uc, &affichees, barre.as_ref(), chemin);
    }
    if points.is_empty() && !en_direct && !a_texte {
        return;
    }
    for (rang, (x, y)) in points.into_iter().enumerate() {
        let fenetres = fenetres_affichees(&pont, uc, application);
        if !appuyer(&pont, uc, application, &fenetres, x, y) {
            println!("[appui] ({x}, {y}) : aucune vue sous ce point");
        }
        let fenetres = toutes_les_fenetres(&pont, uc, application);
        laisser_tourner(&pont, uc, &fenetres);
        let fenetres = toutes_les_fenetres(&pont, uc, application);
        if std::env::var_os("IPART_NATIVE_APRES").is_some() {
            let mut restants = NOEUDS_MAX;
            for &fenetre in &fenetres {
                let cachee = pont.envoyer(uc, fenetre, "isHidden", &[]) & 1;
                let niveau = pont.reel(uc, fenetre, "windowLevel");
                let opacite = pont.reel(uc, fenetre, "alpha");
                println!("[vues] après appui : fenêtre {fenetre:#x} cachée={cachee} niveau={niveau} alpha={opacite}");
                parcourir(&pont, uc, fenetre, 0, &mut restants);
                let racine = pont.envoyer(uc, fenetre, "rootViewController", &[]);
                decrire_barres(&pont, uc, racine, 0);
            }
        }
        for &fenetre in &fenetres {
            let racine = pont.envoyer(uc, fenetre, "rootViewController", &[]);
            let hierarchie = pont.envoyer(uc, racine, "_printHierarchy", &[]);
            println!("[vues] contrôleurs :\n{}", pont.chaine(uc, hierarchie).unwrap_or_default());
        }
        if let Some(chemin) = &capture {
            let affichees = fenetres_affichees(&pont, uc, application);
            graphiques.capturer(&pont, uc, &affichees, barre.as_ref(), &format!("{chemin}-appui{rang}"));
        }
    }
    if let Ok(texte) = std::env::var("IPART_NATIVE_TEXTE") {
        for c in texte.chars() {
            saisir_caractere(&pont, uc, application, c);
        }
        let fenetres = toutes_les_fenetres(&pont, uc, application);
        laisser_tourner(&pont, uc, &fenetres);
        if let Some(chemin) = &capture {
            let affichees = fenetres_affichees(&pont, uc, application);
            graphiques.capturer(&pont, uc, &affichees, barre.as_ref(), &format!("{chemin}-texte"));
        }
    }
    if en_direct {
        fenetre_en_direct(&pont, uc, application, &graphiques, barre.as_ref(), capture.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use super::{
        action_clavier, lire_batterie_dans, lire_points, lire_wifi_dans, ordre_d_affichage, point_dans_fenetre, point_local, reduire, style_barre_d_etat, ActionClavier, BatterieHote,
    };

    #[test]
    fn les_fenetres_sont_superposees_par_niveau_sans_changer_l_ordre_des_egales() {
        assert_eq!(ordre_d_affichage(vec![(1, 999.0), (2, 0.0), (3, 0.0)]), vec![2, 3, 1]);
    }

    #[test]
    fn la_reduction_moyenne_chaque_carre_de_pixels() {
        let rvba = [10, 0, 0, 255, 30, 0, 0, 255, 10, 8, 0, 255, 30, 8, 4, 255];
        assert_eq!(reduire(&rvba, 2, 2, 2), vec![20 << 16 | 4 << 8 | 1]);
    }

    #[test]
    fn les_points_d_appui_sont_lus_en_ignorant_les_entrees_invalides() {
        assert_eq!(lire_points("362,820; 10.5 , 20;x,1;7"), vec![(362.0, 820.0), (10.5, 20.0)]);
    }

    #[test]
    fn le_point_est_converti_dans_le_repere_de_la_fenetre() {
        let cadre = [10.0, 20.0, 414.0, 896.0];
        assert_eq!(point_dans_fenetre(cadre, 50.0, 70.0), Some((40.0, 50.0)));
        assert_eq!(point_dans_fenetre(cadre, 5.0, 70.0), None);
        assert_eq!(point_local(cadre, 5.0, 70.0), (-5.0, 50.0));
    }

    #[test]
    fn les_caracteres_clavier_deviennent_insertion_ou_effacement() {
        assert_eq!(action_clavier('a'), Some(ActionClavier::Inserer("a".into())));
        assert_eq!(action_clavier('\r'), Some(ActionClavier::Inserer("\n".into())));
        assert_eq!(action_clavier('\u{8}'), Some(ActionClavier::Effacer));
        assert_eq!(action_clavier('\u{7f}'), Some(ActionClavier::Effacer));
        assert_eq!(action_clavier('\u{1b}'), None);
    }

    #[test]
    fn le_style_de_barre_d_etat_suit_le_gestionnaire_et_l_apparence() {
        assert_eq!(style_barre_d_etat(1, false), 1);
        assert_eq!(style_barre_d_etat(3, true), 2);
        assert_eq!(style_barre_d_etat(0, false), 2);
        assert_eq!(style_barre_d_etat(0, true), 1);
    }

    #[test]
    fn la_batterie_et_le_wifi_lisent_sysfs_sans_inventer_si_absents() {
        let racine = std::env::temp_dir().join(format!("ipart-sysfs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&racine);
        std::fs::create_dir_all(&racine).unwrap();
        assert_eq!(lire_batterie_dans(&racine), None);
        assert_eq!(lire_wifi_dans(&racine, &racine.join("absent")), None);
        let bat = racine.join("BAT0");
        std::fs::create_dir_all(&bat).unwrap();
        std::fs::write(bat.join("type"), "Battery\n").unwrap();
        std::fs::write(bat.join("capacity"), "82\n").unwrap();
        std::fs::write(bat.join("status"), "Charging\n").unwrap();
        assert_eq!(lire_batterie_dans(&racine), Some(BatterieHote { capacite: 82, etat: 1 }));
        let net = racine.join("net");
        std::fs::create_dir_all(net.join("wlan0/wireless")).unwrap();
        std::fs::write(net.join("wlan0/operstate"), "up\n").unwrap();
        let proc_w = racine.join("wireless");
        std::fs::write(&proc_w, "Inter-|\n face | status | link\n wlan0: 0000 50. -60. -256\n").unwrap();
        assert_eq!(lire_wifi_dans(&net, &proc_w), Some(2));
        let _ = std::fs::remove_dir_all(&racine);
    }

    #[test]
    fn la_cible_clavier_se_replie_sur_le_delegue_si_le_repondeur_ne_repond_pas() {
        assert_eq!(super::choisir_cible_clavier(&[0x10, 0x20], |o| o == 0x20), 0x20);
        assert_eq!(super::choisir_cible_clavier(&[0x10, 0x20], |o| o == 0x10 || o == 0x20), 0x10);
        assert_eq!(super::choisir_cible_clavier(&[0, 0x20], |o| o == 0x20), 0x20);
        assert_eq!(super::choisir_cible_clavier(&[0x10, 0x20], |_| false), 0);
    }
}
