"""Run from the project root after cargo build --release. Requires psutil."""
import os
from pathlib import Path
from runpy import run_path
import subprocess
import sys
import tempfile
import time
import psutil

generate = run_path(str(Path(__file__).with_name('publish-bench.py')))['generate']
commands = {'node': ['node', 'scripts/build.mjs'], 'rust': ['engine/target/release/site-build']}

def build(root, name, mode):
    out = root / (name + mode)
    env = dict(os.environ, BLOG_ORIGIN='https://example.org', SOURCE_DATE_EPOCH='1790812800',
               SITE_PUBLISH='1', SITE_CACHE_DIR=str(root / (name + '-cache')), SITE_FULL_BUILD='',
               SITE_PREVIOUS=str(root / (name + 'full')) if mode == 'edit' else '',
               CONTENT_DIR=str(root), OUT_DIR=str(out), GALLERY_DIR=str(root / 'empty'))
    peak = 0
    with (root / (name + mode + '.log')).open('w+') as log:
        start = time.monotonic()
        proc = subprocess.Popen(commands[name], env=env, stdout=log, stderr=log)
        monitor = psutil.Process(proc.pid)
        while proc.poll() is None:
            try:
                processes = [monitor, *monitor.children(recursive=True)]
                peak = max(peak, sum(p.memory_info().rss for p in processes))
            except psutil.NoSuchProcess:
                pass
            time.sleep(.05)
        elapsed = time.monotonic() - start
        log.seek(0)
        lines = log.read()
        if proc.returncode or '文章缓存未写入' in lines:
            raise RuntimeError(lines[-2000:])
        print(name, mode, f'{elapsed:.2f}s, peak RSS {peak/2**20:.1f} MiB', flush=True)
        for line in lines.splitlines():
            if '复用 Markdown' in line:
                print(line, flush=True)
    return out

def compare(root, n):
    blog = generate(root, n)
    for mode, order in [('full', ('node', 'rust')), ('edit', ('rust', 'node'))]:
        if mode == 'edit':
            with (blog / 'post-0.md').open('a') as f:
                f.write('\n\n文章更新')
        if os.getenv('REVERSE') == '1':
            order = order[::-1]
        dirs = [build(root, name, mode) for name in order]
        subprocess.run(['node', 'test/compare-output.mjs', *dirs], check=True)

for size in map(int, sys.argv[1:] or [500, 1000, 5000]):
    with tempfile.TemporaryDirectory() as tmp:
        compare(Path(tmp), size)
