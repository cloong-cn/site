import test from 'node:test';
import assert from 'node:assert/strict';
import worker from '../deploy/visitor-location.mjs';

test('Only a rounded city and timezone leave the Worker, with no shared cache', async () => {
  const req = new Request('https://example.org/visitor-location.json');
  assert.deepEqual(await (await worker.fetch(req)).json(), {});
  req.cf = { city: 'Osaka', timezone: 'Asia/Tokyo', latitude: '34.69', longitude: '135.502', asn: 123 };
  const response = await worker.fetch(req);
  assert.match(response.headers.get('cache-control'), /no-store/);
  assert.deepEqual(await response.json(), { city: 'Osaka', zone: 'Asia/Tokyo', lat: 34.7, lon: 135.5 });
  req.cf.latitude = '91';
  assert.deepEqual(await (await worker.fetch(req)).json(), {});
  assert.equal((await worker.fetch(new Request('https://example.org/'))).status, 404);
});
