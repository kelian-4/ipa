use crate::foundation::{new_obj, new_str, HObj};
use crate::hle::{align_of_meta, size_of_meta, alloc, make_swift_string, rd_u32, rd_u64, wr_u64, x, Action, Handler, Uc};
use crate::ui::swift_string;
use serde_json::Value;
use unicorn_engine::RegisterARM64 as R;

const SEED: u64 = 0x5eed_1234_abcd_0001;

fn mix(mut h: u64, v: u64) -> u64 {
    h ^= v.wrapping_add(0x9e37_79b9_7f4a_7c15).wrapping_add(h << 6).wrapping_add(h >> 2);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

pub fn hash_string(seed: u64, s: &str) -> u64 {
    let mut h = seed;
    for b in s.bytes() { h = mix(h, b as u64); }
    mix(h, s.len() as u64)
}

const UTF8_ENCODING: u64 = 4;
const DISTANT_PAST: f64 = -63_114_076_800.0;

const OBJECT_REFERENCE_SIZE: u64 = 8;

fn array_count(uc: &Uc, arr: u64) -> u64 {
    let buf = rd_u64(uc, arr);
    if buf == 0 { 0 } else { rd_u64(uc, buf + 0x10) }
}

fn array_reserve(uc: &mut Uc, arr: u64, wanted: u64, size: u64) {
    let old = rd_u64(uc, arr);
    let count = array_count(uc, arr);
    let have = if old == 0 { 0 } else { rd_u64(uc, old + 0x18) >> 1 };
    if old != 0 && have >= wanted && have > 0 && rd_u64(uc, old + 0x20 - 8) != 0 { return; }
    let cap = wanted.max(count * 2).max(4);
    let buf = alloc(uc, 0x20 + size * cap, 16);
    let mut items = vec![0u8; (size * count) as usize];
    if count > 0 { uc.mem_read(old + 0x20, &mut items).ok(); }
    uc.mem_write(buf + 0x20, &items).ok();
    wr_u64(uc, buf + 8, 3);
    wr_u64(uc, buf + 0x10, count);
    wr_u64(uc, buf + 0x18, cap << 1);
    wr_u64(uc, arr, buf);
}

pub fn make_data(uc: &mut Uc, bytes: &[u8]) -> (u64, u64) {
    let st = alloc(uc, 64, 16);
    let buf = alloc(uc, bytes.len() as u64 + 1, 16);
    uc.mem_write(buf, bytes).ok();
    wr_u64(uc, st + 0x10, buf);
    wr_u64(uc, st + 0x18, bytes.len() as u64);
    wr_u64(uc, st + 0x20, 0xDA7A_DA7A);
    ((bytes.len() as u64) << 32, 0x4000_0000_0000_0000 | st)
}

pub fn data_bytes(uc: &mut Uc, w0: u64, w1: u64) -> Vec<u8> {
    let st = w1 & 0x00ff_ffff_ffff_ffff;
    if std::env::var("IPART_EV").is_ok() { eprintln!("[data] w0={w0:#x} w1={w1:#x} magic={:#x}", rd_u64(uc, st + 0x20)); }
    if rd_u64(uc, st + 0x20) != 0xDA7A_DA7A { return vec![]; }
    let (buf, len) = (rd_u64(uc, st + 0x10), rd_u64(uc, st + 0x18));
    let lo = w0 & 0xffff_ffff;
    let hi = w0 >> 32;
    let (a, b) = if hi > 0 && hi <= len { (lo.min(hi), hi) } else { (0, len) };
    let mut v = vec![0u8; (b - a) as usize];
    uc.mem_read(buf + a, &mut v).ok();
    v
}

fn json_to_obj(uc: &mut Uc, v: &Value) -> u64 {
    match v {
        Value::String(s) => new_str(uc, s),
        Value::Number(n) => new_obj(uc, "NSNumber", HObj::Num(n.as_f64().unwrap_or(0.0))),
        Value::Bool(b) => new_obj(uc, "NSNumber", HObj::Num(if *b { 1.0 } else { 0.0 })),
        Value::Null => new_obj(uc, "NSNull", HObj::Num(0.0)),
        Value::Array(a) => {
            let items: Vec<u64> = a.iter().map(|e| json_to_obj(uc, e)).collect();
            new_obj(uc, "NSArray", HObj::Arr(items))
        }
        Value::Object(m) => {
            let items: Vec<(u64, u64)> = m.iter().map(|(k, e)| { let ko = new_str(uc, k); (ko, json_to_obj(uc, e)) }).collect();
            new_obj(uc, "NSDictionary", HObj::Dict(items))
        }
    }
}

fn any_box(uc: &mut Uc, obj: u64) -> u64 {
    let b = alloc(uc, 32, 16);
    if uc.get_data_mut().host_meta == 0 {
        let m = crate::hle::make_meta(uc, 0, 8, 8, &[]);
        uc.get_data_mut().host_meta = m;
    }
    let cls = uc.get_data_mut().host_meta;
    wr_u64(uc, b, obj);
    wr_u64(uc, b + 0x18, cls);
    b
}

fn native_dict(uc: &mut Uc, entries: &[(String, u64)]) -> u64 {
    let n = entries.len() as u64;
    let mut scale = 1u32;
    while ((1u64 << scale) * 3 / 4) < n { scale += 1; }
    let buckets = 1u64 << scale;
    let words = (buckets + 63) / 64;
    let keys_off = (0x40 + words * 8 + 15) & !15;
    let vals_off = keys_off + buckets * 16;
    let total = vals_off + buckets * 32;
    let o = alloc(uc, total + 16, 16);
    wr_u64(uc, o + 0x10, n);
    wr_u64(uc, o + 0x18, buckets * 3 / 4);
    uc.mem_write(o + 0x20, &[scale as u8, 0]).ok();
    wr_u64(uc, o + 0x28, SEED);
    wr_u64(uc, o + 0x30, o + keys_off);
    wr_u64(uc, o + 0x38, o + vals_off);
    let mut bitmap = vec![0u64; words as usize];
    for (k, v) in entries {
        let mut b = mix(hash_string(SEED, k), 0xf1a1) & (buckets - 1);
        while bitmap[(b / 64) as usize] >> (b % 64) & 1 == 1 { b = (b + 1) & (buckets - 1); }
        bitmap[(b / 64) as usize] |= 1 << (b % 64);
        let (w0, w1) = make_swift_string(uc, k);
        wr_u64(uc, o + keys_off + b * 16, w0);
        wr_u64(uc, o + keys_off + b * 16 + 8, w1);
        let a = any_box(uc, *v);
        let mut raw = [0u8; 32];
        uc.mem_read(a, &mut raw).ok();
        uc.mem_write(o + vals_off + b * 32, &raw).ok();
    }
    for (i, w) in bitmap.iter().enumerate() { wr_u64(uc, o + 0x40 + i as u64 * 8, *w); }
    o
}

fn contient(texte: &str, aiguille: &str) -> bool {
    !aiguille.is_empty() && texte.contains(aiguille)
}

fn lire_chaine_generique(uc: &mut Uc, adresse: u64, meta: u64) -> String {
    if uc.get_data().data_names.get(&meta).is_some_and(|n| n == "_$sSsN") {
        let (debut, fin) = (rd_u64(uc, adresse) >> 16, rd_u64(uc, adresse + 8) >> 16);
        let (a, b) = (rd_u64(uc, adresse + 16), rd_u64(uc, adresse + 24));
        let base = swift_string(uc, a, b);
        return base.get(debut as usize..fin as usize).unwrap_or_default().to_string();
    }
    let (a, b) = (rd_u64(uc, adresse), rd_u64(uc, adresse + 8));
    swift_string(uc, a, b)
}

pub fn lookup(name: &str) -> Option<Handler> {
    Some(match name {
        "_swift_setDeallocating" => |_| Action::Void,
        "_backtrace" => |_| Action::Ret(0),
        "_$ss15ContiguousArrayV15reserveCapacityyySiFyXl_Ts5" => |uc| {
            let (voulu, soi) = (x(uc, 0), x(uc, 20));
            array_reserve(uc, soi, voulu, OBJECT_REFERENCE_SIZE);
            Action::Void
        },
        "_$ss15ContiguousArrayV034_makeUniqueAndReserveCapacityIfNotD0yyFyXl_Ts5" => |uc| {
            let soi = x(uc, 20);
            let voulu = array_count(uc, soi) + 1;
            array_reserve(uc, soi, voulu, OBJECT_REFERENCE_SIZE);
            Action::Void
        },
        "_$ss15ContiguousArrayV36_reserveCapacityAssumingUniqueBuffer8oldCountySi_tFyXl_Ts5" => |uc| {
            let (ancien, soi) = (x(uc, 0), x(uc, 20));
            array_reserve(uc, soi, ancien + 1, OBJECT_REFERENCE_SIZE);
            Action::Void
        },
        "_$ss15ContiguousArrayV37_appendElementAssumeUniqueAndCapacity_03newD0ySi_xntFyXl_Ts5" => |uc| {
            let (ancien, element, soi) = (x(uc, 0), x(uc, 1), x(uc, 20));
            let tampon = rd_u64(uc, soi);
            wr_u64(uc, tampon + 0x20 + ancien * OBJECT_REFERENCE_SIZE, element);
            wr_u64(uc, tampon + 0x10, ancien + 1);
            Action::Void
        },
        "_$ss15ContiguousArrayV12_endMutationyyFyXl_Ts5" => |_| Action::Void,
        "_$ss21_findStringSwitchCase5cases6stringSiSays06StaticB0VG_SStF" => |uc| {
            let (cas, a, b) = (crate::hle::x(uc, 0), crate::hle::x(uc, 1), crate::hle::x(uc, 2));
            let voulu = crate::foundation::swift_string(uc, a, b);
            let mot = |uc: &Uc, adresse: u64| { let mut v = [0u8; 8]; uc.mem_read(adresse, &mut v).map_or(0, |_| u64::from_le_bytes(v)) };
            let nombre = mot(uc, cas + 16).min(4096);
            let trouve = (0..nombre).find(|i| {
                let entree = cas + 32 + i * 24;
                let (debut, longueur) = (mot(uc, entree), mot(uc, entree + 8).min(65536));
                let mut octets = vec![0u8; longueur as usize];
                uc.mem_read(debut, &mut octets).is_ok() && octets == voulu.as_bytes()
            });
            Action::Ret(trouve.unwrap_or(u64::MAX))
        },
        "_$s22UniformTypeIdentifiers6UTTypeV6folderACvgZ" => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            uc.mem_write(out, &[0u8; 16]).ok();
            Action::Void
        },
        "_swift_initStackObject" => |uc| {
            let (m, o) = (x(uc, 0), x(uc, 1));
            wr_u64(uc, o, m);
            wr_u64(uc, o + 8, 3);
            Action::Ret(o)
        },
        "_swift_getForeignTypeMetadata" => |uc| {
            let d = x(uc, 1);
            let key = format!("foreign:{d:#x}");
            if let Some(m) = uc.get_data_mut().gmetas.get(&key) { return Action::Ret2(*m, 0); }
            let m = crate::hle::make_meta(uc, 0, 16, 8, &[]);
            uc.get_data_mut().gmetas.insert(key, m);
            Action::Ret2(m, 0)
        },
        n if n.starts_with("_$sSD10FoundationE19_bridgeToObjectiveC") => |uc| {
            let (o, km, vm) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let ks = size_of_meta(uc, km).max(1);
            let vs = size_of_meta(uc, vm).max(1);
            let ka = align_of_meta(uc, km).max(1);
            let va = align_of_meta(uc, vm).max(1);
            let kstride = (ks + ka - 1) / ka * ka;
            let vstride = (vs + va - 1) / va * va;
            let scale = rd_u64(uc, o + 0x20) & 0xff;
            let buckets = 1u64 << scale;
            let (keys, vals) = (rd_u64(uc, o + 0x30), rd_u64(uc, o + 0x38));
            let mut pairs = vec![];
            for b in 0..buckets {
                let w = rd_u64(uc, o + 0x40 + (b / 64) * 8);
                if (w >> (b % 64)) & 1 == 0 { continue; }
                let (k0, k1) = (rd_u64(uc, keys + b * kstride), rd_u64(uc, keys + b * kstride + 8));
                let kobj = new_str(uc, &swift_string(uc, k0, k1));
                let vobj = rd_u64(uc, vals + b * vstride);
                pairs.push((kobj, vobj));
            }
            Action::Ret(new_obj(uc, "NSDictionary", HObj::Dict(pairs)))
        },
        n if n.starts_with("_$ss18_DictionaryStorageC8allocate8capacity") => |uc| {
            let cap = x(uc, 0).max(1);
            let meta = uc.reg_read(R::X20).unwrap_or(0);
            Action::Ret(dict_alloc(uc, meta, cap))
        },
        n if n.starts_with("_$ss18_DictionaryStorageC6resize8original8capacity") => |uc| {
            let (orig, cap) = (x(uc, 0), x(uc, 1).max(1));
            let meta = uc.reg_read(R::X20).unwrap_or(0);
            let o = dict_alloc(uc, meta, cap);
            let count = if orig > 0x1_0000 { rd_u64(uc, orig + 0x10) } else { 0 };
            if count > 0 {
                let (os, ns) = (dict_scale(uc, orig), dict_scale(uc, o));
                if os == ns {
                    let buckets = 1u64 << ns;
                    let words = (buckets + 63) / 64;
                    let (ok, nk) = (rd_u64(uc, orig + 0x30), rd_u64(uc, o + 0x30));
                    let (ov, nv) = (rd_u64(uc, orig + 0x38), rd_u64(uc, o + 0x38));
                    let ksz = (nv - nk) / buckets;
                    let mut kb = vec![0u8; (buckets * ksz) as usize];
                    uc.mem_read(ok, &mut kb).ok();
                    uc.mem_write(nk, &kb).ok();
                    let (_, vs) = dict_strides(uc, meta);
                    let mut vb = vec![0u8; (buckets * vs) as usize];
                    uc.mem_read(ov, &mut vb).ok();
                    uc.mem_write(nv, &vb).ok();
                    for w in 0..words { let v = rd_u64(uc, orig + 0x40 + w * 8); wr_u64(uc, o + 0x40 + w * 8, v); }
                    wr_u64(uc, o + 0x10, count);
                } else {
                    eprintln!("[ipart] dictionnaire: redimensionnement avec rehash non géré (échelle {os} -> {ns})");
                }
            }
            Action::Ret(o)
        },
        n if n.starts_with("_$sSh15minimumCapacityShyxGSi_tcfC") => |uc| {
            let (cap, em) = (x(uc, 0), x(uc, 1));
            Action::Ret(set_alloc(uc, 0, em, cap, &[]))
        },
        n if n.starts_with("_$ss11_SetStorageC8allocate8capacity") => |uc| {
            let cap = x(uc, 0).max(1);
            let meta = uc.reg_read(R::X20).unwrap_or(0);
            let em = uc.get_data_mut().gargs.get(&meta).and_then(|a| a.first().copied()).unwrap_or(0);
            Action::Ret(set_alloc(uc, meta, em, cap, &[]))
        },
        n if n.starts_with("_$ss11_SetStorageC6resize8original8capacity") => |uc| {
            let (orig, cap) = (x(uc, 0), x(uc, 1).max(1));
            let meta = uc.reg_read(R::X20).unwrap_or(0);
            let em = uc.get_data_mut().gargs.get(&meta).and_then(|a| a.first().copied()).unwrap_or(0);
            let o = set_alloc(uc, meta, em, cap, &[]);
            let count = if orig > 0x1_0000 { rd_u64(uc, orig + 0x10) } else { 0 };
            if count > 0 {
                let (os, ns) = (dict_scale(uc, orig), dict_scale(uc, o));
                if os == ns {
                    let buckets = 1u64 << ns;
                    let words = (buckets + 63) / 64;
                    let (oe, ne) = (rd_u64(uc, orig + 0x30), rd_u64(uc, o + 0x30));
                    let es = set_stride(uc, em);
                    let mut b = vec![0u8; (buckets * es) as usize];
                    uc.mem_read(oe, &mut b).ok();
                    uc.mem_write(ne, &b).ok();
                    for w in 0..words { let v = rd_u64(uc, orig + 0x38 + w * 8); wr_u64(uc, o + 0x38 + w * 8, v); }
                    wr_u64(uc, o + 0x10, count);
                } else {
                    eprintln!("[ipart] set: redimensionnement avec rehash non géré (échelle {os} -> {ns})");
                }
            }
            Action::Ret(o)
        },
        "_hypot" => |uc| {
            let (a, b) = (f64::from_bits(uc.reg_read(R::D0).unwrap_or(0)), f64::from_bits(uc.reg_read(R::D1).unwrap_or(0)));
            if std::env::var("IPART_EV").is_ok() { eprintln!("[hypot] {a} {b} -> {}", a.hypot(b)); }
            uc.reg_write(R::D0, a.hypot(b).to_bits()).ok();
            Action::Void
        },
        n if n.contains("OptionSetP8rawValue") => |uc| {
            let (out, brut, meta) = (uc.reg_read(R::X8).unwrap_or(0), x(uc, 0), x(uc, 1));
            if out != 0 && brut != 0 {
                let taille = size_of_meta(uc, meta).min(8) as usize;
                let mut octets = [0u8; 8];
                uc.mem_read(brut, &mut octets[..taille]).ok();
                uc.mem_write(out, &octets[..taille]).ok();
            }
            Action::Void
        },
        "_$ss6HasherV5_hash4seed_S2i_s6UInt64VtFZ" => |uc| Action::Ret(mix(mix(x(uc, 0), x(uc, 1)), 0xf1a1)),
        n if n.starts_with("_$sSh10FoundationE36_unconditionallyBridgeFromObjectiveC") => |uc| {
            let src = x(uc, 0);
            let items = match uc.get_data_mut().objc.hobjs.get(&src) { Some(HObj::Arr(v)) => v.clone(), _ => vec![] };
            Action::Ret(set_alloc(uc, 0, 0, items.len() as u64, &items))
        },
        "_$s10Foundation13__DataStorageC5bytes6lengthACSVSg_Sitcfc" => |uc| {
            let (p, n) = (x(uc, 0), x(uc, 1));
            let mut b = vec![0u8; n.min(1 << 24) as usize];
            if p != 0 { uc.mem_read(p, &mut b).ok(); }
            let (_, w1) = make_data(uc, &b);
            Action::Ret(w1 & 0x00ff_ffff_ffff_ffff)
        },
        "_$s10Foundation4DataV5write2to7optionsyAA3URLV_So20NSDataWritingOptionsVtKF" => |uc| {
            let (url, (w0, w1)) = (x(uc, 0), (x(uc, 2), x(uc, 3)));
            let bytes = data_bytes(uc, w0, w1);
            let path = crate::foundation::url_path(uc, rd_u64(uc, url));
            let ok = crate::foundation::sandbox_file(&path).map_or(false, |f| {
                f.parent().map_or(true, |d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&f, &bytes).is_ok()
            });
            let err = if ok { 0 } else { new_obj(uc, "NSError", HObj::Service) };
            uc.reg_write(R::X21, err).ok();
            Action::Void
        },
        "_$s10Foundation11JSONDecoderCACycfc" => |uc| Action::Ret(x(uc, 0)),
        "_$s10Foundation11JSONDecoderC6decode_4fromxxm_AA4DataVtKSeRzlFTj" => |uc| {
            let err = crate::urlsession::erreur_de_codage(uc, "JSONDecoder.decode");
            uc.reg_write(R::X21, err).ok();
            Action::Void
        },
        "_$s10Foundation11JSONEncoderCACycfc" => |uc| Action::Ret(if x(uc, 20) != 0 { x(uc, 20) } else { x(uc, 0) }),
        "_$s10Foundation11JSONEncoderC6encodeyAA4DataVxKSERzlFTj" => |uc| {
            let err = crate::urlsession::erreur_de_codage(uc, "JSONEncoder.encode");
            uc.reg_write(R::X21, err).ok();
            Action::Ret2(0, 0)
        },
        "_$sSKsSS7ElementRtzrlE6joined9separatorS2S_tF" => |uc| {
            let sep = swift_string(uc, x(uc, 0), x(uc, 1));
            let selfp = x(uc, 20);
            let buf = if selfp > 0x1000 { rd_u64(uc, selfp) } else { 0 };
            let n = if buf > 0x1000 { rd_u64(uc, buf + 16).min(1024) } else { 0 };
            let mut parts = Vec::with_capacity(n as usize);
            for i in 0..n {
                let w0 = rd_u64(uc, buf + 32 + 16 * i);
                let w1 = rd_u64(uc, buf + 40 + 16 * i);
                parts.push(swift_string(uc, w0, w1));
            }
            let (a, b) = make_swift_string(uc, &parts.join(&sep));
            Action::Ret2(a, b)
        },
        "_$s9CryptoKit12HashFunctionPxycfCTj" => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            let id = alloc(uc, 16, 16);
            uc.get_data_mut().hashers.insert(id, Vec::new());
            if out > 0x1000 { wr_u64(uc, out, id); }
            Action::Void
        },
        "_$s9CryptoKit12HashFunctionP6update13bufferPointerySW_tFTj" => |uc| {
            let (base, second, selfp) = (x(uc, 0), x(uc, 1), x(uc, 20));
            let len = if second >= base && second - base <= 1_048_576 { (second - base) as usize } else if second <= 1_048_576 { second as usize } else { 0 };
            if base > 0x1000 && selfp > 0x1000 && len > 0 {
                let id = rd_u64(uc, selfp);
                let mut raw = vec![0u8; len];
                uc.mem_read(base, &mut raw).ok();
                uc.get_data_mut().hashers.entry(id).or_default().extend_from_slice(&raw);
            }
            Action::Void
        },
        "_$s9CryptoKit12HashFunctionP8finalize6DigestQzyFTj" => |uc| {
            let (selfp, out) = (x(uc, 20), uc.reg_read(R::X8).unwrap_or(0));
            let id = if selfp > 0x1000 { rd_u64(uc, selfp) } else { 0 };
            let data = uc.get_data().hashers.get(&id).cloned().unwrap_or_default();
            let digest = sha256(&data);
            if out > 0x1000 { uc.mem_write(out, &digest).ok(); }
            Action::Void
        },
        "_$sST19underestimatedCountSivgTj" => |uc| {
            let (meta, selfp) = (x(uc, 0), x(uc, 20));
            let tn = if meta > 0x2_0000_0000 { crate::hle::type_name(uc, meta) } else { String::new() };
            if tn.contains("Digest") || tn.contains("SHA256") { return Action::Ret(32); }
            if tn.starts_with("Sa<") && selfp > 0x1000 {
                let buf = rd_u64(uc, selfp);
                if buf > 0x1000 { return Action::Ret(rd_u64(uc, buf + 16)); }
            }
            let sz = if meta > 0x2_0000_0000 { crate::hle::size_of_meta(uc, meta) } else { 0 };
            Action::Ret(if sz == 32 { 32 } else { 0 })
        },
        "_$sST12makeIterator0B0QzyFTj" => |uc| {
            let (meta, selfp, out) = (x(uc, 0), x(uc, 20), uc.reg_read(R::X8).unwrap_or(0));
            let sz = if meta > 0x2_0000_0000 { crate::hle::size_of_meta(uc, meta).min(256) } else { 32 };
            let buf = alloc(uc, 32 + sz.max(32), 16);
            wr_u64(uc, buf + 16, sz);
            wr_u64(uc, buf + 24, sz * 2);
            if selfp > 0x1000 {
                let mut raw = vec![0u8; sz as usize];
                uc.mem_read(selfp, &mut raw).ok();
                uc.mem_write(buf + 32, &raw).ok();
            }
            if out > 0x1000 {
                wr_u64(uc, out, buf);
                wr_u64(uc, out + 8, 0);
            }
            Action::Void
        },
        "_$sSt4next7ElementQzSgyFTj" | "_$ss16IndexingIteratorV4next7ElementQzSgyF" => |uc| {
            let (selfp, out) = (x(uc, 20), uc.reg_read(R::X8).unwrap_or(0));
            if selfp > 0x1000 {
                let (buf, idx) = (rd_u64(uc, selfp), rd_u64(uc, selfp + 8));
                let len = if buf > 0x1000 { rd_u64(uc, buf + 16).min(1024) } else { 0 };
                if buf > 0x1000 && idx < len {
                    let mut b = [0u8; 1];
                    uc.mem_read(buf + 32 + idx, &mut b).ok();
                    wr_u64(uc, selfp + 8, idx + 1);
                    if out > 0x1000 { uc.mem_write(out, &[b[0], 0]).ok(); }
                    return Action::Ret2(b[0] as u64, 0);
                }
            }
            if out > 0x1000 { uc.mem_write(out, &[0, 1]).ok(); }
            Action::Ret2(0, 1)
        },
        "_$sSS10reflectingSSx_tclufC" => |uc| {
            let (vp, meta) = (x(uc, 0), x(uc, 1));
            let s = if meta > 0x2_0000_0000 {
                let tn = crate::hle::type_name(uc, meta);
                if tn == "<primitif>" && vp > 0x1000 {
                    let sz = crate::hle::size_of_meta(uc, meta);
                    if sz == 16 { swift_string(uc, rd_u64(uc, vp), rd_u64(uc, vp + 8)) }
                    else if sz == 8 { (rd_u64(uc, vp) as i64).to_string() }
                    else if sz == 1 { let mut b = [0u8; 1]; uc.mem_read(vp, &mut b).ok(); b[0].to_string() }
                    else { tn }
                } else { tn }
            } else { String::new() };
            let (a, b) = make_swift_string(uc, &s);
            Action::Ret2(a, b)
        },
        "_swift_defaultActor_initialize" | "_swift_defaultActor_destroy" => |_| Action::Void,
        "_$ss15ContinuousClockV3nowAB7InstantVvgZ" => |uc| {
            let ns = uc.get_data_mut().now_ns;
            Action::Ret2(ns / 1_000_000_000, (ns % 1_000_000_000) * 1_000_000_000)
        },
        n if n.starts_with("_$s11Observation0A9RegistrarV6access_7keyPath") || n.starts_with("_$s11Observation0A9RegistrarV7willSet_7keyPath") || n.starts_with("_$s11Observation0A9RegistrarV6didSet_7keyPath") => |_| Action::Void,
        n if n.starts_with("_$s11Observation0A9RegistrarV12withMutation2of7keyPath_") => |uc| {
            let (f, ctx, out) = (x(uc, 2), x(uc, 3), uc.reg_read(R::X8).unwrap());
            uc.reg_write(R::X21, 0).ok();
            Action::Call { target: f, args: [0; 6], x8: out, x20: ctx, then: None }
        },
        n if n.starts_with("_$s7SwiftUI7ForEachVA2A4ViewR0_rlE_2id7content") => |uc| {
            let (data, kp, f, ctx, dm) = (x(uc, 0), x(uc, 1), x(uc, 2), x(uc, 3), x(uc, 4));
            let out = uc.reg_read(R::X8).unwrap();
            let ds = size_of_meta(uc, dm).min(4096);
            let mut b = vec![0u8; ds as usize];
            uc.mem_read(data, &mut b).ok();
            uc.mem_write(out, &b).ok();
            let off = out + crate::hle::align_up(ds, 8);
            wr_u64(uc, off, kp);
            wr_u64(uc, off + 8, f);
            wr_u64(uc, off + 16, ctx);
            Action::Void
        },
        n if n.starts_with("_$s7SwiftUI7ForEachV") && n.contains("s12Identifiable") && n.contains("_7content") => |uc| {
            let (data, f, ctx, dm) = (x(uc, 0), x(uc, 1), x(uc, 2), x(uc, 3));
            let out = uc.reg_read(R::X8).unwrap();
            let ds = size_of_meta(uc, dm).min(4096);
            let mut b = vec![0u8; ds as usize];
            uc.mem_read(data, &mut b).ok();
            uc.mem_write(out, &b).ok();
            let off = out + crate::hle::align_up(ds, 8);
            wr_u64(uc, off, 0);
            wr_u64(uc, off + 8, f);
            wr_u64(uc, off + 16, ctx);
            Action::Void
        },
        "_$s7SwiftUI7ForEachV7contentyq0_7ElementQzcvs" => |uc| {
            let (f, ctx, selfm, this) = (x(uc, 0), x(uc, 1), x(uc, 2), uc.reg_read(R::X20).unwrap());
            let dm = uc.get_data_mut().gargs.get(&selfm).and_then(|a| a.first().copied()).unwrap_or(0);
            let off = this + crate::hle::align_up(size_of_meta(uc, dm).min(4096), 8);
            wr_u64(uc, off + 8, f);
            wr_u64(uc, off + 16, ctx);
            Action::Void
        },
        "_$sSS10uppercasedSSyF" => |uc| {
            let text = swift_string(uc, x(uc, 0), x(uc, 1)).to_uppercase();
            let (a, b) = make_swift_string(uc, &text);
            Action::Ret2(a, b)
        },
        "_$sSS10lowercasedSSyF" => |uc| {
            let text = swift_string(uc, x(uc, 0), x(uc, 1)).to_lowercase();
            let (a, b) = make_swift_string(uc, &text);
            Action::Ret2(a, b)
        },
        "_$sSy10FoundationE8containsySbqd__SyRd__lF" => |uc| {
            let (aiguille, meta_aiguille, meta_texte, texte) = (x(uc, 0), x(uc, 1), x(uc, 2), x(uc, 20));
            let aiguille = lire_chaine_generique(uc, aiguille, meta_aiguille);
            let texte = lire_chaine_generique(uc, texte, meta_texte);
            Action::Ret(contient(&texte, &aiguille) as u64)
        },
        "_UIAccessibilityIsMonoAudioEnabled" | "_UIAccessibilityIsReduceMotionEnabled" | "_UIAccessibilityIsVoiceOverRunning" | "_UIAccessibilityIsBoldTextEnabled" | "_UIAccessibilityIsReduceTransparencyEnabled" => |_| Action::Ret(0),
        "_dispatch_semaphore_create" => |uc| {
            let v = x(uc, 0) as i64;
            Action::Ret(new_obj(uc, "OS_dispatch_semaphore", HObj::Num(v as f64)))
        },
        "_dispatch_semaphore_wait" => |uc| {
            let s = x(uc, 0);
            if let Some(HObj::Num(v)) = uc.get_data_mut().objc.hobjs.get_mut(&s) { *v -= 1.0; }
            Action::Ret(0)
        },
        "_dispatch_semaphore_signal" => |uc| {
            let s = x(uc, 0);
            let mut woke = 0;
            if let Some(HObj::Num(v)) = uc.get_data_mut().objc.hobjs.get_mut(&s) { woke = (*v < 0.0) as u64; *v += 1.0; }
            Action::Ret(woke)
        },
        "_$sSS10FoundationE8EncodingV4utf8ACvgZ" => |_| Action::Ret(UTF8_ENCODING),
        "_$sSS10FoundationE4data5using20allowLossyConversionAA4DataVSgSSAAE8EncodingV_SbtF" => |uc| {
            if x(uc, 0) != UTF8_ENCODING { return Action::Ret2(0, 0xc000_0000_0000_0000); }
            let text = swift_string(uc, x(uc, 2), x(uc, 3));
            let (a, b) = make_data(uc, text.as_bytes());
            Action::Ret2(a, b)
        },
        n if n.starts_with("_$sSa28_allocateBufferUninitialized15minimumCapacity") => |uc| {
            let (min, meta) = (x(uc, 0), x(uc, 1));
            let elem = crate::hle::array_element_meta(uc, meta);
            let size = crate::hle::meta_stride(uc, elem).max(64);
            let cap = min.max(1);
            let buf = alloc(uc, 0x20 + size * cap, 16);
            wr_u64(uc, buf + 8, 3);
            wr_u64(uc, buf + 0x10, 0);
            wr_u64(uc, buf + 0x18, cap << 1);
            Action::Ret(buf)
        },
        n if n.starts_with("_$s7SwiftUI8GridItemV_7spacing9alignment") => |_| Action::Void,
        n if n.starts_with("_$sSa034_makeUniqueAndReserveCapacityIfNotB0yyF") && n.ends_with("yXl_Ts5") => |uc| {
            let arr = uc.reg_read(R::X20).unwrap();
            let count = array_count(uc, arr);
            array_reserve(uc, arr, count + 1, OBJECT_REFERENCE_SIZE);
            Action::Void
        },
        n if n.starts_with("_$sSa16_createNewBuffer14bufferIsUnique15minimumCapacity13growForAppend") && n.ends_with("yXl_Ts5") => |uc| {
            let (arr, min) = (uc.reg_read(R::X20).unwrap(), x(uc, 1));
            array_reserve(uc, arr, min, OBJECT_REFERENCE_SIZE);
            Action::Void
        },
        n if n.starts_with("_$sSa37_appendElementAssumeUniqueAndCapacity_03newB0ySi_xntF") && n.ends_with("yXl_Ts5") => |uc| {
            let (arr, old, elem) = (uc.reg_read(R::X20).unwrap(), x(uc, 0), x(uc, 1));
            let size = OBJECT_REFERENCE_SIZE;
            let buf = rd_u64(uc, arr);
            wr_u64(uc, buf + 0x20 + size * old, elem);
            wr_u64(uc, buf + 0x10, old + 1);
            Action::Void
        },
        "_$s10Foundation6LocaleV19autoupdatingCurrentACvgZ" | "_$s10Foundation6LocaleV7currentACvgZ" => |uc| Action::Ret(crate::foundation::singleton(uc, "NSLocale")),
        "_$s10Foundation8CalendarV7currentACvgZ" => |uc| {
            let cal = crate::foundation::singleton(uc, "NSCalendar");
            let out = uc.reg_read(R::X8).unwrap_or(0);
            if out > 0x1000 { wr_u64(uc, out, cal); Action::Void } else { Action::Ret(cal) }
        },
        "_$s10Foundation8CalendarV9component_4fromSiAC9ComponentO_AA4DateVtF" => |uc| {
            let r0 = x(uc, 0);
            let comp = if r0 > 0x1000 { let mut b = [0u8; 1]; uc.mem_read(r0, &mut b).ok(); b[0] } else { r0 as u8 };
            let mut secs = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            if secs == 0.0 && x(uc, 1) > 0x1000 { secs = f64::from_bits(rd_u64(uc, x(uc, 1))); }
            Action::Ret(composante_calendrier(comp, secs) as u64)
        },
        "_$sSS9hasPrefixySbSSF" => |uc| {
            let prefix = swift_string(uc, x(uc, 0), x(uc, 1));
            let soi = swift_string(uc, x(uc, 2), x(uc, 3));
            Action::Ret(soi.starts_with(&prefix) as u64)
        },
        "_$sSSySJSS5IndexVcig" => |uc| {
            let idx = x(uc, 0);
            let soi = swift_string(uc, x(uc, 1), x(uc, 2));
            let ch = caractere_a_index(&soi, idx);
            let (a, b) = make_swift_string(uc, ch);
            Action::Ret2(a, b)
        },
        "_$sSS5index5afterSS5IndexVAD_tF" => |uc| {
            let idx = x(uc, 0);
            let soi = swift_string(uc, x(uc, 1), x(uc, 2));
            Action::Ret(index_suivant_chaine(&soi, idx))
        },
        "_$sSS5index_8offsetBy07limitedC0SS5IndexVSgAE_SiAEtF" => |uc| {
            let (idx, off, lim) = (x(uc, 0), x(uc, 1) as i64, x(uc, 2));
            let soi = swift_string(uc, x(uc, 3), x(uc, 4));
            match decaler_index_chaine(&soi, idx, off, lim) {
                Some(v) => Action::Ret2(v, 0),
                None => Action::Ret2(0, 1),
            }
        },
        "_$sSSySsSnySS5IndexVGcig" => |uc| {
            let (debut, fin, a, b) = (x(uc, 0), x(uc, 1), x(uc, 2), x(uc, 3));
            uc.reg_write(R::X2, a).ok();
            uc.reg_write(R::X3, b).ok();
            Action::Ret2(debut, fin)
        },
        n if n.starts_with("_$sSSySSxcs25LosslessStringConvertible") => |uc| {
            let (valeur, meta) = (x(uc, 0), x(uc, 1));
            if uc.get_data().data_names.get(&meta).is_some_and(|n| n == "_$sSsN") {
                let (debut, fin) = (rd_u64(uc, valeur), rd_u64(uc, valeur + 8));
                let (a, b) = (rd_u64(uc, valeur + 16), rd_u64(uc, valeur + 24));
                let soi = swift_string(uc, a, b);
                let (p, q) = make_swift_string(uc, extraire_sous_chaine(&soi, debut, fin));
                Action::Ret2(p, q)
            } else {
                Action::Ret2(rd_u64(uc, valeur), rd_u64(uc, valeur + 8))
            }
        },
        "_$sSS14_fromSubstringySSSshFZ" => |uc| {
            let (debut, fin, a, b) = (x(uc, 0), x(uc, 1), x(uc, 2), x(uc, 3));
            let soi = swift_string(uc, a, b);
            let morceau = extraire_sous_chaine(&soi, debut, fin);
            let (p, q) = make_swift_string(uc, morceau);
            Action::Ret2(p, q)
        },
        "_$sSy10FoundationE32localizedCaseInsensitiveContainsySbqd__SyRd__lF" => |uc| {
            let (aiguille_ptr, soi_ptr) = (x(uc, 0), uc.reg_read(R::X20).unwrap_or(0));
            let aiguille = if aiguille_ptr > 0x1000 { swift_string(uc, rd_u64(uc, aiguille_ptr), rd_u64(uc, aiguille_ptr + 8)) } else { String::new() };
            let soi = if soi_ptr > 0x1000 { swift_string(uc, rd_u64(uc, soi_ptr), rd_u64(uc, soi_ptr + 8)) } else { String::new() };
            Action::Ret(soi.to_lowercase().contains(&aiguille.to_lowercase()) as u64)
        },
        "_$s10Foundation8TimeZoneV14secondsFromGMTACSgSi_tcfC" => |uc| {
            let (secs, out) = (x(uc, 0), uc.reg_read(R::X8).unwrap_or(0));
            let tz_box = alloc(uc, 16, 8);
            wr_u64(uc, tz_box, secs);
            if out > 0x1000 {
                wr_u64(uc, out, tz_box);
                wr_u64(uc, out + 8, 0);
                Action::Void
            } else {
                Action::Ret2(tz_box, 0)
            }
        },
        n if n.starts_with("_$s10Foundation4DateV18ISO8601FormatStyleV13dateSeparator") => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            if out > 0x1000 {
                uc.mem_write(out, &[0u8; 48]).ok();
                let tz_ptr = x(uc, 5);
                let tz_box = if tz_ptr > 0x1000 { rd_u64(uc, tz_ptr) } else { 0 };
                let tz = if tz_box > 0x1000 { rd_u64(uc, tz_box) } else { 0 };
                wr_u64(uc, out, tz);
            }
            Action::Void
        },
        "_$s10Foundation4DateV13ISO8601FormatySSAC0cD5StyleVF" => |uc| {
            let style_ptr = x(uc, 0);
            let tz = if style_ptr > 0x1000 { rd_u64(uc, style_ptr) as i64 } else { 0 };
            let mut secs = f64::from_bits(uc.reg_read(R::D0).unwrap_or(0));
            let soi_ptr = uc.reg_read(R::X20).unwrap_or(0);
            if secs == 0.0 && soi_ptr > 0x1000 { secs = f64::from_bits(rd_u64(uc, soi_ptr)); }
            let texte = formater_date_iso8601(secs, tz);
            let (a, b) = make_swift_string(uc, &texte);
            Action::Ret2(a, b)
        },
        "_$s10Foundation12CharacterSetV22whitespacesAndNewlinesACvgZ" => |uc| {
            let out = uc.reg_read(R::X8).unwrap_or(0);
            if out > 0x1000 { wr_u64(uc, out, 1); Action::Void } else { Action::Ret(1) }
        },
        "_$sSy10FoundationE18trimmingCharacters2inSSAA12CharacterSetV_tF" => |uc| {
            let set_ptr = x(uc, 0);
            let soi_ptr = uc.reg_read(R::X20).unwrap_or(0);
            let jeu = if set_ptr > 0x1000 { rd_u64(uc, set_ptr) } else { set_ptr };
            let s = swift_string(uc, rd_u64(uc, soi_ptr), rd_u64(uc, soi_ptr + 8));
            let res = rogner_caracteres(&s, jeu);
            let (a, b) = make_swift_string(uc, res);
            Action::Ret2(a, b)
        },
        "_$s7SwiftUI9NamespaceV12wrappedValueAC2IDVvg" => |_| Action::Ret(1),
        "_$sSo20NSNotificationCenterC10FoundationE9publisher3for6objectAbCE9PublisherVSo0A4Namea_yXlSgtF" => |uc| {
            let out = uc.reg_read(R::X8).unwrap();
            let center = uc.reg_read(R::X20).unwrap();
            for (i, v) in [center, x(uc, 0), x(uc, 1)].iter().enumerate() { wr_u64(uc, out + 8 * i as u64, *v); }
            Action::Void
        },
        "_$s10Foundation4DateV11distantPastACvgZ" => |uc| {
            uc.reg_write(R::D0, DISTANT_PAST.to_bits()).ok();
            Action::Void
        },
        "_$s11ActivityKit0A0C10activitiesSayACyxGGvgZ" => |uc| Action::Ret(crate::foundation::empty_array_storage(uc)),
        "_$s10Foundation4DataV19_bridgeToObjectiveCSo6NSDataCyF" => |uc| {
            let (w0, w1) = (x(uc, 0), x(uc, 1));
            let b = data_bytes(uc, w0, w1);
            Action::Ret(new_obj(uc, "NSData", HObj::Data(b)))
        },
        "_$ss018_bridgeAnyObjectToB0yypyXlSgF" => |uc| {
            let (obj, out) = (x(uc, 0), x(uc, 8));
            let a = any_box(uc, obj);
            let mut raw = [0u8; 32];
            uc.mem_read(a, &mut raw).ok();
            uc.mem_write(out, &raw).ok();
            Action::Void
        },
        "_$ss6HasherV5_seedABSi_tcfC" => |uc| {
            let (seed, out) = (x(uc, 0), x(uc, 8));
            wr_u64(uc, out, seed);
            Action::Void
        },
        "_$sSS4hash4intoys6HasherVz_tF" => |uc| {
            let (h, a, b) = (x(uc, 0), x(uc, 1), x(uc, 2));
            let s = swift_string(uc, a, b);
            let st = rd_u64(uc, h);
            wr_u64(uc, h, hash_string(st, &s));
            Action::Void
        },
        "_$ss6HasherV9_finalizeSiyF" => |uc| {
            let h = x(uc, 20);
            let st = rd_u64(uc, h);
            Action::Ret(mix(st, 0xf1a1))
        },
        "_$ss27_stringCompareWithSmolCheck__9expecting_Sb_s11_StringGutsV_ADs01_G16ComparisonResultOtF" => |uc| {
            let a = swift_string(uc, x(uc, 0), x(uc, 1));
            let b = swift_string(uc, x(uc, 2), x(uc, 3));
            Action::Ret((a == b) as u64)
        },
        n if n.starts_with("_$ss27_stringCompareWithSmolCheck") => |uc| {
            let a = swift_string(uc, x(uc, 0), x(uc, 1));
            let b = swift_string(uc, x(uc, 2), x(uc, 3));
            Action::Ret((a == b) as u64)
        },
        "_swift_dynamicCast" => |uc| {
            let (d, s, st, dt) = (x(uc, 0), x(uc, 1), x(uc, 2), x(uc, 3));
            if std::env::var("IPART_EV").is_ok() { let sn = uc.get_data_mut().data_names.get(&st).cloned(); let dn = uc.get_data_mut().data_names.get(&dt).cloned(); eprintln!("[dyncast] src={st:#x} {sn:?} dst={dt:#x} {dn:?} inner={:#x}", rd_u64(uc, s)); }
            let sname = uc.get_data_mut().data_names.get(&st).cloned();
            let any = match sname { Some(n) => n.contains("sypN"), None => { let i = rd_u64(uc, s); uc.get_data_mut().objc.hobjs.contains_key(&i) } };
            if any {
                let inner = rd_u64(uc, s);
                let ho = uc.get_data_mut().objc.hobjs.get(&inner).map(|h| match h {
                    HObj::Str(t) => (0, Some(t.clone()), vec![]),
                    HObj::Dict(v) => (1, None, v.clone()),
                    HObj::Num(v) => (3, Some(v.to_string()), vec![]),
                    _ => (2, None, vec![]),
                });
                let dname = uc.get_data_mut().data_names.get(&dt).cloned().unwrap_or_default();
                let to_string = uc.get_data_mut().data_names.get(&dt).map_or(false, |n| n.contains("SSN"));
                match ho {
                    Some((0, Some(t), _)) if to_string => {
                        let (w0, w1) = make_swift_string(uc, &t);
                        wr_u64(uc, d, w0);
                        wr_u64(uc, d + 8, w1);
                        return Action::Ret(1);
                    }
                    Some((3, Some(t), _)) if dname.contains("SbN") => {
                        let v: f64 = t.parse().unwrap_or(0.0);
                        uc.mem_write(d, &[(v != 0.0) as u8]).ok();
                        return Action::Ret(1);
                    }
                    Some((3, Some(t), _)) if dname.contains("SiN") || dname.contains("SuN") => {
                        let v: f64 = t.parse().unwrap_or(0.0);
                        wr_u64(uc, d, v as i64 as u64);
                        return Action::Ret(1);
                    }
                    Some((3, Some(t), _)) if dname.contains("SdN") => {
                        let v: f64 = t.parse().unwrap_or(0.0);
                        wr_u64(uc, d, v.to_bits());
                        return Action::Ret(1);
                    }
                    Some((1, _, items)) if !to_string && dname.is_empty() => {
                        let mut entries = vec![];
                        for (k, v) in items {
                            if let Some(HObj::Str(ks)) = uc.get_data_mut().objc.hobjs.get(&k) { entries.push((ks.clone(), v)); }
                        }
                        let o = native_dict(uc, &entries);
                        wr_u64(uc, d, o);
                        return Action::Ret(1);
                    }
                    _ => return Action::Ret(0),
                }
            }
            if st != dt { return Action::Ret(0); }
            let sz = if st > 0x2_0000_0000 { crate::hle::size_of_meta(uc, st) } else { 8 }.min(4096);
            let mut b = vec![0u8; sz as usize];
            uc.mem_read(s, &mut b).ok();
            uc.mem_write(d, &b).ok();
            Action::Ret(1)
        },
        _ => return None,
    })
}

