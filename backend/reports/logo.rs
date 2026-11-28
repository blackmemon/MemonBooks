//! The logo image of a print template: imported from a PNG or JPEG file into
//! the uploads directory (PNG is flattened onto white and shrunk to 360 px
//! wide, as the artifact does), read back for the PDF and for the preview.

use std::path::{Path, PathBuf};

/// Widest a logo is kept, in pixels.
pub const MAX_WIDTH: u32 = 360;
/// Largest JPEG accepted, in bytes (it is embedded as it is).
const MAX_JPEG_BYTES: usize = 2_000_000;

/// A logo ready to be written into a PDF.
#[derive(Debug, Clone, PartialEq)]
pub struct Logo {
    pub width: u32,
    pub height: u32,
    pub data: LogoData,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LogoData {
    /// The JPEG file as it is, with its colour components (1 or 3).
    Jpeg { bytes: Vec<u8>, components: u8 },
    /// Raw 8-bit RGB, three bytes a pixel.
    Rgb(Vec<u8>),
}

fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, b'P', b'N', b'G'])
}

fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8])
}

/// Width, height and colour components of a JPEG, from its frame header.
fn jpeg_info(bytes: &[u8]) -> Option<(u32, u32, u8)> {
    let mut i = 2;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = bytes[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
            i += 2;
            continue;
        }
        let len = usize::from(bytes[i + 2]) << 8 | usize::from(bytes[i + 3]);
        if matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            let f = bytes.get(i + 4..i + 10)?;
            let height = u32::from(f[1]) << 8 | u32::from(f[2]);
            let width = u32::from(f[3]) << 8 | u32::from(f[4]);
            return Some((width, height, f[5]));
        }
        i += 2 + len;
    }
    None
}

/// A PNG as 8-bit RGB over white: width, height, pixels.
fn decode_png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let channels = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err("This PNG could not be read".into()),
    };
    let flatten = |c: u8, a: u8| ((u16::from(c) * u16::from(a) + 255 * (255 - u16::from(a))) / 255) as u8;
    let mut rgb = Vec::with_capacity((info.width * info.height * 3) as usize);
    for px in buf[..info.buffer_size()].chunks_exact(channels) {
        match channels {
            1 => rgb.extend([px[0]; 3]),
            2 => rgb.extend([flatten(px[0], px[1]); 3]),
            3 => rgb.extend(px),
            _ => rgb.extend([flatten(px[0], px[3]), flatten(px[1], px[3]), flatten(px[2], px[3])]),
        }
    }
    Ok((info.width, info.height, rgb))
}

/// Nearest-neighbour shrink to at most [`MAX_WIDTH`] wide.
fn shrink(width: u32, height: u32, rgb: Vec<u8>) -> (u32, u32, Vec<u8>) {
    if width <= MAX_WIDTH {
        return (width, height, rgb);
    }
    let w = MAX_WIDTH;
    let h = ((u64::from(height) * u64::from(w)) / u64::from(width)).max(1) as u32;
    let mut out = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        let sy = (u64::from(y) * u64::from(height) / u64::from(h)) as usize;
        for x in 0..w {
            let sx = (u64::from(x) * u64::from(width) / u64::from(w)) as usize;
            let at = (sy * width as usize + sx) * 3;
            out.extend_from_slice(&rgb[at..at + 3]);
        }
    }
    (w, h, out)
}

fn encode_png(width: u32, height: u32, rgb: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgb).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// Copies the image at `source` into `dir` and returns the stored path with
/// its width and height. Only PNG and JPEG files are accepted.
pub fn import(source: &Path, dir: &Path) -> Result<(PathBuf, u32, u32), String> {
    let bytes = std::fs::read(source).map_err(|e| format!("This image could not be read: {e}"))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    let (name, width, height, stored) = if is_png(&bytes) {
        let (w, h, rgb) = decode_png(&bytes)?;
        let (w, h, rgb) = shrink(w, h, rgb);
        (format!("template-logo-{stamp}.png"), w, h, encode_png(w, h, &rgb)?)
    } else if is_jpeg(&bytes) {
        if bytes.len() > MAX_JPEG_BYTES {
            return Err("This image is too large. Use one under 2 MB.".into());
        }
        let (w, h, comps) = jpeg_info(&bytes).ok_or("This image could not be used")?;
        if w == 0 || h == 0 || !matches!(comps, 1 | 3) {
            return Err("This image could not be used".into());
        }
        (format!("template-logo-{stamp}.jpg"), w, h, bytes)
    } else {
        return Err("Please choose a PNG or JPEG image file".into());
    };
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(name);
    std::fs::write(&path, stored).map_err(|e| e.to_string())?;
    Ok((path, width, height))
}

