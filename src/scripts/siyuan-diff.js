/* Compare Markdown by line. Unique shared lines anchor long articles. A
   bounded LCS aligns repeated lines inside gaps, without a document-sized
   quadratic table. Oversized gaps remain visible as replacements. */
(function () {
  'use strict';
  function lines(text) { return text ? text.replace(/\r\n?/g, '\n').split('\n') : []; }

  function unique(rows, start, end) {
    var positions = new Map();
    for (var i = start; i < end; i++) {
      var text = rows[i];
      if (text) positions.set(text, positions.has(text) ? -1 : i);
    }
    return positions;
  }

  /* Longest increasing subsequence of the matching line numbers. */
  function anchors(a, b, start, left, right) {
    var old = unique(a, start, left), next = unique(b, start, right), tails = [];
    old.forEach(function (x, text) {
      var y = next.get(text);
      if (x < 0 || y == null || y < 0) return;
      var lo = 0, hi = tails.length;
      while (lo < hi) {
        var mid = (lo + hi) >> 1;
        if (tails[mid].y < y) lo = mid + 1;
        else hi = mid;
      }
      tails[lo] = { x: x, y: y, prev: tails[lo - 1] };
    });
    var result = [];
    for (var node = tails[tails.length - 1]; node; node = node.prev) result.push(node);
    return result.reverse();
  }

  window.Site.siyuan.diff = function (before, after) {
    var a = lines(before), b = lines(after), changes = [], removed = 0, added = 0;
    var budget = 1000000;
    function change(i, j, x, y) {
      if (i === x && j === y) return;
      changes.push({ oldStart: i, newStart: j, oldEnd: x, newEnd: y });
      removed += x - i;
      added += y - j;
    }
    function gap(i, j, x, y) {
      while (i < x && j < y && a[i] === b[j]) { i++; j++; }
      while (i < x && j < y && a[x - 1] === b[y - 1]) { x--; y--; }
      var width = y - j + 1, size = (x - i + 1) * width;
      if (i === x || j === y || size > budget) return change(i, j, x, y);
      budget -= size;
      var table = new Uint32Array(size);
      for (var r = x - 1; r >= i; r--) {
        for (var c = y - 1; c >= j; c--) {
          var k = (r - i) * width + c - j;
          table[k] = a[r] === b[c] ? 1 + table[k + width + 1] : Math.max(table[k + width], table[k + 1]);
        }
      }
      var u = i, v = j, firstRow = i, firstColumn = j;
      while (u < x && v < y) {
        var at = (u - firstRow) * width + v - firstColumn;
        if (a[u] === b[v]) {
          change(i, j, u, v);
          i = ++u;
          j = ++v;
        } else if (table[at + width] >= table[at + 1]) u++;
        else v++;
      }
      change(i, j, x, y);
    }

    var start = 0, x = a.length, y = b.length;
    while (start < x && start < y && a[start] === b[start]) start++;
    while (start < x && start < y && a[x - 1] === b[y - 1]) { x--; y--; }
    var i = start, j = start;
    if ((x - start) * (y - start) > 100000) {
      anchors(a, b, start, x, y).forEach(function (pair) {
        gap(i, j, pair.x, pair.y);
        i = pair.x + 1;
        j = pair.y + 1;
      });
    }
    gap(i, j, x, y);
    return { before: a, after: b, changes: changes, removed: removed, added: added };
  };
})();
