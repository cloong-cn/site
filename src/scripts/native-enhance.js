// Optional progressive enhancement. Text, headings and links work without scripts.
(function () {
  'use strict';
  if (window.SiteHighlight) document.querySelectorAll('.prose pre > code:not(.hljs)').forEach(function (code) {
    var lang = code.dataset.info || code.className.replace(/^language-/, '');
    code.parentNode.outerHTML = window.SiteHighlight.codeBlock(code.textContent.replace(/\n$/, ''), lang);
  });
  if (window.katex) document.querySelectorAll('.prose .math').forEach(function (node) {
    window.katex.render(node.textContent, node, { displayMode: node.classList.contains('display'), throwOnError: false, trust: false });
  });
})();
