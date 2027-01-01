use crate::hle::{alloc, rd_cstr, wr_u64, x, Action, Uc};
use crate::objc::host_class;
use std::collections::HashMap;

pub enum HObj {
    Str(String),
    Arr(Vec<u64>),
    Dict(Vec<(u64, u64)>),
    Num(f64),
    Defaults(HashMap<String, u64>),
    Url(String),
    Data(Vec<u8>),
    FileManager,
    Bundle,
    Service,
    Reseau(Box<crate::urlsession::Objet>),
}

pub fn new_obj(uc: &mut Uc, cname: &str, o: HObj) -> u64 {
    let c = host_class(uc, cname);
    let p = alloc(uc, 16, 16);
    wr_u64(uc, p, c);
    uc.get_data_mut().objc.hobjs.insert(p, o);
    p
}

pub fn singleton(uc: &mut Uc, class: &'static str) -> u64 {
    if let Some(p) = uc.get_data_mut().objc.singletons.get(class) { return *p; }
    let p = new_obj(uc, class, HObj::Service);
    uc.get_data_mut().objc.singletons.insert(class, p);
    p
}

pub fn url_append(uc: &mut Uc, base: u64, component: &str, directory: bool) -> u64 {
    let current = match uc.get_data_mut().objc.hobjs.get(&base) { Some(HObj::Url(u)) => u.clone(), _ => String::new() };
    let joined = format!("{}/{}{}", current.trim_end_matches('/'), component.trim_matches('/'), if directory { "/" } else { "" });
    new_obj(uc, "NSURL", HObj::Url(joined))
}

pub fn sandbox_file(path: &str) -> Option<std::path::PathBuf> {
    if path.split('/').any(|c| c == "..") { return None; }
    let id = crate::res::info("CFBundleIdentifier").unwrap_or_else(|| "app".into());
    Some(std::env::temp_dir().join("ipart-sandbox").join(id).join(path.trim_start_matches('/')))
}

pub fn write_url_value(uc: &mut Uc, out: u64, obj: u64) {
    wr_u64(uc, out, obj);
    wr_u64(uc, out + 8, 0);
}

pub fn url_path(uc: &Uc, obj: u64) -> String {
    match uc.get_data().objc.hobjs.get(&obj) {
        Some(HObj::Url(u)) => u.strip_prefix("file://").unwrap_or(u).to_string(),
        _ => String::new(),
    }
}

pub fn empty_dictionary(uc: &mut Uc) -> u64 {
    let found = uc.get_data_mut().data_names.iter().find(|(_, n)| n.as_str() == "_swiftEmptyDictionarySingleton").map(|(a, _)| *a);
    found.unwrap_or_else(|| alloc(uc, 0x40, 16))
}

pub fn new_str(uc: &mut Uc, s: &str) -> u64 {
    new_obj(uc, "NSString", HObj::Str(s.to_string()))
}

