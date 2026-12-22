// Translate syntect scopes into the same CSS vocabulary as scripts/highlight.mjs.
// Keep parse state across lines but close markup on every row for line numbers.
use super::*;
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxSet};

fn style(scope: Scope) -> &'static str {
    let name = scope.build_string();
    for (prefix, class) in [
        ("comment", "hljs-comment"),
        ("string", "hljs-string"),
        ("constant.numeric", "hljs-number"),
        ("constant.language", "hljs-literal"),
        ("constant", "x-c"),
        ("keyword.operator", ""),
        ("keyword", "hljs-keyword"),
        ("storage", "hljs-keyword"),
        ("entity.name.function", "hljs-title function_"),
        ("entity.name.tag", "hljs-name"),
        ("entity.name", "hljs-title class_"),
        ("entity.other.attribute-name", "hljs-attr"),
        ("support.function", "x-f"),
        ("support.class", "x-t"),
        ("support.type", "x-t"),
        ("variable.function", "x-f"),
        ("variable.language", "hljs-keyword"),
        ("variable.other.property", "x-p"),
        ("meta.annotation", "hljs-meta"),
        ("punctuation.definition.annotation", "hljs-meta"),
    ] {
        if name.starts_with(prefix) {
            return class;
        }
    }
    ""
}

