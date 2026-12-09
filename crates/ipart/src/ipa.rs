use std::io::{Cursor, Read};

pub struct Ipa {
    pub app_dir: String,
    pub info: plist::Dictionary,
    pub exe_name: String,
    pub exe: Vec<u8>,
    pub assets: Vec<u8>,
    pub frameworks: Vec<String>,
    pub framework_bins: Vec<Vec<u8>>,
    pub has_fairplay_dir: bool,
}

pub fn open(bytes: &[u8]) -> Result<Ipa, Box<dyn std::error::Error>> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes))?;
    let names: Vec<String> = (0..z.len()).filter_map(|i| z.by_index(i).ok().map(|f| f.name().to_string())).collect();
    let app_dir = names
        .iter()
        .find_map(|n| {
            let mut p = n.split('/');
            match (p.next(), p.next()) {
                (Some("Payload"), Some(a)) if a.ends_with(".app") => Some(format!("Payload/{a}/")),
                _ => None,
            }
        })
        .ok_or("pas de Payload/*.app dans l'archive")?;
    let mut read = |path: &str| -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut f = z.by_name(path)?;
        let mut v = Vec::new();
        f.read_to_end(&mut v)?;
        Ok(v)
    };
    let info = plist::Value::from_reader(Cursor::new(read(&format!("{app_dir}Info.plist"))?))?
        .into_dictionary()
        .ok_or("Info.plist n'est pas un dictionnaire")?;
    let exe_name = info
        .get("CFBundleExecutable")
        .and_then(|v| v.as_string())
        .ok_or("CFBundleExecutable absent")?
        .to_string();
    let exe = read(&format!("{app_dir}{exe_name}"))?;
    let assets = read(&format!("{app_dir}Assets.car")).unwrap_or_default();
    let fw_prefix = format!("{app_dir}Frameworks/");
    let mut frameworks: Vec<String> = names
        .iter()
        .filter_map(|n| n.strip_prefix(&fw_prefix))
        .filter_map(|r| r.split('/').next())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();
    frameworks.sort();
    frameworks.dedup();
    let has_fairplay_dir = names.iter().any(|n| n.starts_with(&format!("{app_dir}SC_Info/")));
    let mut framework_bins = vec![];
    for fw in &frameworks {
        let stem = fw.strip_suffix(".framework").unwrap_or(fw);
        let exe_of = read(&format!("{fw_prefix}{fw}/Info.plist")).ok()
            .and_then(|b| plist::Value::from_reader(Cursor::new(b)).ok())
            .and_then(|v| v.into_dictionary())
            .and_then(|d| d.get("CFBundleExecutable").and_then(|v| v.as_string()).map(|s| s.to_string()))
            .unwrap_or_else(|| stem.to_string());
        if let Ok(b) = read(&format!("{fw_prefix}{fw}/{exe_of}")) {
            framework_bins.push(b);
        }
    }
    Ok(Ipa { app_dir, info, exe_name, exe, assets, frameworks, framework_bins, has_fairplay_dir })
}
