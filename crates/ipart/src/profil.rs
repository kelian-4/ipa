use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug, PartialEq)]
pub struct Profil {
    pub identifiant: &'static str,
    pub pixels: (u64, u64),
    pub echelle: f64,
    pub points_par_pouce: u64,
    pub marges_sures: [f64; 4],
    pub processeurs: u32,
    pub memoire: u64,
}

const PROFILS: [Profil; 2] = [
    Profil { identifiant: "iPhone12,1", pixels: (828, 1792), echelle: 2.0, points_par_pouce: 326, marges_sures: [48.0, 0.0, 34.0, 0.0], processeurs: 6, memoire: 4 << 30 },
    Profil { identifiant: "iPhone19,2", pixels: (1206, 2622), echelle: 3.0, points_par_pouce: 460, marges_sures: [62.0, 0.0, 34.0, 0.0], processeurs: 8, memoire: 8 << 30 },
];

pub fn chercher(identifiant: &str) -> Option<&'static Profil> {
    PROFILS.iter().find(|p| p.identifiant == identifiant)
}

pub fn actif() -> &'static Profil {
    static ACTIF: OnceLock<&Profil> = OnceLock::new();
    ACTIF.get_or_init(|| {
        let demande = std::env::var("IPART_APPAREIL").unwrap_or_else(|_| PROFILS[0].identifiant.into());
        chercher(&demande).unwrap_or_else(|| {
            let connus: Vec<&str> = PROFILS.iter().map(|p| p.identifiant).collect();
            eprintln!("erreur: appareil « {demande} » inconnu, disponibles : {}", connus.join(" "));
            std::process::exit(2)
        })
    })
}

pub fn version_systeme(racine: &Path) -> Option<(String, String)> {
    let valeur = plist::Value::from_file(racine.join("System/Library/CoreServices/SystemVersion.plist")).ok()?;
    let champ = |nom: &str| valeur.as_dictionary()?.get(nom)?.as_string().map(str::to_string);
    Some((champ("ProductVersion")?, champ("ProductBuildVersion")?))
}

pub fn version_active() -> Option<&'static (String, String)> {
    static VERSION: OnceLock<Option<(String, String)>> = OnceLock::new();
    VERSION.get_or_init(|| version_systeme(Path::new(&std::env::var_os("IPART_VFS_ROOT")?))).as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_profil_a_une_taille_en_points_entiere() {
        for p in &PROFILS {
            assert_eq!((p.pixels.0 as f64 / p.echelle).fract(), 0.0);
            assert_eq!((p.pixels.1 as f64 / p.echelle).fract(), 0.0);
        }
        assert_eq!(chercher("iPhone12,1").map(|p| p.pixels), Some((828, 1792)));
        assert_eq!(chercher("iPad1,1"), None);
    }

    #[test]
    fn la_version_vient_du_volume_systeme() {
        let racine = std::env::temp_dir().join(format!("ipart-version-{}", std::process::id()));
        let dossier = racine.join("System/Library/CoreServices");
        std::fs::create_dir_all(&dossier).unwrap();
        std::fs::write(dossier.join("SystemVersion.plist"), r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>ProductVersion</key><string>9.8</string><key>ProductBuildVersion</key><string>1A2</string></dict></plist>"#).unwrap();
        assert_eq!(version_systeme(&racine), Some(("9.8".into(), "1A2".into())));
        std::fs::remove_dir_all(&racine).unwrap();
    }
}
