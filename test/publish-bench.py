"""Run from the repository root. Use a private staging area and compare every output byte."""
from datetime import date, timedelta
from pathlib import Path
import hashlib
import json
import os
import random
import re
import subprocess
import tempfile
import xml.etree.ElementTree as ET

def hashes(root):
    return {str(p.relative_to(root)): hashlib.sha256(p.read_bytes()).digest()
            for p in root.rglob('*') if p.is_file()}

def run(root, name, previous=None, full=False, engine="node", expect_local=None):
    env = dict(os.environ, CONTENT_DIR=str(root), OUT_DIR=str(root / name), GALLERY_DIR=str(root / 'empty'),
               BLOG_ORIGIN='https://example.org', SOURCE_DATE_EPOCH='1790812800', SITE_PUBLISH='1', SITE_PREVIOUS=str(previous or ''),
               SITE_FULL_BUILD='1' if full else '', SITE_CACHE_DIR=str(root / ('private-' + engine)))
    command = ['engine/target/release/site-build'] if engine == 'rust' else ['node', 'scripts/build.mjs']
    result = subprocess.check_output(command, env=env, text=True)
    if expect_local is not None:
        assert ('Rust single edit:' in result) == expect_local, (name, result[-300:])
    print(name, *[line for line in result.splitlines() if line.startswith(('复用', 'built', 'Rust single edit:'))], flush=True)
    return root / name

def generate(root, n):
    print(n, flush=True)
    blog = root / 'blog'
    blog.mkdir(parents=True)
    (root / 'empty').mkdir()
    rng = random.Random(41)
    words = '网站 发布 用户 访问 数据 库 系统 缓存 程序 网络 设计 语言 工作 性能 经验 总结 文章 目录 配置 服务 开发 测试 示例 图片 代码 需求 管理 项目 数据库 应用 处理 问题 解决 优化 效率 时间 页面 设计 实践 方法 结构'.split()

    def sentence():
        return ''.join(rng.choices(words, k=14))

    for i in range(n):
        body = '\n\n'.join('## ' + sentence()[:8] + '\n\n' + ''.join(sentence() + '。' for _ in range(7)) for _ in range(5))
        day = date(2026, 10, 1) - timedelta(days=i)
        (blog / f'post-{i}.md').write_text(f'---\ntitle: {sentence()[:15]} {i}\ndate: {day}\ntags: [开发, {rng.choice(words)}]\n---\n\n{body}')
    return blog

def bench(root, n):
    blog = generate(root, n)
    baseline = run(root, 'initial')
    for trial in range(3):
        with (blog / 'post-0.md').open('a') as f:
            f.write('\n\n文章更新 ' + str(trial))
        before = hashes(baseline)
        changed = run(root, f'incremental-{trial}', baseline)
        assert hashes(baseline) == before
        fresh = run(root, f'full-{trial}', full=True)
        actual, expected = hashes(changed), hashes(fresh)
        assert actual == expected, [k for k in actual.keys() | expected.keys() if actual.get(k) != expected.get(k)][:12]
        baseline = changed
    urls = {e.text for e in ET.parse(changed / 'sitemap.xml').iterfind('.//{*}loc')}
    assert f'https://example.org/blog/archive/page/{n // 50}/' in urls
    assert (changed / 'blog/archive/index.html').read_text().count('data-post ') == 50
    assert len(json.loads(next((changed / 'assets').glob('search.*.json')).read_text())) == n
    for i in range(n):
        url = f'https://example.org/blog/post-{i}/'
        html = (changed / f'blog/post-{i}/index.html').read_text()
        data = json.loads(re.search(r'application/ld\+json">(.+?)</script>', html)[1])
        assert url in urls and f'rel="canonical" href="{url}"' in html
        data, crumbs = data['@graph']
        assert crumbs['@type'] == 'BreadcrumbList'
        assert data['isPartOf']['breadcrumb']['@id'] == crumbs['@id']
        assert data['@type'] == 'BlogPosting' and data['url'] == url
        assert crumbs['itemListElement'][-1]['item'] == url
    print('Output and SEO checks passed', flush=True)

if __name__ == '__main__':
    for size in [500, 1000]:
        with tempfile.TemporaryDirectory() as tmp:
            bench(Path(tmp), size)
