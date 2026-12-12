/* Shared by the home weather pill and the blog's Now card. */
export function weekDialog() {
  return `<dialog class="w-week w-weather" data-w-week data-sky="none" aria-labelledby="w-week-title">
<div class="w-sky" aria-hidden="true"><canvas class="w-sky-fx"></canvas></div>
<div class="w-week-in">
<header class="w-week-head">
<div><p class="w-week-title" id="w-week-title"><span data-w-city></span> · 近 7 天</p><p class="w-week-now"><span class="num" data-w-week-temp></span><span data-w-week-sky></span></p>
<p class="w-week-details" data-w-details></p></div>
<button class="w-week-close" type="button" data-w-week-close aria-label="关闭"><svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M2 2l10 10M12 2 2 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg></button>
</header>
<ol class="w-days" data-w-days></ol>
<p class="w-week-src"><span data-w-source>按你浏览器的时区推断城市</span> · 天气数据 Open-Meteo</p>
</div>
</dialog>`;
}
