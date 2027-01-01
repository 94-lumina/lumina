// Run: node --test "browser-extension/tests/*.test.js"
"use strict";

const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.join(__dirname, "..", "background.js"), "utf8");

const settle = () => new Promise((done) => setImmediate(done));

/** background.js with a made-up browser around it. */
const load = (running = true) => {
  const world = { sockets: [], connect: null, now: 10000, running };
  class Socket {
    static OPEN = 1;
    constructor() {
      this.readyState = 0;
      this.sent = [];
      world.sockets.push(this);
    }
    open() {
      this.readyState = 1;
      this.onopen();
    }
    send(text) {
      this.sent.push(JSON.parse(text));
    }
  }
  vm.runInNewContext(source, {
    chrome: { runtime: { onConnect: { addListener: (listen) => (world.connect = listen) } } },
    WebSocket: Socket,
    fetch: () => (world.running ? Promise.resolve() : Promise.reject(new Error("refused"))),
    Date: { now: () => world.now },
  });
  world.tab = (id) => {
    const tab = { told: [] };
    let hear;
    let leave;
    world.connect({
      sender: { tab: { id } },
      postMessage: (state) => tab.told.push(JSON.parse(JSON.stringify(state))),
      onMessage: { addListener: (listen) => (hear = listen) },
      onDisconnect: { addListener: (listen) => (leave = listen) },
    });
    tab.says = async (message) => {
      hear(message);
      await settle();
    };
    tab.plays = (playing = true) => tab.says({ type: "clock", position: 1, playing, rate: 1 });
    tab.close = () => leave();
    return tab;
  };
  return world;
};

const types = (socket) => socket.sent.map((message) => message.type);

test("without Lumina no WebSocket is opened, and the tab is told", async () => {
  const world = load(false);
  const tab = world.tab(1);
  await tab.plays();
  assert.equal(world.sockets.length, 0);
  assert.equal(tab.told.at(-1).connected, false);
  world.running = true;
  world.now += 3000;
  await tab.plays();
  assert.equal(world.sockets.length, 1);
});

test("the greeting goes first and the volume reaches the tab", async () => {
  const world = load();
  const tab = world.tab(1);
  await tab.plays();
  const [socket] = world.sockets;
  socket.open();
  await tab.plays();
  assert.deepEqual(types(socket), ["hello", "clock"]);
  assert.equal(tab.told.at(-1).current, true);
  socket.onmessage({ data: JSON.stringify({ type: "volume", value: 0.4 }) });
  assert.equal(tab.told.at(-1).volume, 0.4);
});

test("a voice that does not load reaches the tab, and is forgotten with the connection", async () => {
  const world = load();
  const tab = world.tab(1);
  await tab.plays();
  const [socket] = world.sockets;
  socket.open();
  socket.onmessage({ data: JSON.stringify({ type: "voice", ready: false }) });
  assert.equal(tab.told.at(-1).ready, false);
  socket.onclose();
  assert.equal(tab.told.at(-1).ready, true);
});

test("only the tab that is read has its sound lowered, and none without Lumina", async () => {
  const world = load();
  const first = world.tab(1);
  await first.plays();
  const [socket] = world.sockets;
  socket.open();
  const second = world.tab(2);
  await second.plays();
  await first.plays(false);
  socket.onmessage({ data: JSON.stringify({ type: "lower", level: 0.3 }) });
  assert.equal(second.told.at(-1).lower, 0.3);
  assert.equal(first.told.at(-1).lower, null);
  socket.onclose();
  assert.equal(second.told.at(-1).lower, null);
});

test("a failed translation reaches the tab, until another video is told", async () => {
  const world = load();
  const tab = world.tab(1);
  await tab.plays();
  const [socket] = world.sockets;
  socket.open();
  socket.onmessage({ data: JSON.stringify({ type: "translation", ready: false }) });
  assert.equal(tab.told.at(-1).translation, false);
  await tab.says({ type: "track", lines: [] });
  assert.equal(tab.told.at(-1).translation, true);
});

test("sentences sent back reach only the tab that is read", async () => {
  const world = load();
  const first = world.tab(1);
  await first.plays();
  const [socket] = world.sockets;
  socket.open();
  const second = world.tab(2);
  await second.plays();
  const lines = { type: "lines", video: "v", lines: [{ start: 1, end: 2, text: "Chào." }] };
  socket.onmessage({ data: JSON.stringify(lines) });
  assert.deepEqual(second.told.at(-1), lines);
  assert.notEqual(first.told.at(-1).type, "lines");
});

test("a Lumina of another version is told apart from one that is not open", async () => {
  const world = load();
  const tab = world.tab(1);
  await tab.plays();
  const [old] = world.sockets;
  old.open();
  assert.equal(old.sent[0].version, 2);
  // It closes without having said anything.
  old.onclose();
  assert.deepEqual([tab.told.at(-1).connected, tab.told.at(-1).outdated], [false, true]);
  world.running = false;
  world.now += 3000;
  await tab.plays();
  assert.equal(tab.told.at(-1).outdated, false, "closed: nothing is known of it");
  world.running = true;
  world.now += 3000;
  await tab.plays();
  const socket = world.sockets.at(-1);
  socket.open();
  socket.onmessage({ data: JSON.stringify({ type: "volume", value: 1 }) });
  assert.deepEqual([tab.told.at(-1).connected, tab.told.at(-1).outdated], [true, false]);
});

test("a connection that never opened says nothing of versions", async () => {
  const world = load();
  const tab = world.tab(1);
  await tab.plays();
  world.sockets[0].onclose();
  assert.deepEqual([tab.told.at(-1).connected, tab.told.at(-1).outdated], [false, false]);
});

test("the tab that started playing last is read", async () => {
  const world = load();
  const first = world.tab(1);
  await first.plays();
  const [socket] = world.sockets;
  socket.open();
  const second = world.tab(2);
  await second.plays();
  assert.equal(second.told.at(-1).current, true);
  assert.equal(first.told.at(-1).current, false);
  assert.ok(types(socket).includes("gone"));
  socket.sent.length = 0;
  await first.plays();
  assert.deepEqual(types(socket), [], "the other one goes on unheard");
  await second.plays(false);
  await first.plays();
  assert.equal(first.told.at(-1).current, true);
});

test("a tab switched off or closed is read no more", async () => {
  const world = load();
  const tab = world.tab(1);
  await tab.plays();
  const [socket] = world.sockets;
  socket.open();
  await tab.plays();
  socket.sent.length = 0;
  await tab.says({ type: "off" });
  assert.deepEqual(types(socket), ["gone"]);
  await tab.plays();
  socket.sent.length = 0;
  tab.close();
  assert.deepEqual(types(socket), ["gone"]);
});
