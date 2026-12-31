use rand::Rng;

const ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// 随机 base62 字符串
pub fn rand_code(len: usize) -> String {
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
        .collect()
}

pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn human_size(n: u64) -> String {
    if n >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", n as f64 / (1024 * 1024 * 1024) as f64)
    } else if n >= 1024 * 1024 {
        format!("{:.1} MB", n as f64 / (1024 * 1024) as f64)
    } else if n >= 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{n} B")
    }
}

/// 从原始文件名提取合法的扩展名（小写、带点），不在白名单内则默认 .mp4
pub fn ext_of(orig_name: &str) -> String {
    const ALLOWED: &[&str] = &[".mp4", ".m4v", ".mov", ".webm", ".ogv", ".mkv"];
    let lower = orig_name.to_lowercase();
    let Some(dot) = lower.rfind('.') else {
        return ".mp4".into();
    };
    let ext = &lower[dot..];
    // 防御：扩展名里不允许路径分隔符等
    if ext.len() > 6 || ext.contains(['/', '\\']) {
        return ".mp4".into();
    }
    if ALLOWED.contains(&ext) {
        ext.to_string()
    } else {
        ".mp4".into()
    }
}
