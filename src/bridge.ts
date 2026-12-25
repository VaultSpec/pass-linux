/**
 * What makes the web app at home in a desktop window.
 *
 * - API calls: the window's origin (tauri://localhost, http://tauri.localhost on Windows) isn't one the Pass and
 *   Cloud APIs accept cross-origin, so calls to them, and to attachment storage, go through the app's Rust side
 *   (tauri-plugin-http), which has no CORS. Only these hosts are reachable that way (src-tauri/capabilities).
 *   Everything the web app encrypts is still encrypted here, before the request leaves the window.
 * - Links: a desktop window has no tabs, so web links open in the default browser.
 * - Unlock with a PIN: `window.vspDesktop` tells the web app it may offer a PIN, and lends it the system keyring
 *   (src-tauri/src/secrets.rs) for a PIN that also works when the app starts. Only sealed data goes there.
 */
import { invoke } from '@tauri-apps/api/core'
import { fetch as nativeFetch } from '@tauri-apps/plugin-http'
import { openUrl } from '@tauri-apps/plugin-opener'

const PASS_API = import.meta.env.VITE_PASS_API ?? ''
const CLOUD_API = import.meta.env.VITE_CLOUD_API ?? ''

const apiOrigins = [PASS_API, CLOUD_API].filter((u) => /^https?:\/\//.test(u)).map((u) => new URL(u).origin)
/** Password Health's breach check asks Have I Been Pwned about the first 5 characters of a hash. */
const breaches = 'https://api.pwnedpasswords.com/range/'
const attachments = /^https:\/\/[a-z0-9.-]+\.t3\.storageapi\.dev\//i

export function viaApp(url: string): boolean {
  return apiOrigins.some((o) => url === o || url.startsWith(o + '/')) || attachments.test(url) || url.startsWith(breaches)
}

function urlOf(input: RequestInfo | URL): string {
  return typeof input === 'string' ? input : input instanceof URL ? input.href : input.url
}

const pageFetch = window.fetch.bind(window)
window.fetch = (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
  const url = urlOf(input)
  if (!viaApp(url)) return pageFetch(input, init)
  // The web app treats a rejected fetch as "no connection": keep it a TypeError, as the page's fetch would.
  return nativeFetch(input, init).catch((e: unknown) => { throw new TypeError(e instanceof Error ? e.message : String(e)) })
}

function external(href: string): boolean {
  try {
    const u = new URL(href, location.href)
    return (u.protocol === 'https:' || u.protocol === 'http:' || u.protocol === 'mailto:') && u.origin !== location.origin
  } catch { return false }
}

// window.open: web links go to the browser. Anything else (a blank tab for a file preview) gets null, so the web app
// saves the file instead.
window.open = (url?: string | URL): Window | null => {
  const href = url == null ? '' : String(url)
  if (href && external(href)) void openUrl(new URL(href, location.href).href)
  return null
}

document.addEventListener('click', (e) => {
  if (e.defaultPrevented || e.button !== 0) return
  const a = (e.target as Element | null)?.closest?.('a[href]') as HTMLAnchorElement | null
  if (!a || a.hasAttribute('download') || !external(a.href)) return
  e.preventDefault()
  void openUrl(a.href)
}, true)

window.vspDesktop = {
  secrets: {
    available: () => invoke<boolean>('secret_available'),
    get: (name) => invoke<string | null>('secret_get', { name }),
    set: (name, value) => invoke<void>('secret_set', { name, value }),
    delete: (name) => invoke<void>('secret_delete', { name }),
  },
}
