import { validServiceAccountSubject as uuid } from './permissions.ts'
import { localeSource, permissionBookmark, restoreBookmark } from './browserPolicy.ts'
import registry from '../../locales.json' with { type: 'json' }

export type Locale = string
export const { defaultLocale, locales } = registry
export const developerTopics = ['quickstart', 'identity', 'architecture', 'deployment'] as const
export type DeveloperTopic = typeof developerTopics[number]
export const portalPages = ['overview', 'companies', 'blueprint', 'discussions', 'developers', 'studio', 'account', 'admin', 'permission-guide', ...developerTopics] as const
export type Page = typeof portalPages[number]

export function isDeveloperTopic(value: string): value is DeveloperTopic {
  return developerTopics.some(topic => topic === value)
}

function pageSegment(page: Page): string {
  if (page === 'overview') return ''
  return isDeveloperTopic(page) ? 'developers/' + page : page
}

export function pageHref(locale: Locale, page: Page): string {
  return '/' + locale + '/' + pageSegment(page)
}

function pageAt(path: string) {
  if (/^companies\/[^/]+$/.test(path)) return 'companies'
  if (path.startsWith('discussions/')) return 'discussions'
  return portalPages.find(page => pageSegment(page) === path)
}

export function isPortalPath(pathname: string): boolean {
  const [code, ...segments] = pathname.slice(1).split('/')
  return locales.some(locale => locale.code === code) && pageAt(segments.join('/').replace(/\/$/, '')) !== undefined
}

export function resolveRoute(url: URL, saved: string | null, languages = registry) {
  const segments = url.pathname.slice(1).split('/')
  const explicit = languages.locales.find(item => item.code === segments[0])
  if (explicit) segments.shift()
  const remembered = languages.locales.find(item => item.code === saved)
  const source = localeSource(Boolean(explicit), Boolean(remembered))
  const locale = source === 'url' ? explicit!.code : source === 'saved' ? remembered!.code : languages.defaultLocale
  let path = segments.join('/').replace(/\/$/, '')
  let hash = url.hash
  if (!path && hash) {
    // Previously published bookmarks stored the route in the fragment on the locale home.
    const oldPath = hash === '#identity' ? 'developers/identity' : hash === '#settings' ? 'studio' : hash.slice(1)
    const known = Boolean(pageAt(oldPath))
    if (restoreBookmark(true, known, known && new URL('/' + oldPath, url).pathname === '/' + oldPath)) {
      path = oldPath
      hash = hash === '#settings' ? '#settings' : ''
    }
  }
  if (permissionBookmark(path === 'admin', hash === '#permission-guide')) {
    path = 'permission-guide'
    hash = ''
  }
  const page = pageAt(path)
  const suffix = '/' + (page ? path : '') + url.search + hash
  return { locale, page: page ?? 'overview', suffix }
}

export function languageLocation(url: URL, locale: Locale): string {
  return '/' + locale + resolveRoute(url, null).suffix
}

export const navigationEvent = 'chrono-portal-navigate'

export function navigateTo(href: string) {
  if (href === location.pathname + location.search + location.hash) return
  history.pushState(null, '', href)
  window.dispatchEvent(new Event(navigationEvent))
}

export function localized<T>(catalogs: Record<Locale, T>, locale: Locale): T {
  return catalogs[locale] ?? catalogs[defaultLocale]
}

export function docPath(path: string, locale: Locale): string {
  return locale === defaultLocale ? path : path.replace(/\.md$/, '.' + locale + '.md')
}

const deskBookmark = 'orbit:desk-login'
type TabStorage = () => Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>
const tabStorage: TabStorage = () => sessionStorage

// A short-lived navigation hint, never a request, a grant or a return URL.
function deskSelection(view: unknown, hash: unknown, section: unknown) {
  if (typeof view === 'string' && /^[a-z][a-z0-9_]{0,47}$/.test(view)) {
    return { view, hash: typeof hash === 'string' && /^#record-[1-9][0-9]{0,15}-[a-f0-9]{24}$/.test(hash) ? hash : '' }
  }
  if (section === 'outputs') {
    return { section, hash: typeof hash === 'string' && /^#output-[a-f0-9]{24}$/.test(hash) ? hash : '' }
  }
  return { section: section === 'team' || section === 'jobs' ? section : '' }
}

export function rememberDesk(url: URL, subject: string | null, storage = tabStorage, at = Date.now()) {
  try {
    const tab = storage()
    tab.removeItem(deskBookmark)
    const q = url.searchParams
    const organization = subject ? q.get('organization') : null
    if (organization !== null && !uuid(organization)) return
    const selection = organization ? deskSelection(q.get('view'), url.hash, q.get('section')) : {}
    tab.setItem(deskBookmark, JSON.stringify({ at, subject, organization, ...selection }))
  } catch { /* With storage disabled the regular account page remains the destination. */ }
}

export function takeDeskReturn(url: URL, subject: string | null, storage = tabStorage, now = Date.now()) {
  try {
    const tab = storage()
    const raw = tab.getItem(deskBookmark)
    if (!raw) return null
    tab.removeItem(deskBookmark)
    const { locale } = resolveRoute(url, null)
    if (!subject || url.pathname !== pageHref(locale, 'account') || url.search || url.hash) return null
    const b = JSON.parse(raw)
    // Same lifetime as the OAuth flow. Rebuild a local path from validated fields only.
    if (!Number.isSafeInteger(b.at) || b.at > now || now - b.at >= 600_000 ||
        (b.subject !== subject && b.subject !== null)) return null
    const base = pageHref(locale, 'blueprint') + '?studio=1'
    if (b.organization === null) return base
    if (b.subject !== subject || !uuid(b.organization)) return null
    const desk = base + '&organization=' + b.organization
    const { view, hash, section } = deskSelection(b.view, b.hash, b.section)
    if (view) return desk + '&view=' + view + hash
    return section ? desk + '&section=' + section + (hash ?? '') : desk
  } catch { return null }
}
