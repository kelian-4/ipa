use super::{Graphiques, Pont, CALQUES_MAX, PROFONDEUR_MAX};
use crate::native::Nu;
use crate::render::MatriceCouleur;
use unicorn_engine::RegisterARM64 as R;

#[derive(Default)]
struct Calque {
    adresse: u64,
    nom: String,
    cadre: [f64; 4],
    limites: [f64; 4],
    cache: bool,
    opacite: f64,
    rayon: f64,
    decoupe: bool,
    filtres: Vec<String>,
    composition: String,
    teinte: Option<([u8; 3], f32)>,
    profondeur: f64,
    remplissage: Option<([u8; 3], f32)>,
    matrice: Option<MatriceCouleur>,
    matrice_verre: Option<MatriceCouleur>,
    flou: f64,
    saturation: Option<f32>,
    enfants: Vec<Calque>,
}

impl Calque {
    fn portail(&self) -> bool {
        self.nom.contains("PortalLayer") || self.composition == "destIn" || (self.nom == "CASDFLayer" && self.filtres.iter().any(|f| f == "vibrantColorMatrix"))
    }

    fn arriere_plan(&self) -> bool {
        self.nom == "CABackdropLayer"
    }

    fn meme_taille(&self, autre: &Calque) -> bool {
        (self.cadre[2] - autre.cadre[2]).abs() < 0.5 && (self.cadre[3] - autre.cadre[3]).abs() < 0.5
    }

    fn ordre_de_dessin(&self) -> Vec<&Calque> {
        let pile_etroite = self.cadre[3] < 100.0 && self.enfants.len() > 1 && self.enfants.iter().all(|e| e.meme_taille(self));
        let verre_dessous = self.nom.ends_with("SDFLayer") || pile_etroite;
        let mut ordre: Vec<&Calque> = self.enfants.iter().collect();
        ordre.sort_by(|a, b| {
            let cle = |c: &Calque| !(verre_dessous && c.contient_arriere_plan());
            a.profondeur.total_cmp(&b.profondeur).then_with(|| cle(a).cmp(&cle(b)))
        });
        ordre
    }

    fn rayon_commun(&self) -> f64 {
        self.enfants.iter().filter(|e| e.meme_taille(self)).map(|e| if e.rayon > 0.0 { e.rayon } else { e.rayon_commun() }).fold(0.0, f64::max)
    }

    fn contient_arriere_plan(&self) -> bool {
        self.arriere_plan() || self.enfants.iter().any(Calque::contient_arriere_plan)
    }

    fn particulier(&self) -> bool {
        self.portail() || self.arriere_plan() || self.remplissage.is_some() || self.matrice.is_some() || self.flou > 0.5 || self.enfants.iter().any(Calque::particulier)
    }

    fn formes_ou_cadre(&self, origine: [f64; 2], rayon: f64) -> Vec<([f64; 4], f64)> {
        let mut sortie = Vec::new();
        self.formes(origine, &mut sortie);
        if sortie.is_empty() && !self.elements_tous_caches() {
            sortie.push(([origine[0], origine[1], self.cadre[2], self.cadre[3]], rayon));
        }
        sortie
    }

    fn compte_elements(&self) -> (usize, usize) {
        self.enfants.iter().fold((0, 0), |(vis, cach), e| {
            let (ev, ec) = e.compte_elements();
            let (dv, dc) = if e.nom == "CASDFElementLayer" {
                if e.cache { (0, 1) } else { (1, 0) }
            } else {
                (0, 0)
            };
            (vis + ev + dv, cach + ec + dc)
        })
    }

    fn elements_tous_caches(&self) -> bool {
        let (visibles, caches) = self.compte_elements();
        caches > 0 && visibles == 0
    }

    fn formes(&self, origine: [f64; 2], sortie: &mut Vec<([f64; 4], f64)>) {
        for enfant in self.enfants.iter().filter(|e| !e.cache) {
            let position = [origine[0] + enfant.cadre[0] - self.limites[0], origine[1] + enfant.cadre[1] - self.limites[1]];
            if enfant.nom == "CASDFElementLayer" && enfant.cadre[2] > 0.0 && enfant.cadre[3] > 0.0 {
                sortie.push(([position[0], position[1], enfant.cadre[2], enfant.cadre[3]], enfant.rayon));
            }
            enfant.formes(position, sortie);
        }
    }

