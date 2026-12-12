/* Keep optional article tools off the initial loading path. The build supplies
   fingerprinted URLs, also relative to the page in an offline preview. */
(function () {
  'use strict';
  var article = document.querySelector('article.article');
  if (!article) return;

  function loader(src) {
    var pending;
    return function load() {
      if (!pending) pending = new Promise(function (resolve, reject) {
        var script = document.createElement('script');
        script.src = src;
        script.onload = resolve;
        script.onerror = function () {
          script.remove();
          pending = null; /* allow another attempt on the next interaction */
          reject(new Error('Script failed: ' + src));
        };
        document.head.appendChild(script);
      });
      return pending;
    };
  }
  function near(nodes, load) {
    if (!nodes.length) return;
    if (!window.IntersectionObserver) { load(); return; }
    var observer = new IntersectionObserver(function (entries) {
      if (!entries.some(function (entry) { return entry.isIntersecting; })) return;
      observer.disconnect();
      load();
    }, { rootMargin: '900px 0px' });
    nodes.forEach(function (node) { observer.observe(node); });
  }
  function ignore() { /* background warm-up, keep native controls on failure */ }

  if (article.dataset.mediaSrc) {
    var media = loader(article.dataset.mediaSrc);
    var ready = false;
    function warmMedia() { media().then(function () { ready = true; }, ignore); }
    near(article.querySelectorAll('.prose .media'), warmMedia);
    /* A fast jump from the outline can beat the observer. Forward the first
       image click once the viewer is ready, leaving native video controls alone. */
    article.addEventListener('click', function (e) {
      if (ready || e.defaultPrevented || e.target.closest('a, button, video')) return;
      var image = e.target.closest('.media.is-image, .media.is-raw');
      if (!image) return;
      media().then(function () {
        ready = true;
        image.click();
      }, function () { Site.toast('图片查看器加载失败，请重试', false); });
    });
  }
  if (article.dataset.commentsSrc) {
    var comments = loader(article.dataset.commentsSrc);
    function discussion() { comments().catch(ignore); }
    function directLink() { if (/^#comment/.test(location.hash)) discussion(); }
    directLink();
    window.addEventListener('hashchange', directLink);
    near(article.querySelectorAll('.article-foot'), discussion);
  }

  var button = article.querySelector('[data-share]');
  if (!button) return;
  var share = loader(article.dataset.shareSrc);
  function warmShare() { share().catch(ignore); }
  button.addEventListener('pointerenter', warmShare, { once: true });
  button.addEventListener('focus', warmShare, { once: true });
  button.addEventListener('click', function () {
    if (Site.toggleShare) { Site.toggleShare(); return; }
    if (button.hasAttribute('aria-busy')) return;
    button.setAttribute('aria-busy', 'true');
    share().then(function () { Site.toggleShare(); }, function () {
      Site.toast('分享菜单加载失败，请重试', false);
    }).finally(function () { button.removeAttribute('aria-busy'); });
  });
  function selection() {
    var selected = window.getSelection();
    if (!selected || selected.isCollapsed || !article.contains(selected.anchorNode)) return;
    share().then(function () { document.removeEventListener('selectionchange', selection); }, ignore);
  }
  document.addEventListener('selectionchange', selection);
})();