pub fn parse_json(uc: &mut Uc, bytes: &[u8]) -> u64 {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(v) => json_to_obj(uc, &v),
        Err(e) => { if std::env::var("IPART_EV").is_ok() { eprintln!("[json] erreur {e} sur {:?}", String::from_utf8_lossy(bytes)); } 0 }
    }
}

#[allow(dead_code)]
fn unused(uc: &mut Uc) { let _ = rd_u32(uc, 0); }

fn dict_strides(uc: &mut Uc, meta: u64) -> (u64, u64) {
    let (km, vm) = match uc.get_data_mut().gargs.get(&meta) { Some(a) if a.len() >= 2 => (a[0], a[1]), _ => (0, 0) };
    let (ks, ka) = if km != 0 { (size_of_meta(uc, km), align_of_meta(uc, km)) } else { (16, 8) };
    let (vs, va) = if vm != 0 { (size_of_meta(uc, vm), align_of_meta(uc, vm)) } else { (32, 8) };
    ((ks + ka - 1) / ka * ka, (vs + va - 1) / va * va)
}

fn dict_alloc(uc: &mut Uc, meta: u64, cap: u64) -> u64 {
    let (km, vm) = match uc.get_data_mut().gargs.get(&meta) { Some(a) if a.len() >= 2 => (a[0], a[1]), _ => (0, 0) };
    let ka = if km != 0 { align_of_meta(uc, km) } else { 8 };
    let va = if vm != 0 { align_of_meta(uc, vm) } else { 8 };
    let (kstride, vstride) = dict_strides(uc, meta);
    let min_entries = ((cap as f64 / 0.75).ceil() as u64).max(cap + 1);
    let scale = (64 - (min_entries.max(2) - 1).leading_zeros() as u64).max(8);
    let buckets = 1u64 << scale;
    let words = (buckets + 63) / 64;
    let keys_off = (0x40 + words * 8 + ka - 1) / ka * ka;
    let vals_off = (keys_off + buckets * kstride + va - 1) / va * va;
    let total = vals_off + buckets * vstride;
    let o = alloc(uc, total + 16, 16);
    if std::env::var("IPART_EV").is_ok() { eprintln!("[dict-alloc] meta={meta:#x} km={km:#x} vm={vm:#x} cap={cap} kstride={kstride} vstride={vstride} scale={scale} -> {o:#x}"); }
    wr_u64(uc, o, meta);
    wr_u64(uc, o + 8, 2);
    wr_u64(uc, o + 0x10, 0);
    wr_u64(uc, o + 0x18, buckets * 3 / 4);
    uc.mem_write(o + 0x20, &[scale as u8, 0]).ok();
    wr_u64(uc, o + 0x28, SEED);
    wr_u64(uc, o + 0x30, o + keys_off);
    wr_u64(uc, o + 0x38, o + vals_off);
    o
}

