// Freeze the same two weights as scripts/fonts.mjs once in CI. These TTFs
// are private inputs to the Rust publisher, never browser-facing assets.
import { readFile, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { createHash } from 'node:crypto';
import subset from 'subset-font';

export async function prepareFonts(out) {
  const require = createRequire(import.meta.resolve('subset-font'));
  const font = await require('fontverter').convert(await readFile('src/fonts/source/NotoSansSC-VF.woff2'), 'truetype');
  const chars = [];
  for (const [first, last] of [[0x2e80, 0x9fff], [0xf900, 0xfaff], [0xfe30, 0xfe4f], [0xff00, 0xffef]]) {
    for (let i = first; i <= last; i++) chars.push(String.fromCharCode(i));
  }
  const digest = createHash('sha256');
  for (const weight of [400, 600]) {
    const bytes = await subset(font, chars.join(''), {
      targetFormat: 'truetype', variationAxes: { wght: weight },
    });
    digest.update(bytes);
    await writeFile(out + '/sc-' + weight + '.ttf', bytes);
  }
  return digest.digest('hex');
}