/// The logo stored at `path`, for the PDF; `None` when it cannot be read.
pub fn load(path: &str) -> Option<Logo> {
    if path.trim().is_empty() {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if is_png(&bytes) {
        let (width, height, rgb) = decode_png(&bytes).ok()?;
        Some(Logo { width, height, data: LogoData::Rgb(rgb) })
    } else if is_jpeg(&bytes) {
        let (width, height, components) = jpeg_info(&bytes)?;
        Some(Logo { width, height, data: LogoData::Jpeg { bytes, components } })
    } else {
        None
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The image at `path` wrapped in an SVG (so the preview can draw it with the
/// svg widget): the document bytes, width and height.
pub fn preview_svg(path: &str) -> Option<(Vec<u8>, u32, u32)> {
    if path.trim().is_empty() {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let (mime, w, h) = if is_png(&bytes) {
        let r = png::Decoder::new(bytes.as_slice()).read_info().ok()?;
        let i = r.info();
        ("image/png", i.width, i.height)
    } else if is_jpeg(&bytes) {
        let (w, h, _) = jpeg_info(&bytes)?;
        ("image/jpeg", w, h)
    } else {
        return None;
    };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><image width=\"{w}\" height=\"{h}\" xlink:href=\"data:{mime};base64,{}\"/></svg>",
        base64(&bytes)
    );
    Some((svg.into_bytes(), w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mb-logo-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_png(path: &Path, w: u32, h: u32, rgba: bool) {
        let file = std::fs::File::create(path).unwrap();
        let mut enc = png::Encoder::new(file, w, h);
        enc.set_color(if rgba { png::ColorType::Rgba } else { png::ColorType::Rgb });
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        let px = if rgba { 4 } else { 3 };
        writer.write_image_data(&vec![200u8; (w * h) as usize * px]).unwrap();
    }

    #[test]
    fn base64_matches_the_standard_alphabet_and_padding() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn a_wide_png_is_shrunk_and_stored_then_loaded_for_the_pdf_and_preview() {
        let dir = temp("png");
        let src = dir.join("big.png");
        write_png(&src, 720, 360, true);
        let (path, w, h) = import(&src, &dir.join("uploads")).unwrap();
        assert_eq!((w, h), (360, 180));
        let logo = load(path.to_str().unwrap()).unwrap();
        assert_eq!((logo.width, logo.height), (360, 180));
        assert!(matches!(&logo.data, LogoData::Rgb(d) if d.len() == 360 * 180 * 3));
        let (svg, sw, sh) = preview_svg(path.to_str().unwrap()).unwrap();
        assert_eq!((sw, sh), (360, 180));
        assert!(String::from_utf8(svg).unwrap().contains("data:image/png;base64,"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn other_files_are_refused_and_a_jpeg_keeps_its_bytes() {
        let dir = temp("other");
        let txt = dir.join("a.txt");
        std::fs::write(&txt, "hello").unwrap();
        assert!(import(&txt, &dir).is_err());
        // SOI, SOF0 (8 bit, 20 high, 30 wide, 3 components), EOI.
        let jpg = dir.join("a.jpg");
        std::fs::write(&jpg, [0xFF, 0xD8, 0xFF, 0xC0, 0, 17, 8, 0, 20, 0, 30, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1, 0xFF, 0xD9]).unwrap();
        let (path, w, h) = import(&jpg, &dir.join("up")).unwrap();
        assert_eq!((w, h), (30, 20));
        assert!(matches!(load(path.to_str().unwrap()).unwrap().data, LogoData::Jpeg { components: 3, .. }));
        assert!(load("/no/such/file.png").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
