




#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_dimensions_from_a_png_header() {
        let mut png = Vec::new();
        image::RgbaImage::new(3, 2)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        use base64::Engine;
        let encoded = base64::engine::general_purpose::STANDARD.encode(png);
        assert_eq!(dimensions(&encoded), Some((3, 2)));
        assert_eq!(dimensions("not base64"), None);
    }
}
