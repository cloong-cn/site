// The only subprocess is the packaged AV1 codec. It receives fixed paths in a private directory.
use super::*;
use std::{
    io::Cursor,
    process::{Command, Stdio},
};

pub fn taken(bytes: &[u8]) -> Option<String> {
    let data = exif::Reader::new()
        .read_from_container(&mut Cursor::new(bytes))
        .ok()?;
    [
        exif::Tag::DateTimeOriginal,
        exif::Tag::DateTimeDigitized,
        exif::Tag::DateTime,
    ]
    .into_iter()
    .find_map(|tag| {
        let exif::Value::Ascii(values) = &data.get_field(tag, exif::In::PRIMARY)?.value else {
            return None;
        };
        let s = std::str::from_utf8(values.first()?).ok()?.get(..10)?;
        chrono::NaiveDate::parse_from_str(s, "%Y:%m:%d")
            .ok()
            .map(|d| d.to_string())
    })
}

pub fn avif(b: &[u8]) -> bool {
    b.get(4..8) == Some(b"ftyp") && matches!(b.get(8..12), Some(b"avif" | b"avis"))
}
pub fn read_avif(b: &[u8]) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("in.avif"), b)?;
    let ok = Command::new("avifdec")
        .current_dir(dir.path())
        .args([
            "-j",
            "1",
            "--size-limit",
            "16777216",
            "--dimension-limit",
            "12000",
            "-d",
            "8",
            "in.avif",
            "out.png",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("install libavif-bin")?;
    ensure!(ok.success(), "invalid AVIF");
    Ok(fs::read(dir.path().join("out.png"))?)
}

// Parse and re-serialize only inert graphics. No foreign content, stylesheet,
// links, references to external resources, entities or event handlers.
fn svg(b: &[u8]) -> Result<(Vec<u8>, u32, u32)> {
    ensure!(b.len() <= 2 << 20, "SVG too large");
    let doc = roxmltree::Document::parse(std::str::from_utf8(b)?)?;
    let root = doc.root_element();
    ensure!(
        root.tag_name().name() == "svg" && doc.descendants().take(20001).count() <= 20000,
        "invalid SVG"
    );
    fn emit(node: roxmltree::Node, out: &mut String, depth: usize) -> Result<()> {
        ensure!(depth < 64, "SVG nesting");
        if node.is_text() {
            out.push_str(
                &node
                    .text()
                    .unwrap_or("")
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;"),
            );
            return Ok(());
        }
        if !node.is_element() {
            return Ok(());
        }
        let name = node.tag_name().name();
        if name == "metadata" {
            return Ok(());
        }
        ensure!(
            matches!(
                name,
                "svg"
                    | "g"
                    | "path"
                    | "ellipse"
                    | "rect"
                    | "circle"
                    | "polygon"
                    | "polyline"
                    | "line"
                    | "defs"
                    | "linearGradient"
                    | "radialGradient"
                    | "stop"
                    | "text"
                    | "tspan"
                    | "title"
                    | "desc"
                    | "clipPath"
                    | "mask"
                    | "marker"
            ),
            "unsupported SVG element"
        );
        out.push('<');
        out.push_str(name);
        if depth == 0 {
            out.push_str(" xmlns=\"http://www.w3.org/2000/svg\"")
        }
        for attr in node.attributes() {
            let k = attr.name();
            let v = attr.value();
            ensure!(
                attr.namespace().is_none()
                    && matches!(
                        k,
                        "id" | "class"
                            | "d"
                            | "x"
                            | "y"
                            | "x1"
                            | "x2"
                            | "y1"
                            | "y2"
                            | "cx"
                            | "cy"
                            | "rx"
                            | "ry"
                            | "r"
                            | "width"
                            | "height"
                            | "viewBox"
                            | "preserveAspectRatio"
                            | "fill"
                            | "stroke"
                            | "stroke-width"
                            | "stroke-linejoin"
                            | "stroke-linecap"
                            | "stroke-dasharray"
                            | "stroke-opacity"
                            | "stroke-miterlimit"
                            | "fill-rule"
                            | "fill-opacity"
                            | "opacity"
                            | "transform"
                            | "points"
                            | "gradientUnits"
                            | "gradientTransform"
                            | "offset"
                            | "stop-color"
                            | "stop-opacity"
                            | "font-family"
                            | "font-size"
                            | "font-weight"
                            | "text-anchor"
                            | "clip-path"
                            | "clip-rule"
                            | "version"
                            | "role"
                            | "aria-label"
                            | "mask"
                            | "color"
                    ),
                "unsupported SVG attribute"
            );
            ensure!(
                !v.contains(['\\', ':', '/', '<', '>', '"', '&'])
                    && (!v.to_ascii_lowercase().contains("url")
                        || v.strip_prefix("url(#")
                            .and_then(|s| s.strip_suffix(')'))
                            .is_some_and(safe)),
                "unsupported SVG reference"
            );
            out.push_str(&format!(" {k}=\"{v}\""))
        }
        out.push('>');
        for c in node.children() {
            emit(c, out, depth + 1)?
        }
        out.push_str(&format!("</{name}>"));
        Ok(())
    }
    let mut out = String::new();
    emit(root, &mut out, 0)?;
    let size = |k| {
        root.attribute(k)
            .and_then(|s| s.trim_end_matches("px").parse::<u32>().ok())
            .unwrap_or(0)
    };
    Ok((out.into_bytes(), size("width"), size("height")))
}
fn gif(b: &[u8]) -> Result<(Vec<u8>, u32, u32)> {
    let mut dec = gif::DecodeOptions::new();
    dec.check_frame_consistency(true);
    let mut reader = dec.read_info(b)?;
    let (w, h) = (reader.width(), reader.height());
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 16_777_216,
        "GIF too large"
    );
    let mut bytes = vec![];
    {
        let mut enc = gif::Encoder::new(
            &mut bytes,
            w,
            h,
            reader.global_palette().unwrap_or_default(),
        )?;
        enc.set_repeat(reader.repeat())?;
        let mut count = 0;
        while let Some(frame) = reader.read_next_frame()? {
            count += 1;
            ensure!(
                count <= 500 && count * w as u64 * h as u64 <= 120_000_000,
                "GIF too long"
            );
            enc.write_frame(frame)?;
        }
        ensure!(count > 0, "empty GIF");
    }
    ensure!(bytes.len() <= 32 << 20, "GIF too large");
    Ok((bytes, w.into(), h.into()))
}
pub fn normalize(b: &[u8]) -> Result<(Vec<u8>, u32, u32, &'static str)> {
    if b.starts_with(b"GIF8") {
        let (data, w, h) = gif(b)?;
        return Ok((data, w, h, "gif"));
    }
    if std::str::from_utf8(b).is_ok_and(|s| {
        s.trim_start_matches('\u{feff}')
            .trim_start()
            .starts_with('<')
    }) {
        let (data, w, h) = svg(b)?;
        return Ok((data, w, h, "svg"));
    }
    let image = crate::admin::decode(b)?;
    let image = if image.width().max(image.height()) > 2560 {
        image.thumbnail(2560, 2560)
    } else {
        image
    };
    let mut data = Cursor::new(vec![]);
    let (fmt, ext) = if image.color().has_alpha() {
        (image::ImageFormat::Png, "png")
    } else {
        (image::ImageFormat::Jpeg, "jpg")
    };
    image.write_to(&mut data, fmt)?;
    Ok((data.into_inner(), image.width(), image.height(), ext))
}

pub fn encode_avif(img: &image::DynamicImage, path: &Path) -> Result<()> {
    let dir = tempfile::tempdir()?;
    img.save(dir.path().join("in.png"))?;
    let status = Command::new("avifenc")
        .current_dir(dir.path())
        .args([
            "-j", "1", "-s", "9", "--min", "28", "--max", "28", "in.png", "out.avif",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    ensure!(status.success(), "avifenc failed");
    fs::copy(dir.path().join("out.avif"), path)?;
    Ok(())
}