    fn propager_matrice_verre(&mut self) {
        let matrice_sdf = self.enfants.iter().find_map(|e| {
            (e.nom == "CASDFLayer" && e.remplissage.is_none()).then_some(e.matrice).flatten()
        });
        if let Some(m) = matrice_sdf {
            for enfant in &mut self.enfants {
                if enfant.arriere_plan() && enfant.filtres.iter().any(|f| f == "glassBackground") && enfant.matrice_verre.is_none() {
                    enfant.matrice_verre = Some(m);
                }
            }
        }
    }
}

fn lire_binaire(uc: &mut Nu<'static>, adresse: u64, taille: usize) -> Option<Vec<u8>> {
    let mut octets = vec![0u8; taille];
    crate::native::page_in(uc, adresse);
    crate::native::page_in(uc, adresse + taille as u64);
    uc.mem_read(adresse, &mut octets).ok()?;
    Some(octets)
}

fn texte_de(pont: &Pont, uc: &mut Nu<'static>, objet: u64, message: &str) -> String {
    let valeur = pont.envoyer(uc, objet, message, &[]);
    pont.chaine(uc, valeur).unwrap_or_default()
}

fn nombre_filtre(pont: &Pont, uc: &mut Nu<'static>, filtre: u64, cle: &str) -> Option<f64> {
    let cle = pont.chaine_ns(uc, cle);
    let valeur = pont.envoyer(uc, filtre, "valueForKey:", &[cle]);
    if valeur == 0 || !pont.repond(uc, valeur, "doubleValue") {
        return None;
    }
    let v = pont.reel(uc, valeur, "doubleValue");
    v.is_finite().then_some(v)
}

pub(super) fn teinte(pont: &Pont, uc: &mut Nu<'static>, couleur: u64) -> Option<([u8; 3], f32)> {
    const COREGRAPHICS: &str = "/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
    if couleur == 0 {
        return None;
    }
    let nombre = uc.get_data().cache.find_export(COREGRAPHICS, "_CGColorGetNumberOfComponents")?;
    let composantes = uc.get_data().cache.find_export(COREGRAPHICS, "_CGColorGetComponents")?;
    let nombre = pont.appeler(uc, nombre, &[couleur]).min(4);
    let adresse = pont.appeler(uc, composantes, &[couleur]);
    if adresse == 0 || nombre < 2 {
        return None;
    }
    let octets = lire_binaire(uc, adresse, nombre as usize * 8)?;
    let valeurs: Vec<f64> = octets.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap_or_default())).collect();
    let octet = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let rvb = if valeurs.len() >= 4 { [octet(valeurs[0]), octet(valeurs[1]), octet(valeurs[2])] } else { [octet(valeurs[0]); 3] };
    let alpha = *valeurs.last()? as f32;
    (alpha > 0.0).then_some((rvb, alpha))
}

fn couleur_d_effet(pont: &Pont, uc: &mut Nu<'static>, calque: u64) -> Option<([u8; 3], f32)> {
    let effet = pont.envoyer(uc, calque, "effect", &[]);
    if effet == 0 || !pont.repond(uc, effet, "colors") {
        return None;
    }
    let couleurs = pont.envoyer(uc, effet, "colors", &[]);
    let premiere = *pont.elements(uc, couleurs).first()?;
    teinte(pont, uc, premiere)
}

fn teinter((rvb, alpha): ([u8; 3], f32), m: &MatriceCouleur) -> ([u8; 3], f32) {
    let e = [rvb[0] as f32 / 255.0, rvb[1] as f32 / 255.0, rvb[2] as f32 / 255.0, alpha];
    let s: [f32; 4] = std::array::from_fn(|i| (m[i * 5] * e[0] + m[i * 5 + 1] * e[1] + m[i * 5 + 2] * e[2] + m[i * 5 + 3] * e[3] + m[i * 5 + 4]).clamp(0.0, 1.0));
    ([(s[0] * 255.0).round() as u8, (s[1] * 255.0).round() as u8, (s[2] * 255.0).round() as u8], s[3])
}

fn matrice(pont: &Pont, uc: &mut Nu<'static>, filtre: u64) -> Option<MatriceCouleur> {
    let cle = pont.chaine_ns(uc, "inputColorMatrix");
    let valeur = pont.envoyer(uc, filtre, "valueForKey:", &[cle]);
    if valeur == 0 {
        return None;
    }
    let tampon = crate::native::heap_alloc(uc, 80);
    uc.mem_write(tampon, &[0u8; 80]).ok();
    pont.envoyer(uc, valeur, "getValue:size:", &[tampon, 80]);
    let octets = lire_binaire(uc, tampon, 80)?;
    let mut sortie = [0f32; 20];
    for (v, c) in sortie.iter_mut().zip(octets.chunks_exact(4)) {
        *v = f32::from_le_bytes(c.try_into().unwrap_or_default());
    }
    if std::env::var_os("IPART_NATIVE_CALQUES").is_some() {
        println!("[matrice] {sortie:?}");
    }
    sortie.iter().any(|v| *v != 0.0).then_some(sortie)
}

