"""Exercise paginated static archives in Chromium. Pass a built site with >50 posts."""
import functools
import http.server
import shutil
import sys
import threading
from playwright.sync_api import sync_playwright, expect


def exercise(browser, origin):
    page = browser.new_page(viewport={'width': 390, 'height': 844})
    requests = []
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.on('request', lambda request: requests.append(request.url))
    page.goto(origin + '/blog/archive/')
    expect(page.locator('[data-list] [data-post]')).to_have_count(50)
    assert not any('/assets/search.' in url for url in requests)
    titles = page.locator('[data-list] .title').all_text_contents()
    page.locator('[data-list] .blog-pager a').click()
    page.wait_for_url('**/blog/archive/page/2/')
    assert page.locator('[data-list] .title').first.inner_text() not in titles
    query = page.locator('input[type=search]')
    # Give all entries a common search term regardless of the fixture's tags.
    def common_term(route):
        response = route.fetch()
        entries = response.json()
        for entry in entries:
            entry[4] = 'pagination-test'
        route.fulfill(json=entries)

    page.route('**/assets/search.*.json', common_term)
    query.fill(titles[0])
    result = page.locator('[data-matches] .title').first
    expect(result).to_have_text(titles[0])
    assert any('/assets/search.' in url for url in requests)
    query.fill('pagination-test')
    pager = page.locator('[data-matches] .blog-pager')
    expect(pager.locator('button').first).to_be_disabled()
    expect(pager.locator('button').first).to_have_css('opacity', '0.5')
    pager.locator('button').last.click()
    first = page.locator('[data-matches] .post-row a').first
    expect(first).to_be_focused()
    expect(first).to_be_in_viewport()
    expect(pager).to_contain_text('2 /')
    pager.locator('button').first.click()
    expect(first).to_be_focused()
    expect(pager).to_contain_text('1 /')
    query.fill('')
    expect(page.locator('[data-list]')).to_be_visible()
    assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
    assert not errors, errors


if __name__ == '__main__':
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=sys.argv[1])
    with http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            with sync_playwright() as pw:
                browser = pw.chromium.launch(executable_path=shutil.which('chromium'))
                exercise(browser, 'http://127.0.0.1:' + str(server.server_port))
                browser.close()
        finally:
            server.shutdown()
    print('Archive checks passed')
