"""Browser regression checks for the Rust build of content/blog/markdown-guide.md."""
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import shutil
import sys
import threading

from playwright.sync_api import sync_playwright, expect


def exercise(browser, origin):
    page = browser.new_page(viewport={"width": 390, "height": 844}, reduced_motion="reduce")
    errors = []
    page.on("pageerror", lambda err: errors.append(str(err)))
    page.route("**/api/comments?post=markdown-guide", lambda r: r.fulfill(json={
        "count": 1, "comments": [{"id": 12, "name": "访客", "content": "测试留言", "at": 1700000000000}]
    }))
    page.goto(origin + "/blog/markdown-guide/")
    expect(page.locator(".prose .callout")).to_have_count(5)
    page.locator("details.callout summary").click()
    expect(page.locator("details.callout[open]")).to_have_count(1)
    page.locator('a[data-fn="2"]').click()
    page.wait_for_url("**/#fn-2")
    page.locator("#fn-2 .fn-back").click()
    page.wait_for_url("**/#fnref-2")
    page.locator(".media.is-raw img").first.click()
    page.wait_for_selector(".lb-close")
    page.locator(".lb-close").click()
    page.locator(".stack .stack-nav button").last.click(timeout=5000)
    expect(page.locator(".stack-count").last).to_contain_text("2 / ")
    page.locator(".article-foot").scroll_into_view_if_needed()
    expect(page.locator("[data-comments]")).to_contain_text("测试留言", timeout=15000)
    if len(sys.argv) > 2:
        page.goto(origin + "/blog/gallery-guide/")
        expect(page.locator(".album-embed")).to_have_count(1)
        page.locator(".album-more a").click()
        page.wait_for_url("**/gallery/sample/")
        expect(page.locator("[data-album] .album-photo")).to_have_count(int(sys.argv[2]))
        page.locator(".album-photo").first.press("Enter")
        page.wait_for_selector(".lb-close")
        page.keyboard.press("Escape")
    assert not errors, errors
    page.close()


if __name__ == "__main__":
    handler = partial(SimpleHTTPRequestHandler, directory=sys.argv[1])
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(executable_path=shutil.which("chromium"))
                exercise(browser, "http://127.0.0.1:" + str(server.server_port))
                browser.close()
        finally:
            server.shutdown()
    print("Native article checks passed")
