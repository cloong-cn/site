// Google Apps Script V8. See docs/weekly.md for the Gmail filter and script properties.
function previewWeekly() { runWeekly_(true); }
function syncWeekly() { runWeekly_(false); }

function runWeekly_(preview) {
  const lock = LockService.getScriptLock();
  if (!lock.tryLock(1000)) return;
  try {
    const props = PropertiesService.getScriptProperties();
    const config = props.getProperties();
    const label = (config.LABEL || 'Grok-AI-Weekly').trim();
    const sender = (config.SENDER || '').trim().toLowerCase();
    const keyword = (config.SUBJECT_CONTAINS || '').trim().toLowerCase();
    if (!/^[^\s@<>,]+@[^\s@<>,]+$/.test(sender) || !keyword) throw Error('请设置 SENDER 和 SUBJECT_CONTAINS');
    if (!preview && (!/^https:\/\/[a-z0-9.-]+(?::\d+)?\/[a-z0-9_-]{16,80}\/api\/import\/ai-weekly$/i.test(config.ENDPOINT || '')
        || !/^[A-Za-z0-9_-]{43,128}$/.test(config.TOKEN || ''))) throw Error('请检查 ENDPOINT 和 TOKEN');

    const target = Gmail.Users.Labels.list('me').labels.find(l => l.type === 'user' && l.name === label);
    if (!target) throw Error('未找到指定的 Gmail 标签');
    const seen = JSON.parse(config.IMPORTED_IDS || '[]');
    const result = Gmail.Users.Messages.list('me', { labelIds: [target.id], q: 'newer_than:30d', maxResults: 50 });
    if (result.nextPageToken) throw Error('单月候选邮件超过 50 封，请缩小 Gmail 标签范围');
    let matches = 0, failures = 0;
    for (const row of result.messages || []) {
      if (!preview && seen.includes(row.id)) continue;
      const message = Gmail.Users.Messages.get('me', row.id, { format: 'full' });
      if (!(message.labelIds || []).includes(target.id)) continue;
      const from = header_(message.payload, 'From').replace(/^[^<>]*<([^<>]+)>$/, '$1').toLowerCase();
      const subject = header_(message.payload, 'Subject');
      if (from !== sender || !subject.toLowerCase().includes(keyword)) continue;
      matches++;
      const body = content_(message.payload);
      if (!body) { failures++; continue; }
      if (preview) continue;
      const date = Utilities.formatDate(new Date(Number(message.internalDate)), Session.getScriptTimeZone(), 'yyyy-MM-dd');
      let response;
      try {
        response = UrlFetchApp.fetch(config.ENDPOINT, {
          method: 'post', contentType: 'application/json', headers: { Authorization: 'Bearer ' + config.TOKEN },
          followRedirects: false, muteHttpExceptions: true,
          payload: JSON.stringify({ id: 'gmail:' + row.id, date, subject, body })
        });
      } catch (_) {
        failures++;
        console.warn('连接失败，下次重试');
        continue;
      }
      const code = response.getResponseCode();
      let status;
      try { status = JSON.parse(response.getContentText()).status; } catch (_) { /* proxy response */ }
      if ((code === 201 && status === 'draft') || (code === 200 && status === 'duplicate')) {
        seen.push(row.id);
        props.setProperty('IMPORTED_IDS', JSON.stringify(seen.slice(-100)));
      } else {
        console.warn('收稿接口返回 HTTP ' + code);
        failures++;
      }
    }
    console.log((preview ? '预检（未发送）' : '本次待处理') + '匹配 ' + matches + ' 封，失败 ' + failures + ' 封');
    if (failures) throw Error('请检查邮件正文和接口状态，未完成的邮件下次重试');
  } finally {
    lock.releaseLock();
  }
}

function header_(part, name) {
  const h = (part.headers || []).find(h => h.name.toLowerCase() === name.toLowerCase());
  return h ? h.value.trim() : '';
}

function content_(payload) {
  function partText(part, mime) {
    if (part.filename || /^attachment/i.test(header_(part, 'Content-Disposition'))) return '';
    if (part.mimeType === mime && part.body && part.body.data) {
      const bytes = Utilities.base64DecodeWebSafe(part.body.data);
      return Utilities.newBlob(bytes).getDataAsString('UTF-8').trim();
    }
    if (/^multipart\//i.test(part.mimeType)) {
      for (const child of part.parts || []) {
        const text = partText(child, mime);
        if (text) return text;
      }
    }
    return '';
  }
  const plain = partText(payload, 'text/plain');
  const text = plain || htmlText_(partText(payload, 'text/html'));
  return text.replace(/\r\n?/g, '\n').replace(/^\s*(?:unsubscribe\b|manage (?:preferences|subscription)\b|取消订阅|退订)[\s\S]*$/im, '').trim();
}

// Best-effort conversion of HTML-only mail. Never fetch images, styles or links.
function htmlText_(html) {
  const entities = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ' };
  return html.replace(/<(head|script|style)\b[^>]*>[\s\S]*?<\/\1\s*>/gi, '')
    .replace(/<!--[\s\S]*?-->/g, '').replace(/\s+/g, ' ')
    .replace(/<a\b[^>]*\shref=["'](https?:\/\/[^"'\s<>]+)["'][^>]*>([\s\S]*?)<\/a>/gi,
      (_, url, label) => '[' + label.replace(/<[^>]*>/g, '').replace(/[\[\]]/g, '') + '](' + url.replace(/\(/g, '%28').replace(/\)/g, '%29') + ')')
    .replace(/<h[1-6]\b[^>]*>/gi, '\n\n## ').replace(/<li\b[^>]*>/gi, '\n- ')
    .replace(/<br\b[^>]*>|<\/li>/gi, '\n').replace(/<\/(?:p|div|h[1-6]|tr)>/gi, '\n\n')
    .replace(/<[^>]*>/g, '')
    .replace(/&(amp|lt|gt|quot|apos|nbsp|#\d+|#x[\da-f]+);/gi, (entity, key) => {
      if (key[0] !== '#') return entities[key.toLowerCase()];
      const n = Number(key.slice(1).replace(/^x/i, '0x'));
      return n <= 0x10ffff ? String.fromCodePoint(n) : entity;
    }).replace(/^[ \t]+/gm, '').replace(/\n{3,}/g, '\n\n').trim();
}
