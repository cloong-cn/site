// The document stays Markdown. Only the visible ranges get decorations, never HTML from a post.
import { EditorState } from '@codemirror/state';
import { EditorView, Decoration, ViewPlugin, WidgetType, keymap, placeholder } from '@codemirror/view';
import { defaultKeymap, history, historyKeymap } from '@codemirror/commands';
import { Language, defineLanguageFacet, languageDataProp, syntaxTree } from '@codemirror/language';
import { parser, GFM } from '@lezer/markdown';

const data = defineLanguageFacet();
const highlight = { resolve: 'Highlight', mark: 'HighlightMark' };
const markdown = new Language(data, parser.configure([GFM, {
  props: [languageDataProp.add({ Document: data })],
  defineNodes: ['Highlight', 'HighlightMark'],
  parseInline: [{
    name: 'Highlight',
    parse(cx, next, pos) {
      if (next !== 61 || cx.char(pos + 1) !== 61) return -1;
      return cx.addDelimiter(highlight, pos, pos + 2, true, true);
    },
  }],
}]));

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
  constructor(url, alt) { super(); this.url = url; this.alt = alt; }
  eq(other) { return this.url === other.url && this.alt === other.alt; }
  toDOM(view) {
    const img = document.createElement('img');
    img.className = 'md-image';
    img.src = this.url;
    img.alt = this.alt || '文章图片';
    img.title = '点击编辑图片说明和地址';
    img.decoding = 'async';
    img.onload = () => view.requestMeasure();
    img.onerror = () => { img.classList.add('md-error'); view.requestMeasure(); };
    img.addEventListener('click', () => {
      const at = view.posAtDOM(img);
      view.dispatch({ selection: { anchor: at } });
      view.focus();
    });
    return img;
  }
}

const format = {
  StrongEmphasis: 'strong', Emphasis: 'italic', Strikethrough: 'strike',
  InlineCode: 'code', Highlight: 'highlight', Link: 'link', Autolink: 'link',
  ListMark: 'list', TaskMarker: 'task', CodeInfo: 'info', TableHeader: 'strong',
  TableDelimiter: 'muted',
};

function decorate(view, api) {
  const { state } = view, { doc } = state;
  const tree = syntaxTree(state);
  const head = state.selection.main.head;
  const active = view.hasFocus ? doc.lineAt(head) : null;
  const ranges = [];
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
      if (/^ATXHeading/.test(name)) {
        line(from, 'h' + name.slice(-1));
      } else if (name === 'HeaderMark' || name === 'QuoteMark') {
        if (name === 'QuoteMark') line(from, 'quote');
        syntax(from, to + (doc.sliceString(to, to + 1) === ' ' ? 1 : 0), editing);
      } else if (name === 'FencedCode' || name === 'CodeBlock') {
        const end = Math.min(visible.to, to);
        for (let n = doc.lineAt(Math.max(from, visible.from)).number; n <= doc.lines; n++) {
          const l = doc.line(n);
          if (l.from > end) break;
          line(l.from, 'fence');
        }
      } else if (name === 'TaskMarker' && !editing) {
        const widget = new Task(doc.sliceString(from + 1, to - 1).toLowerCase() === 'x');
        ranges.push(Decoration.replace({ widget }).range(from, to));
      } else if (name === 'ListMark' && !editing && to - from === 1) {
        mark(from, to, 'bullet');
      } else if (name === 'Image') {
        const url = ref.node.getChild('URL');
        const src = url && doc.sliceString(url.from, url.to);
        // Only local uploads and site images. Never fetch arbitrary URLs from a draft.
        if (src && /^\/(media|images)\//.test(src) && doc.lineAt(from).to >= to) {
          const alt = doc.sliceString(from + 2, url.from - 2);
          const widget = new Picture(api + 'files' + src, alt);
          if (editing) {
            mark(from, to, 'muted');
            ranges.push(Decoration.widget({ widget, side: 1 }).range(to));
          } else ranges.push(Decoration.replace({ widget }).range(from, to));
        } else mark(from, to, 'muted');
        return false;
      } else if (name === 'Link' && doc.lineAt(from).to >= to) {
        const close = ref.node.getChildren('LinkMark')[1];
        if (close) {
          syntax(from, from + 1, editing);
          mark(from + 1, close.from, 'link');
          syntax(close.from, to, editing);
          return false;
        }
      } else if (name === 'CodeMark' && ref.node.parent.name === 'FencedCode') {
        mark(from, to, 'muted');
      } else if (/^(Emphasis|Strikethrough|Highlight|Code)Mark$/.test(name)) {
        syntax(from, to, editing);
      } else if (format[name]) {
        mark(from, to, format[name]);
      }
    } });
  }
  return Decoration.set(ranges, true);
}

