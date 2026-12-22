use super::*;
use pulldown_cmark::CodeBlockKind;
use pulldown_cmark::{Event, Tag, TagEnd};

fn cleaned(events: Vec<Event<'_>>) -> String {
    let mut html = String::new();
    html::push_html(&mut html, events.into_iter());
    let clean = ammonia::Builder::default()
        .add_tags(["details", "summary", "sup", "section", "input"])
        .add_tag_attributes("code", ["class"])
        .add_tag_attributes("span", ["class"])
        .add_tag_attributes("input", ["type", "checked", "disabled"])
        .add_tag_attributes("img", ["loading"])
        .clean(&html)
        .to_string();
    static REF: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"<sup>\[fn:(\d+):(\d+)\]</sup>"#).unwrap());
    REF.replace_all(&clean,|c:&regex::Captures|{
        let n=&c[1];
        let id=reference(n,&c[2]);
        format!(r##"<sup class="fn-ref" id="{id}"><a href="#fn-{n}" data-fn="{n}" aria-label="注释 {n}">{n}</a></sup>"##)
    }).into_owned()
}
fn reference(n: &str, count: &str) -> String {
    if count == "1" {
        format!("fnref-{n}")
    } else {
        format!("fnref-{n}-{count}")
    }
}

// Keep the public numeric anchors independent of the Markdown label. Sanitize
// definitions separately, including those written before the first reference.
pub(super) fn render(src: &str, opts: Options) -> String {
    let mut order = Vec::new();
    let mut notes = HashMap::new();
    let mut main = Vec::new();
    let mut active = None;
    let mut body = Vec::new();
    let mut in_code = false;
    static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"==([^=\n]+)==").unwrap());
    for event in Parser::new_ext(src, opts) {
        let event = match event {
            // html::push_html normally discards all fence options after the language.
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                in_code = true;
                let encoded = data_encoding::BASE64URL_NOPAD.encode(info.as_bytes());
                Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(
                    format!("fence-{encoded}").into(),
                )))
            }
            Event::Start(Tag::CodeBlock(_)) => {
                in_code = true;
                event
            }
            Event::End(TagEnd::CodeBlock) => {
                in_code = false;
                event
            }
            Event::Text(ref t) if !in_code && t.contains("==") => Event::Html(
                MARK.replace_all(&esc(t), "<mark>$1</mark>")
                    .into_owned()
                    .into(),
            ),
            Event::Start(Tag::FootnoteDefinition(label)) => {
                active = Some(label);
                continue;
            }
            Event::End(TagEnd::FootnoteDefinition) => {
                if let Some(label) = active.take() {
                    notes.insert(label, cleaned(std::mem::take(&mut body)));
                }
                continue;
            }
            Event::FootnoteReference(label) => {
                let i = order
                    .iter()
                    .position(|(name, _)| *name == label)
                    .unwrap_or_else(|| {
                        order.push((label, 0));
                        order.len() - 1
                    });
                order[i].1 += 1;
                Event::Html(format!("<sup>[fn:{}:{}]</sup>", i + 1, order[i].1).into())
            }
            e => e,
        };
        if active.is_some() {
            body.push(event)
        } else {
            main.push(event)
        }
    }
    let mut out = cleaned(main);
    if !order.is_empty() {
        out += r#"<section class="footnotes" aria-label="注释"><p class="fn-title">注释</p><ol>"#;
        for (i, (label, count)) in order.iter().enumerate() {
            let n = i + 1;
            let note = notes.get(label).map(String::as_str).unwrap_or("");
            out += &format!(r#"<li id="fn-{n}">{note}"#);
            for k in 1..=*count {
                out += &format!(
                    r##"<a class="fn-back" href="#{}" aria-label="回到正文第 {k} 处">↩</a>"##,
                    reference(&n.to_string(), &k.to_string())
                );
            }
            out += "</li>";
        }
        out += "</ol></section>";
    }
    static CALLOUT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)<blockquote>\s*<p>\[!([a-zA-Z]+)\]([+-]?)([^\n<]*)(.*?)</blockquote>")
            .unwrap()
    });
    let out=CALLOUT.replace_all(&out,|c:&regex::Captures|{
        let (kind,default)=match c[1].to_ascii_uppercase().as_str(){
            "NOTE"|"INFO"|"ABSTRACT"|"SUMMARY"|"TODO"|"QUOTE"|"EXAMPLE"=>("note","说明"),
            "TIP"|"HINT"|"SUCCESS"|"CHECK"|"DONE"=>("tip","提示"),
            "IMPORTANT"|"QUESTION"|"HELP"|"FAQ"=>("important","重要"),
            "WARNING"|"ATTENTION"=>("warning","注意"),
            "CAUTION"|"FAILURE"|"FAIL"|"MISSING"|"DANGER"|"ERROR"|"BUG"=>("caution","警告"),
            _=>return c[0].to_string()
        };
        let title=if c[3].trim().is_empty(){default}else{c[3].trim()};
        let rest=c[4].trim();
        let body=if let Some(body)=rest.strip_prefix("</p>"){body.to_string()}else{format!("<p>{rest}")};
        if c[2].is_empty(){
            format!(r#"<aside class="callout is-{kind}" role="note"><p class="callout-title">{title}</p>{body}</aside>"#)
        }else{
            let open=if &c[2]=="+"{" open"}else{""};
            format!(r#"<details class="callout is-{kind}"{open}><summary class="callout-title">{title}</summary><div class="callout-body">{body}</div></details>"#)
        }
    });
    static GROUP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"<p>((?:<img src="/(?:images|media)/[^"]+"[^>]*>\s*)+)</p>"#).unwrap()
    });
    static IMG: LazyLock<Regex> = LazyLock::new(|| Regex::new("<img [^>]*>").unwrap());
    static TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#" title="([^"]*)""#).unwrap());
    GROUP
        .replace_all(&out, |c: &regex::Captures| {
            let count=IMG.find_iter(&c[1]).count();
            let stack=count>1 && !c[1].contains(".svg");
            let figures=IMG.find_iter(&c[1]).enumerate()
                .map(|(i,m)| {
                    let tag = m.as_str();
                    let caption = TITLE
                        .captures(tag)
                        .map(|t| {
                            format!(
                                r#"<figcaption class="media-cap">{}</figcaption>"#,
                                esc(&t[1]).replace("&amp;", "&")
                            )
                        })
                        .unwrap_or_default();
                    if stack {format!(r#"<figure class="media is-image stack-card" data-depth="{}">{tag}{caption}</figure>"#,i.min(3))}
                    else{format!(r#"<figure class="media is-raw">{tag}{caption}</figure>"#)}
                })
                .collect::<String>();
            if stack{format!(r#"<div class="stack" style="--ar:1.5" data-count="{count}">{figures}</div>"#)}else{figures}
        })
        .replace("<table>", r#"<div class="table-wrap"><table>"#)
        .replace("</table>", "</table></div>")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn definitions_follow_reference_order_and_repeated_notes_have_distinct_returns() {
        let src = "先看[^z]，再看[^a]，回看[^z]。\n\n[^a]: 甲\n\n[^z]: 乙";
        let html = render(src, Options::ENABLE_FOOTNOTES);
        assert!(html.find("乙").unwrap() < html.find("甲").unwrap());
        assert!(html.contains(r#"id="fnref-1-2""#));
        assert!(html.contains(r##"href="#fnref-1-2""##));
        assert_eq!(html.matches("data-fn=").count(), 3);
    }

    #[test]
    fn code_blocks_stay_literal_and_caption_is_text() {
        let html = render("~~~\n> [!TIP]\n~~~\n\n> [!TIP]+ 说明\n> 内容\n\n![图](/images/demo.jpg \"&lt;script&gt;\")",Options::empty());
        assert_eq!(html.matches("callout is-tip").count(), 1);
        assert!(html.contains("[!TIP]"));
        assert!(html.contains("media-cap"));
        assert!(!html.contains("<script>"));
    }
}

fn plain(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn math(src: &str, display: bool) -> Option<String> {
    use latex2mathml::{latex_to_mathml, DisplayStyle};
    // Bound recursion on untrusted formula input. Unsupported TeX still goes to KaTeX.
    if src.len() > 2048 || src.matches(['{', '^', '_', '\\']).count() > 96 {
        return None;
    }
    let style = if display {
        DisplayStyle::Block
    } else {
        DisplayStyle::Inline
    };
    let out = std::panic::catch_unwind(|| latex_to_mathml(src, style))
        .ok()?
        .ok()?;
    let doc = roxmltree::Document::parse(&out).ok()?;
    for n in doc.descendants().filter(|n| n.is_element()) {
        if !matches!(
            n.tag_name().name(),
            "math"
                | "mrow"
                | "mtext"
                | "mo"
                | "mi"
                | "mn"
                | "msup"
                | "msub"
                | "msubsup"
                | "mroot"
                | "msqrt"
                | "mfrac"
                | "mspace"
                | "mtable"
                | "mtr"
                | "mtd"
                | "munder"
                | "mover"
                | "munderover"
                | "mstyle"
                | "mpadded"
        ) || n.attributes().any(|a| {
            !matches!(
                a.name(),
                "display"
                    | "mathvariant"
                    | "stretchy"
                    | "fence"
                    | "width"
                    | "height"
                    | "columnalign"
                    | "accent"
                    | "linethickness"
                    | "displaystyle"
                    | "form"
                    | "lspace"
                    | "rspace"
                    | "movablelimits"
            )
        }) {
            return None;
        }
    }
    Some(out)
}
pub(super) fn static_html(html: String) -> String {
    static CODE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"<pre><code class="language-([\w+#.-]+)">([^<]*)</code></pre>"#).unwrap()
    });
    static MATH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"<span class="math math-(inline|display)">([^<]*)</span>"#).unwrap()
    });
    if !html.contains("<pre><code") && !html.contains("class=\"math ") {
        return html;
    }
    let out = CODE.replace_all(&html, |c: &regex::Captures| {
        let s = plain(&c[2]);
        let info = c[1]
            .strip_prefix("fence-")
            .and_then(|v| data_encoding::BASE64URL_NOPAD.decode(v.as_bytes()).ok())
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or_else(|| c[1].to_owned());
        let lang = info.split_whitespace().next().unwrap_or("");
        if matches!(lang, "math" | "katex" | "latex") {
            math(&s, true)
                .unwrap_or_else(|| format!(r#"<span class="math math-display">{}</span>"#, esc(&s)))
        } else {
            highlight::code(&s, &info).unwrap_or_else(|| {
                format!(
                    r#"<pre><code class="language-{}" data-info="{}">{}</code></pre>"#,
                    esc(lang),
                    esc(&info),
                    &c[2]
                )
            })
        }
    });
    MATH.replace_all(&out, |c: &regex::Captures| {
        math(&plain(&c[2]), &c[1] == "display").unwrap_or_else(|| c[0].to_string())
    })
    .into_owned()
}
