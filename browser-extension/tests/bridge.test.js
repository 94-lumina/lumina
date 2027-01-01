// Run: node --test "browser-extension/tests/*.test.js"
"use strict";

const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.join(__dirname, "..", "bridge.js"), "utf8");

test("a connection that breaks tells the page to leave the video as it was", () => {
  const posted = [];
  let receive;
  let lost;
  const window = {
    addEventListener: (kind, listen) => (receive = listen),
    postMessage: (data) => posted.push(JSON.parse(JSON.stringify(data))),
  };
  const port = {
    onMessage: { addListener: () => {} },
    onDisconnect: { addListener: (listen) => (lost = listen) },
    postMessage: () => {},
  };
  vm.runInNewContext(source, {
    window,
    location: { origin: "https://www.youtube.com" },
    chrome: { runtime: { connect: () => port } },
  });
  receive({ source: window, data: { lumina: "page", message: { type: "clock" } } });
  lost();
  assert.equal(posted.at(-1).state.lower, null);
  assert.equal(posted.at(-1).state.current, false);
});

test("what is heard from background.js reaches the page as what it is", () => {
  const posted = [];
  let receive;
  let hear;
  const window = {
    addEventListener: (kind, listen) => (receive = listen),
    postMessage: (data) => posted.push(JSON.parse(JSON.stringify(data))),
  };
  const port = {
    onMessage: { addListener: (listen) => (hear = listen) },
    onDisconnect: { addListener: () => {} },
    postMessage: () => {},
  };
  vm.runInNewContext(source, {
    window,
    location: { origin: "https://www.youtube.com" },
    chrome: { runtime: { connect: () => port } },
  });
  receive({ source: window, data: { lumina: "page", message: { type: "clock" } } });
  hear({ connected: true });
  hear({ type: "lines", video: "v", lines: [] });
  assert.deepEqual(posted, [
    { lumina: "app", state: { connected: true } },
    { lumina: "lines", video: "v", lines: [] },
  ]);
});