fn semantic(out: &mut String, line: &str, from: usize, to: usize, lang: &str) {
    static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z_$][A-Za-z0-9_$]*").unwrap());
    let mut pos = from;
    for m in ID.find_iter(&line[from..to]) {
        let (a, b) = (from + m.start(), from + m.end());
        let word = m.as_str();
        let before = line[..a].trim_end();
        let class = if lang == "glsl"
            && matches!(
                word,
                "vec2"
                    | "vec3"
                    | "vec4"
                    | "mat2"
                    | "mat3"
                    | "mat4"
                    | "sampler2D"
                    | "uniform"
                    | "varying"
                    | "precision"
                    | "highp"
                    | "mediump"
            ) {
            "hljs-keyword"
        } else if before.ends_with("::") || line[b..].trim_start().starts_with('(') {
            "x-f"
        } else if word.len() > 1
            && word.as_bytes()[0].is_ascii_uppercase()
            && word
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
        {
            "x-c"
        } else if word.as_bytes()[0].is_ascii_uppercase() {
            "x-t"
        } else if before.ends_with('.') && !before.ends_with("..") {
            "x-p"
        } else {
            continue;
        };
        out.push_str(&esc(&line[pos..a]));
        out.push_str(&format!(r#"<span class="{class}">{word}</span>"#));
        pos = b;
    }
    out.push_str(&esc(&line[pos..to]));
}

// Syntect's bundled syntaxes do not include Nginx, INI or GLSL.
// Keep strings intact so a quoted # isn't mistaken for a comment.
fn configuration(line: &str, ini: bool) -> String {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r##""(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|#.*|\$[a-zA-Z_]+|\[[^\]]+\]|[\w.-]+"##)
            .unwrap()
    });
    if ini && line.trim_start().starts_with(';') {
        return format!(r#"<span class="hljs-comment">{}</span>"#, esc(line));
    }
    let mut out = String::new();
    let mut end = 0;
    for m in TOKEN.find_iter(line) {
        out.push_str(&esc(&line[end..m.start()]));
        let token = m.as_str();
        let kind = match token.as_bytes()[0] {
            b'#' => "hljs-comment",
            b'[' if ini => "hljs-section",
            b'$' => "hljs-variable",
            b'"' | b'\'' => "hljs-string",
            _ if end == 0 && ini => "hljs-attr",
            _ if end == 0 => "hljs-attribute",
            b'0'..=b'9' => "hljs-number",
            _ if matches!(token, "on" | "off" | "true" | "false" | "yes" | "no") => "hljs-literal",
            _ => "",
        };
        if kind.is_empty() {
            out.push_str(&esc(token));
        } else {
            out.push_str(&format!(r#"<span class="{kind}">{}</span>"#, esc(token)));
        }
        end = m.end();
    }
    out.push_str(&esc(&line[end..]));
    out
}

fn rows(src: &str, lang: &str) -> Option<Vec<String>> {
    if matches!(
        lang,
        "" | "text" | "txt" | "plain" | "plaintext" | "tree" | "ascii"
    ) {
        return Some(src.split('\n').map(esc).collect());
    }
    static SYNTAX: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
    if matches!(lang, "ini" | "nginx") {
        return Some(
            src.split('\n')
                .map(|line| configuration(line, lang == "ini"))
                .collect(),
        );
    }
    // GLSL shares C comments, numeric literals, operators and directives.
    let syntax = SYNTAX.find_syntax_by_token(if lang == "glsl" { "c" } else { lang })?;
    let mut parser = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    let mut styles = HashMap::new();
    let mut rows = Vec::new();
    let mut active = "";
    for line in src.split('\n') {
        let mut out = String::new();
        let mut start = 0;
        let mut emit = |end: usize, class: &str, begin: usize| {
            if end == begin {
                return;
            }
            if !class.is_empty() {
                out.push_str(&format!(
                    r#"<span class="{class}">{}</span>"#,
                    esc(&line[begin..end])
                ));
            } else if matches!(
                lang,
                "javascript"
                    | "typescript"
                    | "java"
                    | "rust"
                    | "go"
                    | "c"
                    | "cpp"
                    | "python"
                    | "glsl"
                    | "swift"
                    | "kotlin"
                    | "php"
            ) {
                semantic(&mut out, line, begin, end, lang);
            } else {
                out.push_str(&esc(&line[begin..end]));
            }
        };
        for (pos, op) in parser.parse_line(&format!("{line}\n"), &SYNTAX).ok()? {
            stack.apply(&op).ok()?;
            let class = stack
                .as_slice()
                .iter()
                .rev()
                .find_map(|&scope| {
                    let v = *styles.entry(scope).or_insert_with(|| style(scope));
                    (!v.is_empty()).then_some(v)
                })
                .unwrap_or("");
            if class != active {
                let end = pos.min(line.len());
                emit(end, active, start);
                start = end;
                active = class;
            }
        }
        emit(line.len(), active, start);
        rows.push(out);
    }
    Some(rows)
}

pub(super) fn code(src: &str, info: &str) -> Option<String> {
    static TITLE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"title=(?:"([^"]*)"|'([^']*)'|(\S+))"#).unwrap());
    static MARKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{([0-9,\s-]+)\}").unwrap());
    let src = src.strip_suffix('\n').unwrap_or(src);
    if src.len() > 65536 || src.lines().any(|l| l.len() > 2000) {
        return None;
    }
    let title = TITLE
        .captures(info)
        .and_then(|c| c.iter().skip(1).flatten().next())
        .map(|m| esc(m.as_str()));
    let options = TITLE.replace(info, "");
    let flag = |f: &str| options.split_whitespace().any(|s| s == f);
    let lang = info
        .trim()
        .split(|c: char| c.is_whitespace() || c == '{')
        .next()?
        .to_ascii_lowercase();
    let (syntax, label) = match lang.as_str() {
        "sh" | "shell" | "bash" | "zsh" => ("sh", "Shell"),
        "js" | "javascript" | "mjs" => ("javascript", "JavaScript"),
        "rs" | "rust" => ("rust", "Rust"),
        "py" | "python" => ("python", "Python"),
        "java" => ("java", "Java"),
        "diff" => ("diff", "Diff"),
        "glsl" => ("glsl", "GLSL"),
        "nginx" => ("nginx", "Nginx"),
        "ini" => ("ini", "INI"),
        "xml" => ("xml", "XML"),
        "swift" => ("swift", "Swift"),
        "c" => ("c", "C"),
        "md" | "markdown" => ("markdown", "Markdown"),
        "cpp" | "c++" => ("cpp", "C++"),
        "go" => ("go", "Go"),
        "json" => ("json", "JSON"),
        "html" => ("html", "HTML"),
        "css" => ("css", "CSS"),
        "yml" | "yaml" => ("yaml", "YAML"),
        "sql" => ("sql", "SQL"),
        "text" | "txt" | "plaintext" => ("text", "纯文本"),
        other => (other, other),
    };
    let lines = rows(src, syntax)?;
    let n = lines.len();
    let source_lines: Vec<_> = src.split('\n').collect();
    let mut marked = HashSet::new();
    if let Some(cap) = MARKS.captures(&options) {
        for part in cap[1].split(',') {
            let mut ends = part.split('-').map(|v| v.trim().parse::<usize>());
            if let Some(Ok(a)) = ends.next() {
                let b = ends.next().and_then(Result::ok).unwrap_or(a);
                marked.extend(a..=b.min(n).min(a.saturating_add(499)));
            }
        }
    }
    let cols = src
        .split('\n')
        .map(|s| {
            s.chars()
                .map(|c| {
                    if c == '\t' {
                        4
                    } else if c as u32 > 0x2e7f {
                        2
                    } else {
                        1
                    }
                })
                .sum::<usize>()
        })
        .max()?;
    let folds = n > 30 && !flag("nofold") && marked.iter().all(|&i| i <= 18);
    let mut class = "codeblock".to_string();
    if matches!(syntax, "tree" | "ascii") || src.contains("├─") || src.contains("└─") {
        class += " is-tree";
    }
    if n > 1 && !flag("nolines") {
        class += " has-lines";
    }
    if folds {
        class += " is-long";
    }
    let fold = if folds {
        format!(
            r#"<button class="code-fold" type="button" aria-expanded="false" hidden><span class="code-fold-label">展开全部代码</span><span class="code-fold-n">共 {n} 行</span><svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true"><path d="M6 9.5l6 6 6-6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg></button>"#
        )
    } else {
        String::new()
    };
    let label = format!(r#"<span class="code-lang">{}</span>"#, esc(label));
    let header = match title {
        Some(t) => format!(r#"<span class="code-title">{t}</span><span class="code-side">{label}"#),
        None => format!(r#"{label}<span class="code-side">"#),
    };
    let body = lines
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mark = if syntax == "diff" && source_lines[i].starts_with('+') {
                " is-add"
            } else if syntax == "diff" && source_lines[i].starts_with('-') {
                " is-del"
            } else if marked.contains(&(i + 1)) {
                " is-hl"
            } else {
                ""
            };
            format!(r#"<span class="line{mark}">{s}</span>"#)
        })
        .collect::<Vec<_>>()
        .join("\n");
    Some(format!(
        r#"<div class="{class}" data-lines="{n}" style="--rows:{n};--ln:{};--cols:{cols};--fold:18"><div class="code-head">{header}<button class="code-wrap" type="button" aria-pressed="false" hidden>换行</button><button class="code-copy" type="button" hidden>复制</button></span></div><pre><code class="hljs language-{}">{body}</code></pre>{fold}</div>"#,
        n.to_string().len(),
        esc(syntax)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fence_survives_markdown_cleaning() {
        let markdown = r#"```js title="file<&>.js" {2-3} nolines
/* first
second */
const a = obj.read("<b>");
```"#;
        let html = prose::static_html(prose::render(markdown, Options::empty()));
        assert!(
            html.contains(r#"class="code-title">file&lt;&amp;&gt;.js</span>"#),
            "{html}"
        );
        assert_eq!(html.matches("line is-hl").count(), 2);
        assert!(!html.contains("has-lines"));
        assert!(html.contains(r#"class="hljs-comment">second"#), "{html}");
        assert!(html.contains("hljs-string"));
        assert!(!html.contains("<b>"));
    }

    #[test]
    fn configuration_and_shader() {
        for (language, src) in [
            ("glsl", "vec2 pos = uv; // xy"),
            ("ini", "[Service]\nRestart=always"),
            ("nginx", "add_header X \"#tag\"; # comment"),
        ] {
            assert!(code(src, language).unwrap().contains("hljs-"));
        }
    }

    #[test]
    fn fold_respects_marks_and_flags() {
        let src = "value\n".repeat(31);
        let block = |info| code(&src, info).unwrap();
        assert!(block("text").contains("is-long"));
        assert!(!block("text nofold").contains("is-long"));
        assert!(block("text {18}").contains("is-long"));
        assert!(!block("text {19}").contains("is-long"));
        assert!(!code(&"a\n".repeat(30), "text").unwrap().contains("is-long"));
    }
}
