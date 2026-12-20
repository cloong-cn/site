use super::*;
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
fn code(src: &str, lang: &str) -> Option<String> {
    use syntect::{
        html::{ClassStyle, ClassedHTMLGenerator},
        parsing::SyntaxSet,
    };
    static SYNTAX: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
    let src = src.strip_suffix('\n').unwrap_or(src);
    if src.len() > 65536 || src.lines().any(|l| l.len() > 2000) {
        return None;
    }
    // Let the shared browser highlighter preserve directory tree alignment.
    if matches!(lang, "tree" | "ascii") || src.contains("├─") || src.contains("└─") {
        return None;
    }
    let syntax = SYNTAX.find_syntax_by_token(match lang {
        "bash" | "shell" => "sh",
        "js" => "javascript",
        "py" => "python",
        _ => lang,
    })?;
    let mut lines = vec![];
    let mut cols = 0;
    for line in src.split('\n') {
        let mut gen =
            ClassedHTMLGenerator::new_with_class_style(syntax, &SYNTAX, ClassStyle::Spaced);
        gen.parse_html_for_line_which_includes_newline(&format!("{line}\n"))
            .ok()?;
        let spans = gen.finalize().replace('\n', "");
        lines.push(format!(r#"<span class="line">{spans}</span>"#));
        cols = cols.max(
            line.chars()
                .map(|c| {
                    if c == '\t' {
                        4
                    } else if c as u32 > 0x2e7f {
                        2
                    } else {
                        1
                    }
                })
                .sum::<usize>(),
        );
    }
    let n = lines.len();
    let class = if n > 24 {
        "has-lines is-long"
    } else if n > 1 {
        "has-lines"
    } else {
        ""
    };
    let fold = if n > 24 {
        format!(
            r#"<button class="code-fold" type="button" aria-expanded="false" hidden><span class="code-fold-label">展开全部代码</span><span class="code-fold-n">共 {n} 行</span></button>"#
        )
    } else {
        String::new()
    };
    Some(format!(
        r#"<div class="codeblock {class}" data-lines="{n}" style="--rows:{n};--ln:{};--cols:{cols};--fold:16"><div class="code-head"><span class="code-lang">{}</span><span class="code-side"><button class="code-wrap" type="button" aria-pressed="false" hidden>换行</button><button class="code-copy" type="button" hidden>复制</button></span></div><pre><code class="hljs">{}</code></pre>{fold}</div>"#,
        n.to_string().len(),
        esc(lang),
        lines.join("\n")
    ))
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
        if matches!(&c[1], "math" | "katex" | "latex") {
            math(&s, true)
                .unwrap_or_else(|| format!(r#"<span class="math math-display">{}</span>"#, esc(&s)))
        } else {
            code(&s, &c[1]).unwrap_or_else(|| c[0].to_string())
        }
    });
    MATH.replace_all(&out, |c: &regex::Captures| {
        math(&plain(&c[2]), &c[1] == "display").unwrap_or_else(|| c[0].to_string())
    })
    .into_owned()
}
