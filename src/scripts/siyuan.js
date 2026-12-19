/* A read-only client for the editor. The kernel is on the author's computer.
   The document can supply IDs and relative image paths, never an API host. */
(function () {
  'use strict';
  var origin = 'http://127.0.0.1:6806/';
  function parseId(value) {
    var match = /^(?:siyuan:\/\/blocks\/)?(\d{14}-[0-9a-z]{7})(?:[?#].*)?$/.exec(value.trim());
    if (!match) throw new Error('请粘贴思源文档 ID 或 siyuan://blocks/ 开头的文档链接。');
    return match[1];
  }

  function asset(url) {
    var path;
    try { path = decodeURIComponent(url.split(/[?#]/)[0].replace(/\\([()])/g, '$1')).replace(/^\.\//, ''); }
    catch (e) { throw new Error('图片路径编码有误，请检查思源中的图片。'); }
    if (!/^assets\/.+\.(png|jpe?g|webp|gif|avif|svg)$/i.test(path) ||
        /[\\%\x00-\x1f]/.test(path) || path.split('/').some(function (part) { return !part || part === '.' || part === '..'; })) {
      throw new Error('不支持的思源图片路径，请检查后再试。');
    }
    return '/data/' + path;
  }

  function reader(token, signal) {
    async function post(endpoint, body, image) {
      var timeout = new AbortController();
      var abort = function () { timeout.abort(); };
      if (signal.aborted) throw new Error('已取消读取。');
      signal.addEventListener('abort', abort, { once: true });
      var timer = setTimeout(abort, 30000);
      try {
        var headers = { 'Content-Type': 'application/json' };
        if (token) headers.Authorization = 'Token ' + token;
        var res = await fetch(origin + endpoint, {
          method: 'POST', headers: headers, body: JSON.stringify(body), signal: timeout.signal,
          credentials: 'omit', redirect: 'error', cache: 'no-store', referrerPolicy: 'no-referrer',
        });
        if (res.status === 401 || res.status === 403) throw new Error('思源拒绝访问，请检查 API 令牌。');
        if (!res.ok) throw new Error('思源请求失败（HTTP ' + res.status + '）。');
        if (image) {
          if (Number(res.headers.get('Content-Length')) > 25 * 1024 * 1024) throw new Error('有图片超过 25 MB。');
          var blob = await res.blob();
          if (!blob.size || blob.size > 25 * 1024 * 1024 || blob.type.includes('json')) throw new Error('思源图片读取失败，请检查资源文件。');
          return blob;
        }
        var result = await res.json();
        if (result.code !== 0 || !result.data || typeof result.data[endpoint === 'api/block/getBlockKramdown' ? 'kramdown' : 'content'] !== 'string')
          throw new Error('无法导出文档，请检查文档 ID、API 令牌和文档权限。');
        return result.data;
      } catch (err) {
        if (err.name === 'AbortError') throw new Error('读取超时或已取消。');
        if (err instanceof TypeError || err instanceof SyntaxError)
          throw new Error('无法连接本机思源。请确认思源正在运行，浏览器允许访问本地网络，或改用 Markdown 压缩包。');
        throw err;
      } finally {
        clearTimeout(timer);
        signal.removeEventListener('abort', abort);
      }
    }
    return {
      async document(value) {
        var id = parseId(value);
        var data = await post('api/export/exportMdContent', { id: id, yfm: false, addTitle: false });
        var title = String(data.hPath || '').split('/').pop().trim();
        var text = data.content.replace(/\r\n?/g, '\n');
        var heading = /^\s*#\s+([^\n]+)\n/.exec(text);
        if (heading && (!title || heading[1].trim() === title)) {
          title = heading[1].trim();
          text = text.slice(heading[0].length);
        }
        if (!text.trim()) throw new Error('导出的正文为空，请检查文档 ID。');
        if (text.length > 500000) throw new Error('正文超过 50 万字，请拆成几篇文章。');
        return { id: id, title: title.slice(0, 120), body: text };
      },
      async block(id) {
        var data = await post('api/block/getBlockKramdown', { id: parseId(id) });
        var value = data.kramdown.replace(/\u200b/g, '').replace(/\{:[^}\n]*\}/g, '').trim();
        /* Inline only a simple, single paragraph. Never recursively pull in
           nested references, queries, HTML, code blocks or linked assets. */
        if (!value || value.length > 500 || /[\r\n<>]|\(\(|\{\{|siyuan:\/\/|!\[|\]\(|^\x60{3}|^~~~/.test(value))
          throw new Error('引用不是普通短文本，请在思源中填写引用标题。');
        return value.replace(/^#{1,6} +/, '').replace(/([\\\x60*_[\]{}|~$])/g, '\\$1');
      },
      image(url) { return post('api/file/getFile', { path: asset(url) }, true); },
    };
  }

  /* Keep literal examples in code blocks and inline code intact. */
  function prose(text, transform) {
    var parts = text.split(/(^[ \t]*`{3,}[^\n]*\n[\s\S]*?^[ \t]*`{3,}[ \t]*$|^[ \t]*~{3,}[^\n]*\n[\s\S]*?^[ \t]*~{3,}[ \t]*$|`[^`\n]+`)/gm);
    return parts.map(function (part, i) { return i % 2 ? part : transform(part); }).join('');
  }
  /* Scan the destination up to its matching parenthesis, including raw spaces
     in exported asset names. Keep alt text, title, quoting and code untouched. */
  function mapImages(text, visit) {
    return prose(text, function (part) {
      var opener = /!\[(?:\\.|[^\]\\\n])*\]\([ \t]*|<img\b[^>\n]*?\ssrc\s*=\s*(["'])/gi;
      var out = '', last = 0, m;
      while ((m = opener.exec(part))) {
        var start = opener.lastIndex, end = start;
        if (m[1]) {
          end = part.indexOf(m[1], start);
          if (end < 0) continue;
          opener.lastIndex = end + 1;
        } else {
          var depth = 1;
          for (; end < part.length && part[end] !== '\n'; end++) {
            var c = part[end];
            if (c === '\\') end++;
            else if (c === '(') depth++;
            else if (c === ')' && --depth === 0) break;
          }
          opener.lastIndex = end + 1;
          if (depth) continue;
          var source = part.slice(start, end).trimEnd().replace(/[ \t](?:"[^"]*"|'[^']*')$/, '').trimEnd();
          end = start + source.length;
          if (source.startsWith('<') && source.endsWith('>')) { start++; end--; }
        }
        var url = part.slice(start, end);
        if (!url) continue;
        var to = visit(url);
        if (to && to !== url) {
          out += part.slice(last, start) + to;
          last = end;
        }
      }
      return out + part.slice(last);
    });
  }

  function refs(text) {
    var found = new Set();
    mapImages(text, function (url) { found.add(url); });
    return Array.from(found);
  }

  function local(url) { return /^(?:\.\/)?assets\//.test(url); }

  function unresolved(text) {
    var found = false;
    if (!text.includes('((') && !text.includes('{{') && !text.includes('siyuan://')) return false;
    prose(text, function (part) {
      if (/\(\(\d{14}-[0-9a-z]{7}|\{\{[^}\n]*\}\}|siyuan:\/\/blocks\//.test(part)) found = true;
      return part;
    });
    return found;
  }

  /* Only the authenticated post list supplies destinations. Labels are never
     used to guess which document a block belongs to. */
  function linkIndex(posts, current, source) {
    var ids = new Map(), slugs = new Map(), titles = new Map();
    function add(map, key, post) {
      if (!key) return;
      map.set(key, map.has(key) && map.get(key) !== post ? null : post);
    }
    function normalize(title) { return title.trim().replace(/\s+/g, ' ').toLowerCase(); }
    posts.forEach(function (post) {
      if (post.deleted || !post.slug) return;
      add(ids, post.siyuanId, post);
      add(slugs, post.slug, post);
      add(slugs, post.liveSlug, post);
      add(titles, normalize(post.title || ''), post);
    });
    return function (id, wiki) {
      if (id && source === id) return { reason: '指向当前文章' };
      var post = id ? ids.get(id) : slugs.has(wiki) ? slugs.get(wiki) : titles.get(normalize(wiki));
      if (post === null) return { reason: '匹配到多篇文章' };
      if (!post) return { reason: '未找到关联文章' };
      if (current && post.id === current) return { reason: '指向当前文章' };
      return { slug: post.liveSlug || post.slug, title: post.title, draft: post.state === 'draft' };
    };
  }

  /* Handle SiYuan block references, document links and existing wiki links
     in one pass so a generated link is never converted a second time. */
  var reference = /\(\((\d{14}-[0-9a-z]{7})(?:[ \t]+(?:"([^"\n]*)"|'([^'\n]*)'))?\)\)|(?<!!)\[([^\]\n]*)\]\(<?siyuan:\/\/blocks\/(\d{14}-[0-9a-z]{7})(?:[?#][^)\s>]*)?>?\)|(?<!!)\[\[([^\[\]\n|#]+)(#[^\[\]\n|]+)?(?:\|([^\[\]\n]+))?\]\]/g;

  /* Keep unresolved syntax visible. Only explicit user action may read
     another block, which can belong to a private document. */
  function review(text, resolved, match) {
    var links = [], skipped = [];
    var pending = new Set(), queries = 0, labels = 0, unnamed = 0, attachments = 0, loaded = 0;
    var body = prose(text, function (part) {
      return part.replace(/\u200b/g, '')
        .replace(/^[ \t]*\{: [^}\n]*\}[ \t]*$\n?/gm, '')
        .replace(/[ \t]*\{: [^}\n]*\}$/gm, '')
        .replace(/^[ \t]*(?:\{\{\{(?:row|col)|\}\}\})[ \t]*$\n?/gm, '')
        .replace(/^[ \t]*\{\{[^}\n]*\}\}[ \t]*$/gm, function (raw) { queries++; return raw; })
        .replace(/(?<!!)\[[^\]\n]*\]\(<?(?:\.\/)?assets\//g, function (raw) { attachments++; return raw; })
        .replace(reference, function (raw, block, fixed, dynamic, label, link, wiki, section, alias) {
          var id = block || link, name = (fixed || dynamic || label || alias || '').trim();
          if (match) {
            var key = (wiki || '').trim();
            if (wiki && /^\d{14}-[0-9a-z]{7}$/.test(key)) id = key;
            var target = match(id, key);
            if (target.slug && !/[\[\]\n]/.test(name)) {
              var to = target.slug + (section || '');
              links.push({ name: name || target.title, to: to, draft: target.draft });
              return '[[' + to + (name ? '|' + name : '') + ']]';
            }
            if (!resolved || !resolved.has(id)) skipped.push({ name: name || id || wiki, reason: target.reason || '显示文字含方括号' });
            /* The public renderer otherwise chooses the first identical title. */
            if (wiki && target.reason === '匹配到多篇文章') return name || key;
          }
          if (wiki) return raw;
          if (name) { labels++; return name; }
          if (resolved && resolved.has(id)) { loaded++; return resolved.get(id); }
          unnamed++;
          pending.add(id);
          return raw;
        });
    });
    var images = [], invalid = [], remote = 0, other = 0;
    refs(body).forEach(function (url) {
      if (local(url)) {
        try { asset(url); images.push(url); } catch (err) { invalid.push(url); }
      } else if (/^https?:\/\//i.test(url)) remote++;
      else if (!/^(?:\/|data:)/.test(url)) other++;
    });
    return { body: body, links: links, skipped: skipped, images: images, invalid: invalid, remote: remote, other: other, queries: queries,
      labels: labels, unnamed: unnamed, pending: Array.from(pending), loaded: loaded, attachments: attachments };
  }

  window.Site = window.Site || {};
  window.Site.siyuan = { reader: reader, linkIndex: linkIndex, prose: prose, mapImages: mapImages, refs: refs, review: review, unresolved: unresolved, local: local, asset: asset };
})();
