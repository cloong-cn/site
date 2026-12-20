// Shared by the editor preview and the static build. Leave the saved Markdown intact.
export function weeklyMarkdown(source) {
  let text = source.replace(/\r\n?/g, '\n');
  const wrapper = text.trim().match(/^```(?:markdown|md)[ \t]*\n([\s\S]*)\n```$/i);
  if (wrapper && !/^`{3}/m.test(wrapper[1])) text = wrapper[1];

  let fence;
  return text.split('\n').map(line => {
    const marker = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(line);
    if (fence) {
      if (marker && marker[1].startsWith(fence) && !marker[2].trim()) fence = null;
      return line;
    }
    if (marker) fence = marker[1];
    if (marker || /^(?: {4}|\t)/.test(line) || line.includes('`')) return line;

    // Gmail escapes angle brackets. Restore quote syntax only, never decode arbitrary HTML.
    return line.replace(/^&gt;(?=\s)/, '>')
      .replace(/(?:<|&lt;)grok:render\b[^<>&]{0,512}(?:>|&gt;)\s*(?:<|&lt;)argument\b[^<>&]{0,128}(?:>|&gt;)\s*(\d{1,6})\s*(?:<|&lt;)\/argument(?:>|&gt;)\s*(?:<|&lt;)\/grok:render(?:>|&gt;)/gi,
        (tag, id) => /\btype=["']render_inline_citation["']/i.test(tag) ? '〔' + id + '〕' : tag);
  }).join('\n');
}
