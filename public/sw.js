const CACHE_VERSION = "voice-notes-v2";
const APP_SHELL = [
  "./",
  "./index.html",
  "./manifest.json",
  "./icon-192.png",
  "./icon-512.png",
  "./apple-touch-icon.png",
  "./js/audio.js",
  "./js/stt.js",
  "./js/worker.js",
  "./js/whisper/shout.wasm.js"
];

function withIsolationHeaders(response) {
  if (!response || response.status === 0 || response.type === "opaque") {
    return response;
  }
  const headers = new Headers(response.headers);
  headers.set("Cross-Origin-Embedder-Policy", "require-corp");
  headers.set("Cross-Origin-Opener-Policy", "same-origin");
  return new Response(response.body, {
    status: response.status,
    statusText: response.statusText,
    headers
  });
}

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(CACHE_VERSION).then((cache) => cache.addAll(APP_SHELL))
  );
  self.skipWaiting();
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      const keys = await caches.keys();
      const oldKeys = keys.filter((k) => k !== CACHE_VERSION);
      await Promise.all(oldKeys.map((k) => caches.delete(k)));
      await self.clients.claim();

      if (oldKeys.length > 0) {
        const clients = await self.clients.matchAll({ type: "window" });
        for (const client of clients) {
          client.postMessage({ type: "SW_UPDATED", version: CACHE_VERSION });
        }
      }
    })()
  );
});

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET") return;

  const url = new URL(req.url);
  // Only cache same-origin App Shell & Trunk WASM/JS/CSS assets;
  // HuggingFace model weights are cached permanently in IndexedDB.
  if (url.origin !== self.location.origin) return;

  event.respondWith(
    (async () => {
      const cache = await caches.open(CACHE_VERSION);
      const cached = await cache.match(req, { ignoreSearch: req.mode === "navigate" });
      if (cached) {
        return withIsolationHeaders(cached);
      }

      try {
        const networkResp = await fetch(req);
        if (networkResp && networkResp.ok) {
          cache.put(req, networkResp.clone());
        }
        return withIsolationHeaders(networkResp);
      } catch (err) {
        if (req.mode === "navigate") {
          const fallback = await cache.match("./index.html");
          if (fallback) return withIsolationHeaders(fallback);
        }
        throw err;
      }
    })()
  );
});
