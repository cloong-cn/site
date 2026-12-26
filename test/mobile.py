"""Run after npm run build and npm run preview with the sample content."""
import shutil
import sys

from playwright.sync_api import expect, sync_playwright


def exercise(page, base):
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.set_default_timeout(5000)
    page.route('https://ipwho.is/**', lambda route: route.abort())
    page.route('https://api.open-meteo.com/**', lambda route: route.abort())
    for path in ('/', '/blog/', '/blog/archive/', '/work/', '/about/', '/404.html',
                 '/blog/how-this-blog-works/', '/blog/markdown-guide/'):
        page.goto(base + path, wait_until='domcontentloaded')
        page.evaluate('document.fonts.ready')
        for width in (320, 360, 390, 430, 768, 1280, 1440):
            page.set_viewport_size({'width': width, 'height': 780})
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth'), (path, width)
            expect(page.locator('.site-foot')).to_have_count(1)
        page.set_viewport_size({'width': 360, 'height': 780})
        if path == '/':
            expect(page.locator('.latest li')).to_have_count(3)
            assert page.evaluate('document.documentElement.scrollHeight > innerHeight')
        elif path == '/404.html':
            expect(page.locator('.nav-links [aria-current]')).to_have_count(0)
            expect(page.locator('.latest li')).to_have_count(3)
        elif path == '/blog/':
            before = page.locator('.feature').bounding_box()['y']
            page.click('.bh-search-toggle')
            page.fill('#bh-q', 'Java')
            expect(page.locator('#search-pop a').first).to_be_visible()
            assert abs(page.locator('.feature').bounding_box()['y'] - before) < 1
            page.keyboard.press('ArrowDown')
            expect(page.locator('#bh-q')).to_have_attribute('aria-activedescendant', 'sr-0')
            page.keyboard.press('Escape')
            expect(page.locator('.bh-search-toggle')).to_be_focused()
        elif path == '/blog/archive/':
            page.fill('.search input', 'no-such-post-0001')
            expect(page.locator('[data-empty]')).to_be_visible()
            expect(page.locator('#search-pop')).to_be_hidden()
            page.click('[data-reset]')
            expect(page.locator('[data-post]').first).to_be_visible()
        elif path == '/work/':
            expect(page.locator('.pointer-hint')).to_be_hidden()
            page.locator('.tile-zoom').first.click()
            page.locator('.project-preview img').click()
            expect(page.locator('.project-preview img.zoomed')).to_have_count(1)
            expect(page.locator('.project-preview')).to_be_visible()
            page.keyboard.press('Escape')
            expect(page.locator('.tile-zoom').first).to_be_focused()
        elif path == '/blog/markdown-guide/':
            table = page.locator('.table-wrap').first
            assert table.evaluate('el => el.scrollWidth >= 560 && el.clientWidth < 360')
            assert table.locator('th').first.bounding_box()['width'] >= 88
        elif path == '/blog/how-this-blog-works/':
            page.click('.share-btn')
            menu = page.locator('.share-menu')
            expect(menu).to_be_visible()
            title = page.locator('.article-title').bounding_box()
            assert menu.bounding_box()['y'] >= title['y'] + title['height'] + 8
            page.keyboard.press('Escape')
            expect(page.locator('.share-btn')).to_be_focused()
            page.click('.orbit-toggle')
            minutes = page.locator('.orbit-toc').get_attribute('data-minutes')
            expect(page.locator('.article-meta')).to_contain_text('阅读约 ' + minutes + ' 分钟')
            expect(page.locator('[data-orbit-left]')).to_contain_text(minutes + ' 分钟')
            page.keyboard.press('Escape')
            block = page.locator('.has-lines:has(.code-wrap:visible)').first
            block.scroll_into_view_if_needed()
            expect(block.locator('pre.more-right')).to_have_count(1)
            block.locator('.code-wrap').click()
            expect(block.locator('pre.more-right')).to_have_count(0)
            assert block.locator('.line').evaluate_all("""lines => lines.every(line =>
                line.offsetHeight >= 22 && line.scrollWidth <= line.clientWidth + 1)""")
            block.locator('.code-copy').click()
            expect(block.locator('.code-copy')).to_have_attribute('aria-label', '已复制')
            box = page.locator('.orbit-toggle').bounding_box()
            assert box['width'] == box['height'] == 48 and box['x'] + 48 <= 348
    assert not errors, errors


if __name__ == '__main__':
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=shutil.which('chromium'))
        for theme in ('light', 'dark'):
            page = browser.new_page(viewport={'width': 360, 'height': 780},
                                    color_scheme=theme, reduced_motion='reduce', has_touch=True)
            page.add_init_script("localStorage.setItem('theme-override', JSON.stringify({t: '" + theme + "', exp: Date.now() + 60000}))")
            exercise(page, (sys.argv[1] if len(sys.argv) > 1 else 'http://127.0.0.1:4321').rstrip('/'))
            page.close()
        browser.close()
        print('Responsive layout checks passed')
