use crate::hle::{alloc, desc_of, find_witness, make_swift_string, rd_cstr, rd_u32, rd_u64, rel32, witness_table, wr_u64, x, Action, Handler, Uc};
use unicorn_engine::RegisterARM64 as R;

pub fn lookup(name: &str) -> Option<Handler> {
    Some(match name {
        "_$ss5ErrorP10FoundationE20localizedDescriptionSSvg" => description_localisee,
        _ => return None,
    })
}

pub fn contenu_de_boite(uc: &mut Uc, boite: u64) -> (u64, u64) {
    let tete = rd_u64(uc, boite);
    if uc.get_data().data_names.get(&tete).is_some_and(|n| n == "_OBJC_CLASS_$_NSError") {
        let case = alloc(uc, 8, 8);
        wr_u64(uc, case, boite);
        return (tete, case);
    }
    (tete, boite + 32)
}

fn description_localisee(uc: &mut Uc) -> Action {
    let (meta, table, soi) = (x(uc, 0), x(uc, 1), x(uc, 20));
    let objet = rd_u64(uc, soi);
    if let Some(d) = crate::urlsession::description_d_erreur(uc, objet) {
        return chaine(uc, &d);
    }
    let desc = desc_of(uc, meta);
    let conformite = if desc == 0 { None } else { crate::hle::conformance_of(uc, desc, "LocalizedError") };
    if let Some(conformite) = conformite {
        let temoins = witness_table(uc, conformite, meta);
        let lire = find_witness(uc, temoins, "errorDescription");
        if lire != 0 {
            uc.get_data_mut().erreurs_en_cours.push((meta, soi));
            return Action::Call { target: lire, args: [meta, temoins, table, 0, 0, 0], x8: 0, x20: soi, then: Some(apres_description) };
        }
    }
    description_par_defaut(uc, meta, soi)
}

fn apres_description(uc: &mut Uc) -> Action {
    let (a, b) = (uc.reg_read(R::X0).unwrap_or(0), uc.reg_read(R::X1).unwrap_or(0));
    let (meta, soi) = uc.get_data_mut().erreurs_en_cours.pop().unwrap_or((0, 0));
    if b != 0 { return Action::Ret2(a, b); }
    description_par_defaut(uc, meta, soi)
}

fn description_par_defaut(uc: &mut Uc, meta: u64, soi: u64) -> Action {
    let desc = desc_of(uc, meta);
    let (domaine, enumeration) = if desc == 0 || !crate::hle::in_app(uc, desc) {
        (crate::hle::type_name(uc, meta), false)
    } else {
        (nom_complet(uc, desc), rd_u32(uc, desc) & 0x1f == 18)
    };
    let code = if enumeration { crate::hle::enum_tag(uc, soi, meta) } else { 1 };
    let texte = phrase_par_defaut(&domaine, code);
    chaine(uc, &texte)
}

fn phrase_par_defaut(domaine: &str, code: u64) -> String {
    format!("The operation couldn’t be completed. ({domaine} error {code}.)")
}

fn nom_complet(uc: &mut Uc, desc: u64) -> String {
    let mut noms = Vec::new();
    let mut d = desc;
    for _ in 0..8 {
        let genre = rd_u32(uc, d) & 0x1f;
        if genre == 0 || genre >= 16 { noms.push(rd_cstr(uc, rel32(uc, d + 8))); }
        let mut parent = rel32(uc, d + 4);
        if parent == d + 4 { break; }
        if parent & 1 == 1 { parent = rd_u64(uc, parent & !1); }
        if genre == 0 || !crate::hle::in_app(uc, parent) { break; }
        d = parent;
    }
    noms.reverse();
    noms.join(".")
}

fn chaine(uc: &mut Uc, s: &str) -> Action {
    let (a, b) = make_swift_string(uc, s);
    Action::Ret2(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_phrase_par_defaut_suit_foundation() {
        assert_eq!(phrase_par_defaut("Amber.Panne", 1), "The operation couldn’t be completed. (Amber.Panne error 1.)");
    }
}
