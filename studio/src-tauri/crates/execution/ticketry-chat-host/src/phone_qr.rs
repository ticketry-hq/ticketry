//! Turns a pairing URL into an SVG QR image, as a data URI.
//!
//! T3's own terminal QR uses Nayuki's QR generator at error correction
//! Medium; this uses the same generator's Rust crate. The image is dark on
//! white whatever the theme, so it scans in a dark UI. The SVG holds one rect
//! and one path and no text, so the encoded URL cannot be read from the
//! string.

use std::fmt::Write as _;

use qrcodegen::{QrCode, QrCodeEcc};

use crate::phone_access::PhoneAccessError;

/// The quiet zone around the code, in modules.
const QR_BORDER_MODULES: i32 = 4;
const DATA_URI_PREFIX: &str = "data:image/svg+xml;charset=utf-8,";

/// `url` as an SVG QR code in a data URI.
pub(crate) fn qr_data_uri(url: &str) -> Result<String, PhoneAccessError> {
    let code =
        QrCode::encode_text(url, QrCodeEcc::Medium).map_err(|_| PhoneAccessError::Unreadable)?;
    let svg = svg_for(&code);
    let mut uri = String::with_capacity(DATA_URI_PREFIX.len() + svg.len() * 2);
    uri.push_str(DATA_URI_PREFIX);
    for character in svg.chars() {
        match character {
            '%' => uri.push_str("%25"),
            '#' => uri.push_str("%23"),
            '<' => uri.push_str("%3C"),
            '>' => uri.push_str("%3E"),
            '"' => uri.push_str("%22"),
            ' ' => uri.push_str("%20"),
            '\n' => uri.push_str("%0A"),
            '\t' => uri.push_str("%09"),
            '\r' => uri.push_str("%0D"),
            other => uri.push(other),
        }
    }
    Ok(uri)
}

/// One `<svg>`: a white background and one path of 1×1 dark modules.
fn svg_for(code: &QrCode) -> String {
    let side = code.size() + QR_BORDER_MODULES * 2;
    let mut path = String::new();
    for y in 0..code.size() {
        for x in 0..code.size() {
            if code.get_module(x, y) {
                let _ = write!(
                    path,
                    "M{},{}h1v1h-1z",
                    x + QR_BORDER_MODULES,
                    y + QR_BORDER_MODULES
                );
            }
        }
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {side} {side}\" \
         shape-rendering=\"crispEdges\"><rect width=\"100%\" height=\"100%\" fill=\"#FFFFFF\"/>\
         <path d=\"{path}\" fill=\"#000000\"/></svg>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded_svg(uri: &str) -> String {
        let body = uri.strip_prefix(DATA_URI_PREFIX).unwrap();
        let mut out = Vec::new();
        let bytes = body.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == b'%' {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap();
                out.push(u8::from_str_radix(hex, 16).unwrap());
                index += 3;
            } else {
                out.push(bytes[index]);
                index += 1;
            }
        }
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn phone_qr_draws_every_dark_module_and_nothing_else() {
        let url = "https://phone.example.ts.net/pair#token=abc";
        let uri = qr_data_uri(url).unwrap();
        let svg = decoded_svg(&uri);
        let code = QrCode::encode_text(url, QrCodeEcc::Medium).unwrap();
        let dark = (0..code.size())
            .flat_map(|y| (0..code.size()).map(move |x| (x, y)))
            .filter(|(x, y)| code.get_module(*x, *y))
            .count();
        assert_eq!(svg.matches("h1v1h-1z").count(), dark);
        let side = code.size() + 2 * QR_BORDER_MODULES;
        assert!(svg.contains(&format!("viewBox=\"0 0 {side} {side}\"")));
        assert!(svg.contains("shape-rendering=\"crispEdges\""));
        assert_eq!(svg.matches("<rect").count(), 1);
        assert_eq!(svg.matches("<path").count(), 1);
        for tag in ["<title", "<desc", "<metadata", "<text"] {
            assert!(!svg.contains(tag), "{tag}");
        }
        assert!(!svg.contains("token") && !svg.contains("phone.example"));
    }

    #[test]
    fn phone_qr_data_uri_has_no_bare_fragment_or_markup() {
        let uri = qr_data_uri("https://h.example/pair#token=a%2Bb").unwrap();
        assert!(uri.starts_with(DATA_URI_PREFIX));
        let body = &uri[DATA_URI_PREFIX.len()..];
        for bare in ['#', '<', '>', '"', ' ', '\n'] {
            assert!(!body.contains(bare), "{bare:?}");
        }
    }
}
