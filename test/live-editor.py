"""Browser smoke test. Run after npm run build with Python Playwright and Chromium installed."""
import os
from pathlib import Path
import shutil
import socket
import subprocess
import time

from playwright.sync_api import expect, sync_playwright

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


def exercise_import(page, url):
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    doc = '20260101120000-abcdef3'
    target = '20260101120000-abcdef2'
    initial = '第一行\n只在博客里改过'
    exported = '第一行\n看 ((' + target + ' "路线"))'
    headers = {'Access-Control-Allow-Origin': '*', 'Access-Control-Allow-Headers': '*',
               'Access-Control-Allow-Methods': 'POST'}
    calls = []

    def kernel(route):
        if route.request.method == 'OPTIONS':
            route.fulfill(status=204, headers=headers)
            return
        assert route.request.headers['authorization'] == 'Token test'
        endpoint = route.request.url.split('/')[-1]
        calls.append(endpoint)
        if endpoint == 'getFile':
            route.fulfill(path=ROOT / 'src/public/images/demo-1.jpg', headers=headers)
            return
        assert endpoint == 'exportMdContent' and route.request.post_data_json['id'] == doc
        route.fulfill(json={'code': 0, 'data': {'content': exported, 'hPath': '/随笔/思源标题'}}, headers=headers)

    def create(slug, source):
        data = dict(slug=slug, title='博客标题', body=initial, date='2026-02-03',
                    extra=['siyuanId: ' + source], tags=['旅行'])
        return page.request.post(url + 'api/posts/save', data=data).json()['id']

    page.route('http://127.0.0.1:6806/**', kernel)
    page.goto(url + '#/new/siyuan-example')
    apply = page.locator('[data-sy-apply]')
    lines = page.locator('[data-sy-lines]')
    lines.wait_for()
    assert not apply.is_visible() and not calls
    assert page.locator('[data-sy-dialog]').evaluate("e => e.scrollWidth <= e.clientWidth")
    page.click('[data-sy-close]')
    create('route', target)
    post_id = create('walk', doc)
    page.goto(url + '#/edit/' + str(post_id))
    expect(page.locator(".ed-title")).to_have_value("博客标题")

    def saved():
        return page.request.get(url + 'api/posts/get?id=' + str(post_id)).json()

    def read():
        page.click('[data-ed-more] summary')
        page.click('[data-sy-open]')
        assert page.input_value('[data-sy-id]') == doc
        page.fill('[data-sy-token]', 'test')
        page.click('[data-sy-read]')
        lines.wait_for()

    read()
    assert '只在博客里改过' in lines.inner_text() and '[[route|路线]]' in lines.inner_text()
    page.click('[data-sy-view=links]')
    assert '/blog/route/' in page.inner_text('[data-sy-pane=links]')
    page.click('[data-sy-close]')
    assert saved()['body'] == initial
    read()
    with page.expect_response('**/api/posts/save'):
        apply.click()
    post = saved()
    assert post['body'] == '第一行\n看 [[route|路线]]' and post['state'] == 'draft'
    assert post['title'] == '博客标题' and post['tags'] == ['旅行'] and post['slug'] == 'walk'
    read()
    assert '正文相同' in lines.inner_text() and not apply.is_visible()
    page.click('[data-sy-close]')
    exported += '\n![山](assets/mountain.jpg)'
    read()
    assert '上传图片' in apply.inner_text()
    apply.click()
    page.locator('[data-sy-lines]').get_by_text('/media/').wait_for()
    assert saved()['body'] == post['body']
    with page.expect_response('**/api/posts/save'):
        apply.click()
    assert '/media/' in saved()['body'] and calls.count('getFile') == 1
    assert not errors, errors


def exercise_weekly(page, url):
    sample = dict(slug='ai-weekly-sample', title='周报筛选测试', body='示例', date='2026-12-18',
                  extra=['series: AI 周报'], tags=['AI', '每周速报'])
    assert page.request.post(url + 'api/posts/save', data=sample).ok
    page.goto(url + '#/posts')
    page.locator('[data-post-filter] [data-filter=weekly]').click()
    expect(page.locator('[data-post-list] .pi-title')).to_have_text(['周报筛选测试'])
    assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
    page.locator('[data-post-list] .pi-title').click()
    page.locator('[data-ed-publish]').click()
    meter = page.locator('.job-progress')
    expect(meter).to_be_visible()
    for _ in range(9):
        assert page.request.post(url + 'api/publish-all', data={}).ok
    queue = page.locator('.job-queue')
    expect(queue).to_be_visible()
    expect(queue.locator('li').first).to_contain_text('执行中 · 发布：周报筛选测试')
    assert queue.evaluate('el => el.scrollHeight > el.clientHeight')
    expect(meter).to_have_attribute('value', '6')
    page.goto(url + '#/posts')
    page.locator('[data-post-filter] [data-filter=all]').click()
    assert page.locator('[data-post-list] .pi-title').count() > 1


def exercise_sources(page, url):
    page.goto(url + '#/sources')
    pane = page.locator('[data-pane="sources"]')
    pane.locator('summary').click()
    expect(pane.get_by_text('409 文章地址冲突')).to_be_visible()
    pane.locator('form input').fill('每周推送')
    pane.get_by_text('创建接口').click()
    secret = pane.get_by_text('复制令牌')
    expect(secret).to_be_visible()
    assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
    pane.get_by_text('已保存，隐藏令牌').click()
    expect(secret).to_have_count(0)
    card = pane.locator('article').last
    card.get_by_text('改名').click()
    card.locator('input').fill('周报二号')
    card.get_by_text('保存', exact=True).click()
    expect(card.locator('h2')).to_have_text('周报二号')
    for label in ['停用', '启用', '重置令牌', '确认作废旧令牌？']:
        card.get_by_text(label, exact=True).click()
    expect(secret).to_be_visible()
    page.locator('[data-tab="posts"]').click()
    expect(secret).to_have_count(0)
    page.locator('[data-tab="sources"]').click()
    expect(card.locator('h2')).to_have_text('周报二号')
    expect(secret).to_have_count(0)
    card.get_by_text('删除', exact=True).click()
    card.get_by_text('确认删除接口和记录？').click()
    expect(pane.locator('article')).to_have_count(1)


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
            review = browser.new_page(viewport={'width': 390, 'height': 844})
            review.set_default_timeout(6000)
            exercise_import(review, f'http://127.0.0.1:{number}/_admin/')
            weekly = browser.new_page(viewport={'width': 360, 'height': 800})
            weekly.set_default_timeout(6000)
            exercise_weekly(weekly, f'http://127.0.0.1:{number}/_admin/')
            for width in (1280, 360):
                weekly.set_viewport_size({'width': width, 'height': 800})
                exercise_sources(weekly, f'http://127.0.0.1:{number}/_admin/')
            browser.close()
        print('Live editor checks passed')
    finally:
        server.terminate()
        server.wait()
