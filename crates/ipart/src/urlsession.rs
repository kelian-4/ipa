use std::collections::VecDeque;
use std::time::Duration;

use crate::foundation::{new_obj, new_str, singleton, str_of, HObj};
use crate::hle::{alloc, rd_u64, x, Action, Uc};
use crate::http::{envoyer, Reponse, Requete};

const DELAI: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub enum Objet {
    Session { delegue: u64 },
    Requete(Requete),
    Tache { session: u64, requete: Requete, reponse: u64, bloc: u64, numero: u64, etat: u64 },
    Reponse { statut: u16, entetes: Vec<(String, String)>, url: String },
    Erreur { domaine: &'static str, code: i64, description: String },
    Ensemble(String),
    Enumerateur(VecDeque<u64>),
}

#[derive(Debug, Clone, Copy)]
pub enum Rappel {
    Methode { cible: u64, selecteur: &'static str, args: [u64; 3] },
    Bloc { bloc: u64, args: [u64; 3] },
}

#[derive(Default)]
pub struct Reseau {
    rappels: VecDeque<Rappel>,
    taches: u64,
}

pub fn code_d_erreur(description: &str) -> i64 {
    let d = description.to_ascii_lowercase();
    if d.contains("timeout") || d.contains("timed out") { -1001 }
    else if d.contains("resolve") || d.contains("lookup") || d.contains("dns") { -1003 }
    else if d.contains("tls") || d.contains("certificate") { -1200 }
    else if d.contains("désactivé") { -1009 }
    else { -1004 }
}

pub fn caracteres_admis(ensemble: &str) -> Option<&'static str> {
    Some(match ensemble {
        "URLHostAllowedCharacterSet" => "!$&'()*+,-.:;=[]_~",
        "URLPathAllowedCharacterSet" => "!$&'()*+,-./:=@_~",
        "URLQueryAllowedCharacterSet" | "URLFragmentAllowedCharacterSet" => "!$&'()*+,-./:;=?@_~",
        "URLUserAllowedCharacterSet" | "URLPasswordAllowedCharacterSet" => "!$&'()*+,-.;=_~",
        _ => return None,
    })
}

fn ensemble_url(nom: &str) -> Option<String> {
    let ponctuation = caracteres_admis(nom)?;
    Some(('0'..='9').chain('A'..='Z').chain('a'..='z').chain(ponctuation.chars()).collect())
}

pub fn encoder_pour_cent(texte: &str, admis: &str) -> String {
    texte.bytes().map(|o| if o.is_ascii() && admis.contains(char::from(o)) { char::from(o).to_string() } else { format!("%{o:02X}") }).collect()
}

pub fn hote(url: &str) -> Option<&str> {
    let autorite = url.split_once("://")?.1.split(['/', '?', '#']).next()?;
    let sans_identite = autorite.rsplit('@').next()?;
    let hote = match sans_identite.strip_prefix('[') { Some(v6) => v6.split(']').next()?, None => sans_identite.split(':').next()? };
    (!hote.is_empty()).then_some(hote)
}

pub fn rediriger(url: &str, base: &str) -> String {
    let chemin = url.split_once("://").map_or("", |(_, reste)| reste.find(['/', '?']).map_or("", |i| &reste[i..]));
    format!("{}{chemin}", base.trim_end_matches('/'))
}

fn transmettre(requete: &Requete) -> Result<Reponse, String> {
    if std::env::var_os("IPART_SANS_RESEAU").is_some() { return Err("réseau désactivé".into()); }
    match std::env::var("IPART_RESEAU_VERS") {
        Ok(base) => envoyer(&Requete { url: rediriger(&requete.url, &base), ..requete.clone() }, DELAI),
        Err(_) => envoyer(requete, DELAI),
    }
}

pub fn poser_entete(entetes: &mut Vec<(String, String)>, nom: String, valeur: String, ajouter: bool) {
    match entetes.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(&nom)) {
        Some((_, v)) if ajouter => { v.push(','); v.push_str(&valeur); }
        Some((_, v)) => *v = valeur,
        None => entetes.push((nom, valeur)),
    }
}

fn objet(uc: &Uc, o: u64) -> Option<Objet> {
    match uc.get_data().objc.hobjs.get(&o) { Some(HObj::Reseau(v)) => Some((**v).clone()), _ => None }
}

