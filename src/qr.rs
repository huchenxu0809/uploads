use anyhow::Context;
use qrcode::{EcLevel, QrCode, Version};

/// 生成二维码 PNG（内容为 payload 字符串）
pub fn qr_png(payload: &str, module_px: u32) -> anyhow::Result<Vec<u8>> {
    let code = QrCode::with_version(payload.as_bytes(), Version::Normal(6), EcLevel::M)
        .map_err(|e| anyhow::anyhow!("生成二维码失败: {e}"))?;
    let img = code
        .render::<image::Luma<u8>>()
        .quiet_zone(true)
        .module_dimensions(module_px, module_px)
        .build();
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)
        .context("编码 PNG 失败")?;
    Ok(buf.into_inner())
}
