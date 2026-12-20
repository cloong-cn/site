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

    def record_scroll():
        page.evaluate("""() => {
            window.samples = [scrollY]
            window.record = () => samples.push(scrollY)
            addEventListener('scroll', record)
        }""")

    def scroll_samples():
        return page.evaluate("() => { removeEventListener('scroll', record); return samples }")

    def click_section(index):
        link = rail.locator(f'[data-outline="{index}"]')
        record_scroll()
        link.click()
        page.wait_for_function("hash => location.hash === hash", arg=link.evaluate('a => a.hash'))
        samples = scroll_samples()
        assert len(set(samples)) > 4, samples
        error = link.evaluate("""a => {
            const h = document.getElementById(decodeURIComponent(a.hash.slice(1)))
            return h.getBoundingClientRect().top - parseFloat(getComputedStyle(h).scrollMarginTop)
        }""")
        assert abs(error) < 1

    # Cross the H3 to H2 boundary in the first screen without rearranging siblings.
    levels = rail.locator("li a").evaluate_all("links => links.map(a => Number(a.dataset.level))")
    boundary = next(i for i in range(1, 7) if levels[i-1:i+1] == [3, 2])
    read(boundary)
    check(boundary)
    before = rows()
    # Measure the indent relative to the moving arc, not the edge of the screen.
    sub, main = rail.locator(f'[data-outline="{boundary}"], [data-outline="{boundary+1}"]').evaluate_all("""links =>
        links.map(a => {
            const style = getComputedStyle(a)
            return [parseFloat(style.paddingLeft) - parseFloat(style.getPropertyValue('--x')), +style.fontWeight]
        })""")
    assert sub[0] > main[0] + 20 and sub[1] < main[1]
    click_section(boundary + 1)
    check(boundary + 1)
    assert before == rows()
    assert all(abs(b - a - 46) < .1 for a, b in zip(before, before[1:]))

    # Interrupt a long click before its destination. No late scroll or anchor change.
    previous_hash = page.evaluate('location.hash')
    start = page.evaluate('scrollY')
    rail.locator('[data-outline="12"]').click()
    page.wait_for_function('y => scrollY > y + 80', arg=start)
    page.mouse.move(300, 400)
    page.mouse.wheel(0, -100)
    page.wait_for_timeout(100)
    stopped = page.evaluate('scrollY')
    page.wait_for_timeout(660)
    assert page.evaluate('scrollY') == stopped
    assert page.evaluate('location.hash') == previous_hash

    # Clicking a second link retargets the scroll without finishing the first.
    rail.locator('[data-outline="12"]').click()
    page.wait_for_function('y => scrollY > y + 100', arg=stopped)
    click_section(4)
    check(4)

    # In the middle, the same headings pass under the marker during and after a turn.
    read(12)
    check(12)
    box = rail.locator('.orbit-window').bounding_box()
    x, y = box['x'] + 95, box['y'] + box['height'] / 2
    page.mouse.move(x, y)

    # A short drag from halfway through a chapter previews the next one
    # proportionally. Releasing without changing chapters preserves our place.
    page.evaluate('scrollBy(0, 300)')
    start = page.evaluate('scrollY')
    distance = rail.locator('[data-outline="13"]').evaluate("""a => {
        const heading = document.getElementById(decodeURIComponent(a.hash.slice(1)))
        return heading.getBoundingClientRect().top - parseFloat(getComputedStyle(heading).scrollMarginTop)
    }""")
    page.mouse.down()
    page.mouse.move(x, y - 15, steps=3)
    page.wait_for_function('y => scrollY > y', arg=start + distance * .25)
    assert page.evaluate('scrollY') < start + distance * .4
    page.mouse.up()
    page.wait_for_selector('.orbit-toc.is-turning', state='detached')
    assert abs(page.evaluate('scrollY') - start) < 1
    check(12)

    # One notch produces intermediate scroll positions before landing on the heading.
    record_scroll()
    page.mouse.wheel(0, 100)
    page.wait_for_selector('.orbit-toc.is-turning')
    assert not page.locator('.orbit-wheel').count()
    assert rail.locator('.orbit-window').evaluate("v => getComputedStyle(v).opacity") == '1'
    page.wait_for_selector('.orbit-toc.is-turning', state='detached')
    check(13)
    samples = scroll_samples()
    assert len(set(samples)) > 4 and samples == sorted(samples), samples
    assert abs(page.evaluate('scrollY') - start - distance) < 1

    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(x, y + 92, steps=8)
    page.mouse.up()
    page.wait_for_selector('.orbit-toc.is-turning', state='detached')
    check(11)
    assert page.evaluate('location.hash') == rail.locator('[aria-current]').evaluate('a => a.hash')

    # A wheel event over the article cancels any pending movement from the dial.
    page.mouse.wheel(0, 100)
    page.wait_for_selector('.orbit-toc.is-turning')
    page.mouse.move(300, y)
    page.mouse.wheel(0, -100)
    page.wait_for_selector('.orbit-toc.is-turning', state='detached')
    page.wait_for_timeout(100)
    stopped = page.evaluate('scrollY')
    page.wait_for_timeout(450)
    assert page.evaluate('scrollY') == stopped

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
    toggle.locator('.orbit-index').wait_for()
    assert toggle.locator('.orbit-caption').evaluate("el => el.offsetWidth > 0 && getComputedStyle(el).opacity === '1'")
    assert int(toggle.locator('.orbit-index b').inner_text()) > 0
    assert int(toggle.locator('.orbit-index span').inner_text()) == rail.locator('li').count()
    toggle.hover()
    page.mouse.down()
    page.mouse.move(370, 450, steps=5)
    page.wait_for_selector('.orbit-wheel')
    page.mouse.up()
    page.wait_for_selector('.orbit-wheel', state='detached')
    toggle.click()
    page.wait_for_selector('.orbit-panel[open] .orbit-toc.is-list')
    assert rail.locator('[aria-current]').count() == 1
    page.emulate_media(reduced_motion='no-preference')
    click_section(6)
    assert not page.locator('.orbit-panel').is_visible()
    assert not errors, errors


if __name__ == '__main__':
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=shutil.which('chromium'))
        page = browser.new_page(viewport={'width': 1440, 'height': 1100})
        page.set_default_timeout(15000)
        exercise(page, sys.argv[1] if len(sys.argv) > 1 else 'http://127.0.0.1:4321')
        browser.close()
    print('Outline checks passed')
