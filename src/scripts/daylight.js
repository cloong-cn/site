/* Match the visitor clock and weather on both landing pages. */
(function () {
  'use strict';
  var Site = (window.Site = window.Site || {});
  /* the wall clock in a time zone, as minutes ahead of UTC (null for a name this browser does not know) */
  function offsetIn(tz, now) {
    try {
      var p = {};
      new Intl.DateTimeFormat('en-US', { timeZone: tz, hourCycle: 'h23', year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric' })
        .formatToParts(new Date(now)).forEach(function (x) { p[x.type] = x.value; });
      return Math.round((Date.UTC(+p.year, p.month - 1, +p.day, p.hour % 24, +p.minute) - Math.floor(now / 60000) * 60000) / 60000);
    } catch (e) { return null; }
  }

  function city(v) {
    if (!v || typeof v.city !== 'string' || !v.city.trim() || v.city.length > 80 ||
        !Number.isFinite(v.lat) || Math.abs(v.lat) > 90 || !Number.isFinite(v.lon) || Math.abs(v.lon) > 180 ||
        typeof v.zone !== 'string' || !v.zone || offsetIn(v.zone, Date.now()) == null) return null;
    return { city: v.city.trim(), zone: v.zone, lat: Math.round(v.lat * 10) / 10, lon: Math.round(v.lon * 10) / 10, ip: true };
  }
  function lookup(url, ms) {
    var ctrl = window.AbortController ? new AbortController() : null;
    var timeout;
    var remote = fetch(url, { cache: 'no-store', credentials: 'omit', referrerPolicy: 'no-referrer', signal: ctrl && ctrl.signal })
      .then(function (r) { return r.ok ? r.json() : null; }).catch(function () { return null; });
    var limit = new Promise(function (done) {
      timeout = setTimeout(function () { if (ctrl) ctrl.abort(); done(null); }, ms);
    });
    return Promise.race([remote, limit]).finally(function () { clearTimeout(timeout); });
  }
  var pending;
  function visitor(src) {
    if (pending) return pending;
    var locUrl = document.documentElement.dataset.locSrc || '/visitor-location.json';
    pending = lookup(locUrl, 1500).then(function (data) {
      var edge = city(data);
      if (edge) return edge;
      // This request must originate in the visitor's browser, never a server-side proxy.
      return lookup('https://ipwho.is/?fields=success,city,latitude,longitude,timezone.id', 2500).then(function (v) {
        return v && v.success && v.timezone && city({ city: v.city, zone: v.timezone.id, lat: v.latitude, lon: v.longitude });
      });
    }).then(function (result) {
      if (result) return result;
      var zone = '';
      try { zone = Intl.DateTimeFormat().resolvedOptions().timeZone || ''; } catch (e) {}
      return locate(src, zone).then(function (where) {
        var result = where || {};
        result.zone = zone || 'UTC';
        return result;
      });
    });
    return pending;
  }
  var tableRequest;
  function locate(src, zone) {
    if (!tableRequest) tableRequest = fetch(src).then(function (response) { return response.json(); });
    return tableRequest.then(function (table) {
      var name = typeof table[zone] === 'string' ? table[zone] : zone;
      var coords = table[name];
      if (!Array.isArray(coords)) return null;
      return { lat: coords[0], lon: coords[1], city: name.split('/').pop().replace(/_/g, ' ') };
    }).catch(function () { tableRequest = null; return null; });
  }

  /* sunrise and sunset (formulas after Astronomy Answers, accurate to about a minute) */
  var RAD = Math.PI / 180, DAY = 86400000, J1970 = 2440588, J2000 = 2451545, OBL = RAD * 23.4397;
  function sunDay(date, lat, lon) {
    var lw = -lon * RAD, phi = lat * RAD;
    var d = date / DAY - 0.5 + J1970 - J2000;
    var n = Math.round(d - 0.0009 - lw / (2 * Math.PI));
    var ds = 0.0009 + lw / (2 * Math.PI) + n;
    var M = RAD * (357.5291 + 0.98560028 * ds);
    var L = M + RAD * (1.9148 * Math.sin(M) + 0.02 * Math.sin(2 * M) + 0.0003 * Math.sin(3 * M)) + RAD * 102.9372 + Math.PI;
    var dec = Math.asin(Math.sin(OBL) * Math.sin(L));
    var noon = J2000 + ds + 0.0053 * Math.sin(M) - 0.0069 * Math.sin(2 * L);
    var w = Math.acos((Math.sin(-0.833 * RAD) - Math.sin(phi) * Math.sin(dec)) / (Math.cos(phi) * Math.cos(dec)));
    if (isNaN(w)) return null; /* polar day or night */
    var toMs = function (j) { return (j + 0.5 - J1970) * DAY; };
    var set = J2000 + 0.0009 + (w + lw) / (2 * Math.PI) + n + 0.0053 * Math.sin(M) - 0.0069 * Math.sin(2 * L);
    return { rise: toMs(noon - (set - noon)), set: toMs(set) };
  }
  /* the sun's day k days from today, at a place: today by the visitor's calendar, or (off given) by that place's own */
  function dayOf(now, k, where, off) {
    var noon;
    if (off == null) { var day = new Date(now); day.setHours(12, 0, 0, 0); day.setDate(day.getDate() + k); noon = +day; }
    else { var w = new Date(now + off * 60000); noon = Date.UTC(w.getUTCFullYear(), w.getUTCMonth(), w.getUTCDate() + k, 12) - off * 60000; }
    return sunDay(noon, where.lat, where.lon);
  }
  /* how high the sun stands at a moment, in degrees above the horizon (below it: negative). The same formulas as
     sunDay above, carried on to the hour angle (as in SunCalc) */
  function sunAlt(t, lat, lon) {
    var d = t / DAY - 0.5 + J1970 - J2000, phi = lat * RAD;
    var M = RAD * (357.5291 + 0.98560028 * d);
    var L = M + RAD * (1.9148 * Math.sin(M) + 0.02 * Math.sin(2 * M) + 0.0003 * Math.sin(3 * M)) + RAD * 102.9372 + Math.PI;
    var dec = Math.asin(Math.sin(OBL) * Math.sin(L)), ra = Math.atan2(Math.sin(L) * Math.cos(OBL), Math.cos(L));
    var H = RAD * (280.16 + 360.9856235 * d) + lon * RAD - ra;
    return Math.asin(Math.sin(phi) * Math.sin(dec) + Math.cos(phi) * Math.cos(dec) * Math.cos(H)) / RAD;
  }

  Site.daylight = { visitor: visitor, offsetIn: offsetIn, locate: locate, dayOf: dayOf, sunAlt: sunAlt };
})();
