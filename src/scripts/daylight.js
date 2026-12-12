/* The home page uses the visitor's location, the blog uses the author's.
   Both look up city coordinates in the site's time-zone table. */
(function () {
  'use strict';
  var Site = (window.Site = window.Site || {});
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

  Site.daylight = { locate: locate, dayOf: dayOf, sunAlt: sunAlt };
})();
