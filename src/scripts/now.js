/* Blog index: a clock and the path of the sun in the author's time zone. */
(function () {
  'use strict';
  var card = document.querySelector('[data-w-time]');
  if (!card) return;
  var zone = card.getAttribute('data-tz');
  var Site = window.Site, daylight = Site.daylight, mine = null, DAY = 86400000;
  var clock = card.querySelector('[data-w-clock]');
  var arcDone = card.querySelector('.w-arc-done');
  var arcSun = card.querySelector('.w-arc-sun');
  var light = card.querySelector('.now-sun');

  function pad(n) { return (n < 10 ? '0' : '') + n; }
  /* the wall clock in a time zone, as minutes ahead of UTC (null for a name this browser does not know) */
  function offsetIn(tz, now) {
    try {
      var p = {};
      new Intl.DateTimeFormat('en-US', { timeZone: tz, hourCycle: 'h23', year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric' })
        .formatToParts(new Date(now)).forEach(function (x) { p[x.type] = x.value; });
      return Math.round((Date.UTC(+p.year, p.month - 1, +p.day, p.hour % 24, +p.minute) - Math.floor(now / 60000) * 60000) / 60000);
    } catch (e) { return null; }
  }
  function hmAt(t, off) { var d = new Date(t + off * 60000); return pad(d.getUTCHours()) + ':' + pad(d.getUTCMinutes()); }
  function apart(off) {
    var d = off + new Date().getTimezoneOffset(), a = Math.abs(d), h = Math.floor(a / 60), m = a % 60;
    if (!d) return '和你同一时区';
    return (d > 0 ? '比你那边快 ' : '比你那边慢 ') + (h ? h + ' 小时' : '') + (m ? (h ? ' ' : '') + m + ' 分' : '');
  }

  /* the time card's chart: the day from midnight to midnight across, the sun's real height up — one scale for every
     day of the year, so a winter noon stands lower than a summer one. The chart is wide and low (300×64, blog.mjs), so
     it stays short however wide the card grows: the horizon is at y=32; straight up (+90°) is y=2 and straight down
     (−90°) y=62, so nothing is ever cut off */
  var arcTrack = card.querySelector('.w-arc-track');
  var GROUND = 32, SAMPLES = 144, curveKey = '', curve = [];
  function ax(f) { return 6 + 288 * f; }
  function ay(alt) { return GROUND - alt / 3; }
  function pathOf(pts) { return pts.length ? 'M' + pts.map(function (p) { return p[0].toFixed(1) + ' ' + p[1].toFixed(1); }).join('L') : ''; }
  function drawSun(now, off) {
    var w = new Date(now + off * 60000), start = Date.UTC(w.getUTCFullYear(), w.getUTCMonth(), w.getUTCDate()) - off * 60000;
    if (curveKey !== start + ',' + mine.lat + ',' + mine.lon) {
      curveKey = start + ',' + mine.lat + ',' + mine.lon;
      curve = [];
      for (var i = 0; i <= SAMPLES; i++) curve.push([ax(i / SAMPLES), ay(daylight.sunAlt(start + i * DAY / SAMPLES, mine.lat, mine.lon))]);
      arcTrack.setAttribute('d', pathOf(curve));
    }
    var f = (now - start) / DAY, alt = daylight.sunAlt(now, mine.lat, mine.lon), sun = [ax(f), ay(alt)];
    /* the daylight walked so far: the curve above the horizon, from sunrise up to now */
    var done = curve.filter(function (p, i) { return i / SAMPLES <= f && p[1] < GROUND; });
    if (alt > 0) done.push(sun);
    arcDone.setAttribute('d', pathOf(done));
    card.classList.toggle('is-night', alt < -0.833); /* the sun's top edge under the horizon */
    arcSun.setAttribute('cx', sun[0].toFixed(1));
    arcSun.setAttribute('cy', sun[1].toFixed(1));
  }
  var WEEK = '日一二三四五六';
  function dateAt(t, off) {
    var d = new Date(t + off * 60000);
    return d.getUTCFullYear() + '年' + (d.getUTCMonth() + 1) + '月' + d.getUTCDate() + '日 周' + WEEK[d.getUTCDay()];
  }

  function tick() {
    var now = Date.now(), off = offsetIn(zone, now);
    if (off == null) return;
    var value = hmAt(now, off);
    Site.roll(clock, value, card.hidden);
    var mini = document.querySelector('[data-mini-time]');
    mini.textContent = value;
    mini.parentNode.hidden = false;
    card.querySelector('[data-w-date]').textContent = dateAt(now, off);
    card.querySelector('[data-w-diff]').textContent = apart(off);
    card.hidden = false;
    if (!mine) return;
    drawSun(now, off);
    var times = daylight.dayOf(now, 0, mine, off);
    card.querySelector('[data-w-rise]').textContent = times ? '日出 ' + hmAt(times.rise, off) : '';
    card.querySelector('[data-w-set]').textContent = times ? '日落 ' + hmAt(times.set, off) : '';
    light.hidden = false;
  }

  tick();
  if (card.hidden) return;
  daylight.locate(card.getAttribute('data-tz-src'), zone).then(function (where) {
    mine = where;
    if (mine) tick();
  });
  /* Align the clock with changes of the minute, also after the tab has been asleep. */
  function schedule() {
    setTimeout(function () { tick(); schedule(); }, 60000 - Date.now() % 60000);
  }
  schedule();
})();
