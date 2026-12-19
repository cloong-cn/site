/* Visitor weather for both landing pages. Location comes only from the time zone.
   If it cannot be inferred, the blog can show the author's named city instead. */
(function () {
  'use strict';
  var Site = window.Site;
  var hero = document.querySelector('.sec-hero');
  var card = document.querySelector('[data-w-weather]');
  if (!hero && !card) return;
  var status = card && card.querySelector('[data-w-status]');
  var retry = card && card.querySelector('[data-w-retry]');
  var owner = document.querySelector('[data-w-time]');
  var ownerZone = owner && owner.dataset.tz;
  var source = (hero || card).dataset.tzSrc;
  function fill(sel, text) {
    var els = document.querySelectorAll(sel);
    for (var i = 0; i < els.length; i++) els[i].textContent = text;
  }
  var place = null; /* the visitor's */
  var WEEK = '日一二三四五六';
  function pad(n) { return (n < 10 ? '0' : '') + n; }
  function hm(d) { return pad(d.getHours()) + ':' + pad(d.getMinutes()); }
  function nextSun(now) {
    for (var k = 0; k <= 1; k++) {
      var t = Site.daylight.dayOf(now, k, place);
      if (!t) return '';
      if (t.rise > now) return '日出 ' + hm(new Date(t.rise));
      if (t.set > now) return '日落 ' + hm(new Date(t.set));
    }
    return '';
  }
  var clock = hero && hero.querySelector('[data-hud-time]');
  function tick() {
    var now = new Date();
    Site.roll(clock, hm(now), !clock.textContent);
    if (place) fill('[data-hud-sun]', nextSun(+now));
  }
  if (clock) {
    tick();
    setInterval(tick, 10000);
  }

  function unavailable() {
    if (!card) return;
    status.textContent = '天气暂时不可用';
    fill('.now-mini-weather', '天气暂不可用');
    retry.hidden = false;
  }
  function locate() {
    if (card) {
      retry.hidden = true;
      status.textContent = '正在获取天气…';
      fill('.now-mini-weather', '天气加载中');
    }
    var tz = '';
    try { tz = Intl.DateTimeFormat().resolvedOptions().timeZone || ''; } catch (e) { /* old browser */ }
    Site.daylight.locate(source, tz).then(function (where) {
      if (where || !ownerZone) return where;
      tz = ownerZone;
      return Site.daylight.locate(source, tz);
    }).then(function (where) {
      if (!where) { unavailable(); return; }
      place = where;
      if (clock) {
        tick();
        fill('[data-hud-city]', place.city);
      }
      var local = ownerZone && tz === ownerZone;
      var city = local ? owner.querySelector('.now-location span').textContent : place.city;
      fill('[data-w-city]', city);
      if (local) fill('[data-w-source]', city + '当地天气');
      if (card) card.dataset.local = String(!!local);
      if (card) fill('[data-w-label]', local ? city + '天气' : '你那边 · ' + city);
      weather();
    });
  }

  /* WMO weather codes, as Open-Meteo reports them: the words, the kind of sky (its gradient, in home.css) and what
     moves in it (sky.js) — how cloudy, how hard it rains or snows, and whether there is sleet, hail or lightning */
  var WX = {
    0: ['晴', 'clear', { cloud: 0 }], 1: ['大致晴朗', 'clear', { cloud: 0.2 }], 2: ['多云', 'cloudy', { cloud: 0.55 }], 3: ['阴', 'overcast', { cloud: 1 }],
    45: ['有雾', 'fog', { cloud: 0.3, fog: 0.8 }], 48: ['雾凇', 'fog', { cloud: 0.3, fog: 0.95 }],
    51: ['小毛毛雨', 'drizzle', { cloud: 0.8, rain: 0.3, drizzle: true }], 53: ['毛毛雨', 'drizzle', { cloud: 0.85, rain: 0.5, drizzle: true }],
    55: ['较强毛毛雨', 'drizzle', { cloud: 0.9, rain: 0.75, drizzle: true }],
    56: ['冻毛毛雨', 'sleet', { cloud: 0.9, rain: 0.4, drizzle: true, sleet: true }], 57: ['强冻毛毛雨', 'sleet', { cloud: 0.9, rain: 0.7, drizzle: true, sleet: true }],
    61: ['小雨', 'rain', { cloud: 0.9, rain: 0.4 }], 63: ['中雨', 'rain', { cloud: 0.95, rain: 0.7 }], 65: ['大雨', 'heavy-rain', { cloud: 1, rain: 1 }],
    66: ['冻雨', 'sleet', { cloud: 0.95, rain: 0.5, sleet: true }], 67: ['强冻雨', 'sleet', { cloud: 1, rain: 0.9, sleet: true }],
    71: ['小雪', 'snow', { cloud: 0.85, snow: 0.35 }], 73: ['中雪', 'snow', { cloud: 0.9, snow: 0.65 }], 75: ['大雪', 'snow', { cloud: 1, snow: 1 }],
    77: ['米雪', 'snow', { cloud: 0.9, snow: 0.45 }],
    80: ['阵雨', 'rain', { cloud: 0.75, rain: 0.5 }], 81: ['较强阵雨', 'rain', { cloud: 0.85, rain: 0.75 }], 82: ['强阵雨', 'heavy-rain', { cloud: 1, rain: 1 }],
    85: ['阵雪', 'snow', { cloud: 0.8, snow: 0.5 }], 86: ['强阵雪', 'snow', { cloud: 0.95, snow: 1 }],
    95: ['雷阵雨', 'storm', { cloud: 1, rain: 0.8, storm: true }], 96: ['雷阵雨伴有冰雹', 'storm', { cloud: 1, rain: 0.7, storm: true, hail: true }],
    99: ['强雷阵雨伴有冰雹', 'storm', { cloud: 1, rain: 1, storm: true, hail: true }],
  };
  var BEAUFORT = [1, 6, 12, 20, 29, 39, 50, 62, 75, 89, 103, 118];
  function force(kmh) { var n = 0; while (n < BEAUFORT.length && kmh >= BEAUFORT[n]) n++; return n; }
  function windName(kmh, from) {
    var f = force(kmh);
    return f ? ['北', '东北', '东', '东南', '南', '西南', '西', '西北'][Math.round((from || 0) / 45) % 8] + '风 ' + f + ' 级' : '无风';
  }
  /* the weather in words and as a sky. Open-Meteo has no code for a typhoon, so the wind decides: at force 12
     (118 km/h, the line for 台风 in Chinese forecasts) the sky becomes a typhoon's; from force 8 it says 大风 */
  function sky(code, day, wind) {
    var e = WX[Number(code)] || ['', 'cloudy', { cloud: 0.5 }], fx = {}, k;
    for (k in e[2]) fx[k] = e[2][k];
    var text = e[0], kind = e[1], f = force(Number(wind) || 0);
    if (kind === 'clear' || kind === 'cloudy') kind += day ? '-day' : '-night';
    if (f >= 12) { kind = 'typhoon'; text = '台风级大风' + (fx.rain ? ' · ' + text : ''); fx.cloud = 1; fx.rain = Math.max(fx.rain || 0, 0.85); }
    else if (f >= 8) text = (text ? text + ' · ' : '') + '大风';
    return { text: text, kind: kind, fx: fx };
  }
  /* a sky to look at without waiting for the weather: ?sky=typhoon (or clear, cloudy, overcast, fog, drizzle, rain,
     heavy-rain, sleet, snow, storm, hail, gale), and &night=1. It changes only what this page shows */
  var SAMPLE = { clear: [0, 8], cloudy: [2, 12], overcast: [3, 14], fog: [45, 4], drizzle: [53, 10], rain: [63, 18], 'heavy-rain': [65, 30], sleet: [66, 16],
    snow: [73, 12], storm: [95, 34], hail: [99, 40], gale: [3, 70], typhoon: [65, 135] };
  function sample(w) {
    var q = /[?&]sky=([\w-]+)/.exec(location.search), s = q && SAMPLE[q[1]];
    if (!s) return w;
    var o = {}, k;
    for (k in w) o[k] = w[k];
    o.code = s[0]; o.wind = s[1]; o.dir = 300; o.day = /[?&]night=1/.test(location.search) ? 0 : 1;
    return o;
  }
  /* The animated sky behind the forecast stays quiet enough to read over. */
  function paint(el, s, w, alt) {
    if (!el || !Site.sky) return;
    var c = el.querySelector('.w-sky-fx');
    var p = c && (c._sky || (c._sky = Site.sky.create(c)));
    if (!p) return;
    var st = { night: w.day === 0, wind: Number(w.wind) || 0, windDir: w.dir, sunAlt: alt, south: place.lat < 0, cloud: 0, rain: 0, snow: 0, fog: 0 };
    for (var k in s.fx) st[k] = s.fx[k];
    st.rain *= 0.5; st.snow *= 0.5;
    p.set(st);
  }
  /* Reuse one forecast when moving between the two pages. */
  function weather() {
    var key = place.lat + ',' + place.lon, cached = null;
    try { cached = JSON.parse(localStorage.getItem('hud-weather-5') || 'null'); } catch (e) { /* no storage */ }
    if (cached && cached.temp != null && cached.k === key && Date.now() - cached.at < 20 * 60000) { showWeather(cached); return; }
    var ctrl = window.AbortController ? new AbortController() : null;
    var timer = setTimeout(function () { if (ctrl) ctrl.abort(); }, 6000);
    /* now, and the next seven days (today first), in one request; the days are dated by the visitor's own calendar */
    fetch('https://api.open-meteo.com/v1/forecast?latitude=' + place.lat + '&longitude=' + place.lon +
      '&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,wind_speed_10m,wind_direction_10m' +
      '&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,wind_speed_10m_max&timezone=auto&forecast_days=7',
      { signal: ctrl ? ctrl.signal : undefined, priority: 'low' }).then(function (r) {
      if (!r.ok) throw new Error('Weather unavailable');
      return r.json();
    }).then(function (j) {
      if (!j.current || !Number.isFinite(j.current.temperature_2m)) throw new Error('Missing temperature');
      var c = j.current, dl = j.daily || {}, at = function (k, i) { return dl[k] ? dl[k][i] : null; };
      var days = (dl.time || []).map(function (t, i) {
        return { date: t, code: at('weather_code', i), hi: at('temperature_2m_max', i), lo: at('temperature_2m_min', i), rain: at('precipitation_probability_max', i), wind: at('wind_speed_10m_max', i) };
      }).filter(function (d) { return d.hi != null && d.lo != null; });
      var w = { k: key, at: Date.now(), temp: c.temperature_2m, feel: c.apparent_temperature, rh: c.relative_humidity_2m, code: c.weather_code, day: c.is_day,
        wind: c.wind_speed_10m, dir: c.wind_direction_10m, hi: days[0] && days[0].hi, lo: days[0] && days[0].lo, days: days };
      try { localStorage.setItem('hud-weather-5', JSON.stringify(w)); } catch (e) { /* no storage */ }
      showWeather(w);
    }).catch(unavailable).finally(function () { clearTimeout(timer); });
  }
  function deg(v) { return Math.round(v) + '°'; }
  /* the sky's look: its kind, night, and dawn or dusk (the sun within 6° of the horizon, for a clear or cloudy sky) */
  function dress(el, s, w, alt) {
    el.setAttribute('data-sky', s.kind);
    el.toggleAttribute('data-night', w.day === 0);
    el.toggleAttribute('data-dusk', /^(clear|cloudy)/.test(s.kind) && alt > -6 && alt < 6);
  }
  function showWeather(real) {
    var w = sample(real), t = Number(w.temp);
    if (w.temp == null || !isFinite(t)) return;
    fill('[data-hud-temp]', Math.round(t) + '°C');
    var s = sky(w.code, w.day !== 0, w.wind);
    var alt = Site.daylight.sunAlt(Date.now(), place.lat, place.lon);
    if (card) {
      fill('.now-mini-weather', (card.dataset.local === 'true' ? '' : place.city + ' ') + s.text + ' ' + deg(t));
      fill('[data-w-temp]', deg(t));
      fill('[data-w-sky]', s.text);
      fill('[data-w-range]', w.lo != null && w.hi != null ? deg(w.lo) + ' / ' + deg(w.hi) : '');
      card.querySelector('.weather-status').hidden = true;
      card.querySelector('.now-forecast').hidden = false;
      dress(card, s, w, alt);
      paint(card, s, w, alt);
    }
    week(w, s, alt);
  }

  /* The weather pill or the blog strip opens the seven-day forecast. */
  var weekDialog = document.querySelector('[data-w-week]');
  var weekList = document.querySelector('[data-w-days]');
  var weekButton = document.querySelector('[data-w-week-open]');
  /* small line icons, one for each kind of sky (the days are all drawn by daylight) */
  var CLOUD = '<path d="M7.2 17.5h9.6a3.6 3.6 0 0 0 .5-7.16A5.2 5.2 0 0 0 7.3 11a3.27 3.27 0 0 0-.1 6.5z"/>';
  var UP = '<path d="M7.2 14h9.6a3.6 3.6 0 0 0 .5-7.16A5.2 5.2 0 0 0 7.3 7.5a3.27 3.27 0 0 0-.1 6.5z"/>';
  var ICON = {
    'clear-day': '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2.2M12 19.3v2.2M2.5 12h2.2M19.3 12h2.2M5.3 5.3l1.5 1.5M17.2 17.2l1.5 1.5M5.3 18.7l1.5-1.5M17.2 6.8l1.5-1.5"/>',
    'cloudy-day': '<circle cx="8.5" cy="8.5" r="3"/><path d="M8.5 2.8v1.4M2.8 8.5h1.4M4.5 4.5l1 1M12.5 4.5l-1 1"/><path d="M9.4 19h8.4a3.2 3.2 0 0 0 .4-6.37 4.6 4.6 0 0 0-8.9.9 2.9 2.9 0 0 0 .1 5.47z"/>',
    overcast: CLOUD,
    fog: '<path d="M4 8h16M2.5 12h19M4 16h16M7 20h10"/>',
    drizzle: UP + '<path d="M9 17v1.2M12 18.5v1.2M15 17v1.2M10.5 21v.6M13.5 21v.6"/>',
    rain: UP + '<path d="M8.5 16.8l-1 3M12.5 16.8l-1 3M16.5 16.8l-1 3"/>',
    'heavy-rain': UP + '<path d="M7.5 16.5l-1.4 4.4M10.7 16.5l-1.4 4.4M13.9 16.5l-1.4 4.4M17.1 16.5l-1.4 4.4"/>',
    sleet: UP + '<path d="M9 16.8l-1 3M15 16.8l-1 3M12 18h.01M11 21.5h.01M16.5 21h.01"/>',
    snow: UP + '<path d="M8.5 18h.01M12 20h.01M15.5 18h.01M10 21.5h.01M14 21.5h.01"/>',
    storm: UP + '<path d="M12.8 14.5l-2.3 3.6h3l-2.3 3.6"/>',
    /* the typhoon sign of weather maps: an eye and two hooked arms */
    typhoon: '<circle cx="12" cy="12" r="2.6"/><path d="M14.6 12A6.6 6.6 0 0 0 8 5.4c-1.7 0-3.1.5-4.2 1.4M9.4 12A6.6 6.6 0 0 0 16 18.6c1.7 0 3.1-.5 4.2-1.4"/>',
  };
  function icon(kind) { return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + (ICON[kind] || CLOUD) + '</svg>'; }
  function week(w, s, alt) {
    if (!weekDialog || !weekList || !weekButton || !weekDialog.showModal || !w.days || w.days.length < 2) return;
    dress(weekDialog, s, w, alt);
    paint(weekDialog, s, w, alt);
    fill('[data-w-week-temp]', deg(w.temp));
    fill('[data-w-week-sky]', s.text + (w.lo != null && w.hi != null ? '  ' + deg(w.lo) + ' / ' + deg(w.hi) : ''));
    fill('[data-w-details]', [
      w.feel != null && '体感 ' + deg(w.feel),
      w.rh != null && '湿度 ' + Math.round(w.rh) + '%',
      w.wind != null && windName(w.wind, w.dir),
    ].filter(Boolean).join(' · '));
    /* one scale for the whole week, so the bars can be read against each other */
    var lo = Math.min.apply(null, w.days.map(function (d) { return d.lo; }));
    var hi = Math.max.apply(null, w.days.map(function (d) { return d.hi; }));
    var range = Math.max(1, hi - lo), frac = function (v) { return Math.max(0, Math.min(1, (v - lo) / range)).toFixed(3); };
    weekList.innerHTML = w.days.map(function (d, i) {
      var day = sky(d.code, true, d.wind), t = [day.text, day.kind], p = String(d.date).split('-');
      var name = i === 0 ? '今天' : i === 1 ? '明天' : '周' + WEEK[new Date(+p[0], p[1] - 1, +p[2]).getDay()];
      var rain = d.rain != null && d.rain >= 20 ? '<small class="num">' + Math.round(d.rain) + '%</small>' : '';
      var dot = i === 0 && !isNaN(Number(w.temp)) ? '<b class="w-day-now" style="--x:' + frac(w.temp) + '"></b>' : '';
      return '<li class="w-day"><span class="w-day-name">' + name + '<small class="num">' + (+p[1]) + '/' + (+p[2]) + '</small></span>' +
        '<span class="w-day-icon">' + icon(t[1]) + rain + '</span><span class="w-day-sky">' + (t[0] || '—') + '</span>' +
        '<span class="w-day-lo num">' + deg(d.lo) + '</span>' +
        '<span class="w-day-bar"><i style="--l:' + frac(d.lo) + ';--r:' + (1 - frac(d.hi)).toFixed(3) + '"></i>' + dot + '</span>' +
        '<span class="w-day-hi num">' + deg(d.hi) + '</span></li>';
    }).join('');
    weekButton.hidden = false;
    weekButton.parentNode.classList.add('has-week');
  }
  if (weekDialog && weekDialog.showModal && weekButton) {
    weekButton.addEventListener('click', function () { weekDialog.showModal(); });
    /* closed by its button, by Esc (the browser's own), or by a click outside it */
    weekDialog.addEventListener('click', function (e) {
      if (e.target === weekDialog || e.target.closest('[data-w-week-close]')) weekDialog.close();
    });
    weekDialog.addEventListener('close', function () { weekButton.focus({ preventScroll: true }); });
  }

  if (retry) retry.addEventListener('click', locate);
  locate();
})();
