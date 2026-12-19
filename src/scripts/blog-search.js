(function () {
  'use strict';
  var search = document.querySelector('.bh-search-toggle'), input = document.querySelector('#bh-q');
  function showSearch(open) {
    search.setAttribute('aria-expanded', String(open));
    (open ? input : search).focus();
  }
  search.addEventListener('click', function () { showSearch(search.getAttribute('aria-expanded') !== 'true'); });
  input.addEventListener('keydown', function (e) {
    if (e.key === 'Escape' && !input.value && search.offsetWidth) showSearch(false);
  });
})();
