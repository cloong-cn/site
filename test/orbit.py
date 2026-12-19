"""Run after npm run build and npm run preview. Pass the server URL if using a custom port."""
import shutil
import sys

from playwright.sync_api import sync_playwright


def exercise(page, base):
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.goto(base.rstrip('/') + '/blog/how-this-blog-works/', wait_until='domcontentloaded')
    rail = page.locator('.orbit-toc')
    page.wait_for_selector('.orbit-toc[data-ready]')
    page.evaluate('document.fonts.ready')

    def read(index):
        rail.locator(f'[data-outline="{index}"]').evaluate("""a =>
            document.getElementById(decodeURIComponent(a.hash.slice(1))).scrollIntoView({behavior:'instant'})""")
        rail.locator(f'[data-outline="{index}"][aria-current]').wait_for()
        page.wait_for_timeout(320)

    def check(index):
        current = rail.locator(f'[data-outline="{index}"][aria-current]')
        box = current.bounding_box()
        dot = rail.locator('.orbit-dot').bounding_box()
        assert abs(dot['y'] + dot['height'] / 2 - box['y'] - box['height'] / 2) < 1
        assert abs(dot['x'] + dot['width'] / 2 - box['x'] -
                   current.evaluate("a => parseFloat(getComputedStyle(a).getPropertyValue('--x'))")) < 1
        assert rail.locator('[aria-current]').count() == 1

    def rows():
        return rail.locator('li').evaluate_all("items => items.map(row => row.getBoundingClientRect().y)")

    # Cross the H3 to H2 boundary in the first screen without rearranging siblings.
    read(5)
    check(5)
    before = rows()
    read(7)
    check(7)
    assert before == rows()
    assert all(abs(b - a - 46) < .1 for a, b in zip(before, before[1:]))

    # In the middle, the same headings pass under the marker during and after a turn.
    read(12)
    check(12)
    box = rail.locator('.orbit-window').bounding_box()
    x, y = box['x'] + 95, box['y'] + box['height'] / 2
    page.mouse.move(x, y)
    page.mouse.wheel(0, 100)
    page.wait_for_selector('.orbit-toc.is-turning')
    assert not page.locator('.orbit-wheel').count()
    assert rail.locator('.orbit-window').evaluate("v => getComputedStyle(v).opacity") == '1'
    page.wait_for_selector('.orbit-toc.is-turning', state='detached')
    check(13)
    page.mouse.down()
    page.mouse.move(x, y + 92, steps=8)
    page.mouse.up()
    page.wait_for_selector('.orbit-toc.is-turning', state='detached')
    check(11)
    assert page.evaluate('location.hash') == rail.locator('[aria-current]').evaluate('a => a.hash')

    # The straight outline scrolls independently. Returning to the arc restores the marker.
    page.set_viewport_size({'width': 1024, 'height': 680})
    page.emulate_media(reduced_motion='reduce')
    read(12)
    mode = rail.locator('.orbit-mode')
    mode.click()
    view = rail.locator('.orbit-window')
    offset = view.evaluate('v => v.scrollTop')
    article = page.evaluate('scrollY')
    view.hover()
    page.mouse.wheel(0, 120)
    page.wait_for_function("y => document.querySelector('.orbit-window').scrollTop > y", arg=offset)
    assert article == page.evaluate('scrollY')
    mode.click()
    page.wait_for_function("() => !document.querySelector('.orbit-toc.is-morphing')")
    check(12)
    assert view.evaluate('v => v.scrollTop') == 0

    # The phone retains its temporary picker and full dialog.
    page.set_viewport_size({'width': 390, 'height': 844})
    toggle = page.locator('.orbit-toggle')
    toggle.hover()
    page.mouse.down()
    page.mouse.move(370, 450, steps=5)
    page.wait_for_selector('.orbit-wheel')
    page.mouse.up()
    page.wait_for_selector('.orbit-wheel', state='detached')
    toggle.click()
    page.wait_for_selector('.orbit-panel[open] .orbit-toc.is-list')
    assert rail.locator('[aria-current]').count() == 1
    page.keyboard.press('Escape')
    assert not errors, errors


if __name__ == '__main__':
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=shutil.which('chromium'))
        page = browser.new_page(viewport={'width': 1440, 'height': 1100})
        page.set_default_timeout(5000)
        exercise(page, sys.argv[1] if len(sys.argv) > 1 else 'http://127.0.0.1:4321')
        browser.close()
    print('Outline checks passed')
