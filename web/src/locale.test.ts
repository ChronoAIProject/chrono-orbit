import test from 'node:test'
import assert from 'node:assert/strict'
import { deskBrowseRead, prepareDeskRenewal, rememberDesk, takeDeskReturn, docPath, languageLocation, isPortalPath, localized, pageHref, portalPages, resolveRoute } from './locale.ts'
import { compileGuide } from './guideMarkdown.ts'

test('the first visit uses English and a returning visit uses the saved language', () => {
  assert.equal(resolveRoute(new URL('https://app.test/'), null).locale, 'en')
  assert.equal(resolveRoute(new URL('https://app.test/'), 'zh').locale, 'zh')
  assert.equal(resolveRoute(new URL('https://app.test/'), 'other').locale, 'en')
})

test('shareable page links use the explicit language and survive switching back and refreshing', () => {
  for (const page of portalPages) {
    const url = new URL(pageHref('zh', page), 'https://app.test')
    assert.equal(url.hash, '')
    const route = resolveRoute(url, 'en')
    assert.equal(route.locale, 'zh')
    assert.equal(route.page, page)
    assert.equal(languageLocation(url, 'zh'), url.pathname)
    const translated = new URL(languageLocation(url, 'en'), url)
    assert.equal(translated.pathname, pageHref('en', page))
    assert.equal(resolveRoute(translated, 'zh').page, page)
    assert.equal(languageLocation(translated, 'zh'), url.pathname)
    assert.equal(isPortalPath(url.pathname), true)
  }
  assert.equal(pageHref('zh', 'overview'), '/zh/')
  assert.equal(pageHref('zh', 'identity'), '/zh/developers/identity')
  assert.equal(pageHref('en', 'studio'), '/en/studio')
  for (const path of ['/api/auth/nyxid/login', '/assets/index.js', '/en/other']) assert.equal(isPortalPath(path), false)
})

test('published bookmarks and a legacy OAuth return resolve to the canonical path', () => {
  for (const [before, after] of [
    ['/?auth=cancelled&source=a%2Fb#account', '/zh/account?auth=cancelled&source=a%2Fb'],
    ['/zh/admin?from=bookmark#permission-guide', '/zh/permission-guide?from=bookmark'],
    ['/zh#settings', '/zh/studio#settings'],
    ['/zh/#studio', '/zh/studio'],
    ['/zh/#identity', '/zh/developers/identity'],
    ['/zh/#developers/architecture', '/zh/developers/architecture'],
    ['/zh/?source=chat#discussions/thread/123', '/zh/discussions/thread/123?source=chat'],
    ['/zh/#discussions/organization/team%3A1', '/zh/discussions/organization/team%3A1'],
    ['/zh/account/?source=link#browser-heading', '/zh/account?source=link#browser-heading'],
    ['/developers/deployment', '/zh/developers/deployment'],
  ]) {
    const url = new URL(before, 'https://app.test')
    assert.equal(languageLocation(url, 'zh'), after)
    assert.equal(resolveRoute(url, 'zh').page, resolveRoute(new URL(after, url), null).page)
  }
})

test('changing language keeps the Studio inspector anchor and URL parameters', () => {
  const bookmark = new URL('https://app.test/zh/?source=preview#settings')
  const studio = new URL(languageLocation(bookmark, 'zh'), bookmark)
  assert.equal(studio.pathname, '/zh/studio')
  assert.equal(languageLocation(studio, 'en'), '/en/studio?source=preview#settings')
})

