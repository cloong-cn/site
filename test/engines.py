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

def build(root, name, mode, previous=None):
    out = root / (name + mode)
    env = dict(os.environ, BLOG_ORIGIN='https://example.org', SOURCE_DATE_EPOCH='1790812800',
               SITE_PUBLISH='1', SITE_CACHE_DIR=str(root / (name + '-cache')), SITE_FULL_BUILD='',
               SITE_PREVIOUS=str(previous or ''),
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
            if '复用 Markdown' in line or line.startswith(('Rust sources:', 'Rust built', 'Rust single edit')):
                print(line, flush=True)
    return out

def compare(root, n):
    blog = generate(root, n)
    previous = {}
    rounds = int(os.getenv('EDIT_ROUNDS', '1'))
    for trial in range(rounds + 1):
        order = ('node', 'rust')
        if (trial % 2 == 1) != (os.getenv('REVERSE') == '1'):
            order = order[::-1]
        mode = 'full' if trial == 0 else f'edit{trial}'
        if trial:
            with (blog / 'post-0.md').open('a') as f:
                f.write('\n\n文章更新')
        for name in order:
            previous[name] = build(root, name, mode, previous.get(name))
            cache = root / (name + '-cache')
            size = sum(p.stat().st_size for p in cache.glob('*.json'))
            print(f'{name} build cache {size/2**20:.1f} MiB', flush=True)
        subprocess.run(['node', 'test/compare-output.mjs', previous['node'], previous['rust']], check=True)

for size in map(int, sys.argv[1:] or [500, 1000, 5000]):
    with tempfile.TemporaryDirectory() as tmp:
        compare(Path(tmp), size)