fn dict_scale(uc: &mut Uc, p: u64) -> u64 {
    let mut b = [0u8; 1];
    uc.mem_read(p + 0x20, &mut b).ok();
    b[0] as u64
}

fn set_stride(uc: &mut Uc, em: u64) -> u64 {
    if em == 0 { return 8; }
    let (s, a) = (size_of_meta(uc, em), align_of_meta(uc, em));
    (s + a - 1) / a * a
}

fn set_alloc(uc: &mut Uc, meta: u64, em: u64, cap: u64, items: &[u64]) -> u64 {
    let es = set_stride(uc, em);
    let ea = if em == 0 { 8 } else { align_of_meta(uc, em) };
    let n = items.len() as u64;
    let cap = cap.max(n);
    let min_entries = ((cap as f64 / 0.75).ceil() as u64).max(cap + 1);
    let scale = (64 - (min_entries.max(2) - 1).leading_zeros() as u64).max(8);
    let buckets = 1u64 << scale;
    let words = (buckets + 63) / 64;
    let elems_off = (0x38 + words * 8 + ea - 1) / ea * ea;
    let o = alloc(uc, elems_off + buckets * es + 16, 16);
    wr_u64(uc, o, meta);
    wr_u64(uc, o + 8, 2);
    wr_u64(uc, o + 0x10, n);
    wr_u64(uc, o + 0x18, buckets * 3 / 4);
    uc.mem_write(o + 0x20, &[scale as u8, 0]).ok();
    wr_u64(uc, o + 0x28, SEED);
    wr_u64(uc, o + 0x30, o + elems_off);
    for (i, it) in items.iter().enumerate() {
        wr_u64(uc, o + elems_off + i as u64 * es, *it);
        let w = o + 0x38 + (i as u64 / 64) * 8;
        let cur = rd_u64(uc, w);
        wr_u64(uc, w, cur | (1u64 << (i % 64)));
    }
    o
}