pub fn description_d_erreur(uc: &Uc, o: u64) -> Option<String> {
    match objet(uc, o) { Some(Objet::Erreur { description, .. }) => Some(description), _ => None }
}

pub fn erreur_de_codage(uc: &mut Uc, operation: &str) -> u64 {
    let description = format!("ipart ne prend pas encore en charge {operation}.");
    eprintln!("[absent] {operation}");
    creer(uc, "NSError", Objet::Erreur { domaine: "NSCocoaErrorDomain", code: 4864, description })
}

fn modifier(uc: &mut Uc, o: u64, f: impl FnOnce(&mut Objet)) {
    if let Some(HObj::Reseau(v)) = uc.get_data_mut().objc.hobjs.get_mut(&o) { f(v) }
}

fn creer(uc: &mut Uc, classe: &str, o: Objet) -> u64 { new_obj(uc, classe, HObj::Reseau(Box::new(o))) }

fn url_de(uc: &Uc, url: u64) -> String {
    match uc.get_data().objc.hobjs.get(&url) { Some(HObj::Url(u)) => u.clone(), _ => String::new() }
}

fn octets(uc: &Uc, donnees: u64) -> Vec<u8> {
    match uc.get_data().objc.hobjs.get(&donnees) { Some(HObj::Data(d)) => d.clone(), _ => Vec::new() }
}

fn requete_de(uc: &Uc, o: u64) -> Requete {
    match objet(uc, o) {
        Some(Objet::Requete(r)) => r,
        _ => Requete { url: url_de(uc, o), ..Requete::default() },
    }
}

fn nouvelle_requete(uc: &mut Uc, url: u64) -> u64 {
    let url = url_de(uc, url);
    creer(uc, "NSMutableURLRequest", Objet::Requete(Requete { methode: "GET".into(), url, ..Requete::default() }))
}

fn dictionnaire(uc: &mut Uc, paires: &[(String, String)]) -> u64 {
    let paires: Vec<(u64, u64)> = paires.iter().map(|(n, v)| (new_str(uc, n), new_str(uc, v))).collect();
    new_obj(uc, "NSDictionary", HObj::Dict(paires))
}

fn achever(uc: &mut Uc, tache: u64, resultat: Result<Reponse, String>) {
    let Some(Objet::Tache { session, requete, bloc, .. }) = objet(uc, tache) else { return };
    let (reponse, donnees, erreur) = match resultat {
        Ok(r) => {
            let reponse = creer(uc, "NSHTTPURLResponse", Objet::Reponse { statut: r.statut, entetes: r.entetes, url: requete.url });
            (reponse, new_obj(uc, "NSData", HObj::Data(r.corps)), 0)
        }
        Err(description) => (0, 0, creer(uc, "NSError", Objet::Erreur { domaine: "NSURLErrorDomain", code: code_d_erreur(&description), description })),
    };
    modifier(uc, tache, |o| if let Objet::Tache { reponse: r, .. } = o { *r = reponse });
    let delegue = match objet(uc, session) { Some(Objet::Session { delegue }) => delegue, _ => 0 };
    let file = &mut uc.get_data_mut().reseau.rappels;
    if bloc != 0 {
        file.push_back(Rappel::Bloc { bloc, args: [donnees, reponse, erreur] });
    } else if delegue != 0 {
        if donnees != 0 {
            file.push_back(Rappel::Methode { cible: delegue, selecteur: "URLSession:dataTask:didReceiveData:", args: [session, tache, donnees] });
        }
        file.push_back(Rappel::Methode { cible: delegue, selecteur: "URLSession:task:didCompleteWithError:", args: [session, tache, erreur] });
    }
}

fn lancer(uc: &mut Uc, tache: u64) {
    let Some(Objet::Tache { requete, .. }) = objet(uc, tache) else { return };
    let resultat = transmettre(&requete);
    if std::env::var_os("IPART_RESEAU").is_some() {
        match &resultat {
            Ok(r) => eprintln!("[reseau] {} {} -> {} ({} octets)", requete.methode, requete.url, r.statut, r.corps.len()),
            Err(e) => eprintln!("[reseau] {} {} -> {e}", requete.methode, requete.url),
        }
    }
    modifier(uc, tache, |o| if let Objet::Tache { etat, .. } = o { *etat = 3 });
    achever(uc, tache, resultat);
    let entree = uc.get_data().stub_by_name.get("__rappel_reseau").copied().unwrap_or(0);
    if !crate::fils::lancer(uc, entree) {
        uc.get_data_mut().log.push("[reseau] réponse non livrée : les fils sont désactivés".into());
    }
}

