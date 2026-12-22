// Counts the page's visits and records its sessions with PostHog, on a page
// whose owner turned it on. Off unless they do: build-page.sh copies this
// file and posthog.js into the page, and names them in index.html, only
// when it is given a PostHog project key (GP_PAGE_POSTHOG_KEY, and
// GP_PAGE_POSTHOG_HOST for the address events go to), which it writes in
// page.json's `analytics.posthog`; the About box then says so. No key is in
// the repo's page source: this file reads it from page.json.
//
// posthog.js is posthog-js's array.full.no-external.js, pinned in
// scripts/web/package.json: the whole library in one file that loads nothing
// from elsewhere, since the Content-Security-Policy allows scripts from the
// page's own files only, and none inline. Events go to the key's https
// address, which connect-src allows.
//
// posthog.js (0.8 MB) is not named in index.html: this file adds it once
// the page has loaded and the browser is idle, so the page and its game
// are there first and the page's first download stays what the page check
// holds it to (check-page.mjs's no-rom-fetch, under 1 MB before a ROM is
// picked, everything counted).
//
// A page served from this machine (`gp registry serve`'s), or opened by an
// automated browser (navigator.webdriver: the release check's, at the
// hidden version's preview address too, whose check holds every request to
// the page's own server and its source), starts nothing and asks PostHog
// for nothing.
(function () {
  "use strict";
  var host = location.hostname;
  if (navigator.webdriver || host === "localhost" || host === "127.0.0.1" || host === "[::1]") return;
  var start = function () {
    fetch("page.json")
      .then(function (r) {
        return r.ok ? r.json() : null;
      })
      .then(function (page) {
        var ph = page && page.analytics && page.analytics.posthog;
        if (!ph || typeof ph.key !== "string" || !/^phc_[A-Za-z0-9]+$/.test(ph.key)) return;
        var api = typeof ph.host === "string" && /^https:\/\/[^\s/?#]+$/.test(ph.host) ? ph.host : "https://us.i.posthog.com";
        var lib = document.createElement("script");
        lib.src = "posthog.js";
        lib.onload = function () {
          if (!window.posthog) return;
          window.posthog.init(ph.key, {
            api_host: api,
            defaults: "2026-05-30",
            disable_external_dependency_loading: true
          });
        };
        document.body.appendChild(lib);
      })
      .catch(function () {});
  };
  var later = function () {
    if (typeof window.requestIdleCallback === "function") window.requestIdleCallback(start, { timeout: 5000 });
    else setTimeout(start, 1500);
  };
  if (document.readyState === "complete") later();
  else window.addEventListener("load", later);
})();