pub fn fmt_double(v: f64) -> String {
    if v.is_nan() { return "nan".into(); }
    if v.is_infinite() { return if v > 0.0 { "inf".into() } else { "-inf".into() }; }
    if v == v.trunc() && v.abs() < 1e16 { return format!("{v:.1}"); }
    format!("{v}")
}

fn composante_calendrier(composante: u8, secs_depuis_2001: f64) -> i64 {
    let unix = (secs_depuis_2001 + 978_307_200.0).floor() as i64;
    let jours = unix.div_euclid(86_400);
    let reste = unix.rem_euclid(86_400);
    let z = jours + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let jour = (doy - (153 * mp + 2) / 5 + 1) as i64;
    let mois = if mp < 10 { mp + 3 } else { mp - 9 } as i64;
    let annee = y + i64::from(mois <= 2);
    let jour_semaine = (jours + 4).rem_euclid(7) + 1;
    match composante {
        0 => i64::from(annee > 0),
        1 => annee,
        2 => mois,
        3 => jour,
        4 => reste / 3600,
        5 => (reste % 3600) / 60,
        6 => reste % 60,
        7 => jour_semaine,
        9 => (mois - 1) / 3 + 1,
        _ => 0,
    }
}

fn caractere_a_index(s: &str, brut: u64) -> &str {
    let off = (brut >> 16) as usize;
    let Some(reste) = s.get(off..) else { return ""; };
    match reste.chars().next() {
        Some(c) => &reste[..c.len_utf8()],
        None => "",
    }
}

