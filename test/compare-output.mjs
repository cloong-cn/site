// Compression streams are implementation-specific. Check their contents, plus
// the complete list of outputs and uncompressed bytes, including hashed assets.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { brotliDecompressSync, gunzipSync } from 'node:zlib';
import assert from 'node:assert/strict';

const [left, right] = process.argv.slice(2);
function files(dir) {
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter(f => f.isFile()).map(f => join(f.parentPath || f.path, f.name).slice(dir.length + 1)).sort();
}
const names = files(left);
assert.deepEqual(names, files(right));
for (const file of names) {
  const a = readFileSync(join(left, file)), b = readFileSync(join(right, file));
  const decode = file.endsWith('.br') ? brotliDecompressSync : file.endsWith('.gz') ? gunzipSync : null;
  if (decode) {
    const raw = readFileSync(join(left, file.slice(0, -3)));
    assert.ok(raw.equals(decode(a)) && raw.equals(decode(b)), file);
  } else assert.ok(a.equals(b), file);
}
console.log('Output parity:', names.length, 'files');
