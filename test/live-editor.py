"""Browser smoke test. Run after npm run build with Python Playwright and Chromium installed."""
import os
from pathlib import Path
import shutil
import socket
import subprocess
import time

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]


def exercise(page, url):
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.goto(url + '#/new')
    editor = page.locator('[data-ed-live] .cm-content')
    source = page.locator('textarea[name=body]')

    def switch(mode):
        page.locator(f'.ed-mode button[data-mode="{mode}"]').click()

    editor.click()
    text = '## 标题\n\n这是 **粗体** 和 ==高亮==。\n\n- [ ] 待办\n\n正文'
    page.keyboard.insert_text(text)
    editor.locator('.md-strong').wait_for()
    editor.locator('.md-highlight').wait_for()
    editor.locator('input.md-task').check()
    switch('write')
    expected = text.replace('[ ]', '[x]')
    assert source.input_value() == expected
    source.press('Control+End')
    page.keyboard.insert_text('补充')
    switch('split')
    page.frame_locator('[data-ed-frame]').get_by_text('正文补充').wait_for()
    switch('preview')
    assert not source.is_visible()
    switch('live')
    editor.focus()
    page.keyboard.insert_text('。')
    page.keyboard.press('Control+z')
    switch('write')
    assert source.input_value() == expected + '补充'

    # No title, so the mock service never saves this experiment.
    page.reload()
    editor.click()
    long_text = '## 标题\n\n一段普通的 **Markdown**。\n\n' * 1250
    page.context.grant_permissions(['clipboard-read', 'clipboard-write'])
    page.evaluate('(value) => navigator.clipboard.writeText(value)', long_text)
    page.keyboard.press('Control+v')
    source.wait_for()
    assert source.input_value() == long_text
    switch('live')
    editor.wait_for()
    assert 0 < editor.locator('.cm-line').count() < 200
    page.set_viewport_size({'width': 390, 'height': 844})
    assert not page.locator('.ed-mode [data-mode=split]').is_visible()
    assert page.evaluate('document.documentElement.scrollWidth') <= 390
    assert not errors, errors


if __name__ == '__main__':
    with socket.socket() as port:
        port.bind(('127.0.0.1', 0))
        number = port.getsockname()[1]
    env = dict(os.environ, HOST='127.0.0.1', PORT=str(number), ADMIN_PATH='/_admin')
    server = subprocess.Popen(['node', 'scripts/dev.mjs', '--serve', '--admin-demo'], cwd=ROOT, env=env)
    try:
        with sync_playwright() as pw:
            browser = pw.chromium.launch(executable_path=shutil.which('chromium'))
            for attempt in range(100):
                with socket.socket() as connection:
                    if connection.connect_ex(('127.0.0.1', number)) == 0:
                        break
                time.sleep(0.05)
            assert server.poll() is None
            page = browser.new_page()
            page.set_default_timeout(8000)
            exercise(page, f'http://127.0.0.1:{number}/_admin/')
            browser.close()
        print('Live editor checks passed')
    finally:
        server.terminate()
        server.wait()
