"""Exercise the compact cache against clean Node builds and stale releases."""
from pathlib import Path
from runpy import run_path
import json
import os
import subprocess
import tempfile

helpers = run_path(str(Path(__file__).with_name('publish-bench.py')))
run, hashes = helpers['run'], helpers['hashes']


def compare(actual, expected):
    subprocess.run(['node', 'test/compare-output.mjs', actual, expected], check=True)


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    blog = root / 'blog'
    blog.mkdir()
    (root / 'empty').mkdir()
    for i in range(12):
        (blog / f'p{i}.md').write_text(
            f'---\ntitle: 文章 {i}\ndate: 2026-01-{i+1:02}\ndescription: 固定摘要\n---\n\n开头\n\n内容 A')
    first = run(root, 'first', engine='rust')
    original = hashes(first)
    cache = root / 'private-rust/articles-rust.json'
    entries = json.loads(cache.read_text())['entries']
    assert all('html' not in entry['page'] and entry['page']['finalHash'] for entry in entries.values())

    # Neither time nor length catches this change. Keep the word count unchanged too.
    source = blog / 'p0.md'
    stat = source.stat()
    source.write_text(source.read_text().replace('内容 A', '内容 B'))
    os.utime(source, ns=(stat.st_atime_ns, stat.st_mtime_ns))
    second = run(root, 'second', first, engine='rust', expect_local=True)
    reference = run(root, 'reference', full=True)
    compare(second, reference)
    assert (first / 'blog/p1/index.html').samefile(second / 'blog/p1/index.html')
    assert not (first / 'blog/p0/index.html').samefile(second / 'blog/p0/index.html')

    # Rotate between articles and add/remove a unique glyph. The feed and
    # referenced font set must match a clean release on every step.
    other = blog / 'p7.md'
    text = other.read_text()
    other.write_text(text + '\n\n龘')
    extra = run(root, 'new-cut', second, engine='rust', expect_local=True)
    compare(extra, run(root, 'new-reference', full=True))
    other.write_text(text)
    restored = run(root, 'restore-cut', extra, engine='rust', expect_local=True)
    compare(restored, reference)

    # Cache describes a later release, but the live symlink rolled back.
    rollback = run(root, 'rollback', first, engine='rust')
    compare(rollback, reference)
    assert original == hashes(first)
    # Simulate an incomplete prior release without modifying shared inodes.
    (rollback / 'blog/p3/index.html.br').unlink()
    repaired = run(root, 'repaired', rollback, engine='rust')
    compare(repaired, reference)
    assert original == hashes(first)

    # Move a rare character into the shared font subset. Unchanged articles
    # must also get the new font URLs.
    for i in range(9):
        with (blog / f'p{i}.md').open('a') as f:
            f.write('\n\n龘')
    changed = run(root, 'fonts', repaired, engine='rust')
    compare(changed, run(root, 'fresh', full=True))
    assert (changed / 'blog/p11/index.html').read_bytes() != (repaired / 'blog/p11/index.html').read_bytes()
    # A new wiki link changes another page. A title edit changes the archive.
    source.write_text(source.read_text() + '\n\n[[p11]]')
    linked = run(root, 'linked', changed, engine='rust', expect_local=False)
    compare(linked, run(root, 'fresh-links', full=True))
    other.write_text(other.read_text().replace('title: 文章 7', 'title: 标题变更'))
    renamed = run(root, 'new-title', linked, engine='rust', expect_local=False)
    compare(renamed, run(root, 'fresh-title', full=True))
    print('Source hashes, rollback, missing sidecars and shared fonts OK')
