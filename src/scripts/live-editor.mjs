// The document stays Markdown. Only the visible ranges get decorations, never HTML from a post.
import { EditorState, StateEffect, StateField } from '@codemirror/state';
import { EditorView, Decoration, ViewPlugin, WidgetType, keymap, placeholder } from '@codemirror/view';
import { defaultKeymap, history, historyKeymap } from '@codemirror/commands';
import { Language, defineLanguageFacet, languageDataProp, syntaxTree } from '@codemirror/language';
import { parser, GFM } from '@lezer/markdown';

const refreshEffect = StateEffect.define();
const data = defineLanguageFacet();
const highlight = { resolve: 'Highlight', mark: 'HighlightMark' };

const CALLOUTS = { NOTE: '说明', TIP: '提示', IMPORTANT: '重要', WARNING: '注意', CAUTION: '警告' };
const CALLOUT_ALIAS = {
  INFO: 'NOTE', ABSTRACT: 'NOTE', SUMMARY: 'NOTE', TODO: 'NOTE', QUOTE: 'NOTE', EXAMPLE: 'NOTE',
  HINT: 'TIP', SUCCESS: 'TIP', CHECK: 'TIP', DONE: 'TIP',
  QUESTION: 'IMPORTANT', HELP: 'IMPORTANT', FAQ: 'IMPORTANT',
  ATTENTION: 'WARNING',
  FAILURE: 'CAUTION', FAIL: 'CAUTION', MISSING: 'CAUTION', DANGER: 'CAUTION', ERROR: 'CAUTION', BUG: 'CAUTION',
};
const CALLOUT_PATHS = {
  NOTE: ['M12 11v5', 'M12 7.6v.4'],
  TIP: ['M9 18h6', 'M10 21h4', 'M12 3a6 6 0 0 0-3.6 10.8c.6.5 1 1.2 1 2V16h5.2v-.2c0-.8.4-1.5 1-2A6 6 0 0 0 12 3z'],
  IMPORTANT: ['M4 5.5A1.5 1.5 0 0 1 5.5 4h13A1.5 1.5 0 0 1 20 5.5v10a1.5 1.5 0 0 1-1.5 1.5H10l-4.5 3.5V17h0A1.5 1.5 0 0 1 4 15.5z', 'M12 8v3.5', 'M12 14v.3'],
  WARNING: ['M10.3 4.2 2.8 17.5A2 2 0 0 0 4.5 20.5h15a2 2 0 0 0 1.7-3L13.7 4.2a2 2 0 0 0-3.4 0z', 'M12 9.5v4', 'M12 16.8v.2'],
  CAUTION: ['M8.3 3h7.4L21 8.3v7.4L15.7 21H8.3L3 15.7V8.3z', 'M12 8v5', 'M12 16v.2'],
};
const LANG_NAMES = {
  java: 'Java', kotlin: 'Kotlin', kt: 'Kotlin', groovy: 'Groovy', gradle: 'Gradle', scala: 'Scala',
  js: 'JavaScript', javascript: 'JavaScript', mjs: 'JavaScript', jsx: 'JSX', ts: 'TypeScript', typescript: 'TypeScript', tsx: 'TSX',
  vue: 'Vue', html: 'HTML', xml: 'XML', css: 'CSS', scss: 'SCSS', less: 'Less', json: 'JSON', yaml: 'YAML', yml: 'YAML',
  toml: 'TOML', ini: 'INI', properties: 'Properties', sql: 'SQL', bash: 'Shell', sh: 'Shell', shell: 'Shell', zsh: 'Shell',
  console: '终端', powershell: 'PowerShell', ps1: 'PowerShell', python: 'Python', py: 'Python', go: 'Go', rust: 'Rust', rs: 'Rust',
  c: 'C', cpp: 'C++', 'c++': 'C++', cs: 'C#', csharp: 'C#', php: 'PHP', ruby: 'Ruby', swift: 'Swift', dart: 'Dart',
  dockerfile: 'Dockerfile', docker: 'Dockerfile', nginx: 'Nginx', makefile: 'Makefile', md: 'Markdown', markdown: 'Markdown',
  diff: 'Diff', http: 'HTTP', graphql: 'GraphQL', lua: 'Lua', glsl: 'GLSL', text: '纯文本', txt: '纯文本', plaintext: '纯文本',
};
const MATH_LANG = /^(math|latex|katex)$/i;

