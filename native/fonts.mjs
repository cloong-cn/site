// Build reusable variable-weight shards once. CSS unicode-range keeps unused
// shards off the network and allows immutable caching across releases.
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import subset from 'subset-font';

export async function fontFaces(emit) {
  const require = createRequire(import.meta.resolve('subset-font'));
  const font = await require('fontverter').convert(await readFile('src/fonts/source/NotoSansSC-VF.woff2'), 'truetype');
  const chars = new Set();
  // Group frequent characters before uncommon ones using the GB2312 level-one list.
  const decoder = new TextDecoder('gb18030');
  for (let i = 0xb0; i <= 0xd7; i++) {
    for (let j = 0xa1; j <= 0xfe; j++) chars.add(decoder.decode(Uint8Array.of(i,j)));
  }
  for (const [first,last] of [[0x3000,0x303f],[0xff01,0xff60],[0x4e00,0x9fff],[0x3400,0x4dbf]]) {
    for (let i=first; i<=last; i++) chars.add(String.fromCharCode(i));
  }
  const all = [...chars];
  let css = '';
  for (let i=0; i<all.length; i+=512) {
    const group = all.slice(i,i+512);
    const ranges = [];
    for (const code of group.map(c=>c.codePointAt(0)).sort((a,b)=>a-b)) {
      const last = ranges.at(-1);
      if (last && code === last[1]+1) last[1] = code;
      else ranges.push([code,code]);
    }
    const unicode = ranges.map(([a,b])=>'U+'+a.toString(16)+(a===b?'':'-'+b.toString(16))).join(',');
    const bytes = await subset(font, group.join(''), {targetFormat:'woff2'});
    const file = await emit('fonts/sc-'+i+'.woff2', bytes);
    css += '@font-face{font-family:"Noto Sans SC Web";font-weight:100 900;font-display:swap;src:url(/assets/'+file+') format("woff2");unicode-range:'+unicode+'}\n';
  }
  return css;
}
