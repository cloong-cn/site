"""Compare public build directories in Chromium. Usage: python3 test/font-bench.py OLD NEW"""
import argparse
import json
import shutil
import statistics
import threading
from contextlib import ExitStack
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from playwright.sync_api import sync_playwright


class Static(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def send_head(self):
        path = Path(self.translate_path(self.path))
        if path.is_dir():
            path /= "index.html"
        gz = Path(str(path) + ".gz")
        if gz.is_file() and "gzip" in self.headers.get("Accept-Encoding", ""):
            self.send_response(200)
            self.send_header("Content-Type", self.guess_type(str(path)))
            self.send_header("Content-Encoding", "gzip")
            self.send_header("Content-Length", str(gz.stat().st_size))
            self.end_headers()
            return gz.open("rb")
        return super().send_head()

    def end_headers(self):
        self.send_header("Cache-Control", "public, max-age=86400, immutable"
                         if self.path.startswith("/assets/") else "no-store")
        super().end_headers()


def measure(browser, url, mbps, latency):
    context = browser.new_context(viewport={"width": 1360, "height": 900}, reduced_motion="reduce")
    try:
        page = context.new_page()
        page.set_default_timeout(120000)
        session = context.new_cdp_session(page)
        session.send("Network.enable")
        session.send("Network.emulateNetworkConditions", dict(
            offline=False, latency=latency, downloadThroughput=mbps * 125000,
            uploadThroughput=mbps * 125000))
        page.add_init_script("""performance.setResourceTimingBufferSize(2000);
            document.addEventListener('DOMContentLoaded', () => {
                document.body.offsetHeight;
                document.fonts.ready.then(() => {window.fontReadyTime = performance.now()});
            });""")
        result = []
        for _ in range(2):
            assert page.goto(url).ok
            page.wait_for_function('window.fontReadyTime > 0')
            values = page.evaluate("""() => {
                const fonts = performance.getEntriesByType('resource')
                    .filter(e => /\\/sc-[^/]+\\.woff2$/.test(e.name));
                if (!fonts.length || [...document.fonts].some(f=>f.status==='error'))
                    throw Error('No CJK requests or font errors');
                const p = getComputedStyle(document.querySelector('.prose p'));
                if (p.fontWeight !== '400' || p.fontSize !== '17px') throw Error('Typography changed');
                return {
                    requests: fonts.filter(e=>e.transferSize>0).length,
                    bytes: fonts.reduce((n,e)=>n+(e.transferSize ? e.encodedBodySize : 0),0),
                    span_ms: Math.round(Math.max(...fonts.map(e=>e.responseEnd)) -
                                        Math.min(...fonts.map(e=>e.startTime))),
                    ready_ms: Math.round(window.fontReadyTime)
                };
            }""")
            if not result:
                details = page.evaluate("""() => {
                    const count = selector => document.querySelectorAll('.prose ' + selector).length;
                    return [count('.codeblock'), count('.code-title'), count('.is-hl'), count('.is-long')];
                }""")
                session.send('DOM.enable')
                session.send('CSS.enable')
                doc = session.send('DOM.getDocument')['root']['nodeId']
                node = session.send('DOM.querySelector', dict(nodeId=doc, selector='.prose p'))
                fonts = session.send('CSS.getPlatformFontsForNode', node)['fonts']
                if not any(f['isCustomFont'] and 'NotoSansSC' in f['postScriptName'] for f in fonts):
                    raise AssertionError(fonts)
                print("blocks, titles, marked, folded:", details, flush=True)
            result.append(values)
        return result
    finally:
        context.close()


def main():
    args = argparse.ArgumentParser()
    args.add_argument("roots", nargs="+", type=Path)
    args.add_argument("--path", default="/blog/how-this-blog-works/")
    args.add_argument("--runs", type=int, default=3)
    args.add_argument("--mbps", type=float, default=10)
    args.add_argument("--latency", type=int, default=40)
    opt = args.parse_args()
    with ExitStack() as stack:
        servers = {}
        for root in opt.roots:
            server = stack.enter_context(ThreadingHTTPServer(
                ("127.0.0.1", 0), partial(Static, directory=str(root.resolve()))))
            threading.Thread(target=server.serve_forever, daemon=True).start()
            stack.callback(server.shutdown)
            servers[root] = f"http://127.0.0.1:{server.server_port}{opt.path}"
        pw = stack.enter_context(sync_playwright())
        browser = pw.chromium.launch(executable_path=shutil.which("chromium"))
        print(browser.version, opt.mbps, 'Mbps', opt.latency, 'ms', opt.path, flush=True)
        results = {k: [] for k in servers}
        for i in range(opt.runs):
            j = i % len(opt.roots)
            for root in opt.roots[j:] + opt.roots[:j]:
                pair = measure(browser, servers[root], opt.mbps, opt.latency)
                results[root].append(pair)
                print(root, i + 1, json.dumps(pair), flush=True)
        for root, rounds in results.items():
            for i, cache in enumerate(("cold", "warm")):
                print(root, cache, {k: statistics.median(r[i][k] for r in rounds)
                                    for k in rounds[0][i]})
        browser.close()


if __name__ == "__main__":
    main()