const markdown = new Language(data, parser.configure([GFM, {
  props: [languageDataProp.add({ Document: data })],
  defineNodes: ['Highlight', 'HighlightMark', 'Wikilink', 'FootnoteRef', 'MathInline'],
  parseInline: [{
    name: 'Highlight',
    parse(cx, next, pos) {
      if (next !== 61 || cx.char(pos + 1) !== 61) return -1;
      return cx.addDelimiter(highlight, pos, pos + 2, true, true);
    },
  }, {
    name: 'MathInline',
    before: 'Emphasis',
    parse(cx, next, pos) {
      if (next !== 36) return -1;
      const tail = cx.text.slice(pos - cx.offset);
      const m = /^\$(?![\s$])((?:\\.|[^\\$\n])+?)(?<!\s)\$(?!\d)/.exec(tail);
      if (!m) return -1;
      return cx.addElement(cx.elt('MathInline', pos, pos + m[0].length));
    },
  }, {
    name: 'Wikilink',
    before: 'Link',
    parse(cx, next, pos) {
      if (next !== 91 || cx.char(pos + 1) !== 91) return -1;
      const tail = cx.text.slice(pos - cx.offset);
      const m = /^\[\[([^\[\]\n|#]*?)(?:#([^\[\]\n|]+?))?(?:\|([^\[\]\n]+?))?\]\]/.exec(tail);
      if (!m || (!m[1].trim() && !m[2])) return -1;
      return cx.addElement(cx.elt('Wikilink', pos, pos + m[0].length));
    },
  }, {
    name: 'FootnoteRef',
    before: 'Link',
    parse(cx, next, pos) {
      if (next !== 91 || cx.char(pos + 1) !== 94) return -1;
      const tail = cx.text.slice(pos - cx.offset);
      const m = /^\[\^([^\]\s\n]+)\](?!:)/.exec(tail);
      if (!m) return -1;
      return cx.addElement(cx.elt('FootnoteRef', pos, pos + m[0].length));
    },
  }],
}]));

function svgIcon(paths, circle) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  if (circle) {
    const c = document.createElementNS(ns, 'circle');
    c.setAttribute('cx', '12'); c.setAttribute('cy', '12'); c.setAttribute('r', '9');
    svg.appendChild(c);
  }
  for (const d of paths) {
    const p = document.createElementNS(ns, 'path');
    p.setAttribute('d', d);
    svg.appendChild(p);
  }
  return svg;
}

function parseFenceInfo(lineText) {
  const m = /^\s*(?:`{3,}|~{3,})\s*(.*)$/.exec(lineText);
  const raw = m ? m[1].trim() : '';
  const langMatch = /^([^\s{"]+)/.exec(raw);
  const lang = langMatch ? langMatch[1].toLowerCase() : '';
  const titleMatch = /title="([^"]+)"/.exec(raw);
  const title = titleMatch ? titleMatch[1] : '';
  const hl = new Set();
  const hlMatch = /\{([0-9,\s-]+)\}/.exec(raw);
  if (hlMatch) {
    for (const part of hlMatch[1].split(',')) {
      const r = /^(\d+)\s*(?:-\s*(\d+))?$/.exec(part.trim());
      if (!r) continue;
      const a = Number(r[1]), b = r[2] ? Number(r[2]) : a;
      for (let i = a; i <= Math.min(b, a + 200); i++) hl.add(i);
    }
  }
  return { lang, label: LANG_NAMES[lang] || (lang ? lang.toUpperCase() : '代码'), title, hl };
}

function calloutType(lineText) {
  const m = /^(\s*>\s*)\[!([A-Za-z]+)\]([+-]?)(.*)$/.exec(lineText);
  if (!m) return null;
  const raw = m[2].toUpperCase();
  const type = CALLOUT_ALIAS[raw] || raw;
  if (!CALLOUTS[type]) return null;
  const prefixLen = m[1].length + 3 + m[2].length + m[3].length;
  const rest = m[4];
  const hasCustomTitle = rest.trim().length > 0;
  const trimSpace = hasCustomTitle && rest[0] === ' ' ? 1 : 0;
  return { type, fold: m[3], prefixLen: prefixLen + trimSpace, label: hasCustomTitle ? '' : CALLOUTS[type], hasCustomTitle };
}

function cursorIn(state, from, to) {
  const s = state.selection.main;
  return s.from <= to && s.to >= from;
}

function focusAt(view, pos) {
  view.dispatch({ selection: { anchor: pos } });
  view.focus();
}

/* ---------------------------------------------------------------- widgets */

class CalloutBadge extends WidgetType {
  constructor(type, label, fold, pos) { super(); this.type = type; this.label = label; this.fold = fold; this.pos = pos; }
  eq(other) { return this.type === other.type && this.label === other.label && this.fold === other.fold && this.pos === other.pos; }
  toDOM(view) {
    const span = document.createElement('span');
    span.className = 'md-callout-badge';
    span.title = '点击编辑提示框类型或标题';
    span.appendChild(svgIcon(CALLOUT_PATHS[this.type] || CALLOUT_PATHS.NOTE, this.type === 'NOTE'));
    if (this.label) span.appendChild(document.createTextNode(this.label));
    if (this.fold) {
      const tag = document.createElement('span');
      tag.className = 'md-callout-fold';
      tag.textContent = this.fold === '-' ? '默认折叠' : '可折叠';
      span.appendChild(tag);
    }
    span.addEventListener('mousedown', (e) => { e.preventDefault(); focusAt(view, this.pos); });
    return span;
  }
}

class CodeHeader extends WidgetType {
  constructor(label, title, pos) { super(); this.label = label; this.title = title; this.pos = pos; }
  eq(other) { return this.label === other.label && this.title === other.title && this.pos === other.pos; }
  toDOM(view) {
    const bar = document.createElement('span');
    bar.className = 'md-fence-head';
    bar.title = '点击编辑代码块语言或标题';
    if (this.title) {
      const t = document.createElement('span');
      t.className = 'md-fence-title';
      t.textContent = this.title;
      bar.appendChild(t);
    }
    const lang = document.createElement('span');
    lang.className = 'md-fence-lang';
    lang.textContent = this.label;
    bar.appendChild(lang);
    bar.addEventListener('mousedown', (e) => { e.preventDefault(); focusAt(view, this.pos); });
    return bar;
  }
}

class Task extends WidgetType {
  constructor(checked) { super(); this.checked = checked; }
  eq(other) { return this.checked === other.checked; }
  toDOM(view) {
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.className = 'md-task';
    box.checked = this.checked;
    box.setAttribute('aria-label', '切换任务完成状态');
    box.addEventListener('change', () => {
      const from = view.posAtDOM(box) + 1;
      view.dispatch({ changes: { from, to: from + 1, insert: box.checked ? 'x' : ' ' } });
    });
    return box;
  }
}

class Picture extends WidgetType {
  constructor(url, alt, caption, isSvg, pos) { super(); this.url = url; this.alt = alt; this.caption = caption; this.isSvg = isSvg; this.pos = pos; }
  eq(other) { return this.url === other.url && this.alt === other.alt && this.caption === other.caption && this.isSvg === other.isSvg && this.pos === other.pos; }
  toDOM(view) {
    const wrap = document.createElement('span');
    wrap.className = 'md-figure';
    const img = document.createElement('img');
    img.className = 'md-image' + (this.isSvg ? ' md-image-svg' : '');
    img.src = this.url;
    img.alt = this.alt || '文章图片';
    img.title = '点击编辑图片说明和地址';
    img.decoding = 'async';
    img.onload = () => view.requestMeasure();
    img.onerror = () => { img.classList.add('md-error'); view.requestMeasure(); };
    wrap.appendChild(img);
    if (this.caption) {
      const cap = document.createElement('span');
      cap.className = 'md-figcaption';
      cap.textContent = this.caption;
      wrap.appendChild(cap);
    }
    wrap.addEventListener('mousedown', (e) => { e.preventDefault(); focusAt(view, this.pos); });
    return wrap;
  }
}

class MediaCard extends WidgetType {
  constructor(kind, title, sub, pos) { super(); this.kind = kind; this.title = title; this.sub = sub; this.pos = pos; }
  eq(other) { return this.kind === other.kind && this.title === other.title && this.sub === other.sub && this.pos === other.pos; }
  toDOM(view) {
    const card = document.createElement('span');
    card.className = 'md-card';
    card.title = '点击编辑原始标记';
    const icon = document.createElement('span');
    icon.className = 'md-card-icon';
    icon.appendChild(svgIcon(this.kind === 'video'
      ? ['M5 5.5A2.5 2.5 0 0 1 7.5 3h9A2.5 2.5 0 0 1 19 5.5v13a2.5 2.5 0 0 1-2.5 2.5h-9A2.5 2.5 0 0 1 5 18.5z', 'M10 9l5 3-5 3z']
      : ['M4 6.5A2.5 2.5 0 0 1 6.5 4h11A2.5 2.5 0 0 1 20 6.5v11a2.5 2.5 0 0 1-2.5 2.5h-11A2.5 2.5 0 0 1 4 17.5z', 'M4 16l4.5-4.5a2 2 0 0 1 2.8 0L17 17', 'M15.5 8.5h.01']));
    const body = document.createElement('span');
    body.className = 'md-card-body';
    const main = document.createElement('span');
    main.className = 'md-card-title';
    main.textContent = this.title;
    const sub = document.createElement('span');
    sub.className = 'md-card-sub';
    sub.textContent = this.sub;
    body.append(main, sub);
    card.append(icon, body);
    card.addEventListener('mousedown', (e) => { e.preventDefault(); focusAt(view, this.pos); });
    return card;
  }
}

class RuleWidget extends WidgetType {
  constructor(pos) { super(); this.pos = pos; }
  eq(other) { return this.pos === other.pos; }
  toDOM(view) {
    const hr = document.createElement('span');
    hr.className = 'md-hr';
    hr.title = '点击编辑分割线';
    hr.addEventListener('mousedown', (e) => { e.preventDefault(); focusAt(view, this.pos); });
    return hr;
  }
}

class SummaryBadge extends WidgetType {
  constructor(pos) { super(); this.pos = pos; }
  eq(other) { return this.pos === other.pos; }
  toDOM(view) {
    const arrow = document.createElement('span');
    arrow.className = 'md-summary-arrow';
    arrow.textContent = '▸';
    arrow.addEventListener('mousedown', (e) => { e.preventDefault(); focusAt(view, this.pos); });
    return arrow;
  }
}

function appendMath(container, src, display, renderMath) {
  const res = renderMath ? renderMath(src, display) : null;
  if (res && res.html) {
    const parsed = new DOMParser().parseFromString(res.html, 'text/html');
    for (const node of Array.from(parsed.body.childNodes)) {
      container.appendChild(document.importNode(node, true));
    }
  } else if (res && res.error) {
    container.classList.add('md-math-err');
    container.title = res.error;
    container.textContent = src;
  } else {
    container.classList.add('md-math-raw');
    container.textContent = src;
  }
}

class MathInlineWidget extends WidgetType {
  constructor(src, renderMath, pos) { super(); this.src = src; this.renderMath = renderMath; this.pos = pos; this.ready = Boolean(window.katex); }
  eq(other) { return this.src === other.src && this.pos === other.pos && this.ready === other.ready; }
  toDOM(view) {
    const span = document.createElement('span');
    span.className = 'md-math-inline';
    span.title = '点击编辑公式';
    appendMath(span, this.src, false, this.renderMath);
    span.addEventListener('mousedown', (e) => { e.preventDefault(); focusAt(view, this.pos + 1); });
    return span;
  }
}

class MathBlockWidget extends WidgetType {
  constructor(src, renderMath, pos) { super(); this.src = src; this.renderMath = renderMath; this.pos = pos; this.ready = Boolean(window.katex); }
  eq(other) { return this.src === other.src && this.pos === other.pos && this.ready === other.ready; }
  toDOM(view) {
    const box = document.createElement('div');
    box.className = 'md-math-block';
    box.title = '点击编辑公式';
    appendMath(box, this.src, true, this.renderMath);
    box.addEventListener('mousedown', (e) => { e.preventDefault(); focusAt(view, this.pos); });
    return box;
  }
}

/* safely render common inline Markdown inside a table cell using DOM nodes (never raw user HTML) */
function renderCellText(parent, text, renderMath) {
  const re = /(`[^`\n]+`|\*\*[^*\n]+\*\*|\*[^*\n]+\*|~~[^~\n]+~~|==[^=\n]+==|\$(?![\s$])(?:\\.|[^\\$\n])+?(?<!\s)\$(?!\d)|\[\[[^\[\]\n]+\]\]|\[[^\]\n]+\]\([^)\n]+\)|<kbd>[^<\n]+<\/kbd>)/g;
  let last = 0, m;
  while ((m = re.exec(text))) {
    if (m.index > last) parent.appendChild(document.createTextNode(text.slice(last, m.index)));
    const tok = m[0];
    if (tok.startsWith('`')) {
      const c = document.createElement('code');
      c.className = 'md-code';
      c.textContent = tok.slice(1, -1);
      parent.appendChild(c);
    } else if (tok.startsWith('**')) {
      const b = document.createElement('strong');
      b.textContent = tok.slice(2, -2);
      parent.appendChild(b);
    } else if (tok.startsWith('*')) {
      const em = document.createElement('em');
      em.textContent = tok.slice(1, -1);
      parent.appendChild(em);
    } else if (tok.startsWith('~~')) {
      const s = document.createElement('del');
      s.textContent = tok.slice(2, -2);
      parent.appendChild(s);
    } else if (tok.startsWith('==')) {
      const mk = document.createElement('mark');
      mk.className = 'md-highlight';
      mk.textContent = tok.slice(2, -2);
      parent.appendChild(mk);
    } else if (tok.startsWith('$')) {
      const sp = document.createElement('span');
      sp.className = 'md-math-inline';
      appendMath(sp, tok.slice(1, -1), false, renderMath);
      parent.appendChild(sp);
    } else if (tok.startsWith('[[')) {
      const inner = tok.slice(2, -2);
      const pipe = inner.indexOf('|');
      const sp = document.createElement('span');
      sp.className = 'md-wikilink';
      sp.textContent = pipe >= 0 ? inner.slice(pipe + 1) : inner;
      parent.appendChild(sp);
    } else if (tok.startsWith('[')) {
      const close = tok.indexOf('](');
      const sp = document.createElement('span');
      sp.className = 'md-link';
      sp.textContent = tok.slice(1, close);
      parent.appendChild(sp);
    } else if (tok.startsWith('<kbd>')) {
      const k = document.createElement('span');
      k.className = 'md-kbd';
      k.textContent = tok.slice(5, -6);
      parent.appendChild(k);
    }
    last = re.lastIndex;
  }
  if (last < text.length) parent.appendChild(document.createTextNode(text.slice(last)));
}

function splitTableRow(line, baseOffset = 0) {
  let start = 0, end = line.length;
  while (start < end && (line[start] === ' ' || line[start] === '\t')) start++;
  while (end > start && (line[end - 1] === ' ' || line[end - 1] === '\t')) end--;
  if (line[start] === '|') start++;
  if (end > start && line[end - 1] === '|' && line[end - 2] !== '\\') end--;
  const cells = [];
  let cur = '', segStart = start;
  const push = (segEnd) => {
    let off = segStart;
    while (off < segEnd && (line[off] === ' ' || line[off] === '\t')) off++;
    cells.push({ text: cur.trim(), offset: baseOffset + off });
  };
  for (let i = start; i < end; i++) {
    if (line[i] === '\\' && line[i + 1] === '|') { cur += '|'; i++; }
    else if (line[i] === '|') { push(i); cur = ''; segStart = i + 1; }
    else cur += line[i];
  }
  push(end);
  return cells;
}

class TableWidget extends WidgetType {
  constructor(raw, renderMath, pos) { super(); this.raw = raw; this.renderMath = renderMath; this.pos = pos; this.ready = Boolean(window.katex); }
  eq(other) { return this.raw === other.raw && this.pos === other.pos && this.ready === other.ready; }
  toDOM(view) {
    const wrap = document.createElement('div');
    wrap.className = 'md-table-wrap';
    wrap.title = '点击任意单元格编辑表格';
    const rawLines = this.raw.split('\n');
    const rows = [];
    let off = this.pos;
    for (const line of rawLines) {
      if (line.trim()) rows.push({ line, offset: off });
      off += line.length + 1;
    }
    const table = document.createElement('table');
    table.className = 'md-table';
    let firstCellPos = this.pos;
    if (rows.length >= 2) {
      const aligns = splitTableRow(rows[1].line, rows[1].offset).map(({ text: c }) => {
        const l = c.startsWith(':'), r = c.endsWith(':');
        return l && r ? 'center' : r ? 'right' : '';
      });
      const thead = document.createElement('thead');
      const hr = document.createElement('tr');
      const headCells = splitTableRow(rows[0].line, rows[0].offset);
      if (headCells[0]) firstCellPos = headCells[0].offset;
      headCells.forEach((cell, i) => {
        const th = document.createElement('th');
        if (aligns[i]) th.className = 'md-align-' + aligns[i];
        renderCellText(th, cell.text, this.renderMath);
        th.addEventListener('mousedown', (e) => { e.preventDefault(); e.stopPropagation(); focusAt(view, cell.offset); });
        hr.appendChild(th);
      });
      thead.appendChild(hr);
      table.appendChild(thead);
      if (rows.length > 2) {
        const tbody = document.createElement('tbody');
        for (let r = 2; r < rows.length; r++) {
          const tr = document.createElement('tr');
          splitTableRow(rows[r].line, rows[r].offset).forEach((cell, i) => {
            const td = document.createElement('td');
            if (aligns[i]) td.className = 'md-align-' + aligns[i];
            renderCellText(td, cell.text, this.renderMath);
            td.addEventListener('mousedown', (e) => { e.preventDefault(); e.stopPropagation(); focusAt(view, cell.offset); });
            tr.appendChild(td);
          });
          tbody.appendChild(tr);
        }
        table.appendChild(tbody);
      }
    }
    wrap.appendChild(table);
    wrap.addEventListener('mousedown', (e) => { e.preventDefault(); focusAt(view, firstCellPos); });
    return wrap;
  }
}

/* ---------------------------------------------------------------- block decorations (StateField) */

function buildBlockDecorations(state, renderMath) {
  const doc = state.doc;
  if (doc.length > 60000) return Decoration.none;
  const tree = syntaxTree(state);
  const ranges = [];
  const skipRanges = [];

  tree.iterate({
    enter(ref) {
      const { from, to, name } = ref;
      if (name === 'FencedCode') {
        skipRanges.push([from, to]);
        const firstLine = doc.lineAt(from);
        const info = parseFenceInfo(firstLine.text);
        if (MATH_LANG.test(info.lang)) {
          const lastLine = doc.lineAt(Math.max(from, to - 1));
          const closed = lastLine.number > firstLine.number && /^\s*(?:`{3,}|~{3,})\s*$/.test(lastLine.text);
          if (closed && !cursorIn(state, from, to)) {
            const body = doc.sliceString(firstLine.to + 1, lastLine.from).trim();
            if (body) {
              ranges.push(Decoration.replace({
                widget: new MathBlockWidget(body, renderMath, firstLine.to + 1),
                block: true,
              }).range(from, to));
            }
          }
        }
        return false;
      }
      if (name === 'Table') {
        skipRanges.push([from, to]);
        if (!cursorIn(state, from, to)) {
          ranges.push(Decoration.replace({
            widget: new TableWidget(doc.sliceString(from, to), renderMath, from),
            block: true,
          }).range(from, to));
        }
        return false;
      }
    },
  });

  // Scan $$ ... $$ block math outside fenced code and tables
  const full = doc.toString();
  const blockMathRe = /^\$\$[ \t]*\n([\s\S]+?)\n\$\$[ \t]*$|^\$\$[ \t]*([^\n$]+?)[ \t]*\$\$[ \t]*$/gm;
  let m;
  while ((m = blockMathRe.exec(full))) {
    const from = m.index, to = from + m[0].length;
    if (skipRanges.some(([a, b]) => from >= a && from < b)) continue;
    if (!cursorIn(state, from, to)) {
      const expr = (m[1] || m[2] || '').trim();
      if (expr) {
        ranges.push(Decoration.replace({
          widget: new MathBlockWidget(expr, renderMath, from),
          block: true,
        }).range(from, to));
      }
    }
  }
  return Decoration.set(ranges, true);
}

function blockFormatting(renderMath) {
  return StateField.define({
    create(state) { return buildBlockDecorations(state, renderMath); },
    update(deco, tr) {
      if (tr.docChanged || tr.selection || tr.effects.some(e => e.is(refreshEffect)) ||
          syntaxTree(tr.startState) !== syntaxTree(tr.state)) {
        return buildBlockDecorations(tr.state, renderMath);
      }
      return deco;
    },
    provide: f => EditorView.decorations.from(f),
  });
}

/* ---------------------------------------------------------------- inline & line decorations (ViewPlugin) */

const format = {
  StrongEmphasis: 'strong', Emphasis: 'italic', Strikethrough: 'strike',
  InlineCode: 'code', Highlight: 'highlight', Autolink: 'link',
  ListMark: 'list', TaskMarker: 'task', CodeInfo: 'info', TableHeader: 'strong',
  TableDelimiter: 'muted',
};

function decorate(view, api, renderMath, highlightCode) {
  const { state } = view, { doc } = state;
  const tree = syntaxTree(state);
  const head = state.selection.main.head;
  const active = view.hasFocus ? doc.lineAt(head) : null;
  const ranges = [];
  const calloutLines = new Set();
  const skipLineNums = new Set();

  function mark(from, to, style) {
    if (to > from) ranges.push(Decoration.mark({ class: 'md-' + style }).range(from, to));
  }
  function syntax(from, to, reveal) {
    if (reveal) mark(from, to, 'muted');
    else if (to > from) ranges.push(Decoration.replace({}).range(from, to));
  }
  function line(at, name) {
    ranges.push(Decoration.line({ class: 'md-' + name }).range(doc.lineAt(at).from));
  }

  for (const visible of view.visibleRanges) {
    tree.iterate({ ...visible, enter(ref) {
      const { from, to, name } = ref;
      if (from >= to || to < visible.from || from > visible.to) return;
      const editing = active && active.from <= to && active.to >= from;

      if (name === 'Blockquote') {
        const firstLine = doc.lineAt(from);
        const info = calloutType(firstLine.text);
        if (info) {
          const lastLine = doc.lineAt(Math.max(from, to - 1));
          const startNum = Math.max(firstLine.number, doc.lineAt(Math.max(from, visible.from)).number);
          const endNum = Math.min(lastLine.number, doc.lineAt(Math.min(to, visible.to)).number);
          const cls = 'callout md-callout-' + info.type.toLowerCase();
          for (let n = startNum; n <= endNum; n++) {
            const l = doc.line(n);
            calloutLines.add(l.number);
            const pos = (n === firstLine.number ? ' md-callout-first' : '') + (n === lastLine.number ? ' md-callout-last' : '');
            line(l.from, cls + pos);
          }
          if (firstLine.from <= visible.to && firstLine.to >= visible.from) {
            const editingHead = active && active.number === firstLine.number;
            const headEnd = firstLine.from + info.prefixLen;
            if (editingHead) mark(firstLine.from, headEnd, 'muted');
            else ranges.push(Decoration.replace({ widget: new CalloutBadge(info.type, info.label, info.fold, firstLine.from) }).range(firstLine.from, headEnd));
            if (info.hasCustomTitle) mark(headEnd, firstLine.to, 'callout-title');
          }
        }
      } else if (name === 'FencedCode') {
        const firstLine = doc.lineAt(from);
        const lastLine = doc.lineAt(Math.max(from, to - 1));
        const info = parseFenceInfo(firstLine.text);
        const closed = lastLine.number > firstLine.number && /^\s*(?:`{3,}|~{3,})\s*$/.test(lastLine.text);
        if (MATH_LANG.test(info.lang) && closed && !cursorIn(state, from, to)) return false;
        const bodyLastNum = closed ? lastLine.number - 1 : lastLine.number;
        const codeStart = firstLine.number < bodyLastNum ? firstLine.to + 1 : -1;
        const codeEnd = codeStart >= 0 ? doc.line(bodyLastNum).to : -1;
        const hl = codeStart >= 0 && codeEnd > codeStart && highlightCode && info.lang
          ? highlightCode(doc.sliceString(codeStart, codeEnd), info.lang) : null;
        const langCls = hl ? ' language-' + hl.lang : '';
        const startNum = Math.max(firstLine.number, doc.lineAt(Math.max(from, visible.from)).number);
        const endNum = Math.min(lastLine.number, doc.lineAt(Math.min(to, visible.to)).number);
        for (let n = startNum; n <= endNum; n++) {
          const l = doc.line(n);
          skipLineNums.add(n);
          const isFirst = n === firstLine.number;
          const isLast = n === lastLine.number;
          const editingLine = active && active.number === n;
          if (isFirst) {
            line(l.from, 'fence md-fence-first' + (isLast ? ' md-fence-last' : ''));
            if (editingLine) mark(l.from, l.to, 'muted');
            else ranges.push(Decoration.replace({ widget: new CodeHeader(info.label, info.title, l.from) }).range(l.from, l.to));
          } else if (isLast && closed) {
            line(l.from, 'fence md-fence-last' + (editingLine ? '' : ' md-fence-close'));
            if (editingLine) mark(l.from, l.to, 'muted');
            else ranges.push(Decoration.replace({}).range(l.from, l.to));
          } else {
            let cls = 'fence' + langCls + (isLast ? ' md-fence-last' : '');
            const codeLineNo = n - firstLine.number;
            if (info.hl.has(codeLineNo)) cls += ' md-fence-hl';
            if (info.lang === 'diff') {
              if (l.text.startsWith('+')) cls += ' md-diff-add';
              else if (l.text.startsWith('-')) cls += ' md-diff-del';
            }
            line(l.from, cls);
          }
        }
        if (hl && hl.spans.length) {
          const visStart = Math.max(codeStart, visible.from);
          const visEnd = Math.min(codeEnd, visible.to);
          for (const [s, e, cls] of hl.spans) {
            const a = Math.max(visStart, codeStart + s);
            const b = Math.min(visEnd, codeStart + e);
            if (b > a) ranges.push(Decoration.mark({ class: cls }).range(a, b));
          }
        }
        return false;
      } else if (name === 'CodeBlock') {
        const end = Math.min(visible.to, to);
        for (let n = doc.lineAt(Math.max(from, visible.from)).number; n <= doc.lines; n++) {
          const l = doc.line(n);
          if (l.from > end) break;
          skipLineNums.add(n);
          line(l.from, 'fence');
        }
        return false;
      } else if (name === 'Table') {
        if (!cursorIn(state, from, to)) return false;
        const startNum = doc.lineAt(Math.max(from, visible.from)).number;
        const endNum = doc.lineAt(Math.min(to, visible.to)).number;
        for (let n = startNum; n <= endNum; n++) line(doc.line(n).from, 'table-src');
      } else if (name === 'HorizontalRule') {
        const l = doc.lineAt(from);
        if (!editing) ranges.push(Decoration.replace({ widget: new RuleWidget(l.from) }).range(l.from, l.to));
        else mark(from, to, 'muted');
        return false;
      } else if (/^ATXHeading/.test(name)) {
        line(from, 'h' + name.slice(-1));
      } else if (name === 'HeaderMark' || name === 'QuoteMark') {
        const l = doc.lineAt(from);
        if (name === 'QuoteMark') {
          if (calloutLines.has(l.number)) {
            const bq = ref.node.parent;
            if (bq && doc.lineAt(bq.from).number === l.number) return;
          } else {
            line(from, 'quote');
          }
        }
        syntax(from, to + (doc.sliceString(to, to + 1) === ' ' ? 1 : 0), editing);
      } else if (name === 'TaskMarker') {
        const done = doc.sliceString(from + 1, to - 1).toLowerCase() === 'x';
        if (done) line(from, 'task-done');
        if (!editing) {
          ranges.push(Decoration.replace({ widget: new Task(done) }).range(from, to));
        } else {
          mark(from, to, 'task');
        }
      } else if (name === 'ListMark' && !editing && to - from === 1) {
        mark(from, to, 'bullet');
      } else if (name === 'MathInline') {
        if (editing) {
          mark(from, to, 'math-edit');
        } else {
          const expr = doc.sliceString(from + 1, to - 1);
          ranges.push(Decoration.replace({ widget: new MathInlineWidget(expr, renderMath, from) }).range(from, to));
        }
        return false;
      } else if (name === 'Wikilink') {
        const raw = doc.sliceString(from, to);
        const pipe = raw.indexOf('|');
        if (pipe > 0) {
          syntax(from, from + pipe + 1, editing);
          mark(from + pipe + 1, to - 2, 'wikilink');
          syntax(to - 2, to, editing);
        } else {
          syntax(from, from + 2, editing);
          mark(from + 2, to - 2, 'wikilink');
          syntax(to - 2, to, editing);
        }
        return false;
      } else if (name === 'FootnoteRef') {
        if (editing) {
          mark(from, to, 'muted');
        } else {
          syntax(from, from + 2, false);
          mark(from + 2, to - 1, 'fn');
          syntax(to - 1, to, false);
        }
        return false;
      } else if (name === 'Image') {
        const url = ref.node.getChild('URL');
        const src = url && doc.sliceString(url.from, url.to);
        if (src && doc.lineAt(from).to >= to) {
          const alt = doc.sliceString(from + 2, url.from - 2);
          const titleNode = ref.node.getChild('LinkTitle');
          const caption = titleNode ? doc.sliceString(titleNode.from + 1, titleNode.to - 1) : '';
          if (/^\/(media|images)\//.test(src)) {
            const widget = new Picture(api + 'files' + src, alt, caption, /\.svg(?:$|[?#])/i.test(src), from);
            if (editing) {
              mark(from, to, 'muted');
              ranges.push(Decoration.widget({ widget, side: 1 }).range(to));
            } else ranges.push(Decoration.replace({ widget }).range(from, to));
            return false;
          }
          if (/^\/videos\/.+\.(mp4|m4v|webm|mov)$/i.test(src)) {
            const widget = new MediaCard('video', alt || src.split('/').pop(), caption || ('视频 · ' + src + '（发布后展示播放器）'), from);
            if (editing) mark(from, to, 'muted');
            else ranges.push(Decoration.replace({ widget }).range(from, to));
            return false;
          }
        }
        mark(from, to, 'muted');
        return false;
      } else if (name === 'Link' && doc.lineAt(from).to >= to) {
        const url = ref.node.getChild('URL');
        if (!url) return false;
        const close = ref.node.getChildren('LinkMark')[1];
        if (close) {
          const href = doc.sliceString(url.from, url.to);
          const ext = /^https?:\/\//i.test(href);
          syntax(from, from + 1, editing);
          mark(from + 1, close.from, ext ? 'link md-link-ext' : 'link');
          syntax(close.from, to, editing);
          return false;
        }
      } else if (/^(Emphasis|Strikethrough|Highlight|Code)Mark$/.test(name)) {
        syntax(from, to, editing);
      } else if (format[name]) {
        mark(from, to, format[name]);
      }
    } });

    // Line-level pass for blog-specific extensions outside fenced code:
    // ::gallery[...], [^id]: footnote definitions, <details>/<summary>, inline <kbd>/<u>/<sup>/<sub>
    const startLine = doc.lineAt(visible.from).number;
    const endLine = doc.lineAt(visible.to).number;
    for (let n = startLine; n <= endLine; n++) {
      if (skipLineNums.has(n)) continue;
      const l = doc.line(n);
      const editingLine = active && active.number === n;
      const t = l.text;

      // ::gallery[name]{show=4}
      const gal = /^::gallery\[([^\]\s]+)\](?:\{show=(\d+)\})?\s*$/.exec(t);
      if (gal) {
        if (editingLine) mark(l.from, l.to, 'muted');
        else ranges.push(Decoration.replace({
          widget: new MediaCard('gallery', '图集：' + gal[1], '展示 ' + (gal[2] || 4) + ' 张预览（发布后生效）', l.from),
        }).range(l.from, l.to));
        continue;
      }

      // [^id]: footnote definition
      const fnDef = /^(\[\^[^\]\s]+\]:)(\s*)/.exec(t);
      if (fnDef) {
        line(l.from, 'fn-def');
        mark(l.from, l.from + fnDef[1].length, 'fn-def-mark');
        continue;
      }

      // <details> / </details> / <summary>...</summary>
      if (/^\s*<\/?details>\s*$/i.test(t)) {
        line(l.from, 'details-tag');
        if (!editingLine) mark(l.from, l.to, 'muted');
        continue;
      }
      const sum = /^(\s*<summary>)(.*?)(<\/summary>\s*)$/i.exec(t);
      if (sum) {
        line(l.from, 'summary');
        const openEnd = l.from + sum[1].length;
        const closeStart = l.to - sum[3].length;
        if (editingLine) {
          mark(l.from, openEnd, 'muted');
          mark(closeStart, l.to, 'muted');
        } else {
          ranges.push(Decoration.replace({ widget: new SummaryBadge(l.from) }).range(l.from, openEnd));
          ranges.push(Decoration.replace({}).range(closeStart, l.to));
        }
        continue;
      }

      // Inline safe HTML tags: <kbd>, <u>, <sup>, <sub> (only outside inline code backticks)
      if (t.includes('<')) {
        const tagRe = /<(kbd|u|sup|sub)>([^<\n]+)<\/\1>/gi;
        let m;
        while ((m = tagRe.exec(t))) {
          const a = l.from + m.index;
          // skip if inside inline code
          if (t.slice(0, m.index).split('`').length % 2 === 0) continue;
          const openLen = m[1].length + 2;
          const closeLen = m[1].length + 3;
          const b = a + m[0].length;
          syntax(a, a + openLen, editingLine);
          mark(a + openLen, b - closeLen, m[1].toLowerCase());
          syntax(b - closeLen, b, editingLine);
        }
      }
    }
  }
  return Decoration.set(ranges, true);
}

function liveFormatting(api, renderMath, highlightCode) {
  return ViewPlugin.fromClass(class {
    constructor(view) { this.draw(view); }
    draw(view) {
      this.active = view.state.doc.lineAt(view.state.selection.main.head).number;
      this.decorations = decorate(view, api, renderMath, highlightCode);
    }
    update(u) {
      if (u.docChanged || u.viewportChanged || u.focusChanged ||
          u.transactions.some(t => t.effects.some(e => e.is(refreshEffect))) ||
          syntaxTree(u.startState) !== syntaxTree(u.state) ||
          (u.selectionSet && u.state.doc.lineAt(u.state.selection.main.head).number !== this.active)) {
        this.draw(u.view);
      }
    }
  }, { decorations: plugin => plugin.decorations });
}

/* ---------------------------------------------------------------- theme */

const theme = EditorView.theme({
  '&': { height: '100%', color: 'var(--text)', fontSize: '17px' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': { fontFamily: 'var(--font-sans)', lineHeight: '1.85', overflow: 'auto', scrollPaddingBlock: '32px' },
  '.cm-content': { boxSizing: 'border-box', maxWidth: '810px', margin: '0 auto', padding: '26px 22px 100px', caretColor: 'var(--link)' },
  '.cm-line': { overflowWrap: 'anywhere' },
  '.cm-placeholder, .md-muted': { color: 'var(--text-3)' },
  '.md-h1, .md-h2, .md-h3, .md-h4, .md-h5, .md-h6': { fontFamily: 'var(--font-display)', fontWeight: '600', lineHeight: '1.5', paddingBlock: '6px' },
  '.md-h1': { fontSize: '1.85em' },
  '.md-h2': { fontSize: '1.52em' },
  '.md-h3': { fontSize: '1.24em' },
  '.md-strong': { fontWeight: '700' },
  '.md-italic': { fontStyle: 'italic' },
  '.md-strike': { textDecoration: 'line-through', color: 'var(--text-3)' },
  '.md-u': { textDecoration: 'underline', textUnderlineOffset: '.18em' },
  '.md-sup': { fontSize: '.74em', verticalAlign: 'super', lineHeight: '0' },
  '.md-sub': { fontSize: '.74em', verticalAlign: 'sub', lineHeight: '0' },
  '.md-highlight': { backgroundColor: 'rgba(248,185,38,.28)', borderRadius: '3px', padding: '0 .12em' },
  '.md-kbd': {
    display: 'inline-block', minWidth: '1.6em', padding: '0 .42em', borderRadius: '6px',
    backgroundColor: 'var(--surface)', boxShadow: 'inset 0 0 0 1px var(--line), inset 0 -1.5px 0 var(--line-strong)',
    fontFamily: 'var(--font-sans)', fontSize: '.8em', fontWeight: '500', lineHeight: '1.65', textAlign: 'center', color: 'var(--text-2)',
  },
  '.md-link': { color: 'var(--link)', textDecoration: 'underline', textUnderlineOffset: '.2em' },
  '.md-link-ext::after': { content: '"↗"', display: 'inline-block', marginLeft: '.1em', fontSize: '.78em', textDecoration: 'none' },
  '.md-wikilink': { color: 'var(--link)', padding: '.05em .35em', borderRadius: '6px', backgroundColor: 'color-mix(in srgb, var(--link) 10%, transparent)' },
  '.md-fn': { fontSize: '.75em', verticalAlign: 'super', padding: '.05em .38em', borderRadius: '5px', fontWeight: '600', color: 'var(--link)', backgroundColor: 'color-mix(in srgb, var(--link) 12%, transparent)' },
  '.md-fn-def': { fontSize: '14.5px', color: 'var(--text-2)' },
  '.md-fn-def-mark': { fontFamily: 'var(--font-mono)', fontSize: '.88em', fontWeight: '600', color: 'var(--link)', marginRight: '4px' },
  '.md-quote': { borderLeft: '3px solid var(--line-strong)', paddingLeft: '1em', color: 'var(--text-2)' },

  // Callout cards
  '.md-callout': { '--c': 'var(--c-note)', padding: '2px 18px', borderLeft: '3px solid var(--c)', backgroundColor: 'color-mix(in srgb, var(--c) 8%, var(--surface))' },
  '.md-callout-note': { '--c': 'var(--c-note)' },
  '.md-callout-tip': { '--c': 'var(--c-tip)' },
  '.md-callout-important': { '--c': 'var(--c-important)' },
  '.md-callout-warning': { '--c': 'var(--c-warning)' },
  '.md-callout-caution': { '--c': 'var(--c-caution)' },
  '.md-callout-first': { paddingTop: '12px', borderTopLeftRadius: '10px', borderTopRightRadius: '10px' },
  '.md-callout-last': { paddingBottom: '12px', borderBottomLeftRadius: '10px', borderBottomRightRadius: '10px' },
  '.md-callout-badge': { display: 'inline-flex', alignItems: 'center', gap: '6px', color: 'var(--c)', fontSize: '14px', fontWeight: '600', verticalAlign: 'baseline', marginRight: '4px' },
  '.md-callout-badge svg': { width: '16px', height: '16px', fill: 'none', stroke: 'currentColor', strokeWidth: '1.8', strokeLinecap: 'round', strokeLinejoin: 'round', flexShrink: '0', transform: 'translateY(2px)' },
  '.md-callout-fold': { fontSize: '11.5px', fontWeight: '500', padding: '1px 7px', borderRadius: '999px', backgroundColor: 'color-mix(in srgb, var(--c) 14%, transparent)', marginLeft: '4px' },
  '.md-callout-title': { color: 'var(--c)', fontSize: '14px', fontWeight: '600' },

  // Code blocks
  '.md-code': { fontFamily: 'var(--font-mono)', backgroundColor: 'var(--surface)', fontSize: '.88em', padding: '.12em .38em', borderRadius: '5px' },
  '.md-fence': {
    fontFamily: 'var(--font-mono)', backgroundColor: 'var(--surface)', fontSize: '14px', lineHeight: '1.7',
    paddingInline: '18px', borderLeft: '1px solid var(--line)', borderRight: '1px solid var(--line)',
  },
  '.md-fence-first': {
    paddingTop: '8px', paddingBottom: '7px', borderTop: '1px solid var(--line)',
    borderTopLeftRadius: '12px', borderTopRightRadius: '12px', borderBottom: '1px solid var(--line)',
  },
  '.md-fence-first + .md-fence': { paddingTop: '8px' },
  '.md-fence-last': { paddingBottom: '10px', borderBottom: '1px solid var(--line)', borderBottomLeftRadius: '12px', borderBottomRightRadius: '12px' },
  '.md-fence-close': { height: '10px', lineHeight: '10px', paddingTop: '0', paddingBottom: '0', fontSize: '0' },
  '.md-fence-head': { display: 'inline-flex', alignItems: 'center', gap: '10px', width: '100%', fontFamily: 'var(--font-sans)', fontSize: '12px', color: 'var(--text-3)', cursor: 'pointer', userSelect: 'none' },
  '.md-fence-title': { color: 'var(--text-2)', fontWeight: '500', fontFamily: 'var(--font-mono)' },
  '.md-fence-lang': { marginLeft: 'auto', fontWeight: '500', letterSpacing: '.03em' },
  '.md-fence-hl': { backgroundColor: 'color-mix(in srgb, var(--link) 11%, var(--surface))', boxShadow: 'inset 3px 0 0 var(--link)' },
  '.md-diff-add': { backgroundColor: 'color-mix(in srgb, var(--c-tip) 12%, var(--surface))' },
  '.md-diff-del': { backgroundColor: 'color-mix(in srgb, var(--c-caution) 12%, var(--surface))' },

  // Xcode syntax colours (same tokens as blog.css / base.css)
  '.hljs-comment, .hljs-quote': { color: 'var(--x-com)' },
  '.hljs-doctag': { color: 'var(--x-com)', fontWeight: '600' },
  '.hljs-string, .hljs-regexp, .hljs-char, .hljs-code': { color: 'var(--x-str)' },
  '.hljs-number, .hljs-symbol': { color: 'var(--x-num)' },
  '.hljs-keyword, .hljs-literal, .hljs-variable.language_, .hljs-section, .hljs-selector-tag, .hljs-bullet': { color: 'var(--x-kw)', fontWeight: '600' },
  '.hljs-type, .hljs-built_in, .hljs-title.class_, .hljs-selector-class, .hljs-selector-id, .x-t': { color: 'var(--x-type)' },
  '.hljs-title.class_.decl__': { color: 'var(--x-decl)' },
  '.hljs-title.function_': { color: 'var(--x-fdecl)' },
  '.hljs-title.function_.invoke__, .x-f, .x-cmd': { color: 'var(--x-fn)' },
  '.hljs-property, .hljs-attribute, .hljs-variable, .hljs-template-variable, .x-p, .x-c': { color: 'var(--x-fn)' },
  '.hljs-attr': { color: 'var(--x-fdecl)' },
  '.hljs-meta': { color: 'var(--x-attr)' },
  '.hljs-meta.hljs-string': { color: 'var(--x-str)' },
  '.hljs-meta.hljs-keyword': { color: 'var(--x-pp)' },
  '.hljs-name': { color: 'var(--x-kw)' },
  '.hljs-tag.hljs-attr': { color: 'var(--x-attr)' },
  '.hljs-link': { color: 'var(--x-url)', textDecoration: 'underline' },
  '.hljs-addition': { color: 'var(--ok)' },
  '.hljs-deletion': { color: 'var(--x-str)' },
  '.hljs-emphasis': { fontStyle: 'italic' },
  '.hljs-strong': { fontWeight: '600' },
  '.hljs-params, .hljs-operator, .hljs-punctuation, .hljs-subst, .x-path': { color: 'inherit', fontWeight: 'inherit' },
  '.language-c .hljs-meta, .language-cpp .hljs-meta': { color: 'var(--x-pp)' },
  ':is(.language-java, .language-kotlin, .language-go, .language-rust) .hljs-variable': { color: 'inherit' },
  ':is(.language-java, .language-kotlin) .hljs-built_in': { color: 'var(--x-kw)', fontWeight: '600' },
  ':is(.language-typescript, .language-javascript) .hljs-attr': { color: 'inherit' },
  ':is(.language-bash, .language-shell, .language-python, .language-sql, .language-dockerfile) .hljs-built_in': { color: 'var(--x-fn)' },

  // Lists & tasks
  '.md-bullet': { fontSize: '0' },
  '.md-bullet::before': { content: '"•"', fontSize: '17px', color: 'var(--link)' },
  'input.md-task': { width: '1em', height: '1em', verticalAlign: 'middle', margin: '0 .2em 0 0', accentColor: 'var(--link)', cursor: 'pointer' },
  '.md-task-done': { color: 'var(--text-3)' },
  '.md-list, .md-task, .md-info': { color: 'var(--link)', fontWeight: '600' },

  // Horizontal rule
  '.md-hr': { display: 'block', width: '100%', height: '1px', marginBlock: '14px', backgroundColor: 'var(--line)', cursor: 'pointer' },

  // Details / summary
  '.md-details-tag': { fontFamily: 'var(--font-mono)', fontSize: '12.5px', opacity: '.65' },
  '.md-summary': { fontWeight: '600', color: 'var(--text)' },
  '.md-summary-arrow': { display: 'inline-block', marginRight: '6px', color: 'var(--text-3)' },

  // Math
  '.md-math-inline': { display: 'inline-block', padding: '0 .15em', borderRadius: '4px', cursor: 'pointer' },
  '.md-math-inline:hover': { backgroundColor: 'color-mix(in srgb, var(--link) 8%, transparent)' },
  '.md-math-block': {
    margin: '12px 0', padding: '14px 16px', borderRadius: '12px', backgroundColor: 'var(--surface)',
    border: '1px solid var(--line)', textAlign: 'center', overflowX: 'auto', cursor: 'pointer',
  },
  '.md-math-block:hover': { borderColor: 'var(--line-strong)' },
  '.md-math-edit': { fontFamily: 'var(--font-mono)', fontSize: '.9em', color: 'var(--link)', backgroundColor: 'color-mix(in srgb, var(--link) 8%, transparent)', borderRadius: '4px', padding: '0 .2em' },
  '.md-math-raw': { fontFamily: 'var(--font-mono)', fontSize: '.9em', color: 'var(--text-2)' },
  '.md-math-err': { color: 'var(--c-caution)', fontFamily: 'var(--font-mono)', fontSize: '.9em' },

  // Tables
  '.md-table-wrap': { margin: '12px 0', overflowX: 'auto', borderRadius: '10px', cursor: 'pointer' },
  '.md-table': { width: '100%', borderCollapse: 'collapse', fontSize: '15px', lineHeight: '1.6', fontVariantNumeric: 'tabular-nums' },
  '.md-table th, .md-table td': { padding: '10px 16px 10px 0', borderBottom: '1px solid var(--line)', textAlign: 'left', verticalAlign: 'top' },
  '.md-table th': { fontSize: '13px', fontWeight: '600', color: 'var(--text-3)', borderBottomColor: 'var(--line-strong)' },
  '.md-table th:last-child, .md-table td:last-child': { paddingRight: '0' },
  '.md-table .md-align-center': { textAlign: 'center' },
  '.md-table .md-align-right': { textAlign: 'right' },
  '.md-table-src': { fontFamily: 'var(--font-mono)', fontSize: '14px', backgroundColor: 'var(--surface)', paddingInline: '10px' },

  // Images, SVG, videos, gallery cards
  '.md-figure': { display: 'block', margin: '10px 0', textAlign: 'center', cursor: 'pointer' },
  '.md-image': { display: 'block', maxWidth: '100%', maxHeight: '48vh', borderRadius: '12px', margin: '0 auto', cursor: 'text' },
  '.md-image-svg': { backgroundColor: '#fff', padding: '10px', border: '1px solid var(--line)' },
  '.md-figcaption': { display: 'block', marginTop: '6px', fontSize: '13px', color: 'var(--text-3)' },
  '.md-error': { color: 'var(--c-caution)' },
  '.md-card': {
    display: 'flex', alignItems: 'center', gap: '12px', margin: '8px 0', padding: '12px 16px',
    borderRadius: '12px', backgroundColor: 'var(--surface)', border: '1px solid var(--line)', cursor: 'pointer',
  },
  '.md-card:hover': { borderColor: 'var(--line-strong)' },
  '.md-card-icon': { display: 'grid', placeItems: 'center', width: '36px', height: '36px', borderRadius: '10px', backgroundColor: 'color-mix(in srgb, var(--link) 12%, transparent)', color: 'var(--link)', flexShrink: '0' },
  '.md-card-icon svg': { width: '18px', height: '18px', fill: 'none', stroke: 'currentColor', strokeWidth: '1.8', strokeLinecap: 'round', strokeLinejoin: 'round' },
  '.md-card-body': { display: 'flex', flexDirection: 'column', gap: '2px', minWidth: '0' },
  '.md-card-title': { fontSize: '14.5px', fontWeight: '600', color: 'var(--text)' },
  '.md-card-sub': { fontSize: '12.5px', color: 'var(--text-3)' },

  '@media (max-width: 700px)': {
    '&': { fontSize: '16px' },
    '.cm-content': { padding: '16px 12px 64px' },
  },
});

export function mount(host, options) {
  // Constructed stylesheets keep the editor isolated without relaxing the admin CSP.
  const root = host.shadowRoot || host.attachShadow({ mode: 'open' });
  if (!root.adoptedStyleSheets) throw new Error('Constructed stylesheets unavailable');
  let cachedText = options.text;
  const view = new EditorView({
    root, parent: root,
    state: EditorState.create({
      doc: options.text, selection: options.selection,
      extensions: [
        markdown,
        blockFormatting(options.math),
        liveFormatting(options.api, options.math, options.highlight),
        theme,
        history(),
        EditorView.lineWrapping,
        keymap.of([...historyKeymap, ...defaultKeymap]),
        EditorView.contentAttributes.of({ 'aria-label': '文章正文，即时渲染', spellcheck: 'false' }),
        placeholder('用 Markdown 写正文，点击文字即可编辑标记。'),
        EditorView.updateListener.of(u => {
          if (u.docChanged) {
            cachedText = null;
            options.changed();
          }
        }),
      ],
    }),
  });
  return {
    get value() { return cachedText ??= view.state.doc.toString(); },
    get selectionStart() { return view.state.selection.main.from; },
    get selectionEnd() { return view.state.selection.main.to; },
    focus() { view.focus(); },
    refresh() { view.dispatch({ effects: refreshEffect.of(null) }); },
    caret(pos) { return view.coordsAtPos(pos); },
    select(anchor, head) { view.dispatch({ selection: { anchor, head }, scrollIntoView: true }); },
    replace(from, to, insert, start = insert.length, end = start) {
      view.dispatch({ changes: { from, to, insert }, selection: { anchor: from + start, head: from + end }, scrollIntoView: true });
      view.focus();
    },
    destroy() { view.destroy(); },
  };
}
