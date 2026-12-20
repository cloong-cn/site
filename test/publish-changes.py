"""Verify incremental invalidation for changes that also affect other pages."""
from pathlib import Path
from runpy import run_path
import os
import subprocess
import tempfile

helpers = run_path(str(Path(__file__).with_name('publish-bench.py')))
hashes = helpers['hashes']

def run(root, name, previous=None, full=False):
    out = helpers['run'](root, name, previous, full)
    if os.getenv('TEST_RUST') == '1':
        prior = previous.with_name('rust-' + previous.name) if previous else None
        rust = helpers['run'](root, 'rust-' + name, prior, full, engine='rust')
        subprocess.run(['node', 'test/compare-output.mjs', out, rust], check=True)
    return out

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    blog = root / 'blog'
    blog.mkdir()
    (root / 'empty').mkdir()
    for slug in ['a', 'b', 'c', 'd']:
        (blog / f'{slug}.md').write_text(f'---\ntitle: {slug}\ndate: 2026-01-01\ntags: [test]\n---\n\n[[a]] and [[b]]')
    for i in range(13):
        (blog / f'weekly-{i}.md').write_text(f'---\ntitle: Issue {i}\ndate: 2026-{i % 12 + 1:02}-{"23" if i == 12 else "01"}\nseries: AI 周报\n---\n\nIssue')
    old = run(root, 'before')
    original = hashes(old)
    (blog / 'a.md').rename(blog / 'renamed.md')
    (blog / 'renamed.md').write_text('---\ntitle: Updated\ndate: 2026-01-02\naliases: [a]\n---\n\n[[d]]')
    (blog / 'b.md').unlink()
    (blog / 'new.md').write_text('---\ntitle: New\ndate: 2026-01-03\ntags: [test]\n---\n\n[[c]]')
    changed = run(root, 'changed', old)
    fresh = run(root, 'full', full=True)
    assert original == hashes(old)
    assert hashes(changed) == hashes(fresh)
    assert not (changed / 'blog/b').exists()
    assert (changed / 'blog/a/redirect.txt').read_text() == 'renamed'
    assert 'rel="canonical" href="https://example.org/blog/renamed/"' in (changed / 'blog/a/index.html').read_text()
    assert 'https://example.org/blog/a/' not in (changed / 'sitemap.xml').read_text()
    assert 'https://example.org/blog/series/ai-weekly/page/2/' in (changed / 'sitemap.xml').read_text()
    assert 'Issue 0' in (changed / 'blog/series/ai-weekly/page/2/index.html').read_text()
    print('Rename, removal, links and weekly pagination OK')