fn lire(pont: &Pont, uc: &mut Nu<'static>, adresse: u64, profondeur: usize, restants: &mut usize) -> Option<Calque> {
    if adresse == 0 || profondeur > PROFONDEUR_MAX || *restants == 0 {
        return None;
    }
    *restants -= 1;
    let mut calque = Calque {
        adresse,
        nom: pont.nom_de(uc, adresse),
        cadre: pont.rectangle(uc, adresse, "frame"),
        limites: pont.rectangle(uc, adresse, "bounds"),
        cache: pont.envoyer(uc, adresse, "isHidden", &[]) & 1 != 0,
        opacite: f64::from(f32::from_bits(pont.reel(uc, adresse, "opacity").to_bits() as u32)),
        rayon: pont.reel(uc, adresse, "cornerRadius"),
        decoupe: pont.envoyer(uc, adresse, "masksToBounds", &[]) & 1 != 0,
        profondeur: pont.reel(uc, adresse, "zPosition"),
        ..Calque::default()
    };
    let filtres = pont.envoyer(uc, adresse, "filters", &[]);
    for filtre in pont.elements(uc, filtres) {
        let nom = texte_de(pont, uc, filtre, "name");
        if nom == "vibrantColorMatrix" || nom == "colorMatrix" {
            calque.matrice = matrice(pont, uc, filtre);
        } else if nom == "gaussianBlur" || nom == "variableBlur" {
            if let Some(r) = nombre_filtre(pont, uc, filtre, "inputRadius") {
                calque.flou = calque.flou.max(r);
            }
        } else if nom == "colorSaturate" {
            if let Some(s) = nombre_filtre(pont, uc, filtre, "inputAmount") {
                calque.saturation = Some(s as f32);
            }
        }
        calque.filtres.push(nom);
    }
    let composition = pont.envoyer(uc, adresse, "compositingFilter", &[]);
    if composition != 0 {
        calque.composition = if pont.repond(uc, composition, "name") { texte_de(pont, uc, composition, "name") } else { pont.chaine(uc, composition).unwrap_or_default() };
    }
    if calque.arriere_plan() {
        let couleur = pont.envoyer(uc, adresse, "backgroundColor", &[]);
        calque.teinte = teinte(pont, uc, couleur);
    }
    if calque.nom == "CASDFLayer" && calque.composition != "destIn" {
        if let Some(matrice) = calque.matrice {
            calque.remplissage = couleur_d_effet(pont, uc, adresse).map(|couleur| teinter(couleur, &matrice));
        }
    }
    let enfants = pont.envoyer(uc, adresse, "sublayers", &[]);
    for enfant in pont.elements(uc, enfants) {
        calque.enfants.extend(lire(pont, uc, enfant, profondeur + 1, restants));
    }
    calque.propager_matrice_verre();
    Some(calque)
}

struct Composeur<'a> {
    pont: &'a Pont,
    ecran: &'a Graphiques,
    hors_champ: &'a Graphiques,
    fonctions: [u64; 4],
}