fn index_suivant_chaine(s: &str, brut: u64) -> u64 {
    let off = (brut >> 16) as usize;
    let next = match s.get(off..).and_then(|r| r.chars().next()) {
        Some(c) => (off + c.len_utf8()).min(s.len()),
        None => s.len(),
    };
    ((next as u64) << 16) | 0xf
}

fn decaler_index_chaine(s: &str, brut: u64, decalage: i64, limite: u64) -> Option<u64> {
    let mut off = ((brut >> 16) as usize).min(s.len());
    let lim = ((limite >> 16) as usize).min(s.len());
    if decalage >= 0 {
        for _ in 0..decalage {
            if off >= lim { return None; }
            let c = s.get(off..)?.chars().next()?;
            off += c.len_utf8();
            if off > lim { return None; }
        }
    } else {
        for _ in 0..(-decalage) {
            if off <= lim { return None; }
            let c = s.get(..off)?.chars().next_back()?;
            off -= c.len_utf8();
            if off < lim { return None; }
        }
    }
    Some(((off as u64) << 16) | 0xf)
}

fn extraire_sous_chaine(s: &str, debut: u64, fin: u64) -> &str {
    let a = ((debut >> 16) as usize).min(s.len());
    let b = ((fin >> 16) as usize).min(s.len());
    if a <= b && s.is_char_boundary(a) && s.is_char_boundary(b) { &s[a..b] } else { "" }
}

