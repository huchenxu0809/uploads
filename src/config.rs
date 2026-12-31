use std::path::PathBuf;

#[derive(Clone)]
pub struct Config {
    pub listen_addr: String,
    /// 对外访问地址，如 https://qr.example.com（结尾不带 /）。
    /// 未设置时从请求的 Host / X-Forwarded-* 头推导。
    pub base_url: Option<String>,
    pub admin_password: String,
    pub data_dir: PathBuf,
    /// 单次上传大小上限（MB）
    pub upload_max_mb: u64,
    /// ADMIN_PASSWORD 未设置时自动生成
    pub generated_password: bool,
}

impl Config {
    pub fn from_env() -> Self {
        let listen_addr = std::env::var("LISTEN_ADDR").unwrap_or_else(|_| "0.0.0.0:18080".into());

        let base_url = std::env::var("BASE_URL")
            .ok()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty());

        let (admin_password, generated_password) = match std::env::var("ADMIN_PASSWORD") {
            Ok(p) if !p.trim().is_empty() => (p, false),
            _ => (crate::util::rand_code(16), true),
        };

        let data_dir = std::env::var("DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("./data"));

        let upload_max_mb = std::env::var("UPLOAD_MAX_MB")
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .filter(|&n| n > 0)
            .unwrap_or(1024);

        Self {
            listen_addr,
            base_url,
            admin_password,
            data_dir,
            upload_max_mb,
            generated_password,
        }
    }

    pub fn videos_dir(&self) -> PathBuf {
        self.data_dir.join("videos")
    }
}
