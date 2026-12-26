use crate::native::{interpose, Nu};
use unicorn_engine::unicorn_const::Prot;
use unicorn_engine::RegisterARM64 as R;

const GESTALT: &str = "/usr/lib/libMobileGestalt.dylib";
const FONDATION: &str = "/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation";
const NOMBRES: &str = "/System/Library/Frameworks/Foundation.framework/Foundation";

#[derive(Debug, PartialEq)]
pub enum Reponse {
    Texte(&'static str),
    Entier(i64),
}

pub fn reponse(cle: &str) -> Option<Reponse> {
    match cle {
        "DeviceClass" | "DeviceName" => Some(Reponse::Texte("iPhone")),
        "ProductType" => Some(Reponse::Texte(crate::profil::actif().identifiant)),
        "DeviceClassNumber" => Some(Reponse::Entier(1)),
        "HomeButtonType" => Some(Reponse::Entier(2)),
        "HasThinBezel" => Some(Reponse::Entier(1)),
        _ => None,
    }
}

#[derive(Default, Clone, Copy)]
pub struct Appareil {
    copie: u64,
    entier: u64,
    booleen: u64,
    texte: u64,
    nombre: u64,
    page: u64,
    occupe: u64,
}

fn cle(uc: &mut Nu<'_>) -> String {
    let objet = uc.reg_read(R::X0).unwrap_or(0);
    let mut champs = [0u8; 16];
    if uc.mem_read(objet.wrapping_add(16), &mut champs).is_err() {
        return String::new();
    }
    let pointeur = u64::from_le_bytes(champs[..8].try_into().unwrap_or_default()) & 0x7f_ffff_ffff;
    let longueur = u64::from_le_bytes(champs[8..].try_into().unwrap_or_default()).min(64);
    let mut nom = vec![0u8; longueur as usize];
    if uc.mem_read(pointeur, &mut nom).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&nom).into_owned()
}

fn ecrire(uc: &mut Nu<'_>, mots: &[u64], octets: &[u8]) -> u64 {
    let a = uc.get_data().appareil;
    let debut = a.page + a.occupe;
    let fin = debut + mots.len() as u64 * 8;
    let mut brut: Vec<u8> = mots.iter().flat_map(|m| m.to_le_bytes()).collect();
    brut.extend_from_slice(octets);
    brut.push(0);
    if a.occupe + brut.len() as u64 > 0x4000 {
        return 0;
    }
    uc.mem_write(debut, &brut).ok();
    if !octets.is_empty() {
        uc.mem_write(debut + 16, &fin.to_le_bytes()).ok();
    }
    uc.get_data_mut().appareil.occupe += (brut.len() as u64).next_multiple_of(16);
    debut
}

fn copier(uc: &mut Nu<'_>) -> Option<u64> {
    let a = uc.get_data().appareil;
    let objet = match reponse(&cle(uc)) {
        Some(Reponse::Texte(t)) => ecrire(uc, &[a.texte, 0x07c8, 0, t.len() as u64], t.as_bytes()),
        Some(Reponse::Entier(v)) => {
            let encodage = ecrire(uc, &[], b"q");
            ecrire(uc, &[a.nombre, encodage, v as u64], &[])
        }
        None => return Some(a.copie + 4),
    };
    uc.reg_write(R::X0, objet).ok();
    None
}

fn lire_entier(uc: &mut Nu<'_>) -> Option<u64> {
    match reponse(&cle(uc)) {
        Some(Reponse::Entier(v)) => {
            uc.reg_write(R::X0, v as u64).ok();
            None
        }
        _ => Some(uc.get_data().appareil.entier + 4),
    }
}

fn lire_booleen(uc: &mut Nu<'_>) -> Option<u64> {
    match reponse(&cle(uc)) {
        Some(Reponse::Entier(v)) => {
            uc.reg_write(R::X0, u64::from(v != 0)).ok();
            None
        }
        _ => Some(uc.get_data().appareil.booleen + 4),
    }
}

pub fn installer(uc: &mut Nu<'_>) {
    let adresse = |uc: &Nu<'_>, image: &str, nom: &str| {
        let cache = &uc.get_data().cache;
        cache.find_export(image, nom).or_else(|| cache.find_symbol(image, nom))
    };
    let (Some(copie), Some(entier), Some(booleen), Some(texte), Some(nombre)) = (
        adresse(uc, GESTALT, "_MGCopyAnswer"),
        adresse(uc, GESTALT, "_MGGetSInt32Answer"),
        adresse(uc, GESTALT, "_MGGetBoolAnswer"),
        adresse(uc, FONDATION, "___CFConstantStringClassReference"),
        adresse(uc, NOMBRES, "_OBJC_CLASS_$_NSConstantIntegerNumber"),
    ) else {
        eprintln!("[appareil] MobileGestalt incomplet dans le cache");
        return;
    };
    let Some(page) = crate::kernel::alloc_pages(uc, 0x4000, 0) else { return };
    uc.mem_protect(page, 0x4000, Prot::READ | Prot::WRITE).ok();
    uc.get_data_mut().appareil = Appareil { copie, entier, booleen, texte, nombre, page, occupe: 0 };
    interpose(uc, GESTALT, "_MGCopyAnswer", copier);
    interpose(uc, GESTALT, "_MGGetSInt32Answer", lire_entier);
    interpose(uc, GESTALT, "_MGGetBoolAnswer", lire_booleen);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_appareil_se_declare_comme_un_iphone_sans_bouton() {
        assert_eq!(reponse("DeviceClass"), Some(Reponse::Texte("iPhone")));
        assert_eq!(reponse("HomeButtonType"), Some(Reponse::Entier(2)));
        assert_eq!(reponse("cle-inconnue"), None);
    }
}