fn formater_date_iso8601(secs_2001: f64, decalage_tz: i64) -> String {
    let s = secs_2001 + decalage_tz as f64;
    let annee = composante_calendrier(1, s);
    let mois = composante_calendrier(2, s);
    let jour = composante_calendrier(3, s);
    let heure = composante_calendrier(4, s);
    let minute = composante_calendrier(5, s);
    let seconde = composante_calendrier(6, s);
    if decalage_tz == 0 {
        format!("{annee:04}-{mois:02}-{jour:02}T{heure:02}:{minute:02}:{seconde:02}Z")
    } else {
        let signe = if decalage_tz >= 0 { '+' } else { '-' };
        let abs = decalage_tz.abs();
        format!("{annee:04}-{mois:02}-{jour:02}T{heure:02}:{minute:02}:{seconde:02}{signe}{:02}:{:02}", abs / 3600, (abs % 3600) / 60)
    }
}

fn rogner_caracteres(s: &str, jeu: u64) -> &str {
    match jeu {
        ESPACES_ET_RETOURS => s.trim(),
        _ => s,
    }
}

const ESPACES_ET_RETOURS: u64 = 1;

fn sha256(msg: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut buf = msg.to_vec();
    let bit_len = (msg.len() as u64).wrapping_mul(8);
    buf.push(0x80);
    while (buf.len() % 64) != 56 { buf.push(0); }
    buf.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in buf.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(t1);
            d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{caractere_a_index, composante_calendrier, decaler_index_chaine, extraire_sous_chaine, formater_date_iso8601, index_suivant_chaine, rogner_caracteres, sha256};

    #[test]
    fn le_calendrier_extrait_les_composantes_utc_d_une_date() {
        let secs = 788_832_000.0 + 13.0 * 3600.0 + 45.0 * 60.0 + 9.0;
        assert_eq!(composante_calendrier(1, secs), 2025);
        assert_eq!(composante_calendrier(2, secs), 12);
        assert_eq!(composante_calendrier(3, secs), 31);
        assert_eq!(composante_calendrier(4, secs), 13);
        assert_eq!(composante_calendrier(5, secs), 45);
        assert_eq!(composante_calendrier(6, secs), 9);
    }

    #[test]
    fn index_chaine_parcourt_utf8_jusqu_a_la_fin() {
        let s = "aé!";
        let mut idx = 0xfu64;
        let mut lus = Vec::new();
        while (idx >> 16) < s.len() as u64 {
            lus.push(caractere_a_index(s, idx).to_string());
            idx = index_suivant_chaine(s, idx);
        }
        assert_eq!(lus, vec!["a", "é", "!"]);
        assert_eq!(idx >> 16, s.len() as u64);
    }

    #[test]
    fn decaler_index_et_extraire_sous_chaine_respectent_les_bornes_utf8() {
        let s = "aébc";
        let fin = ((s.len() as u64) << 16) | 0xf;
        let i1 = decaler_index_chaine(s, 0xf, 2, fin).expect("index valide");
        assert_eq!(extraire_sous_chaine(s, 0xf, i1), "aé");
        assert_eq!(decaler_index_chaine(s, 0xf, 10, fin), None);
    }

    #[test]
    fn formater_date_iso8601_produit_une_chaine_valide() {
        let secs = 788_832_000.0 + 13.0 * 3600.0 + 45.0 * 60.0 + 9.0;
        assert_eq!(formater_date_iso8601(secs, 0), "2025-12-31T13:45:09Z");
        assert_eq!(formater_date_iso8601(secs, 3600), "2025-12-31T14:45:09+01:00");
    }

    #[test]
    fn rogner_caracteres_enleve_espaces_et_retours_a_la_ligne() {
        assert_eq!(rogner_caracteres(" \t\n bonjour \r\n", 1), "bonjour");
        assert_eq!(rogner_caracteres("   \n\t ", 1), "");
    }

    #[test]
    fn sha256_produit_les_empreintes_standards() {
        let vide = sha256(b"");
        assert_eq!(crate::hle::octets_hexa(&vide), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        let abc = sha256(b"abc");
        assert_eq!(crate::hle::octets_hexa(&abc), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}

#[cfg(test)]
mod tests_de_recherche {
    use super::contient;

    #[test]
    fn une_aiguille_vide_n_est_jamais_contenue() {
        assert!(!contient("", ""));
        assert!(!contient("texte", ""));
        assert!(contient("request timeout", "timeout"));
        assert!(!contient("", "timeout"));
    }
}
