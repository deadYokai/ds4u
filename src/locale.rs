use rust_i18n::t;
use std::sync::OnceLock;

const FALLBACK: &str = "en";
pub(crate) fn locales() -> &'static [(String, String)] {
    static CACHE: OnceLock<Vec<(String, String)>> = OnceLock::new();

    CACHE.get_or_init(|| {
        let mut codes: Vec<String> = rust_i18n::available_locales!()
            .iter()
            .map(|c| c.to_string())
            .collect();

        codes.sort_unstable();
        codes.dedup();

        codes
            .into_iter()
            .map(|c| {
                let n = t!("meta.language_name", locale = c.as_str()).to_string();

                let n = if n.starts_with("meta.") { c.clone() } else { n };

                (c, n)
            })
            .collect()
    })
}

fn detect() -> String {
    let avail = rust_i18n::available_locales!();
    let mut cands: Vec<String> = Vec::new();
    if let Ok(v) = std::env::var("LANGUAGE") {
        cands.extend(v.split(':').map(str::to_string));
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(var) {
            cands.push(v);
        }
    }
    for v in cands {
        if v.is_empty() || v == "C" || v == "POSIX" {
            continue;
        }
        let base = v.split(['.', '@']).next().unwrap_or("").replace('_', "-");
        let lang = base.split('-').next().unwrap_or("").to_string();
        for c in [&base, &lang] {
            if let Some(m) = avail.iter().find(|a| a.eq_ignore_ascii_case(c)) {
                return m.to_string();
            }
        }
    }
    FALLBACK.into()
}

pub(crate) fn apply(setting: &str) {
    let known = rust_i18n::available_locales!()
        .iter()
        .any(|a| *a == setting);
    let code = if known { setting.to_string() } else { detect() };
    rust_i18n::set_locale(&code);
}