impl Composeur<'_> {
    fn graphique(&self, uc: &mut Nu<'static>, fonction: usize, contexte: u64, valeurs: &[f64]) {
        crate::native::revenir_au_principal(uc);
        for (registre, valeur) in [R::D0, R::D1, R::D2, R::D3].into_iter().zip(valeurs) {
            uc.reg_write(registre, valeur.to_bits()).ok();
        }
        self.pont.appeler(uc, self.fonctions[fonction], &[contexte]);
    }

    fn rendre(&self, uc: &mut Nu<'static>, calque: &Calque, origine: [f64; 2], cible: &Graphiques) {
        self.graphique(uc, 0, cible.contexte, &[]);
        self.graphique(uc, 2, cible.contexte, &[origine[0] - calque.limites[0], origine[1] - calque.limites[1]]);
        self.pont.envoyer(uc, calque.adresse, "renderInContext:", &[cible.contexte]);
        self.graphique(uc, 1, cible.contexte, &[]);
    }

    fn composer(&self, uc: &mut Nu<'static>, calque: &Calque, origine: [f64; 2], rayon: f64, cible: &Graphiques) {
        if calque.cache || calque.opacite <= 0.0 || !origine.iter().chain(&calque.cadre).all(|v| v.is_finite()) {
            return;
        }
        let rayon = if calque.rayon > 0.0 { calque.rayon } else { rayon };
        if let Some((couleur, alpha)) = calque.remplissage {
            let formes = calque.formes_ou_cadre(origine, rayon);
            if let Some(mut toile) = cible.lire(uc) {
                for ([x, y, w, h], r) in formes {
                    toile.rrect_alpha(x, y, w, h, r, couleur, alpha);
                }
                uc.mem_write(cible.pixels, &toile.px).ok();
            }
            return;
        }
        if calque.portail() {
            return;
        }
        if calque.arriere_plan() {
            let formes = calque.formes_ou_cadre(origine, rayon);
            if calque.filtres.iter().any(|f| f == "glassBackground") {
                if let Some(mut toile) = cible.lire(uc) {
                    for ([x, y, w, h], r) in formes {
                        toile.glass_avec_matrice(x, y, w, h, r, calque.teinte, calque.matrice_verre.as_ref());
                    }
                    uc.mem_write(cible.pixels, &toile.px).ok();
                }
            } else if calque.flou > 0.0 || calque.matrice.is_some() || calque.teinte.is_some() {
                if let Some(mut toile) = cible.lire(uc) {
                    for ([x, y, w, h], r) in formes {
                        toile.flou_arriere_plan(x, y, w, h, r, calque.flou, calque.saturation, calque.teinte, calque.matrice.as_ref());
                    }
                    uc.mem_write(cible.pixels, &toile.px).ok();
                }
            }
            return;
        }
        if let Some(matrice) = &calque.matrice {
            uc.mem_write(self.hors_champ.pixels, &vec![0u8; self.hors_champ.taille as usize]).ok();
            self.rendre(uc, calque, origine, self.hors_champ);
            if let (Some(mut source), Some(mut toile)) = (self.hors_champ.lire(uc), cible.lire(uc)) {
                if calque.flou > 0.5 {
                    source.flouter_en_place(calque.flou);
                }
                toile.poser_avec_matrice(&source, matrice);
                uc.mem_write(cible.pixels, &toile.px).ok();
            }
            return;
        }
        if calque.flou > 0.5 {
            uc.mem_write(self.hors_champ.pixels, &vec![0u8; self.hors_champ.taille as usize]).ok();
            self.rendre(uc, calque, origine, self.hors_champ);
            if let (Some(mut source), Some(mut toile)) = (self.hors_champ.lire(uc), cible.lire(uc)) {
                source.flouter_en_place(calque.flou);
                toile.composer_sur(&source);
                uc.mem_write(cible.pixels, &toile.px).ok();
            }
            return;
        }
        if !calque.particulier() {
            self.rendre(uc, calque, origine, cible);
            return;
        }
        let montres: Vec<u64> = calque.enfants.iter().filter(|e| !e.cache).map(|e| e.adresse).collect();
        for &enfant in &montres {
            self.pont.envoyer(uc, enfant, "setHidden:", &[1]);
        }
        self.rendre(uc, calque, origine, cible);
        for &enfant in &montres {
            self.pont.envoyer(uc, enfant, "setHidden:", &[0]);
        }
        self.graphique(uc, 0, cible.contexte, &[]);
        if calque.decoupe {
            self.graphique(uc, 3, cible.contexte, &[origine[0], origine[1], calque.cadre[2], calque.cadre[3]]);
        }
        let commun = calque.rayon_commun();
        let rayon = if commun > 0.0 { commun } else { rayon };
        for enfant in calque.ordre_de_dessin() {
            let position = [origine[0] + enfant.cadre[0] - calque.limites[0], origine[1] + enfant.cadre[1] - calque.limites[1]];
            self.composer(uc, enfant, position, rayon, cible);
        }
        self.graphique(uc, 1, cible.contexte, &[]);
    }
}

