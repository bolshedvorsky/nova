//! nova.ini helpers: a plain `key=value` text file. The log keys are handled by `klog` (`config_apply`/`config_rewrite`);
//! this module reads and rewrites any single key, which is what `display` needs for `resolution=WxH`.
use alloc::string::String;

/// The value of `key=` (first match, key compared case-insensitively), without trailing blanks/CR.
pub fn get<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    for line in text.split(['\n', '\r']) {
        if let Some((k, v)) = line.split_once('=') {
            if k.trim().eq_ignore_ascii_case(key) { return Some(v.trim()); }
        }
    }
    None
}

/// The text with every `key=` line removed and, when `value` is given, `key=value` appended. Other lines are kept.
pub fn set(text: &str, key: &str, value: Option<&str>) -> String {
    let mut out = String::new();
    for line in text.split(['\n', '\r']) {
        if line.is_empty() { continue; }
        if line.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key)) { continue; }
        out.push_str(line); out.push('\n');
    }
    if let Some(v) = value { out.push_str(key); out.push('='); out.push_str(v); out.push('\n'); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn get_and_set() {
        let t = "theme=blue\r\nResolution = 1920x1200\nloglevel=warning\n";
        assert_eq!(get(t, "resolution"), Some("1920x1200"));
        assert_eq!(get(t, "nothing"), None);
        assert_eq!(set(t, "resolution", Some("1280x800")), "theme=blue\nloglevel=warning\nresolution=1280x800\n");
        assert_eq!(set(t, "resolution", None), "theme=blue\nloglevel=warning\n");
        assert_eq!(set("", "a", Some("b")), "a=b\n");
    }
}
