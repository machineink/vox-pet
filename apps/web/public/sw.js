// Offline shell: the app's files are cached; the API is always fetched live
// (pet state comes from the server's clock, so a stale copy would mislead).
const CACHE = "vox-pet-v2";
self.addEventListener("install", (e) => {
  e.waitUntil(caches.open(CACHE).then((c) => c.addAll(["/", "/index.html", "/manifest.webmanifest", "/icon.svg", "/pkg/pet_wasm_bg.wasm"])));
  self.skipWaiting();
});
self.addEventListener("activate", (e) => {
  e.waitUntil(caches.keys().then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k)))));
  self.clients.claim();
});
self.addEventListener("fetch", (e) => {
  const url = new URL(e.request.url);
  if (e.request.method !== "GET" || url.origin !== location.origin || url.pathname.startsWith("/v1/")) return;
  // Network first, cache as fallback, so a new build shows up at once.
  e.respondWith(
    fetch(e.request)
      .then((res) => {
        const copy = res.clone();
        if (res.ok) void caches.open(CACHE).then((c) => c.put(e.request, copy));
        return res;
      })
      .catch(() => caches.match(e.request).then((r) => r ?? caches.match("/index.html")))
      .then((r) => r ?? new Response("offline", { status: 503 })),
  );
});

// Reminders (pet-api PushMessage: { title, pet_urn }).
self.addEventListener("push", (e) => {
  let msg = { title: "vox.pet", pet_urn: "" };
  try {
    msg = { ...msg, ...e.data.json() };
  } catch {
    // not JSON: show the default
  }
  e.waitUntil(
    self.registration.showNotification(msg.title, {
      icon: "/icon.svg",
      badge: "/icon.svg",
      tag: msg.pet_urn || "vox-pet",
      data: { pet: msg.pet_urn },
    }),
  );
});

self.addEventListener("notificationclick", (e) => {
  e.notification.close();
  e.waitUntil(
    self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((wins) => {
      const open = wins.find((w) => new URL(w.url).origin === location.origin);
      return open ? open.focus() : self.clients.openWindow("/");
    }),
  );
});