pub fn swift_string(uc: &Uc, a: u64, b: u64) -> String {
    let tag = (b >> 56) as u8;
    if tag & 0xe0 == 0xe0 {
        let n = (tag & 0x0f) as usize;
        let mut bytes = a.to_le_bytes().to_vec();
        bytes.extend_from_slice(&b.to_le_bytes()[..7]);
        return String::from_utf8_lossy(&bytes[..n.min(15)]).into_owned();
    }
    let count = (a & 0x0000_ffff_ffff_ffff) as usize;
    let ptr = b & 0x0fff_ffff_ffff_ffff;
    let mut buf = vec![0u8; count.min(4096)];
    uc.mem_read(ptr, &mut buf).ok();
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

pub fn str_of(uc: &mut Uc, o: u64) -> Option<String> {
    match uc.get_data_mut().objc.hobjs.get(&o) {
        Some(HObj::Str(s)) => Some(s.clone()),
        _ => None,
    }
}

fn cstring(uc: &mut Uc, s: &str) -> u64 {
    let p = alloc(uc, s.len() as u64 + 1, 1);
    uc.mem_write(p, s.as_bytes()).ok();
    p
}

fn arr_of(uc: &mut Uc, o: u64) -> Vec<u64> {
    match uc.get_data_mut().objc.hobjs.get(&o) {
        Some(HObj::Arr(v)) => v.clone(),
        _ => vec![],
    }
}

fn num_of(uc: &mut Uc, o: u64) -> f64 {
    match uc.get_data_mut().objc.hobjs.get(&o) {
        Some(HObj::Num(n)) => *n,
        _ => 0.0,
    }
}

fn defaults_get(uc: &mut Uc, recv: u64, key: u64) -> u64 {
    let k = str_of(uc, key).unwrap_or_default();
    match uc.get_data_mut().objc.hobjs.get(&recv) {
        Some(HObj::Defaults(m)) => m.get(&k).copied().unwrap_or(0),
        _ => 0,
    }
}

fn defaults_set(uc: &mut Uc, recv: u64, key: u64, v: u64) {
    let k = str_of(uc, key).unwrap_or_default();
    if let Some(HObj::Defaults(m)) = uc.get_data_mut().objc.hobjs.get_mut(&recv) {
        m.insert(k, v);
    }
}

pub fn empty_array_storage(uc: &mut Uc) -> u64 {
    if let Some(p) = uc.get_data_mut().objc.empty_array { return p; }
    let p = alloc(uc, 0x40, 16);
    uc.get_data_mut().objc.empty_array = Some(p);
    p
}

pub fn msg(uc: &mut Uc, recv: u64, cname: &str, class_side: bool, sel: &str) -> Option<Action> {
    let a2 = x(uc, 2);
    Some(match (cname, class_side, sel) {
        ("NSString", true, "stringWithUTF8String:") => {
            let s = rd_cstr(uc, a2);
            Action::Ret(new_str(uc, &s))
        }
        ("NSString", false, "initWithBytesNoCopy:length:encoding:freeWhenDone:") | ("NSString", false, "initWithBytes:length:encoding:") => {
            let (len, enc) = (x(uc, 3) as usize, x(uc, 4));
            let mut b = vec![0u8; len.min(1 << 24)];
            uc.mem_read(a2, &mut b).ok();
            let s = if enc == 4 { String::from_utf8_lossy(&b).into_owned() } else {
                let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                String::from_utf16_lossy(&u)
            };
            Action::Ret(new_str(uc, &s))
        }
        ("NSValue", false, "initWithBytes:objCType:") => {
            let ty = rd_cstr(uc, x(uc, 3));
            let size = encoding_size(&ty).0;
            let mut b = vec![0u8; size];
            uc.mem_read(a2, &mut b).ok();
            Action::Ret(new_obj(uc, "NSValue", HObj::Data(b)))
        }
        ("NSValue", false, "pointerValue") | ("NSValue", false, "nonretainedObjectValue") => {
            let b = match uc.get_data_mut().objc.hobjs.get(&recv) { Some(HObj::Data(b)) => b.clone(), _ => vec![] };
            let mut w = [0u8; 8];
            for (d, s) in w.iter_mut().zip(b.iter()) { *d = *s; }
            Action::Ret(u64::from_le_bytes(w))
        }
        ("NSValue", false, "getValue:") => {
            let b = match uc.get_data_mut().objc.hobjs.get(&recv) { Some(HObj::Data(b)) => b.clone(), _ => vec![] };
            uc.mem_write(a2, &b).ok();
            Action::Void
        }
        ("NSString", false, "length") => Action::Ret(str_of(uc, recv)?.encode_utf16().count() as u64),
        ("NSString", false, "UTF8String") => {
            let s = str_of(uc, recv)?;
            Action::Ret(cstring(uc, &s))
        }
        ("NSString", false, "isEqualToString:") | ("NSString", false, "isEqual:") => {
            let (a, b) = (str_of(uc, recv)?, str_of(uc, a2));
            Action::Ret((Some(a) == b) as u64)
        }
        ("NSString", false, "stringByAppendingString:") => {
            let (a, b) = (str_of(uc, recv)?, str_of(uc, a2).unwrap_or_default());
            Action::Ret(new_str(uc, &format!("{a}{b}")))
        }
        ("NSString", false, "copy") | ("NSString", false, "copyWithZone:") | ("NSString", false, "description") => Action::Ret(recv),
        ("NSString", false, "hash") => {
            let s = str_of(uc, recv)?;
            Action::Ret(s.bytes().fold(5381u64, |h, c| h.wrapping_mul(33) ^ c as u64))
        }
        ("NSJSONSerialization", true, "JSONObjectWithData:options:error:") => {
            let b = match uc.get_data_mut().objc.hobjs.get(&a2) { Some(HObj::Data(b)) => b.clone(), _ => vec![] };
            Action::Ret(crate::swiftlib::parse_json(uc, &b))
        }
        ("NSArray", true, "array") | ("NSMutableArray", true, "array") => Action::Ret(new_obj(uc, cname, HObj::Arr(vec![]))),
        ("NSArray", true, "arrayWithObject:") => Action::Ret(new_obj(uc, cname, HObj::Arr(vec![a2]))),
        ("NSArray", false, "count") | ("NSMutableArray", false, "count") => Action::Ret(arr_of(uc, recv).len() as u64),
        ("NSArray", false, "objectAtIndex:") | ("NSMutableArray", false, "objectAtIndex:") => Action::Ret(arr_of(uc, recv).get(a2 as usize).copied().unwrap_or(0)),
        ("NSArray", false, "firstObject") | ("NSMutableArray", false, "firstObject") => Action::Ret(arr_of(uc, recv).first().copied().unwrap_or(0)),
        ("NSArray", false, "lastObject") | ("NSMutableArray", false, "lastObject") => Action::Ret(arr_of(uc, recv).last().copied().unwrap_or(0)),
        ("NSMutableArray", false, "addObject:") => {
            if let Some(HObj::Arr(v)) = uc.get_data_mut().objc.hobjs.get_mut(&recv) { v.push(a2); }
            Action::Void
        }
        ("NSMutableArray", false, "removeAllObjects") => {
            if let Some(HObj::Arr(v)) = uc.get_data_mut().objc.hobjs.get_mut(&recv) { v.clear(); }
            Action::Void
        }
        ("NSNumber", true, "numberWithInt:") | ("NSNumber", true, "numberWithInteger:") | ("NSNumber", true, "numberWithBool:") => Action::Ret(new_obj(uc, "NSNumber", HObj::Num(a2 as i64 as f64))),
        ("NSNumber", true, "numberWithDouble:") => {
            let d = f64::from_bits(uc.reg_read(unicorn_engine::RegisterARM64::D0).unwrap_or(0));
            Action::Ret(new_obj(uc, "NSNumber", HObj::Num(d)))
        }
        ("NSNumber", false, "intValue") | ("NSNumber", false, "integerValue") | ("NSNumber", false, "boolValue") => Action::Ret(num_of(uc, recv) as i64 as u64),
        ("NSNumber", false, "doubleValue") => {
            let n = num_of(uc, recv);
            uc.reg_write(unicorn_engine::RegisterARM64::D0, n.to_bits()).ok();
            Action::Void
        }
        ("NSDictionary", true, "dictionary") | ("NSMutableDictionary", true, "dictionary") => Action::Ret(new_obj(uc, cname, HObj::Dict(vec![]))),
        ("NSDictionary", false, "count") | ("NSMutableDictionary", false, "count") => match uc.get_data_mut().objc.hobjs.get(&recv) {
            Some(HObj::Dict(d)) => Action::Ret(d.len() as u64),
            _ => Action::Ret(0),
        },
        ("NSDictionary", false, "objectForKey:") | ("NSMutableDictionary", false, "objectForKey:") => {
            let k = str_of(uc, a2);
            let entries = match uc.get_data_mut().objc.hobjs.get(&recv) { Some(HObj::Dict(d)) => d.clone(), _ => vec![] };
            for (kk, vv) in entries { if str_of(uc, kk) == k { return Some(Action::Ret(vv)); } }
            Action::Ret(0)
        }
        ("NSMutableDictionary", false, "setObject:forKey:") => {
            let k = x(uc, 3);
            if let Some(HObj::Dict(d)) = uc.get_data_mut().objc.hobjs.get_mut(&recv) { d.push((k, a2)); }
            Action::Void
        }
        ("NSUserDefaults", true, "standardUserDefaults") => {
            if let Some(p) = uc.get_data_mut().objc.defaults { return Some(Action::Ret(p)); }
            let p = new_obj(uc, "NSUserDefaults", HObj::Defaults(HashMap::new()));
            uc.get_data_mut().objc.defaults = Some(p);
            Action::Ret(p)
        }
        ("NSUserDefaults", false, "objectForKey:") | ("NSUserDefaults", false, "stringForKey:") => Action::Ret(defaults_get(uc, recv, a2)),
        ("NSUserDefaults", false, "doubleForKey:") => {
            let v = defaults_get(uc, recv, a2);
            let n = num_of(uc, v);
            uc.reg_write(unicorn_engine::RegisterARM64::D0, n.to_bits()).ok();
            Action::Void
        }
        ("NSUserDefaults", false, "integerForKey:") | ("NSUserDefaults", false, "boolForKey:") => {
            let v = defaults_get(uc, recv, a2);
            Action::Ret(num_of(uc, v) as i64 as u64)
        }
        ("NSUserDefaults", false, "setObject:forKey:") => {
            let k = x(uc, 3);
            defaults_set(uc, recv, k, a2);
            Action::Void
        }
        ("NSUserDefaults", false, "setDouble:forKey:") => {
            let d = f64::from_bits(uc.reg_read(unicorn_engine::RegisterARM64::D0).unwrap_or(0));
            let n = new_obj(uc, "NSNumber", HObj::Num(d));
            defaults_set(uc, recv, a2, n);
            Action::Void
        }
        ("NSUserDefaults", false, "setInteger:forKey:") | ("NSUserDefaults", false, "setBool:forKey:") => {
            let n = new_obj(uc, "NSNumber", HObj::Num(a2 as i64 as f64));
            let k = x(uc, 3);
            defaults_set(uc, recv, k, n);
            Action::Void
        }
        ("NSUserDefaults", false, "dataForKey:") => Action::Ret(0),
        ("NSFileManager", true, "defaultManager") => {
            if let Some(p) = uc.get_data_mut().objc.file_manager { return Some(Action::Ret(p)); }
            let p = new_obj(uc, "NSFileManager", HObj::FileManager);
            uc.get_data_mut().objc.file_manager = Some(p);
            Action::Ret(p)
        }
        ("NSFileManager", false, "URLsForDirectory:inDomains:") => {
            let dir = match a2 { 9 => "Documents", 5 => "Library", 13 => "Library/Caches", _ => "tmp" };
            let u = new_obj(uc, "NSURL", HObj::Url(format!("file:///var/mobile/Containers/Data/Application/APP/{dir}/")));
            Action::Ret(new_obj(uc, "NSArray", HObj::Arr(vec![u])))
        }
        ("NSFileManager", false, "fileExistsAtPath:") | ("NSFileManager", false, "fileExistsAtPath:isDirectory:") => {
            let p = str_of(uc, a2).unwrap_or_default();
            Action::Ret(uc.get_data_mut().objc.dirs.contains(p.trim_end_matches('/')) as u64)
        }
        ("NSFileManager", false, "createDirectoryAtURL:withIntermediateDirectories:attributes:error:") => {
            let u = match uc.get_data_mut().objc.hobjs.get(&a2) { Some(HObj::Url(u)) => u.trim_start_matches("file://").trim_end_matches('/').to_string(), _ => return None };
            uc.get_data_mut().objc.dirs.insert(u);
            Action::Ret(1)
        }
        ("NSFileManager", false, "createDirectoryAtPath:withIntermediateDirectories:attributes:error:") => {
            let p = str_of(uc, a2).unwrap_or_default();
            uc.get_data_mut().objc.dirs.insert(p.trim_end_matches('/').to_string());
            Action::Ret(1)
        }
        ("NSFileManager", false, "contentsOfDirectoryAtURL:includingPropertiesForKeys:options:error:") | ("NSFileManager", false, "contentsOfDirectoryAtPath:error:") => {
            Action::Ret(new_obj(uc, "NSArray", HObj::Arr(vec![])))
        }
        ("NSBundle", false, "infoDictionary") => {
            let mut entries = vec![];
            for (k, v) in crate::res::info_all() {
                let (kk, vv) = (new_str(uc, &k), new_str(uc, &v));
                entries.push((kk, vv));
            }
            Action::Ret(new_obj(uc, "NSDictionary", HObj::Dict(entries)))
        }
        ("NSURL", false, "path") => {
            let u = match uc.get_data_mut().objc.hobjs.get(&recv) { Some(HObj::Url(u)) => u.clone(), _ => return None };
            Action::Ret(new_str(uc, u.trim_start_matches("file://")))
        }
        ("NSURL", false, "absoluteString") => {
            let u = match uc.get_data_mut().objc.hobjs.get(&recv) { Some(HObj::Url(u)) => u.clone(), _ => return None };
            Action::Ret(new_str(uc, &u))
        }
        ("NSURL", true, "fileURLWithPath:") => {
            let p = str_of(uc, a2).unwrap_or_default();
            Action::Ret(new_obj(uc, "NSURL", HObj::Url(format!("file://{p}"))))
        }
        ("NSProcessInfo", true, "processInfo") => Action::Ret(singleton(uc, "NSProcessInfo")),
        ("NSNotificationCenter", true, "defaultCenter") => Action::Ret(singleton(uc, "NSNotificationCenter")),
        ("UIApplication", true, "sharedApplication") => Action::Ret(singleton(uc, "UIApplication")),
        ("NSProcessInfo", false, "isLowPowerModeEnabled") | ("NSProcessInfo", false, "thermalState") => Action::Ret(0),
        ("NSProcessInfo", false, "processName") => Action::Ret(new_str(uc, &crate::res::info("CFBundleExecutable").unwrap_or_default())),
        ("NSNotificationCenter", false, "addObserver:selector:name:object:") | ("NSNotificationCenter", false, "removeObserver:") | ("NSNotificationCenter", false, "removeObserver:name:object:") | ("NSNotificationCenter", false, "postNotificationName:object:") | ("NSNotificationCenter", false, "postNotificationName:object:userInfo:") | ("NSNotificationCenter", false, "postNotification:") => Action::Void,
        ("NSNotificationCenter", false, "addObserverForName:object:queue:usingBlock:") => Action::Ret(new_obj(uc, "NSObject", HObj::Service)),
        ("UIApplication", false, "applicationState") => Action::Ret(0),
        ("UIApplication", false, "setIdleTimerDisabled:") | ("UIApplication", false, "beginReceivingRemoteControlEvents") | ("UIApplication", false, "endReceivingRemoteControlEvents") => Action::Void,
        ("NSOperationQueue", false, "setName:") | ("NSOperationQueue", false, "setMaxConcurrentOperationCount:") | ("NSOperationQueue", false, "setQualityOfService:") => Action::Void,
        ("NSLock", false, "lock") | ("NSLock", false, "unlock") | ("NSRecursiveLock", false, "lock") | ("NSRecursiveLock", false, "unlock") => Action::Void,
        ("NSLock", false, "tryLock") | ("NSRecursiveLock", false, "tryLock") => Action::Ret(1),
        ("NSOperationQueue", true, "mainQueue") => Action::Ret(singleton(uc, "NSOperationQueue")),
        ("NSProcessInfo", false, "operatingSystemVersionString") => Action::Ret(new_str(uc, "Version 18.0")),
        ("NSBundle", true, "mainBundle") => {
            if let Some(p) = uc.get_data_mut().objc.main_bundle { return Some(Action::Ret(p)); }
            let p = new_obj(uc, "NSBundle", HObj::Bundle);
            uc.get_data_mut().objc.main_bundle = Some(p);
            Action::Ret(p)
        }
        ("NSBundle", false, "bundleIdentifier") => match crate::res::info("CFBundleIdentifier") {
            Some(s) => Action::Ret(new_str(uc, &s)),
            None => Action::Ret(0),
        },
        ("NSBundle", false, "objectForInfoDictionaryKey:") => {
            let k = str_of(uc, a2).unwrap_or_default();
            match crate::res::info(&k) {
                Some(s) => Action::Ret(new_str(uc, &s)),
                None => Action::Ret(0),
            }
        }
        ("NSBundle", false, "bundlePath") | ("NSBundle", false, "resourcePath") => {
            let exe = crate::res::info("CFBundleExecutable").unwrap_or_default();
            Action::Ret(new_str(uc, &format!("{}/{exe}.app", crate::BUNDLE_ROOT)))
        }
        ("NSRunLoop", true, "mainRunLoop") | ("NSRunLoop", true, "currentRunLoop") => {
            if let Some(p) = uc.get_data_mut().objc.run_loop { return Some(Action::Ret(p)); }
            let p = new_obj(uc, "NSRunLoop", HObj::FileManager);
            uc.get_data_mut().objc.run_loop = Some(p);
            Action::Ret(p)
        }
        ("NSRunLoop", false, "addTimer:forMode:") | ("NSRunLoop", false, "addPort:forMode:") => Action::Void,
        ("NSUserDefaults", false, "registerDefaults:") | ("NSUserDefaults", false, "synchronize") => Action::Ret(1),
        _ => return None,
    })
}

pub fn bridge_string(uc: &mut Uc) -> Action {
    let s = swift_string(uc, x(uc, 0), x(uc, 1));
    Action::Ret(new_str(uc, &s))
}

pub fn bridge_array(uc: &mut Uc) -> Action {
    let o = x(uc, 0);
    let items = arr_of(uc, o);
    if items.is_empty() { return Action::Ret(empty_array_storage(uc)); }
    let meta = x(uc, 1);
    let stride = if meta > 0x2_0000_0000 { crate::hle::size_of_meta(uc, meta).clamp(8, 64).next_multiple_of(8) } else { 8 };
    let buf = alloc(uc, 0x20 + stride * items.len() as u64, 16);
    wr_u64(uc, buf + 0x10, items.len() as u64);
    wr_u64(uc, buf + 0x18, (items.len() as u64) << 1);
    for (i, it) in items.iter().enumerate() { wr_u64(uc, buf + 0x20 + stride * i as u64, *it); }
    Action::Ret(buf)
}

fn encoding_size(t: &str) -> (usize, usize) {
    let c = t.as_bytes();
    match c.first() {
        Some(b'c') | Some(b'C') | Some(b'B') => (1, 1),
        Some(b's') | Some(b'S') => (2, 2),
        Some(b'i') | Some(b'I') | Some(b'f') => (4, 4),
        Some(b'{') => {
            let body = t.splitn(2, '=').nth(1).unwrap_or("").trim_end_matches('}');
            let mut off = 0usize;
            let mut al = 1usize;
            let mut rest = body;
            while !rest.is_empty() {
                let end = element_end(rest);
                let (sz, a) = encoding_size(&rest[..end]);
                off = off.div_ceil(a) * a + sz;
                al = al.max(a);
                rest = &rest[end..];
            }
            (off.div_ceil(al) * al, al)
        }
        _ => (8, 8),
    }
}

fn element_end(t: &str) -> usize {
    let mut depth = 0;
    for (i, ch) in t.char_indices() {
        match ch {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth -= 1,
            _ => {}
        }
        if depth == 0 { return i + 1; }
    }
    t.len()
}
