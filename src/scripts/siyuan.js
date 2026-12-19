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
    try { path = decodeURIComponent(url.split(/[?#]/)[0]).replace(/^\.\//, ''); }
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
        if (result.code !== 0 || !result.data || typeof result.data.content !== 'string')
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
      image(url) { return post('api/file/getFile', { path: asset(url) }, true); },
    };
  }

  /* Keep literal examples in code blocks and inline code intact. */
  function prose(text, transform) {
    var parts = text.split(/(^[ \t]*`{3,}[^\n]*\n[\s\S]*?^[ \t]*`{3,}[ \t]*$|^[ \t]*~{3,}[^\n]*\n[\s\S]*?^[ \t]*~{3,}[ \t]*$|`[^`\n]+`)/gm);
    return parts.map(function (part, i) { return i % 2 ? part : transform(part); }).join('');
  }
  window.Site = window.Site || {};
  window.Site.siyuan = { reader: reader, prose: prose };
})();