pub(super) fn composer(pont: &Pont, uc: &mut Nu<'static>, ecran: &Graphiques, hors_champ: &Graphiques, racine: u64) -> Option<()> {
    const COREGRAPHICS: &str = "/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
    let mut fonctions = [0u64; 4];
    for (place, nom) in fonctions.iter_mut().zip(["_CGContextSaveGState", "_CGContextRestoreGState", "_CGContextTranslateCTM", "_CGContextClipToRect"]) {
        *place = uc.get_data().cache.find_export(COREGRAPHICS, nom)?;
    }
    let mut restants = CALQUES_MAX;
    let arbre = lire(pont, uc, racine, 0, &mut restants)?;
    let composeur = Composeur { pont, ecran, hors_champ, fonctions };
    composeur.composer(uc, &arbre, [arbre.cadre[0], arbre.cadre[1]], 0.0, composeur.ecran);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::Calque;

    fn calque(nom: &str, taille: [f64; 2], enfants: Vec<Calque>) -> Calque {
        Calque { nom: nom.into(), cadre: [0.0, 0.0, taille[0], taille[1]], enfants, ..Calque::default() }
    }

    #[test]
    fn le_verre_passe_sous_son_libelle_dans_une_pile_de_meme_taille() {
        let verre = calque("CALayer", [300.0, 50.0], vec![calque("CABackdropLayer", [300.0, 50.0], vec![])]);
        let mut libelle = calque("CALayer", [300.0, 50.0], vec![]);
        libelle.rayon = 25.0;
        let bouton = calque("CALayer", [300.0, 50.0], vec![libelle, verre]);
        assert!(bouton.ordre_de_dessin()[0].contient_arriere_plan());
        assert_eq!(bouton.rayon_commun(), 25.0);
        let enveloppe = calque("CALayer", [300.0, 50.0], vec![bouton]);
        assert_eq!(enveloppe.rayon_commun(), 25.0);
    }

    #[test]
    fn la_matrice_donne_la_teinte_d_un_remplissage_blanc() {
        let mut m = [0f32; 20];
        m[4] = 1.0;
        m[9] = 0.5;
        m[18] = 1.0;
        assert_eq!(super::teinter(([255, 255, 255], 1.0), &m), ([255, 128, 0], 1.0));
    }

    #[test]
    fn un_ecran_entier_garde_son_ordre() {
        let fond = calque("CALayer", [400.0, 800.0], vec![]);
        let barre = calque("CALayer", [400.0, 800.0], vec![calque("CABackdropLayer", [300.0, 50.0], vec![])]);
        let racine = calque("CALayer", [400.0, 800.0], vec![fond, barre]);
        assert!(!racine.ordre_de_dessin()[0].contient_arriere_plan());
    }

    #[test]
    fn une_forme_cachee_n_est_pas_remplie() {
        let mut cachee = calque("CASDFElementLayer", [44.0, 44.0], vec![]);
        cachee.cache = true;
        let visible = calque("CASDFElementLayer", [44.0, 44.0], vec![]);
        let fond = calque("CASDFLayer", [374.0, 44.0], vec![cachee, visible]);
        assert_eq!(fond.formes_ou_cadre([0.0, 0.0], 0.0).len(), 1);
        let mut seule = calque("CASDFElementLayer", [44.0, 44.0], vec![]);
        seule.cache = true;
        assert!(calque("CASDFLayer", [374.0, 44.0], vec![seule]).formes_ou_cadre([0.0, 0.0], 0.0).is_empty());
        assert_eq!(calque("CALayer", [10.0, 10.0], vec![]).formes_ou_cadre([0.0, 0.0], 0.0).len(), 1);
    }

    #[test]
    fn le_verre_recupere_la_matrice_de_son_frere_sdf() {
        let mut fond = calque("CABackdropLayer", [320.0, 172.0], vec![]);
        fond.filtres.push("glassBackground".into());
        let mut sdf = calque("CASDFLayer", [320.0, 172.0], vec![]);
        let mut m = [0f32; 20];
        m[0] = 1.1;
        sdf.matrice = Some(m);
        let mut parent = calque("CALayer", [320.0, 172.0], vec![fond, sdf]);
        parent.propager_matrice_verre();
        assert_eq!(parent.enfants[0].matrice_verre, Some(m));
    }

    #[test]
    fn un_element_sdf_visible_sans_taille_prend_le_cadre_du_parent() {
        let anime = calque("CASDFElementLayer", [0.0, 0.0], vec![]);
        let enveloppe = calque("CALayer", [338.0, 52.0], vec![anime]);
        let fond = calque("CASDFLayer", [338.0, 52.0], vec![enveloppe]);
        assert_eq!(fond.formes_ou_cadre([38.0, 800.0], 26.0), vec![([38.0, 800.0, 338.0, 52.0], 26.0)]);
    }
}