pub fn livrer(uc: &mut Uc) -> Action {
    loop {
        let Some(rappel) = uc.get_data_mut().reseau.rappels.pop_front() else { return Action::Void };
        let (cible, args) = match rappel {
            Rappel::Methode { cible, selecteur, args } => {
                let classe = rd_u64(uc, cible) & 0x0000_000f_ffff_fff8;
                let Some(imp) = crate::objc::find_method_pub(uc, classe, selecteur) else { continue };
                let s = crate::objc::sel_ptr_pub(uc, selecteur);
                (imp, [cible, s, args[0], args[1], args[2], 0])
            }
            Rappel::Bloc { bloc, args } => (rd_u64(uc, bloc + 16), [bloc, args[0], args[1], args[2], 0, 0]),
        };
        return Action::Call { target: cible, args, x8: 0, x20: 0, then: Some(livrer) };
    }
}

pub fn msg(uc: &mut Uc, recv: u64, classe: &str, cote_classe: bool, sel: &str) -> Option<Action> {
    let (a2, a3) = (x(uc, 2), x(uc, 3));
    if cote_classe {
        return Some(match (classe, sel) {
            ("NSURLSessionConfiguration", _) if sel.ends_with("SessionConfiguration") => Action::Ret(singleton(uc, "NSURLSessionConfiguration")),
            ("NSURLSession", "sessionWithConfiguration:delegate:delegateQueue:") => Action::Ret(creer(uc, "NSURLSession", Objet::Session { delegue: a3 })),
            ("NSURLSession", "sessionWithConfiguration:") => Action::Ret(creer(uc, "NSURLSession", Objet::Session { delegue: 0 })),
            ("NSURLRequest" | "NSMutableURLRequest", "requestWithURL:") => Action::Ret(nouvelle_requete(uc, a2)),
            ("NSURLRequest" | "NSMutableURLRequest", "alloc") => Action::Ret(creer(uc, "NSMutableURLRequest", Objet::Requete(Requete { methode: "GET".into(), ..Requete::default() }))),
            ("NSCharacterSet", _) if caracteres_admis(sel).is_some() => { let e = ensemble_url(sel)?; Action::Ret(creer(uc, "NSCharacterSet", Objet::Ensemble(e))) }
            ("NSNull", "null") => Action::Ret(singleton(uc, "NSNull")),
            ("NSOperationQueue", "currentQueue" | "mainQueue") => Action::Ret(singleton(uc, "NSOperationQueue")),
            ("NSBundle", "bundleForClass:") => Action::Ret(new_obj(uc, "NSBundle", HObj::Bundle)),
            ("NSHTTPCookieStorage", "sharedHTTPCookieStorage" | "sharedCookieStorageForGroupContainerIdentifier:") => Action::Ret(singleton(uc, "NSHTTPCookieStorage")),
            ("NSURL", "URLWithString:") => { let s = str_of(uc, a2)?; Action::Ret(new_obj(uc, "NSURL", HObj::Url(s))) }
            _ => return None,
        });
    }
    if sel == "stringByAddingPercentEncodingWithAllowedCharacters:" {
        let texte = str_of(uc, recv)?;
        let Some(Objet::Ensemble(admis)) = objet(uc, a2) else { return None };
        return Some(Action::Ret(new_str(uc, &encoder_pour_cent(&texte, &admis))));
    }
    if classe == "NSHTTPCookieStorage" && sel == "cookies" { return Some(Action::Ret(new_obj(uc, "NSArray", HObj::Arr(Vec::new())))); }
    if classe == "NSURL" && sel == "initWithString:" {
        let texte = str_of(uc, a2)?;
        if texte.is_empty() { return Some(Action::Ret(0)); }
        uc.get_data_mut().objc.hobjs.insert(recv, HObj::Url(texte));
        return Some(Action::Ret(recv));
    }
    if sel == "host" {
        let url = url_de(uc, recv);
        return Some(match hote(&url) { Some(h) => Action::Ret(new_str(uc, h)), None => Action::Ret(0) });
    }
    if classe == "NSMutableData" && sel == "init" {
        uc.get_data_mut().objc.hobjs.insert(recv, HObj::Data(Vec::new()));
        return Some(Action::Ret(recv));
    }
    if classe == "NSMutableData" && sel == "appendBytes:length:" {
        let mut ajout = vec![0; a3.min(32 * 1024 * 1024) as usize];
        uc.mem_read(a2, &mut ajout).ok();
        if let Some(HObj::Data(d)) = uc.get_data_mut().objc.hobjs.get_mut(&recv) { d.extend_from_slice(&ajout); }
        return Some(Action::Void);
    }
    if classe == "NSString" && sel == "initWithData:encoding:" {
        let brut = octets(uc, a2);
        let texte = match a3 {
            1 | 4 => String::from_utf8(brut).ok(),
            5 => Some(brut.into_iter().map(char::from).collect()),
            _ => return None,
        };
        let Some(texte) = texte else { return Some(Action::Ret(0)) };
        uc.get_data_mut().objc.hobjs.insert(recv, HObj::Str(texte));
        return Some(Action::Ret(recv));
    }
    if classe == "NSDictionary" && sel == "keyEnumerator" {
        let cles = match uc.get_data().objc.hobjs.get(&recv) { Some(HObj::Dict(paires)) => paires.iter().map(|(c, _)| *c).collect(), _ => VecDeque::new() };
        return Some(Action::Ret(creer(uc, "NSEnumerator", Objet::Enumerateur(cles))));
    }
    if classe == "NSData" || classe == "NSMutableData" {
        return Some(match sel {
            "length" => Action::Ret(octets(uc, recv).len() as u64),
            "bytes" => {
                let d = octets(uc, recv);
                let p = alloc(uc, d.len().max(1) as u64, 16);
                uc.mem_write(p, &d).ok();
                Action::Ret(p)
            }
            _ => return None,
        });
    }
    Some(match (objet(uc, recv)?, sel) {
        (Objet::Session { .. }, "dataTaskWithRequest:" | "dataTaskWithRequest:completionHandler:" | "dataTaskWithURL:" | "dataTaskWithURL:completionHandler:") => {
            let requete = requete_de(uc, a2);
            let requete = Requete { methode: if requete.methode.is_empty() { "GET".into() } else { requete.methode.clone() }, ..requete };
            let bloc = if sel.ends_with("completionHandler:") { a3 } else { 0 };
            uc.get_data_mut().reseau.taches += 1;
            let numero = uc.get_data().reseau.taches;
            Action::Ret(creer(uc, "NSURLSessionDataTask", Objet::Tache { session: recv, requete, reponse: 0, bloc, numero, etat: 1 }))
        }
        (Objet::Ensemble(e), "mutableCopy") => Action::Ret(creer(uc, "NSMutableCharacterSet", Objet::Ensemble(e))),
        (Objet::Ensemble(e), "characterIsMember:") => Action::Ret(char::from_u32(a2 as u32 & 0xffff).is_some_and(|c| e.contains(c)) as u64),
        (Objet::Ensemble(mut e), "addCharactersInString:" | "removeCharactersInString:") => {
            let texte = str_of(uc, a2).unwrap_or_default();
            if sel.starts_with("add") { e.push_str(&texte) } else { e.retain(|c| !texte.contains(c)) }
            modifier(uc, recv, |o| *o = Objet::Ensemble(e));
            Action::Void
        }
        (Objet::Enumerateur(mut reste), "nextObject") => {
            let suivant = reste.pop_front().unwrap_or(0);
            modifier(uc, recv, |o| *o = Objet::Enumerateur(reste));
            Action::Ret(suivant)
        }
        (Objet::Tache { .. }, "resume") => { lancer(uc, recv); Action::Void }
        (Objet::Tache { .. }, "cancel") => Action::Void,
        (Objet::Tache { numero, .. }, "taskIdentifier") => Action::Ret(numero),
        (Objet::Tache { etat, .. }, "state") => Action::Ret(etat),
        (Objet::Tache { reponse, .. }, "response") => Action::Ret(reponse),
        (Objet::Tache { requete, .. }, "originalRequest" | "currentRequest") => Action::Ret(creer(uc, "NSMutableURLRequest", Objet::Requete(requete))),
        (Objet::Requete(_), "initWithURL:") => { let url = url_de(uc, a2); modifier(uc, recv, |o| if let Objet::Requete(r) = o { r.url = url }); Action::Ret(recv) }
        (Objet::Requete(_), "init") => Action::Ret(recv),
        (Objet::Requete(_), "setURL:") => { let url = url_de(uc, a2); modifier(uc, recv, |o| if let Objet::Requete(r) = o { r.url = url }); Action::Void }
        (Objet::Requete(_), "setHTTPMethod:") => { let m = str_of(uc, a2).unwrap_or_default(); modifier(uc, recv, |o| if let Objet::Requete(r) = o { r.methode = m }); Action::Void }
        (Objet::Requete(_), "setHTTPBody:") => { let c = octets(uc, a2); modifier(uc, recv, |o| if let Objet::Requete(r) = o { r.corps = c }); Action::Void }
        (Objet::Requete(_), "setValue:forHTTPHeaderField:" | "addValue:forHTTPHeaderField:") => {
            let (valeur, nom) = (str_of(uc, a2).unwrap_or_default(), str_of(uc, a3).unwrap_or_default());
            let ajouter = sel.starts_with("add");
            modifier(uc, recv, |o| if let Objet::Requete(r) = o { poser_entete(&mut r.entetes, nom, valeur, ajouter) });
            Action::Void
        }
        (Objet::Requete(_), "setCachePolicy:" | "setTimeoutInterval:" | "setHTTPShouldHandleCookies:") => Action::Void,
        (Objet::Requete(r), "valueForHTTPHeaderField:") => {
            let nom = str_of(uc, a2).unwrap_or_default();
            match r.entetes.iter().find(|(n, _)| n.eq_ignore_ascii_case(&nom)) { Some((_, v)) => Action::Ret(new_str(uc, v)), None => Action::Ret(0) }
        }
        (Objet::Requete(r), "HTTPMethod") => Action::Ret(new_str(uc, &r.methode)),
        (Objet::Requete(r), "URL") => Action::Ret(new_obj(uc, "NSURL", HObj::Url(r.url))),
        (Objet::Reponse { statut, .. }, "statusCode") => Action::Ret(u64::from(statut)),
        (Objet::Reponse { entetes, .. }, "allHeaderFields") => Action::Ret(dictionnaire(uc, &entetes)),
        (Objet::Reponse { url, .. }, "URL") => Action::Ret(new_obj(uc, "NSURL", HObj::Url(url))),
        (Objet::Erreur { code, .. }, "code") => Action::Ret(code as u64),
        (Objet::Erreur { domaine, .. }, "domain") => Action::Ret(new_str(uc, domaine)),
        (Objet::Erreur { description, .. }, "localizedDescription" | "description") => Action::Ret(new_str(uc, &description)),
        (Objet::Erreur { .. }, "userInfo") => Action::Ret(dictionnaire(uc, &[])),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_encodage_pour_cent_suit_l_ensemble_admis() {
        let chemin = ensemble_url("URLPathAllowedCharacterSet").unwrap();
        assert_eq!(encoder_pour_cent("/a b;é?x=1", &chemin), "/a%20b%3B%C3%A9%3Fx=1");
    }

    #[test]
    fn l_hote_et_la_redirection_gardent_chemin_et_requete() {
        assert_eq!(hote("https://u:m@exemple.test:8443/a?b=1"), Some("exemple.test"));
        assert_eq!(hote("file:///tmp/x"), None);
        assert_eq!(rediriger("https://exemple.test/a/b?c=1", "http://127.0.0.1:80/"), "http://127.0.0.1:80/a/b?c=1");
        assert_eq!(rediriger("https://exemple.test", "http://127.0.0.1:80"), "http://127.0.0.1:80");
    }

    #[test]
    fn un_entete_est_remplace_ou_complete_sans_tenir_compte_de_la_casse() {
        let mut e = Vec::new();
        poser_entete(&mut e, "Accept".into(), "a".into(), false);
        poser_entete(&mut e, "accept".into(), "b".into(), true);
        assert_eq!(e, [("Accept".to_string(), "a,b".to_string())]);
        poser_entete(&mut e, "ACCEPT".into(), "c".into(), false);
        assert_eq!(e, [("Accept".to_string(), "c".to_string())]);
    }

    #[test]
    fn les_echecs_ont_les_codes_documentes_de_nsurlerror() {
        assert_eq!(code_d_erreur("timeout: global"), -1001);
        assert_eq!(code_d_erreur("failed to resolve host"), -1003);
        assert_eq!(code_d_erreur("invalid peer certificate"), -1200);
        assert_eq!(code_d_erreur("connection refused"), -1004);
    }
}
