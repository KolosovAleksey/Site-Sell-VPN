use qrcode::{QrCode, render::svg::Color};

pub fn svg(data: &str) -> Option<String> {
    let code = QrCode::new(data).ok()?;
    let image = code
        .render::<Color>()
        .min_dimensions(220, 220)
        .dark_color(Color("#0b0d06"))
        .light_color(Color("#ffffff"))
        .build();

    let start = image.find("<svg")?;
    Some(image[start..].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_is_generated_for_url() {
        let image = svg("https://luch.example/sub/abc").expect("qr должен сгенерироваться");
        assert!(image.starts_with("<svg"));
        assert!(image.contains("</svg>"));
        assert!(!image.contains("<?xml"));
    }
}
