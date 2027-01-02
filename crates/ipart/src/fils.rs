use crate::hle::{alloc, rd_u64, wr_u64, x, Action, Handler, Uc};
use unicorn_engine::RegisterARM64 as R;

const PILE: u64 = 0x10_0000;
const AVANCE_AU_REPOS: u64 = 100_000_000;
const TRANCHE_VIRTUELLE: u64 = 20_000_000;
const PLAFOND_DE_REPRISES: u32 = 20_000;
const PARTAGES: [R; 11] = [R::X19, R::X20, R::X21, R::X22, R::X23, R::X24, R::X25, R::X26, R::X27, R::X28, R::X29];
const FLOTTANTS: [R; 8] = [R::D8, R::D9, R::D10, R::D11, R::D12, R::D13, R::D14, R::D15];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motif {
    Signal(u64),
    Fin(usize),
    Delai,
    Boucle(u64),
    Verrou(u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EtatDeFil {
    Pret,
    Attend { motif: Motif, echeance: Option<u64> },
    Fini,
}

#[derive(Default)]
struct Contexte {
    entiers: [u64; 11],
    flottants: [u64; 8],
    pile: u64,
    suite: u64,
    depart: Option<u64>,
    x0: u64,
    tls: u64,
    appels: Vec<(u64, Option<Handler>, u64)>,
    taches: Vec<u64>,
    registres_de_taches: Vec<[u64; 11]>,
    registres_de_flux: Vec<[u64; 11]>,
    processeur: Option<unicorn_engine::Context>,
}

struct Source {
    adresse: u64,
    info: u64,
    action: u64,
    boucle: u64,
    signalee: bool,
}

#[derive(Default)]
struct Boucle {
    adresse: u64,
    arretee: bool,
    retours: Vec<u64>,
}

struct Fil {
    etat: EtatDeFil,
    contexte: Contexte,
}

pub struct Fils {
    fils: Vec<Fil>,
    courant: usize,
    reprises: u32,
    horizon: u64,
    repos: bool,
    a_reprendre: Option<usize>,
    appels_de_tranche: u32,
    coupure: bool,
    boucles: std::collections::HashMap<usize, Boucle>,
    sources: Vec<Source>,
    verrous: std::collections::HashMap<u64, (usize, u32)>,
}

impl Default for Fils {
    fn default() -> Self {
        Fils { fils: vec![Fil { etat: EtatDeFil::Pret, contexte: Contexte::default() }], courant: 0, reprises: 0, horizon: 0, repos: false, a_reprendre: None, appels_de_tranche: 0, coupure: false, boucles: Default::default(), sources: Vec::new(), verrous: Default::default() }
    }
}

impl Fils {
    pub fn compter_un_appel(&mut self) -> bool {
        if self.courant == 0 || self.a_reprendre.is_some() { return false; }
        self.appels_de_tranche += 1;
        if self.appels_de_tranche < APPELS_PAR_TRANCHE { return false; }
        self.appels_de_tranche = 0;
        self.coupure = true;
        true
    }

    pub fn prendre_la_coupure(&mut self) -> bool {
        std::mem::take(&mut self.coupure)
    }

    pub fn courant(&self) -> usize { self.courant }

    fn nouveau(&mut self, contexte: Contexte) -> usize {
        self.fils.push(Fil { etat: EtatDeFil::Pret, contexte });
        self.fils.len() - 1
    }

    fn attendre(&mut self, motif: Motif, echeance: Option<u64>) {
        let i = self.courant;
        self.fils[i].etat = EtatDeFil::Attend { motif, echeance };
    }

    pub fn reveiller(&mut self, cherche: Motif, tous: bool) {
        for f in &mut self.fils {
            if matches!(f.etat, EtatDeFil::Attend { motif, .. } if motif == cherche) {
                f.etat = EtatDeFil::Pret;
                if !tous { break; }
            }
        }
    }

    fn declencher(&mut self, boucle: u64) -> Option<(u64, u64)> {
        let s = self.sources.iter_mut().find(|s| s.boucle == boucle && s.signalee && s.action != 0)?;
        s.signalee = false;
        Some((s.action, s.info))
    }

    pub fn prendre(&mut self, verrou: u64) -> bool {
        let courant = self.courant;
        let v = self.verrous.entry(verrou).or_insert((courant, 0));
        if v.0 != courant { return false; }
        v.1 += 1;
        true
    }

    pub fn rendre(&mut self, verrou: u64) -> u32 {
        let courant = self.courant;
        let Some(v) = self.verrous.get_mut(&verrou) else { return 0 };
        if v.0 != courant { return 0; }
        v.1 -= 1;
        if v.1 == 0 {
            self.verrous.remove(&verrou);
            self.reveiller(Motif::Verrou(verrou), true);
        }
        1
    }

    pub fn entrer_au_repos(&mut self, maintenant: u64) {
        if self.repos { return; }
        self.repos = true;
        self.reprises = 0;
        self.horizon = maintenant + AVANCE_AU_REPOS;
    }

    pub fn choisir(&mut self, maintenant: &mut u64) -> Option<usize> {
        let au_repos = self.repos;
        let n = self.fils.len();
        let premier = usize::from(au_repos);
        for f in &mut self.fils[premier..] {
            if matches!(f.etat, EtatDeFil::Attend { echeance: Some(t), .. } if t <= *maintenant) {
                f.etat = EtatDeFil::Pret;
            }
        }
        let pret = (1..=n).map(|d| (self.courant + d) % n).find(|&i| i >= premier && self.fils[i].etat == EtatDeFil::Pret);
        if pret.is_some() { return pret; }
        let limite = if au_repos { self.horizon } else { u64::MAX };
        let (i, t) = (premier..n)
            .filter_map(|i| match self.fils[i].etat { EtatDeFil::Attend { echeance: Some(t), .. } if t <= limite => Some((i, t)), _ => None })
            .min_by_key(|&(_, t)| t)?;
        *maintenant = (*maintenant).max(t);
        self.fils[i].etat = EtatDeFil::Pret;
        Some(i)
    }
}

const APPELS_PAR_TRANCHE: u32 = 1_000;

fn boucle_de(uc: &mut Uc, fil: usize) -> u64 {
    if let Some(b) = uc.get_data().fils.boucles.get(&fil) { return b.adresse; }
    let adresse = alloc(uc, 32, 16);
    uc.get_data_mut().fils.boucles.insert(fil, Boucle { adresse, ..Boucle::default() });
    adresse
}

fn tourner(uc: &mut Uc) -> Action {
    let fil = uc.get_data().fils.courant;
    if fil == 0 { return Action::Void; }
    let boucle = boucle_de(uc, fil);
    let reprise = uc.get_data().stub_by_name.get("_CFRunLoopRun").copied().unwrap_or(0);
    let lr = uc.reg_read(R::LR).unwrap_or(0);
    let Some(b) = uc.get_data_mut().fils.boucles.get_mut(&fil) else { return Action::Void };
    if lr != reprise { b.retours.push(lr); }
    if std::mem::take(&mut b.arretee) {
        let retour = b.retours.pop().unwrap_or(0);
        uc.reg_write(R::LR, retour).ok();
        return Action::Tail(retour);
    }
    uc.reg_write(R::LR, reprise).ok();
    match uc.get_data_mut().fils.declencher(boucle) {
        Some((action, info)) => {
            uc.reg_write(R::X0, info).ok();
            Action::Tail(action)
        }
        None => bloquer(uc, Motif::Boucle(boucle), None, 0),
    }
}

fn ranger(uc: &mut Uc, suite: u64, x0: u64) {
    let mut entiers = [0u64; 11];
    for (case, reg) in entiers.iter_mut().zip(PARTAGES) { *case = uc.reg_read(reg).unwrap_or(0); }
    let mut flottants = [0u64; 8];
    for (case, reg) in flottants.iter_mut().zip(FLOTTANTS) { *case = uc.reg_read(reg).unwrap_or(0); }
    let pile = uc.reg_read(R::SP).unwrap_or(0);
    let h = uc.get_data_mut();
    let c = Contexte {
        entiers, flottants, pile, suite, x0, depart: None,
        tls: h.tls.block,
        appels: std::mem::take(&mut h.cont),
        taches: std::mem::take(&mut h.task_stack),
        registres_de_taches: std::mem::take(&mut h.saved_task_regs),
        registres_de_flux: std::mem::take(&mut h.flux.registres),
        processeur: None,
    };
    let i = h.fils.courant;
    h.fils.fils[i].contexte = c;
}

fn installer(uc: &mut Uc, i: usize) -> u64 {
    if uc.get_data().fils.fils[i].contexte.processeur.is_some() {
        uc.get_data_mut().fils.a_reprendre = Some(i);
        uc.emu_stop().ok();
        return 0;
    }
    let h = uc.get_data_mut();
    h.fils.courant = i;
    let c = std::mem::take(&mut h.fils.fils[i].contexte);
    h.tls.block = c.tls;
    h.cont = c.appels;
    h.task_stack = c.taches;
    h.saved_task_regs = c.registres_de_taches;
    h.flux.registres = c.registres_de_flux;
    for (val, reg) in c.entiers.into_iter().zip(PARTAGES) { uc.reg_write(reg, val).ok(); }
    for (val, reg) in c.flottants.into_iter().zip(FLOTTANTS) { uc.reg_write(reg, val).ok(); }
    uc.reg_write(R::SP, c.pile).ok();
    uc.reg_write(R::LR, c.suite).ok();
    uc.reg_write(R::X0, c.x0).ok();
    c.depart.unwrap_or(c.suite)
}

fn choisir(uc: &mut Uc) -> Option<usize> {
    let h = uc.get_data_mut();
    let mut maintenant = h.now_ns;
    let choix = h.fils.choisir(&mut maintenant);
    h.now_ns = maintenant;
    choix
}

fn bloquer(uc: &mut Uc, motif: Motif, echeance: Option<u64>, resultat: u64) -> Action {
    let suite = uc.reg_read(R::LR).unwrap_or(0);
    uc.get_data_mut().fils.attendre(motif, echeance);
    ranger(uc, suite, resultat);
    passer_la_main(uc)
}

fn passer_la_main(uc: &mut Uc) -> Action {
    let h = uc.get_data_mut();
    h.fils.reprises += u32::from(h.fils.repos);
    let epuise = h.fils.repos && h.fils.reprises > PLAFOND_DE_REPRISES;
    let suivant = if epuise { None } else { choisir(uc) };
    match suivant {
        Some(i) => Action::Tail(installer(uc, i)),
        None if uc.get_data().fils.repos => Action::Tail(installer(uc, 0)),
        None => {
            let h = uc.get_data_mut();
            let i = h.fils.courant;
            h.fils.fils[i].etat = EtatDeFil::Pret;
            h.log.push(format!("[fils] fil {i} en attente sans personne pour le réveiller"));
            Action::Tail(installer(uc, i))
        }
    }
}

fn changer_de_piles(uc: &mut Uc, c: &mut Contexte) {
    let h = uc.get_data_mut();
    std::mem::swap(&mut h.tls.block, &mut c.tls);
    std::mem::swap(&mut h.cont, &mut c.appels);
    std::mem::swap(&mut h.task_stack, &mut c.taches);
    std::mem::swap(&mut h.saved_task_regs, &mut c.registres_de_taches);
    std::mem::swap(&mut h.flux.registres, &mut c.registres_de_flux);
}

pub fn reprendre_interrompu(uc: &mut Uc) -> Option<u64> {
    let i = uc.get_data_mut().fils.a_reprendre.take()?;
    let mut c = std::mem::take(&mut uc.get_data_mut().fils.fils[i].contexte);
    uc.get_data_mut().fils.courant = i;
    changer_de_piles(uc, &mut c);
    uc.context_restore(c.processeur.as_ref()?).ok()?;
    uc.reg_read(R::PC).ok()
}

pub fn preempter(uc: &mut Uc) -> Option<u64> {
    let courant = uc.get_data().fils.courant;
    if courant == 0 { return None; }
    let h = uc.get_data_mut();
    h.now_ns += TRANCHE_VIRTUELLE;
    h.fils.horizon = h.fils.horizon.saturating_add(TRANCHE_VIRTUELLE);
    h.fils.reprises += u32::from(h.fils.repos);
    let epuise = h.fils.repos && h.fils.reprises > PLAFOND_DE_REPRISES;
    h.fils.fils[courant].etat = EtatDeFil::Attend { motif: Motif::Delai, echeance: None };
    let suivant = if epuise { None } else { choisir(uc) };
    uc.get_data_mut().fils.fils[courant].etat = EtatDeFil::Pret;
    let suivant = match suivant {
        Some(i) => i,
        None if epuise => 0,
        None => return None,
    };
    let mut processeur = uc.context_init().ok()?;
    uc.context_save(&mut processeur).ok()?;
    let mut c = Contexte { processeur: Some(processeur), ..Contexte::default() };
    changer_de_piles(uc, &mut c);
    uc.get_data_mut().fils.fils[courant].contexte = c;
    let suite = installer(uc, suivant);
    reprendre_interrompu(uc).or(Some(suite))
}

pub fn au_repos(uc: &mut Uc) -> bool {
    let courant = uc.get_data().fils.courant;
    if uc.get_data().fils.fils.len() == 1 { return false; }
    if courant != 0 {
        let h = uc.get_data_mut();
        h.fils.fils[courant].etat = EtatDeFil::Fini;
        h.fils.reveiller(Motif::Fin(courant), true);
    }
    let h = uc.get_data_mut();
    h.fils.entrer_au_repos(h.now_ns);
    let repos = crate::emu::STUB_BASE + 16;
    ranger(uc, repos, 0);
    uc.get_data_mut().fils.reprises += 1;
    let suivant = if uc.get_data().fils.reprises > PLAFOND_DE_REPRISES { None } else { choisir(uc) };
    if let Some(i) = suivant {
        let suite = installer(uc, i);
        uc.reg_write(R::X17, suite).ok();
        return true;
    }
    installer(uc, 0);
    let principale = boucle_de(uc, 0);
    let sous_plafond = uc.get_data().fils.reprises <= PLAFOND_DE_REPRISES;
    if let Some((action, info)) = sous_plafond.then(|| uc.get_data_mut().fils.declencher(principale)).flatten() {
        let appel = Action::Call { target: action, args: [info, 0, 0, 0, 0, 0], x8: 0, x20: 0, then: Some(|_| Action::Void) };
        crate::emu::apply(uc, appel, repos);
        return true;
    }
    if std::mem::take(&mut uc.get_data_mut().flux.a_redessiner) {
        let action = crate::hle::restart_root(uc);
        crate::emu::apply(uc, action, repos);
        return true;
    }
    uc.get_data_mut().fils.repos = false;
    false
}

const PRENDRE: &str = "_pthread_mutex_lock";
const PRENDRE_CXX: &str = "__ZNSt3__15mutex4lockEv";

fn verrouiller(uc: &mut Uc) -> Action {
    let verrou = x(uc, 0);
    if uc.get_data_mut().fils.prendre(verrou) { return Action::Ret(0); }
    let lr = uc.reg_read(R::LR).unwrap_or(0);
    let reprise = uc.get_data().stub_by_name.get(PRENDRE).or_else(|| uc.get_data().stub_by_name.get(PRENDRE_CXX)).copied().unwrap_or(lr);
    attendre_puis_reprendre(uc, Motif::Verrou(verrou), None, reprise, verrou, lr)
}

fn attendre_puis_reprendre(uc: &mut Uc, motif: Motif, echeance: Option<u64>, reprise: u64, x0: u64, lr: u64) -> Action {
    uc.get_data_mut().fils.attendre(motif, echeance);
    ranger(uc, lr, x0);
    let i = uc.get_data().fils.courant;
    uc.get_data_mut().fils.fils[i].contexte.depart = Some(reprise);
    passer_la_main(uc)
}

fn attendre_condition(uc: &mut Uc, condition: u64, verrou: u64, echeance: Option<u64>) -> Action {
    let lr = uc.reg_read(R::LR).unwrap_or(0);
    let tenu = uc.get_data_mut().fils.rendre(verrou) == 1;
    let reprise = uc.get_data().stub_by_name.get(PRENDRE).or_else(|| uc.get_data().stub_by_name.get(PRENDRE_CXX)).copied();
    match reprise {
        Some(reprise) if tenu => attendre_puis_reprendre(uc, Motif::Signal(condition), echeance, reprise, verrou, lr),
        _ => bloquer(uc, Motif::Signal(condition), echeance, 0),
    }
}

fn creer(uc: &mut Uc) -> Action {
    let (sortie, depart, argument) = (x(uc, 0), x(uc, 2), x(uc, 3));
    if std::env::var_os("IPART_SANS_FILS").is_some() {
        if sortie != 0 { wr_u64(uc, sortie, identifiant(1)); }
        return Action::Ret(0);
    }
    let i = ajouter(uc, depart, argument);
    if sortie != 0 { wr_u64(uc, sortie, identifiant(i)); }
    Action::Ret(0)
}

fn ajouter(uc: &mut Uc, depart: u64, argument: u64) -> usize {
    let pile = alloc(uc, PILE, 16) + PILE - 0x100;
    let c = Contexte { pile, suite: crate::emu::STUB_BASE + 16, depart: Some(depart), x0: argument, ..Contexte::default() };
    uc.get_data_mut().fils.nouveau(c)
}

pub fn lancer(uc: &mut Uc, depart: u64) -> bool {
    if std::env::var_os("IPART_SANS_FILS").is_some() || depart == 0 { return false; }
    ajouter(uc, depart, 0);
    true
}

fn identifiant(i: usize) -> u64 { 0x7000_0001 + i as u64 }

fn qualite_de_service(fil: usize) -> u64 { if fil == 0 { 0x21 } else { 0x15 } }

fn date_utc(instant: i64) -> [i32; 9] {
    let (jours, reste) = (instant.div_euclid(86_400), instant.rem_euclid(86_400));
    let z = jours + 719_468;
    let ere = z.div_euclid(146_097);
    let jour_d_ere = z - ere * 146_097;
    let an_d_ere = (jour_d_ere - jour_d_ere / 1460 + jour_d_ere / 36_524 - jour_d_ere / 146_096) / 365;
    let jour_d_an_mars = jour_d_ere - (365 * an_d_ere + an_d_ere / 4 - an_d_ere / 100);
    let mois_mars = (5 * jour_d_an_mars + 2) / 153;
    let jour = jour_d_an_mars - (153 * mois_mars + 2) / 5 + 1;
    let mois = if mois_mars < 10 { mois_mars + 3 } else { mois_mars - 9 };
    let an = an_d_ere + ere * 400 + i64::from(mois <= 2);
    let bissextile = an % 4 == 0 && (an % 100 != 0 || an % 400 == 0);
    let jour_d_an = if mois > 2 { jour_d_an_mars + 59 + i64::from(bissextile) } else { jour_d_an_mars - 306 };
    let semaine = (jours + 4).rem_euclid(7);
    [(reste % 60) as i32, (reste / 60 % 60) as i32, (reste / 3600) as i32, jour as i32, mois as i32 - 1, (an - 1900) as i32, semaine as i32, jour_d_an as i32, 0]
}

fn echeance_absolue(uc: &Uc, instant: u64) -> u64 {
    if instant == 0 { return uc.get_data().now_ns; }
    rd_u64(uc, instant).saturating_mul(1_000_000_000).saturating_add(rd_u64(uc, instant + 8))
}

fn dormir(uc: &mut Uc, duree: u64) -> Action {
    let t = uc.get_data().now_ns.saturating_add(duree);
    bloquer(uc, Motif::Delai, Some(t), 0)
}

pub fn lookup(nom: &str) -> Option<Handler> {
    let h: Handler = match nom {
        "_pthread_create" => creer,
        "__ZNSt3__119__thread_local_dataEv" => |uc| { let p = alloc(uc, 16, 16); wr_u64(uc, p, u64::from(u32::MAX)); Action::Ret(p) },
        "_pthread_self" => |uc| Action::Ret(identifiant(uc.get_data().fils.courant)),
        "_pthread_main_np" => |uc| Action::Ret((uc.get_data().fils.courant == 0) as u64),
        "_pthread_threadid_np" => |uc| {
            let (out, i) = (x(uc, 1), uc.get_data().fils.courant);
            if out != 0 { wr_u64(uc, out, i as u64 + 1); }
            Action::Ret(0)
        },
        "_pthread_mutex_lock" | "__ZNSt3__15mutex4lockEv" | "__ZNSt3__115recursive_mutex4lockEv" | "_os_unfair_lock_lock" => verrouiller,
        "_pthread_mutex_trylock" => |uc| { let v = x(uc, 0); Action::Ret(if uc.get_data_mut().fils.prendre(v) { 0 } else { 16 }) },
        "__ZNSt3__15mutex8try_lockEv" => |uc| { let v = x(uc, 0); Action::Ret(u64::from(uc.get_data_mut().fils.prendre(v))) },
        "_pthread_mutex_unlock" | "__ZNSt3__15mutex6unlockEv" | "__ZNSt3__115recursive_mutex6unlockEv" | "_os_unfair_lock_unlock" => |uc| {
            let v = x(uc, 0);
            uc.get_data_mut().fils.rendre(v);
            Action::Ret(0)
        },
        "_pthread_cond_wait" => |uc| { let (c, v) = (x(uc, 0), x(uc, 1)); attendre_condition(uc, c, v, None) },
        "__ZNSt3__118condition_variable4waitERNS_11unique_lockINS_5mutexEEE" => |uc| {
            let (c, l) = (x(uc, 0), x(uc, 1));
            let v = rd_u64(uc, l);
            attendre_condition(uc, c, v, None)
        },
        "_pthread_cond_timedwait" => |uc| {
            let (c, v, instant) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let t = echeance_absolue(uc, instant);
            attendre_condition(uc, c, v, Some(t))
        },
        n if n.starts_with("__ZNSt3__118condition_variable15__do_timed_wait") => |uc| {
            let (c, l, t) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let v = rd_u64(uc, l);
            attendre_condition(uc, c, v, Some(t))
        },
        "_pthread_cond_signal" | "__ZNSt3__118condition_variable10notify_oneEv" => |uc| {
            let c = x(uc, 0);
            uc.get_data_mut().fils.reveiller(Motif::Signal(c), false);
            Action::Ret(0)
        },
        "_pthread_cond_broadcast" | "__ZNSt3__118condition_variable10notify_allEv" => |uc| {
            let c = x(uc, 0);
            uc.get_data_mut().fils.reveiller(Motif::Signal(c), true);
            Action::Ret(0)
        },
        "_pthread_join" => |uc| {
            let cible = x(uc, 0).wrapping_sub(identifiant(0)) as usize;
            let vivant = uc.get_data().fils.fils.get(cible).is_some_and(|f| f.etat != EtatDeFil::Fini);
            if vivant { bloquer(uc, Motif::Fin(cible), None, 0) } else { Action::Ret(0) }
        },
        "_pthread_setname_np" => |_| Action::Ret(0),
        "_gettimeofday" => |uc| {
            let tv = x(uc, 0);
            uc.get_data_mut().now_ns += 1_000;
            let t = uc.get_data().now_ns;
            if tv != 0 {
                wr_u64(uc, tv, t / 1_000_000_000);
                wr_u64(uc, tv + 8, t % 1_000_000_000 / 1_000);
            }
            Action::Ret(0)
        },
        "_qos_class_self" => |uc| Action::Ret(qualite_de_service(uc.get_data().fils.courant)),
        "_pthread_get_qos_class_np" => |uc| {
            let (classe, priorite, courant) = (x(uc, 1), x(uc, 2), uc.get_data().fils.courant);
            if classe != 0 { uc.mem_write(classe, &(qualite_de_service(courant) as u32).to_le_bytes()).ok(); }
            if priorite != 0 { uc.mem_write(priorite, &0u32.to_le_bytes()).ok(); }
            Action::Ret(0)
        },
        "_clock_gettime" => |uc| {
            let sortie = x(uc, 1);
            uc.get_data_mut().now_ns += 1_000;
            let t = uc.get_data().now_ns;
            if sortie != 0 {
                wr_u64(uc, sortie, t / 1_000_000_000);
                wr_u64(uc, sortie + 8, t % 1_000_000_000);
            }
            Action::Ret(0)
        },
        "_gmtime_r" => |uc| {
            let (instant, sortie) = (x(uc, 0), x(uc, 1));
            if instant == 0 || sortie == 0 { return Action::Ret(0); }
            let champs = date_utc(rd_u64(uc, instant) as i64);
            let mut octets = [0u8; 56];
            for (i, v) in champs.into_iter().enumerate() {
                octets[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            uc.mem_write(sortie, &octets).ok();
            Action::Ret(sortie)
        },
        "__ZNSt3__16chrono12system_clock3nowEv" => |uc| Action::Ret(uc.get_data().now_ns / 1_000),
        "__ZNSt3__119__shared_mutex_base4lockEv" | "__ZNSt3__119__shared_mutex_base6unlockEv"
        | "__ZNSt3__119__shared_mutex_base11lock_sharedEv" | "__ZNSt3__119__shared_mutex_base13unlock_sharedEv" => |_| Action::Void,
        "__ZNSt3__15mutexD1Ev" | "__ZNSt3__118condition_variableD1Ev" | "__ZNSt3__16threadD1Ev" => |uc| Action::Ret(x(uc, 0)),
        "_CFRunLoopRun" => tourner,
        "_CFRunLoopGetMain" => |uc| Action::Ret(boucle_de(uc, 0)),
        "_CFRunLoopGetCurrent" => |uc| { let i = uc.get_data().fils.courant; Action::Ret(boucle_de(uc, i)) },
        "_CFRunLoopSourceCreate" => |uc| {
            let contexte = x(uc, 2);
            let (info, action) = (rd_u64(uc, contexte + 8), rd_u64(uc, contexte + 72));
            let adresse = alloc(uc, 32, 16);
            uc.get_data_mut().fils.sources.push(Source { adresse, info, action, boucle: 0, signalee: false });
            Action::Ret(adresse)
        },
        "_CFRunLoopAddSource" => |uc| {
            let (boucle, source) = (x(uc, 0), x(uc, 1));
            if let Some(s) = uc.get_data_mut().fils.sources.iter_mut().find(|s| s.adresse == source) { s.boucle = boucle; }
            Action::Void
        },
        "_CFRunLoopRemoveSource" => |uc| {
            let source = x(uc, 1);
            if let Some(s) = uc.get_data_mut().fils.sources.iter_mut().find(|s| s.adresse == source) { s.boucle = 0; }
            Action::Void
        },
        "_CFRunLoopSourceSignal" => |uc| {
            let source = x(uc, 0);
            if let Some(s) = uc.get_data_mut().fils.sources.iter_mut().find(|s| s.adresse == source) { s.signalee = true; }
            Action::Void
        },
        "_CFRunLoopWakeUp" => |uc| {
            let boucle = x(uc, 0);
            uc.get_data_mut().fils.reveiller(Motif::Boucle(boucle), true);
            Action::Void
        },
        "_CFRunLoopStop" => |uc| {
            let boucle = x(uc, 0);
            let h = uc.get_data_mut();
            if let Some(b) = h.fils.boucles.values_mut().find(|b| b.adresse == boucle) { b.arretee = true; }
            h.fils.reveiller(Motif::Boucle(boucle), true);
            Action::Void
        },
        "_CFRelease" => |_| Action::Void,
        "_munmap" => |_| Action::Ret(0),
        "_swift_getErrorValue" => |uc| {
            let (boite, sortie) = (x(uc, 0), x(uc, 2));
            let (meta, valeur) = crate::erreurs::contenu_de_boite(uc, boite);
            wr_u64(uc, sortie, valeur);
            wr_u64(uc, sortie + 8, meta);
            wr_u64(uc, sortie + 16, 0);
            Action::Void
        },
        "_swift_allocError" => |uc| {
            let (meta, valeur) = (x(uc, 0), x(uc, 2));
            let taille = crate::hle::size_of_meta(uc, meta);
            let boite = alloc(uc, 32 + taille, 16);
            wr_u64(uc, boite, meta);
            if valeur != 0 {
                let mut octets = vec![0u8; taille as usize];
                uc.mem_read(valeur, &mut octets).ok();
                uc.mem_write(boite + 32, &octets).ok();
            }
            Action::Ret2(boite, boite + 32)
        },
        "_sched_yield" => |uc| dormir(uc, 0),
        "_sleep" => |uc| { let s = x(uc, 0); dormir(uc, s.saturating_mul(1_000_000_000)) },
        "_nanosleep" => |uc| {
            let p = x(uc, 0);
            let d = rd_u64(uc, p).saturating_mul(1_000_000_000).saturating_add(rd_u64(uc, p + 8));
            dormir(uc, d)
        },
        _ => return None,
    };
    Some(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deux_fils() -> Fils {
        let mut f = Fils::default();
        f.nouveau(Contexte::default());
        f
    }

    #[test]
    fn a_waiting_thread_runs_again_only_once_signalled() {
        let mut f = deux_fils();
        f.courant = 1;
        f.attendre(Motif::Signal(8), None);
        let mut t = 0;
        f.entrer_au_repos(t);
        assert_eq!(f.choisir(&mut t), None);
        f.reveiller(Motif::Signal(9), true);
        assert_eq!(f.choisir(&mut t), None);
        f.reveiller(Motif::Signal(8), false);
        assert_eq!(f.choisir(&mut t), Some(1));
    }

    #[test]
    fn at_rest_only_close_deadlines_move_the_clock() {
        let mut f = deux_fils();
        f.courant = 1;
        f.attendre(Motif::Delai, Some(AVANCE_AU_REPOS * 3));
        let mut t = 0;
        f.entrer_au_repos(t);
        assert_eq!(f.choisir(&mut t), None);
        f.attendre(Motif::Delai, Some(5));
        assert_eq!(f.choisir(&mut t), Some(1));
        assert_eq!(t, 5);
    }

    #[test]
    fn un_delai_echu_n_est_pas_affame_par_un_fil_toujours_pret() {
        let mut f = deux_fils();
        f.nouveau(Contexte::default());
        f.courant = 1;
        f.attendre(Motif::Delai, Some(5));
        f.courant = 2;
        let mut t = 5;
        assert_eq!(f.choisir(&mut t), Some(0));
        f.courant = 0;
        assert_eq!(f.choisir(&mut t), Some(1));
    }

    #[test]
    fn la_date_utc_suit_le_calendrier_gregorien() {
        assert_eq!(date_utc(0), [0, 0, 0, 1, 0, 70, 4, 0, 0]);
        assert_eq!(date_utc(1_709_208_000), [0, 0, 12, 29, 1, 124, 4, 59, 0]);
        assert_eq!(date_utc(1_798_761_599), [59, 59, 23, 31, 11, 126, 4, 364, 0]);
    }

    #[test]
    fn a_periodic_timer_cannot_keep_the_rest_going() {
        let mut f = deux_fils();
        f.courant = 1;
        let mut t = 0;
        f.entrer_au_repos(t);
        let mut tours = 0;
        loop {
            f.attendre(Motif::Delai, Some(t + AVANCE_AU_REPOS / 4));
            if f.choisir(&mut t).is_none() { break; }
            tours += 1;
        }
        assert_eq!(tours, 4);
    }

    #[test]
    fn a_blocked_main_thread_lets_the_other_run_and_is_never_picked_at_rest() {
        let mut f = deux_fils();
        let mut t = 0;
        assert_eq!(f.choisir(&mut t), Some(1));
        f.courant = 1;
        assert_eq!(f.choisir(&mut t), Some(0));
        f.entrer_au_repos(t);
        assert_eq!(f.choisir(&mut t), Some(1));
    }

    #[test]
    fn a_held_lock_is_refused_to_others_until_released() {
        let mut f = deux_fils();
        assert!(f.prendre(8));
        assert!(f.prendre(8));
        f.courant = 1;
        assert!(!f.prendre(8));
        f.attendre(Motif::Verrou(8), None);
        f.courant = 0;
        assert_eq!(f.rendre(8), 1);
        assert!(matches!(f.fils[1].etat, EtatDeFil::Attend { .. }));
        f.rendre(8);
        assert_eq!(f.fils[1].etat, EtatDeFil::Pret);
    }
}

#[cfg(test)]
mod tests_du_decoupage {
    use super::*;

    #[test]
    fn only_secondary_threads_are_cut_into_slices_between_two_system_calls() {
        let mut f = Fils::default();
        assert!((0..3 * APPELS_PAR_TRANCHE).all(|_| !f.compter_un_appel()));
        f.courant = 1;
        assert_eq!((1..=APPELS_PAR_TRANCHE).find(|_| f.compter_un_appel()), Some(APPELS_PAR_TRANCHE));
        assert!(f.prendre_la_coupure());
        assert!(!f.prendre_la_coupure());
    }
}
