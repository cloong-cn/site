// Bind to <proxied-host>/visitor-location.json (or a dedicated Cloudflare Custom Domain).
// Never put visitor data in shared caches.
export default {
  async fetch(request) {
    const headers = {
      'Cache-Control': 'private, no-store',
      'CDN-Cache-Control': 'no-store',
      'Access-Control-Allow-Origin': '*',
    };
    if (request.method !== 'GET' || new URL(request.url).pathname !== '/visitor-location.json') {
      return new Response(null, { status: 404, headers });
    }
    const cf = request.cf || {};
    const lat = Number(cf.latitude), lon = Number(cf.longitude);
    const valid = cf.city && cf.timezone && cf.latitude != null && cf.longitude != null &&
      cf.latitude !== '' && cf.longitude !== '' && Math.abs(lat) <= 90 && Math.abs(lon) <= 180;
    return Response.json(valid ? {
      city: cf.city, zone: cf.timezone,
      lat: Math.round(lat * 10) / 10, lon: Math.round(lon * 10) / 10,
    } : {}, { headers });
  },
};