function liveFormatting(api) {
  return ViewPlugin.fromClass(class {
    constructor(view) { this.draw(view); }
    draw(view) {
      this.active = view.state.doc.lineAt(view.state.selection.main.head).number;
      this.decorations = decorate(view, api);
    }
    update(u) {
      if (u.docChanged || u.viewportChanged || u.focusChanged ||
          syntaxTree(u.startState) !== syntaxTree(u.state) ||
          (u.selectionSet && u.state.doc.lineAt(u.state.selection.main.head).number !== this.active)) {
        this.draw(u.view);
      }
    }
  }, { decorations: plugin => plugin.decorations });
}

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
  '.md-strike': { textDecoration: 'line-through' },
  '.md-highlight': { backgroundColor: 'rgba(248,185,38,.28)', borderRadius: '3px' },
  '.md-link': { color: 'var(--link)', textDecoration: 'underline', textUnderlineOffset: '.2em' },
  '.md-quote': { borderLeft: '3px solid var(--link)', paddingLeft: '1em', color: 'var(--text-2)' },
  '.md-code, .md-fence': { fontFamily: 'var(--font-mono)', backgroundColor: 'var(--line)', fontSize: '.9em' },
  '.md-code': { padding: '.12em .28em', borderRadius: '5px' },
  '.md-fence': { paddingInline: '14px' },
  '.md-bullet': { fontSize: '0' },
  '.md-bullet::before': { content: '"•"', fontSize: '17px', color: 'var(--link)' },
  'input.md-task': { width: '1em', height: '1em', verticalAlign: 'middle', margin: '0 .15em', accentColor: 'var(--link)', cursor: 'pointer' },
  '.md-list, .md-task, .md-info': { color: 'var(--link)', fontWeight: '600' },
  '.md-image': { display: 'block', maxWidth: '100%', maxHeight: '48vh', borderRadius: '12px', margin: '8px auto', cursor: 'text' },
  '.md-error': { color: 'var(--c-caution)' },
  '@media (max-width: 700px)': {
    '&': { fontSize: '16px' },
    '.cm-content': { padding: '16px 12px 64px' },
  },
});

export function mount(host, options) {
  // Constructed stylesheets keep the editor isolated without relaxing the admin CSP.
  const root = host.shadowRoot || host.attachShadow({mode: 'open'});
  if (!root.adoptedStyleSheets) throw new Error('Constructed stylesheets unavailable');
  let cachedText = options.text;
  const view = new EditorView({
    root, parent: root,
    state: EditorState.create({
      doc: options.text, selection: options.selection,
      extensions: [
        markdown, liveFormatting(options.api), theme, history(), EditorView.lineWrapping,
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
    caret(pos) { return view.coordsAtPos(pos); },
    select(anchor, head) { view.dispatch({ selection: { anchor, head }, scrollIntoView: true }); },
    replace(from, to, insert, start = insert.length, end = start) {
      view.dispatch({ changes: { from, to, insert }, selection: { anchor: from + start, head: from + end }, scrollIntoView: true });
      view.focus();
    },
    destroy() { view.destroy(); },
  };
}
