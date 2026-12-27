use std::path::Path;

const MASQUE_PORTRAIT: u64 = 1 << 1;
const MASQUE_PAYSAGE: u64 = (1 << 3) | (1 << 4);

pub fn ecran(paysage: bool) -> [f64; 2] {
    let p = crate::profil::actif();
    let (l, h) = (p.pixels.0 as f64 / p.echelle, p.pixels.1 as f64 / p.echelle);
    if paysage { [h, l] } else { [l, h] }
}

pub fn paysage_selon_masque(masque: u64) -> Option<bool> {
    if masque & MASQUE_PORTRAIT != 0 { return Some(false); }
    (masque & MASQUE_PAYSAGE != 0).then_some(true)
}

pub fn paysage_selon_plist(valeur: &plist::Value) -> bool {
    let Some(liste) = valeur.as_dictionary().and_then(|d| d.get("UISupportedInterfaceOrientations")).and_then(|v| v.as_array()) else { return false };
    let noms: Vec<&str> = liste.iter().filter_map(|v| v.as_string()).collect();
    !noms.is_empty() && noms.iter().all(|n| n.starts_with("UIInterfaceOrientationLandscape"))
}

pub fn paysage_du_paquet(executable: &str) -> bool {
    let Some(dossier) = Path::new(executable).parent() else { return false };
    plist::Value::from_file(dossier.join("Info.plist")).is_ok_and(|v| paysage_selon_plist(&v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declaration(noms: &[&str]) -> plist::Value {
        let mut d = plist::Dictionary::new();
        d.insert("UISupportedInterfaceOrientations".into(), plist::Value::Array(noms.iter().map(|n| plist::Value::String((*n).into())).collect()));
        plist::Value::Dictionary(d)
    }

    #[test]
    fn seule_une_liste_entierement_paysage_tourne_l_ecran() {
        assert!(paysage_selon_plist(&declaration(&["UIInterfaceOrientationLandscapeLeft", "UIInterfaceOrientationLandscapeRight"])));
        assert!(!paysage_selon_plist(&declaration(&["UIInterfaceOrientationPortrait", "UIInterfaceOrientationLandscapeLeft"])));
        assert!(!paysage_selon_plist(&declaration(&[])));
        assert!(!paysage_selon_plist(&plist::Value::Dictionary(plist::Dictionary::new())));
    }

    #[test]
    fn le_masque_du_delegue_suit_les_bits_d_uikit() {
        assert_eq!(paysage_selon_masque(2), Some(false));
        assert_eq!(paysage_selon_masque(24), Some(true));
        assert_eq!(paysage_selon_masque(30), Some(false));
        assert_eq!(paysage_selon_masque(0), None);
    }
}
