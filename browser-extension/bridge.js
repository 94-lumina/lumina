// Passes messages between a site's script (sites/), which the extension's own interfaces are
// closed to, and background.js.
(() => {
  "use strict";

  let port = null;

  const connect = () => {
    port = chrome.runtime.connect();
    port.onMessage.addListener((message) => {
      // Sentences to be shown, or else what the panel is to say.
      const { type, ...rest } = message;
      const data = type === "lines" ? { lumina: "lines", ...rest } : { lumina: "app", state: message };
      window.postMessage(data, location.origin);
    });
    port.onDisconnect.addListener(() => {
      port = null;
      // Nothing more comes this way, so the page must not wait to be told to raise its sound.
      const state = { connected: null, current: false, volume: null, ready: true, translation: true, lower: null };
      window.postMessage({ lumina: "app", state }, location.origin);
    });
  };

  window.addEventListener("message", (event) => {
    if (event.source !== window || event.data?.lumina !== "page") return;
    try {
      // The background worker sleeps when idle; a new connection wakes it.
      if (!port) connect();
      port.postMessage(event.data.message);
    } catch {
      // The extension was reloaded: this page must be too.
      port = null;
    }
  });
})();
