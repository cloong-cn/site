// Only this one-shot container sees all credentials. Never print them to compose logs.
import { randomBytes } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync, chownSync, renameSync } from 'node:fs';

const domain = process.env.BLOG_DOMAIN;
const local = domain === 'localhost';
const ingest = process.env.BLOG_INGEST === 'true';
if (!local && !/^(?:[a-z0-9][a-z0-9-]*\.)+[a-z]{2,}$/.test(domain)) throw Error('BLOG_DOMAIN 只接受域名');
if (local && ingest) throw Error('Grok 直推需要正式 HTTPS 域名');
const origin = local ? 'http://localhost:8080' : 'https://' + domain;
const read = file => readFileSync(file, 'utf8');
function save(file, value, uid = 0) {
  writeFileSync(file + '.new', value, { mode: 0o600 });
  chownSync(file + '.new', uid, uid);
  renameSync(file + '.new', file);
}
const secret = () => randomBytes(32).toString('hex');
if (!existsSync('/keys/state')) {
  if (existsSync('/dbconfig/password')) throw Error('缺少原始 keys 卷，请恢复备份');
  const password = randomBytes(24).toString('base64url');
  const hash = execFileSync('java', ['-jar', '/opt/blog.jar', 'hash-password'],
    { input: password + '\n' + password + '\n', encoding: 'utf8' }).trim();
  const totp = Array.from(randomBytes(32), n => 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'[n % 32]).join('');
  save('/keys/state', JSON.stringify({ password, hash, totp, path: '/editor-' + secret().slice(0, 32),
    root: secret(), admin: secret(), web: secret(), salt: secret(), ingest: secret() }));
}
const k = JSON.parse(read('/keys/state'));
save('/keys/login', `后台 ${origin}${k.path}/\n密码 ${k.password}\n验证器密钥 ${k.totp}\n`);
save('/keys/grok', ingest ? `BLOG_INGEST_URL=${origin}${k.path}/api/ingest/draft\nBLOG_INGEST_TOKEN=${k.ingest}\n` : '尚未启用 BLOG_INGEST\n');

// postgres:16-alpine runs init scripts as uid 70. Only the empty database runs schema.sql.
save('/dbconfig/password', k.root + '\n', 70);
save('/dbconfig/01-schema.sql', read('server/schema.sql'), 70);
save('/dbconfig/02-roles.sql', `ALTER ROLE blog_admin PASSWORD '${k.admin}';
ALTER ROLE blog_web PASSWORD '${k.web}';
`, 70);

const common = `site.origin=${origin}
db.host=db
db.name=blog
listen.host=127.0.0.1
`;
save('/adminconfig/origin', origin, 1000);
save('/adminconfig/service.properties', common + `db.user=blog_admin
db.password=${k.admin}
admin.path=${k.path}
${k.hash}
admin.totpSecret=${k.totp}
admin.cookieSecure=${!local}
ingest.token=${ingest ? k.ingest : ''}
`, 1000);
save('/commentsconfig/service.properties', common + `db.user=blog_web
db.password=${k.web}
security.ipSalt=${k.salt}
site.root=/srv/blog/live
`, 1000);
chownSync('/srv/blog', 1000, 1000);

// Serve a single hostname so a subdomain deployment never requests a certificate for www.blog.*.
const template = read('deploy/Caddyfile');
const block = template.slice(template.indexOf('\nyourname.dev {'));
save('/webconfig/Caddyfile', '{\n admin off\n}\n' + block
  .replace('yourname.dev', local ? 'http://localhost' : domain)
  .replaceAll('ADMIN_PATH', k.path.slice(1)));