test('guide compilation preserves app actions and links to the correct repository anchors', () => {
  const source = 'https://github.com/example/custom-template'
  const html = compileGuide([
    '[Identity](./identity.zh.md)',
    '[Architecture](../docs/architecture.md)',
    '[Deployment](deployment.md)',
    '[Section of Identity](identity.zh.md#browser-setup)',
    '[OAuth](../api/oauth.zh.md#client)',
    '[Local section](#verify)',
    '[Studio](/zh/studio)',
    '[OpenAPI](/api/openapi.json)',
    '[External](https://example.com/docs#task)',
    '[English](quickstart.md)',
  ].join('\n\n'), 'quickstart.zh.md', source)
  for (const href of ['identity', 'architecture', 'deployment',
    source + '/blob/HEAD/docs/identity.zh.md#browser-setup', source + '/blob/HEAD/api/oauth.zh.md#client',
    source + '/blob/HEAD/docs/quickstart.zh.md#verify', '/zh/studio', '/api/openapi.json', 'https://example.com/docs#task',
    '/en/developers/quickstart']) {
    assert.ok(html.includes('href="' + href + '"'), href)
  }
})

test('a third registered language uses the same navigation, catalog and documentation rules', () => {
  const languages = { defaultLocale: 'en', locales: [{ code: 'en', label: 'English' }, { code: 'pt-BR', label: 'Português' }] }
  const url = new URL('https://app.test/pt-BR/developers/identity')
  assert.equal(resolveRoute(url, null, languages).locale, 'pt-BR')
  assert.equal(resolveRoute(new URL('https://app.test/'), 'pt-BR', languages).locale, 'pt-BR')
  assert.equal(resolveRoute(new URL('https://app.test/en/developers/identity'), 'pt-BR', languages).locale, 'en')
  assert.equal(localized({ en: 'guide', 'pt-BR': 'guia' }, 'pt-BR'), 'guia')
  assert.equal(localized({ en: 'guide' }, 'pt-BR'), 'guide')
  assert.equal(docPath('api/README.md', 'pt-BR'), 'api/README.pt-BR.md')
  assert.equal(docPath('api/README.md', 'en'), 'api/README.md')
})

const org = '11111111-2222-3333-4444-555555555555'
const record = '#record-2-0123456789abcdefabcdefab'
const site = 'https://app.test/zh/'
const desk = 'blueprint?studio=1&organization=' + org
function bookmark(path: string, owner: string | null = 'person-A') {
  const data = new Map<string, string>()
  const storage = () => ({
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => { data.set(key, value) },
    removeItem: (key: string) => { data.delete(key) },
  })
  rememberDesk(new URL(site + path), owner, storage, 3000)
  return { data, storage, read: (user: string | null = 'person-A', path = 'account', now = 4000) =>
    takeDeskReturn(new URL(site + path), user, storage, now) }
}

test('a desk sign-in restores only the selected view and row once, with no arbitrary URL or write input', () => {
  const b = bookmark(desk + '&view=source_1&next=https://wrong.test&text=private&submit=1' + record)
  assert.doesNotMatch([...b.data.values()].join(''), /wrong|text|private|submit/)
  assert.equal(b.read(), '/zh/' + desk + '&view=source_1' + record)
  assert.equal(b.read(), null)
  for (const section of ['team', 'jobs', 'outputs']) {
    assert.equal(bookmark(desk + '&section=' + section).read(), '/zh/' + desk + '&section=' + section)
  }
  assert.equal(bookmark(desk, null).read(), '/zh/blueprint?studio=1')
  const library = desk + '&section=outputs'
  const delivery = '#output-0123456789abcdef01234567'
  assert.equal(bookmark(library + delivery).read(), '/zh/' + library + delivery)
  assert.equal(bookmark(library + '#output-bad').read(), '/zh/' + library)
  assert.equal(bookmark(library + delivery).read('another'), null)
})

test('local desk sign-in starts once per tab window and only returns to the same verified account', () => {
  const url = new URL('http://localhost:24604/zh/'+desk+'&view=items'+record)
  const b = bookmark(desk)
  b.data.clear()
  assert.equal(prepareDeskRenewal(url,'person-A',b.storage,3000),true)
  assert.equal(b.read(),'/zh/'+desk+'&view=items'+record)
  assert.equal(prepareDeskRenewal(url,'person-A',b.storage,5000),false)
  assert.equal(prepareDeskRenewal(url,'person-B',b.storage,5000),false)
  assert.equal(b.read(),null)
  assert.equal(prepareDeskRenewal(url,'person-A',b.storage,603000),true)
  assert.equal(b.read('person-B','account',603001),null)
  assert.equal(prepareDeskRenewal(url,'person-B',b.storage,603002),false)
})

