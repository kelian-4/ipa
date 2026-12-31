use std::io::Read;
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct Requete {
    pub methode: String,
    pub url: String,
    pub entetes: Vec<(String, String)>,
    pub corps: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Reponse {
    pub statut: u16,
    pub entetes: Vec<(String, String)>,
    pub corps: Vec<u8>,
}

const TAILLE_MAXIMALE: u64 = 32 * 1024 * 1024;

pub fn envoyer(requete: &Requete, delai: Duration) -> Result<Reponse, String> {
    let agent = ureq::Agent::new_with_config(ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(delai)).build());
    let methode = if requete.methode.is_empty() { "GET" } else { requete.methode.as_str() };
    let mut constructeur = ureq::http::Request::builder().method(methode).uri(requete.url.as_str());
    for (nom, valeur) in &requete.entetes {
        constructeur = constructeur.header(nom, valeur);
    }
    let resultat = if requete.corps.is_empty() {
        constructeur.body(()).map_err(|e| e.to_string()).and_then(|r| agent.run(r).map_err(|e| e.to_string()))
    } else {
        constructeur.body(requete.corps.as_slice()).map_err(|e| e.to_string()).and_then(|r| agent.run(r).map_err(|e| e.to_string()))
    };
    let reponse = resultat?;
    let statut = reponse.status().as_u16();
    let entetes = reponse.headers().iter().map(|(n, v)| (n.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).collect();
    let mut corps = Vec::new();
    reponse.into_body().into_reader().take(TAILLE_MAXIMALE).read_to_end(&mut corps).map_err(|e| e.to_string())?;
    Ok(Reponse { statut, entetes, corps })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    fn serveur(reponse: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", ecoute.local_addr().unwrap());
        let fil = std::thread::spawn(move || {
            let (mut flux, _) = ecoute.accept().unwrap();
            let mut recu = Vec::new();
            let mut tampon = [0u8; 1024];
            loop {
                let n = flux.read(&mut tampon).unwrap();
                recu.extend_from_slice(&tampon[..n]);
                let texte = String::from_utf8_lossy(&recu);
                if n == 0 || texte.split_once("\r\n\r\n").is_some_and(|(tete, corps)| !tete.starts_with("POST") || corps.len() >= 5) {
                    break;
                }
            }
            flux.write_all(reponse.as_bytes()).unwrap();
            String::from_utf8_lossy(&recu).into_owned()
        });
        (url, fil)
    }

    #[test]
    fn une_requete_transmet_methode_entetes_et_corps() {
        let (url, fil) = serveur("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
        let requete = Requete { methode: "POST".into(), url: format!("{url}/api"), entetes: vec![("X-Essai".into(), "oui".into())], corps: b"salut".to_vec() };
        let reponse = envoyer(&requete, Duration::from_secs(5)).unwrap();
        let recu = fil.join().unwrap().to_lowercase();
        assert_eq!((reponse.statut, reponse.corps.as_slice()), (200, &b"{}"[..]));
        assert!(reponse.entetes.iter().any(|(n, v)| n == "content-type" && v == "application/json"));
        assert!(recu.starts_with("post /api ") && recu.contains("x-essai: oui") && recu.ends_with("salut"), "{recu}");
    }

    #[test]
    fn un_statut_d_erreur_est_une_reponse_et_non_un_echec() {
        let (url, fil) = serveur("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let reponse = envoyer(&Requete { url, ..Default::default() }, Duration::from_secs(5)).unwrap();
        fil.join().unwrap();
        assert_eq!(reponse.statut, 404);
    }
}
