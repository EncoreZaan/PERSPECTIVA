// Lets the app open without a network. Browsers only accept JavaScript for a service worker: this
// is the only file of the project not in Rust, and nothing of the app is in it.
const CACHE = "perspectiva";
self.addEventListener("install", (e) => {
  self.skipWaiting();
  e.waitUntil(keepAll());
});
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));
self.addEventListener("fetch", (e) => {
  if (e.request.method === "GET" && new URL(e.request.url).origin === location.origin) e.respondWith(answer(e.request));
});

// The first visit is enough: the page and every file it names are kept at once.
async function keepAll() {
  const cache = await caches.open(CACHE);
  const page = await fetch("./");
  const names = (await page.clone().text()).matchAll(/["'](?:\.\/)?([\w-]+\.(?:js|wasm|png|webmanifest))["']/g);
  await cache.put("./", page);
  await cache.addAll([...new Set([...names].map((m) => m[1]))]);
}

// The network first, so that a new version shows at once; what was kept otherwise.
async function answer(request) {
  const cache = await caches.open(CACHE);
  try {
    const fresh = await fetch(request);
    if (fresh.ok) {
      if (request.mode === "navigate") await forget(cache, await fresh.clone().text());
      await cache.put(request, fresh.clone());
    }
    return fresh;
  } catch (e) {
    const kept = await cache.match(request, { ignoreSearch: true });
    if (kept) return kept;
    throw e;
  }
}

// Files built by trunk carry a hash in their name: those the page no longer names are of no use.
async function forget(cache, page) {
  for (const r of await cache.keys()) {
    const name = new URL(r.url).pathname.split("/").pop();
    if (/-[0-9a-f]{8,}/.test(name) && !page.includes(name)) await cache.delete(r);
  }
}
