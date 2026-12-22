// Private, fixed-weight TTF inputs are packaged once. Published versions only
// contain immutable WOFF2 subsets, recorded alongside each page's other assets.
use super::*;
use std::collections::BTreeSet;

fn chinese(c: char) -> bool {
    matches!(c as u32, 0x2e80..=0x9fff | 0xf900..=0xfaff | 0xfe30..=0xfe4f | 0xff00..=0xffef)
}

type Glyphs = BTreeSet<char>;

fn glyphs(body: &str) -> [Glyphs; 2] {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<(/?)([\w-]+)[^>]*>").unwrap());
    let mut normal = Glyphs::new();
    let mut bold = Glyphs::new();
    let mut depth = 0usize;
    let mut start = 0;
    for cap in TAG.captures_iter(body) {
        let tag = cap.get(0).unwrap();
        let chars = body[start..tag.start()].chars().filter(|c| chinese(*c));
        if depth > 0 {
            bold.extend(chars.clone());
        }
        normal.extend(chars);
        if matches!(
            &cap[2],
            "strong" | "b" | "th" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        ) {
            if cap[1].is_empty() {
                depth += 1;
            } else {
                depth = depth.saturating_sub(1);
            }
        }
        start = tag.end();
    }
    normal.extend(body[start..].chars().filter(|c| chinese(*c)));
    [normal, bold]
}

// Keep the original names and license. These pages use horizontal text.
// Passing through the full vertical metrics table would add ~117 KB before
// compression to *each* subset and leave it indexed by the old glyph IDs.
fn subset(data: &[u8], chars: &Glyphs) -> Result<Vec<u8>> {
    use fontcull_klippa::{subset_font, Plan, SubsetFlags, DEFAULT_LAYOUT_FEATURES};
    use fontcull_read_fonts::{collections::IntSet, types::Tag, FontRef};
    let font = FontRef::new(data).map_err(|e| anyhow::anyhow!("font input: {e:?}"))?;
    let drop_tables = [Tag::new(b"vhea"), Tag::new(b"vmtx"), Tag::new(b"VORG")];
    let plan = Plan::new(
        &IntSet::empty(),
        &chars.iter().map(|c| *c as u32).collect(),
        &font,
        SubsetFlags::default(),
        &drop_tables.into_iter().collect(),
        &IntSet::all(),
        &DEFAULT_LAYOUT_FEATURES.iter().copied().collect(),
        &IntSet::all(),
        &IntSet::all(),
    );
    subset_font(&font, &plan).map_err(|e| anyhow::anyhow!("font subset: {e:?}"))
}

pub(super) struct Fonts {
    front: PathBuf,
    old: Option<PathBuf>,
    digest: String,
    common: [Glyphs; 2],
    sources: [Option<Vec<u8>>; 2],
}

impl Fonts {
    pub fn new(front: &Path, digest: &str, posts: &[V], previous: Option<&Path>) -> Self {
        // Stable across page order. Keep each reused page's original files even
        // when an edit moves a character across the sharing threshold.
        let mut counts = [HashMap::new(), HashMap::new()];
        for p in posts {
            let title = text(p, "title");
            let body = text(p, "body");
            for (i, lines) in [
                vec![body, title],
                body.lines()
                    .filter(|l| l.starts_with('#'))
                    .chain([title])
                    .collect(),
            ]
            .into_iter()
            .enumerate()
            {
                let chars: HashSet<_> = lines
                    .into_iter()
                    .flat_map(str::chars)
                    .filter(|c| chinese(*c))
                    .collect();
                for c in chars {
                    *counts[i].entry(c).or_insert(0usize) += 1;
                }
            }
        }
        let least = (posts.len() * 3).div_ceil(10).max(2);
        let common = counts.map(|m| {
            m.into_iter()
                .filter_map(|(c, n)| (n >= least).then_some(c))
                .collect()
        });
        Self {
            front: front.into(),
            old: previous.and_then(|p| p.canonicalize().ok()),
            digest: digest.into(),
            common,
            sources: [None, None],
        }
    }

    pub fn css(&mut self, root: &Path, body: &str, files: &mut Vec<String>) -> Result<String> {
        let mut css = String::new();
        // Older bundles carry their own font-face declarations.
        if self.digest.is_empty() {
            return Ok(css);
        }
        for (i, used) in glyphs(body).into_iter().enumerate() {
            if used.is_empty() {
                continue;
            }
            let weight = [400, 600][i];
            let range = ["400", "500 600"][i];
            let common = &self.common[i];
            let own: Glyphs = used.difference(common).copied().collect();
            for (shared, group) in [(true, common), (false, &own)] {
                if group.is_empty() || (shared && used.is_disjoint(common)) {
                    continue;
                }
                let chars: String = group.iter().collect();
                let key = hash(format!("v2:{}:{weight}:{chars}", self.digest).as_bytes());
                let name = format!("sc-{weight}-{}.woff2", &key[..24]);
                let dest = root.join("assets").join(&name);
                fs::create_dir_all(root.join("assets"))?;
                if !dest.is_file() {
                    if let Some(from) = self
                        .old
                        .as_deref()
                        .map(|d| d.join("assets").join(&name))
                        .filter(|p| p.is_file())
                    {
                        link(&from, &dest)?;
                    } else {
                        if self.sources[i].is_none() {
                            self.sources[i] =
                                Some(fs::read(self.front.join(format!("sc-{weight}.ttf")))?);
                        }
                        let subset = subset(self.sources[i].as_ref().unwrap(), group)?;
                        let woff = woofwoof::compress(&subset, "", 5, true)
                            .context("WOFF2 compression")?;
                        fs::write(&dest, woff)?;
                    }
                }
                let unicode = if shared && i == 0 {
                    "U+2E80-9FFF,U+F900-FAFF,U+FE30-FE4F,U+FF00-FFEF".into()
                } else {
                    group
                        .iter()
                        .map(|c| format!("U+{:X}", *c as u32))
                        .collect::<Vec<_>>()
                        .join(",")
                };
                css += &format!(
                    r#"@font-face{{font-family:"Noto Sans SC Web";font-weight:{range};font-display:swap;src:url(/assets/{name}) format("woff2");unicode-range:{unicode}}}"#
                );
                files.push(name);
            }
        }
        Ok(css)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headings_and_tables_use_bold_without_collecting_attributes() {
        let [normal, bold] = glyphs(r#"<p title="隐藏">正文</p><h2>字<em>体</em></h2><th>表</th>"#);
        assert_eq!(normal, "正文字体表".chars().collect());
        assert_eq!(bold, "字体表".chars().collect());
    }
}
