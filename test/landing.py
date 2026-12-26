"""Run after npm run build and npm run preview with the sample content."""
import json
import shutil
import sys

from playwright.sync_api import expect, sync_playwright


def weather(route):
    route.fulfill(headers={'Access-Control-Allow-Origin': '*'}, json={
        'current': {'temperature_2m': 23, 'weather_code': 3, 'is_day': 0},
        'daily': {'time': [f'2026-01-0{i}' for i in range(1, 8)],
                  'temperature_2m_min': [16] * 7, 'temperature_2m_max': [25] * 7,
                  'weather_code': [3] * 7},
    })


def exercise(page, base):
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.route('https://ipwho.is/**', lambda route: route.abort())
    page.route('https://api.open-meteo.com/**', weather)
    page.set_default_timeout(6000)
    page.goto(base + '/blog/')
    page.evaluate('document.fonts.ready')
    expect(page.locator('[data-w-temp]')).to_have_text('23°')
    feature = page.locator('.feature').bounding_box()
    now = page.locator('.bh-now').bounding_box()
    assert abs(feature['y'] - now['y']) < 1 and abs(feature['height'] - now['height']) < 1
    rows = page.locator('.post-list .row:visible')
    titles = rows.locator('h3').all_text_contents()
    assert titles and not rows.locator('picture').count()
    for row in rows.all():
        meta = row.locator('.row-meta').bounding_box()
        date = row.locator('time[datetime]').bounding_box()
        assert abs(date['x'] + date['width'] - meta['x'] - meta['width']) < 1
        assert row.locator('svg').bounding_box()['x'] > date['x'] + date['width']
    for link in page.locator('[data-topic]').all():
        link.click()
        tag = link.get_attribute('data-topic')
        assert 0 < rows.count() <= 5
        assert page.locator('[data-all-posts]').evaluate('el => el.href') == link.evaluate('el => el.href')
        if tag:
            assert all(t == tag for t in rows.locator('.row-tag').all_text_contents())
    page.locator('[data-topic=""]').click()
    assert rows.locator('h3').all_text_contents() == titles

    page.set_viewport_size({'width': 390, 'height': 844})
    toggle = page.locator('.now-toggle')
    expect(toggle).to_contain_text('23°')
    expect(page.locator('.now-details')).to_be_hidden()
    toggle.click()
    page.click('.now-weather [data-w-week-open]')
    expect(page.locator('[data-w-week] .w-day')).to_have_count(7)
    page.keyboard.press('Escape')
    toggle.click()
    page.click('.bh-search-toggle')
    expect(page.locator('#bh-q')).to_be_focused()
    page.fill('#bh-q', 'Java')
    page.press('#bh-q', 'Enter')
    page.wait_for_url('**/blog/archive/?q=Java')
    for route in ('work', 'about', 'blog'):
        page.click(f'.nav-links a[href="/{route}/"]')
        page.wait_for_url(base + '/' + route + '/')
        assert page.locator('.nav-links [aria-current]').get_attribute('href') == '/' + route + '/'
        assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
    page.click('.nav-brand')
    page.wait_for_url(base + '/')
    assert page.locator('.home-main > section').count() == 1
    for route in ('work', 'about'):
        page.goto(base + '/#' + route)
        page.wait_for_url(base + '/' + route + '/')
    assert not errors, errors


if __name__ == '__main__':
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=shutil.which('chromium'))
        page = browser.new_page(viewport={'width': 1360, 'height': 900}, timezone_id='Asia/Taipei')
        exercise(page, (sys.argv[1] if len(sys.argv) > 1 else 'http://127.0.0.1:4321').rstrip('/'))
        base = (sys.argv[1] if len(sys.argv) > 1 else 'http://127.0.0.1:4321').rstrip('/')
        for location, zone, label in [
            ({}, 'Asia/Shanghai', 'Shanghai'),
            ({}, 'Asia/Tokyo', 'Tokyo'),
            (dict(city='Osaka', lat=34.7, lon=135.5, zone='Asia/Tokyo'), 'Asia/Tokyo', 'Osaka'),
            (dict(city='Bad', lat=200, lon=0, zone='Invalid'), 'Asia/Shanghai', 'Shanghai'),
        ]:
            tab = browser.new_page(timezone_id='Asia/Shanghai')
            # Resolve inside the browser, independent of Playwright's IPC latency and the 1.5s cutoff.
            tab.add_init_script("""
                const fetchResource = window.fetch.bind(window);
                window.fetch = (url, options) => url === '/visitor-location.json'
                    ? Promise.resolve(Response.json(%s)) : fetchResource(url, options);
            """ % json.dumps(location))
            if label == 'Tokyo':
                tab.route('https://ipwho.is/**', lambda route: route.fulfill(
                    headers={'Access-Control-Allow-Origin': '*'},
                    json=dict(success=True, city='Tokyo', latitude=35.68, longitude=139.76, timezone={'id': 'Asia/Tokyo'})))
            else:
                tab.route('https://ipwho.is/**', lambda route: route.abort())
            tab.route('https://api.open-meteo.com/**', weather)
            tab.goto(base + '/blog/')
            expect(tab.locator('[data-w-time]')).to_have_attribute('data-tz', zone)
            expect(tab.locator('[data-mini-city]')).to_have_text(label)
            expect(tab.locator('[data-w-label]')).to_contain_text(label)
            expect(tab.locator('[data-w-temp]')).to_have_text('23°')
            tab.goto(base + '/')
            expect(tab.locator('[data-hud-city]').first).to_have_text(label)
            tab.close()
        browser.close()
        print('Landing page checks passed')