test('in-page renewal is limited to idle, unedited company browsing and returns to the same output', () => {
  const local = 'http://localhost:24604/zh/'+desk
  const output = '&section=outputs#output-0123456789abcdef01234567'
  const state = {org, editing:false, pending:false, busy:false}
  for (const suffix of ['', '&section=team', '&section=jobs', output]) {
    const url = new URL(local+suffix)
    assert.ok(deskBrowseRead(url,state))
    for (const key of ['editing','pending','busy']) assert.equal(deskBrowseRead(url,{...state,[key]:true}),false)
    assert.equal(deskBrowseRead(url,{...state,org:'11111111-2222-3333-4444-555555555556'}),false)
  }
  for (const suffix of ['&view=records', '&section=edit', '&section=team&view=a', '&view=']) {
    assert.equal(deskBrowseRead(new URL(local+suffix),state),false)
  }
  const b = bookmark(desk)
  const url = new URL(local+output)
  assert.equal(prepareDeskRenewal(url,'person-A',b.storage,3000),true)
  assert.equal(prepareDeskRenewal(url,'person-A',b.storage,3001),false)
  assert.equal(b.read(),'/zh/'+desk+output)
  assert.equal(b.read(),null)
})

test('renewal leaves production, ambiguous routes, outstanding operations and unavailable storage alone', () => {
  const b = bookmark(desk)
  b.data.clear()
  const local = 'http://127.0.0.1:24604/zh/'
  const url = new URL(local+desk)
  for (const path of [site+desk,local+'companies?studio=1',local+'blueprint?studio=0',
    local+desk+'&organization='+org,local+desk+'&lifecycle=1',local+desk+'&submit=1',
    local+'blueprint?studio=1&organization=bad']) {
    assert.equal(prepareDeskRenewal(new URL(path),'person-A',b.storage,3000),false)
  }
  assert.equal(prepareDeskRenewal(url,'',b.storage,3000),false)
  assert.equal(prepareDeskRenewal(url,'person-A',()=>{throw Error('storage blocked')},3000),false)
  assert.equal(b.data.size,0)
  b.data.set('orbit:blueprint:'+JSON.stringify(['person-A',org]),'pending-request')
  assert.equal(prepareDeskRenewal(url,'person-A',b.storage,3000),false)
  assert.deepEqual([...b.data.values()],['pending-request'])
  assert.equal(prepareDeskRenewal(new URL(local+'blueprint?studio=1'),'person-A',b.storage,3000),true)
  assert.equal(b.read(),'/zh/blueprint?studio=1')
  assert.deepEqual([...b.data.values()].filter(value=>value==='pending-request'),['pending-request'])
})

test('cancellation, a different identity, expired or corrupted bookmarks never restore the prior desk', () => {
  for (const [user, path, time] of [['person-B'], [null], ['person-A','account?auth=failed'],
    ['person-A','account?auth=cancelled'], ['person-A','account#registration-heading'], ['person-A','companies'],
    ['person-A','account', 1000], ['person-A','account', 610000]] as const) {
    const b = bookmark(desk)
    assert.equal(b.read(user, path, time), null)
    assert.equal(b.read(), null)
  }
  for (const bad of ['{', 'null', '{"subject":"person-A","at":3000,"organization":"//wrong.test"}']) {
    const b = bookmark(desk)
    b.data.forEach((_, k) => b.data.set(k, bad))
    assert.equal(b.read(), null)
  }
  assert.equal(bookmark(desk + '&view=//bad#record-wrong').read(), '/zh/' + desk)
  const blocked = () => { throw Error('storage disabled') }
  rememberDesk(new URL(site + desk), 'person-A', blocked)
  assert.equal(takeDeskReturn(new URL(site + 'account'), 'person-A', blocked), null)
})
