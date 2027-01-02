// Run: node --test "browser-extension/tests/*.test.js"
"use strict";

const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.join(__dirname, "..", "sites", "youtube.js"), "utf8");

const element = (tag) => ({
  tag,
  tagName: tag.toUpperCase(),
  style: {
    setProperty(name, value) {
      this[name] = value;
    },
  },
  setAttribute(name, value) {
    this[name] = value;
  },
  contains(other) {
    return Boolean(find(this, (node) => node === other));
  },
  children: [],
  listeners: {},
  append(...nodes) {
    this.children.push(...nodes);
  },
  prepend(...nodes) {
    this.children.unshift(...nodes);
  },
  addEventListener(kind, listen) {
    this.listeners[kind] = listen;
  },
});

const find = (node, wanted) =>
  wanted(node) ? node : node.children.map((child) => find(child, wanted)).find(Boolean);

const track = (languageCode, kind) => ({ languageCode, kind, vssId: `.${languageCode}` });

/** youtube.js on a made-up player. `bodies` are the lines each requested track answers with. */
const load = ({ tracks = [track("en", "asr")], translatable = true, bodies = {} } = {}) => {
  const world = { posted: [], requested: [], captions: { languageCode: "shown" }, now: 10000 };
  world.media = { volume: 0.8 };
  const heard = {};
  const controls = element("div");
  // The button of the captions, among others in a group of its own.
  world.group = [];
  const captions = { before: (node) => world.group.push(node) };
  controls.querySelector = () => captions;
  const player = element("div");
  let tick;
  let receive;
  const window = {
    addEventListener: (kind, listen) => (receive = listen),
    postMessage: (data) => world.posted.push(JSON.parse(JSON.stringify(data.message))),
    fetch: async (url) => {
      const q = new URL(url).searchParams;
      const name = q.get("tlang") ? `${q.get("lang")}>${q.get("tlang")}` : q.get("lang");
      world.requested.push(name);
      const text = (bodies[name] || []).map((utf8, i) => ({ tStartMs: i * 1000, segs: [{ utf8 }] }));
      const body = JSON.stringify({ events: text });
      return { status: 200, clone: () => ({ text: async () => body }), text: async () => body };
    },
  };
  Object.assign(player, {
    ad: false,
    state: 1,
    classList: { contains: () => player.ad },
    querySelector: (wanted) => {
      if (wanted === "video") return world.media;
      if (!wanted.startsWith(".ytp-settings-button")) return controls;
      return world.settingsOpen ? { click: () => (world.settingsOpen = false) } : null;
    },
    getPlayerState: () => player.state,
    getCurrentTime: () => 2,
    getPlaybackRate: () => 1,
    getOption: () => world.captions,
    loadModule: () => {},
    setOption: (module, option, value) => {
      world.captions = value;
      if (!value.languageCode || value.languageCode === "shown") return;
      const url = new URL("https://www.youtube.com/api/timedtext");
      url.searchParams.set("v", "v1");
      url.searchParams.set("lang", value.languageCode);
      if (value.kind) url.searchParams.set("kind", value.kind);
      const to = value.translationLanguage?.languageCode;
      if (to) url.searchParams.set("tlang", to);
      window.fetch(url.toString());
    },
    getPlayerResponse: () => ({
      videoDetails: { videoId: "v1", title: "A video" },
      captions: {
        playerCaptionsTracklistRenderer: {
          captionTracks: tracks,
          translationLanguages: translatable ? [{ languageCode: "vi" }] : [],
        },
      },
    }),
  });
  class Request {
    open() {}
  }
  world.drawn = { lines: [], look: null, ticks: [] };
  const drawing = () => ({
    add: (lines) => world.drawn.lines.push(...lines.map((line) => line.text)),
    clear: () => (world.drawn.lines = []),
    set: (look) => (world.drawn.look = JSON.parse(JSON.stringify(look))),
    tick: (clock) => world.drawn.ticks.push(clock),
  });
  const kept = new Map();
  vm.runInNewContext(source, {
    LuminaCaptions: drawing,
    localStorage: {
      getItem: (key) => kept.get(key) ?? null,
      setItem: (key, value) => kept.set(key, value),
    },
    window,
    location: { origin: "https://www.youtube.com" },
    document: {
      getElementById: () => player,
      createElement: element,
      createElementNS: (space, tag) => element(tag),
      head: element("head"),
      addEventListener: (kind, listen) => (heard[kind] = listen),
    },
    XMLHttpRequest: Request,
    URL,
    Date: { now: () => world.now },
    setTimeout: (done) => {
      const timer = { done };
      setImmediate(() => timer.done?.());
      return timer;
    },
    clearTimeout: (timer) => timer && (timer.done = null),
    setInterval: (run) => (tick = run),
  });
  world.player = player;
  world.tick = async () => {
    world.now += 1000;
    tick();
    // Long enough for a track to be taken, whose waits are immediate here.
    for (let i = 0; i < 200; i++) await new Promise((done) => setImmediate(done));
  };
  // A Lumina of today unless the test says otherwise.
  world.app = (state) =>
    receive({ source: window, data: { lumina: "app", state: { can: ["read-switch", "lines"], ...state } } });
  world.switch = async (on) => {
    const toggle = find(player, (node) => node.type === "checkbox");
    toggle.checked = on;
    toggle.listeners.change();
    await world.tick();
  };
  world.status = () => find(player, (node) => node.className === "lumina-status").textContent;
  world.panel = () => find(player, (node) => node.className === "lumina-panel");
  world.button = () => world.group[0];
  world.press = (target) => heard.pointerdown({ target });
  world.click = (event) => heard.click(event);
  world.lower = async (lower) => {
    world.app({ connected: true, current: true, volume: 1, lower });
    await new Promise((done) => setImmediate(done));
  };
  /** The viewer moves the player's volume. */
  world.turn = (volume) => {
    world.media.volume = volume;
    heard.volumechange();
  };
  /** Whether the choice can be pressed. */
  world.offered = (name) =>
    !find(player, (node) => node.className === "lumina-choice" && node.title === name).disabled;
  /** Presses one of the panel's choices. */
  world.choose = async (name) => {
    const choice = find(player, (node) => node.className === "lumina-choice" && node.title === name);
    choice.listeners.click();
    await world.tick();
  };
  world.lines = (video, lines) =>
    receive({ source: window, data: { lumina: "lines", video, lines } });
  world.clock = () => world.posted.filter((message) => message.type === "clock").at(-1);
  world.track = () => world.posted.filter((message) => message.type === "track").at(-1);
  /** Switched on, with Lumina there and this tab the one read. */
  world.read = async () => {
    await world.tick();
    await world.switch(true);
    world.app({ connected: true, current: true, volume: 1 });
    await world.tick();
  };
  return world;
};

test("the button is the app's icon, beside the captions button", async () => {
  const world = load();
  await world.tick();
  const button = world.button();
  assert.ok(find(button, (node) => node.tag === "svg"));
  assert.ok(!button.textContent);
});

test("the panel closes on a press anywhere else, not on one inside it", async () => {
  const world = load();
  await world.tick();
  const open = () => world.panel().style.display !== "none";
  assert.ok(!open());
  world.button().listeners.click({ stopPropagation: () => {} });
  assert.ok(open());
  world.press(world.panel().children[0]);
  world.press(world.button());
  assert.ok(open());
  world.press(world.player);
  assert.ok(!open());
});

test("a press on the picture that closes the panel does not pause the video", async () => {
  const world = load();
  await world.tick();
  /** A press and the click that follows it; whether the player never gets that click. */
  const click = (target) => {
    let stopped = false;
    world.press(target);
    world.click({ target, stopPropagation: () => (stopped = true) });
    return stopped;
  };
  const picture = element("video");
  assert.ok(!click(picture), "no panel, nothing of Lumina's");
  world.button().listeners.click({ stopPropagation: () => {} });
  assert.ok(click(picture));
  assert.ok(!click(picture), "the next one is the player's");
  world.button().listeners.click({ stopPropagation: () => {} });
  assert.ok(!click(element("button")), "another control does its own work");
});

test("opening the panel closes the player's settings menu", async () => {
  const world = load();
  await world.tick();
  world.settingsOpen = true;
  world.button().listeners.click({ stopPropagation: () => {} });
  assert.ok(!world.settingsOpen);
});

test("the slider stays where it is held while the panel is drawn anew", async () => {
  const world = load();
  await world.read();
  const slider = find(world.player, (node) => node.type === "range");
  const volumes = () => world.posted.filter((message) => message.type === "volume");
  slider.value = "80";
  slider.listeners.input();
  await world.tick();
  world.app({ connected: true, current: true, volume: 1, lower: 0.5 });
  assert.equal(slider.value, "80");
  slider.listeners.change();
  assert.deepEqual(volumes(), [{ type: "volume", value: 0.8 }]);
  await world.tick();
  assert.equal(slider.value, "80");
  // Let go where it was taken up: the browser tells of no change.
  slider.value = "30";
  slider.listeners.input();
  slider.listeners.pointerup();
  slider.listeners.change();
  assert.deepEqual(volumes().slice(1), [{ type: "volume", value: 0.3 }], "told once");
});

test("subtitles alone: Lumina is asked for them and not to read", async () => {
  const world = load({ bodies: { "en>vi": ["Xin chào."] } });
  await world.tick();
  await world.choose("Bên dưới");
  world.app({ connected: true, current: true, volume: 1 });
  await world.tick();
  assert.equal(world.track().language, "vi");
  assert.deepEqual([world.clock().read, world.clock().show], [false, true]);
  assert.equal(world.status(), "Đang hiện phụ đề");
  world.lines("v1", [{ start: 0, end: 2, text: "Xin chào." }]);
  world.lines("another", [{ start: 0, end: 2, text: "Lạc." }]);
  assert.deepEqual(world.drawn.lines, ["Xin chào."]);
  assert.equal(world.drawn.look.mode, "below");
  assert.equal(world.drawn.ticks.at(-1).position, 2);
  world.posted.length = 0;
  await world.choose("Tắt");
  assert.deepEqual(world.posted, [{ type: "off" }]);
});

test("reading switched off while the subtitles stay on does not leave Lumina", async () => {
  const world = load();
  await world.read();
  await world.choose("Chạy ngang");
  assert.deepEqual([world.clock().read, world.clock().show], [true, true]);
  world.posted.length = 0;
  await world.switch(false);
  assert.ok(!world.posted.some((message) => message.type === "off"));
  assert.deepEqual([world.clock().read, world.clock().show], [false, true]);
});

test("the look of the subtitles is chosen in the panel and remembered", async () => {
  const world = load();
  await world.tick();
  const extras = () => find(world.player, (node) => node.className === "lumina-look").style.display;
  assert.equal(extras(), "none", "nothing to choose while there are none");
  await world.choose("Bên dưới");
  assert.equal(extras(), "");
  await world.choose("Lớn");
  await world.choose("Đậm");
  await world.choose("Vàng");
  assert.deepEqual(world.drawn.look, {
    mode: "below",
    size: "large",
    background: "strong",
    colour: "yellow",
  });
});

test("switched off it tells nothing and leaves the captions alone", async () => {
  const world = load();
  await world.tick();
  await world.tick();
  assert.deepEqual(world.posted, []);
  assert.equal(world.captions.languageCode, "shown");
  assert.equal(world.status(), "Đang tắt");
});

test("Vietnamese by a person comes before every other", async () => {
  const world = load({
    tracks: [track("en"), track("vi", "asr"), track("vi")],
    bodies: { vi: ["Xin chào."] },
  });
  await world.read();
  assert.deepEqual(world.requested, ["vi"]);
  assert.equal(world.track().language, "vi");
  assert.equal(world.status(), "Đang đọc");
  assert.equal(world.captions.languageCode, "shown", "what the viewer had is put back");
});

test("YouTube's translation is taken when there is no Vietnamese, the original last", async () => {
  const translated = load({ bodies: { "en>vi": ["Xin chào."], en: ["Hello."] } });
  await translated.read();
  assert.equal(translated.track().language, "vi");
  const original = load({ translatable: false, bodies: { en: ["Hello."] } });
  await original.read();
  assert.equal(original.track().language, "en");
  assert.equal(original.status(), "Đang dịch và đọc");
});

test("the panel says when there is nothing to read in either language, or no translating", async () => {
  const french = load({ tracks: [track("fr")], translatable: false, bodies: { fr: ["Salut."] } });
  await french.read();
  assert.equal(french.status(), "Không có phụ đề tiếng Việt hay tiếng Anh");
  const english = load({ translatable: false, bodies: { en: ["Hello."] } });
  await english.read();
  english.app({ connected: true, current: true, volume: 1, translation: false });
  assert.equal(english.status(), "Lumina không dịch được, xem app");
});

test("the panel says when Lumina is not open, and the track is sent anew when it is", async () => {
  const world = load({ bodies: { "en>vi": ["Xin chào."] } });
  await world.read();
  world.app({ connected: false, current: true, volume: 1 });
  assert.equal(world.status(), "Chưa mở Lumina");
  world.posted.length = 0;
  world.app({ connected: true, current: true, volume: 1 });
  assert.equal(world.track().lines.length, 1);
});

test("with a Lumina that cannot send subtitles they are not offered, and nothing is misread", async () => {
  const world = load();
  await world.read();
  await world.choose("Bên dưới");
  await world.switch(false);
  // It would read aloud whatever the switch says: the video is not played to it.
  world.app({ connected: true, current: true, volume: 1, can: [] });
  await world.tick();
  assert.equal(world.status(), "Cập nhật Lumina để dùng phụ đề");
  assert.deepEqual([world.clock().playing, world.clock().show], [false, false]);
  assert.deepEqual([world.offered("Chạy ngang"), world.offered("Tắt")], [false, true]);
  // Reading itself is what every Lumina does.
  await world.switch(true);
  assert.deepEqual([world.clock().playing, world.clock().read], [true, true]);
});

test("with a Lumina that can, subtitles are offered", async () => {
  const world = load();
  await world.read();
  await world.switch(false);
  await world.choose("Bên dưới");
  assert.deepEqual([world.clock().playing, world.clock().show], [true, true]);
  assert.ok(world.offered("Chạy ngang"));
});

test("the panel says when Lumina cannot read at all", async () => {
  const world = load({ bodies: { "en>vi": ["Xin chào."] } });
  await world.read();
  world.app({ connected: true, current: true, volume: 1, ready: false });
  assert.equal(world.status(), "Lumina không đọc được, xem app");
});

test("the video's sound is lowered while a line is read, and put back as it was", async () => {
  const world = load();
  await world.read();
  await world.lower(0.5);
  assert.equal(world.media.volume, 0.4);
  await world.lower(null);
  assert.equal(world.media.volume, 0.8);
});

test("a volume set by the viewer meanwhile is the one lowered and put back", async () => {
  const world = load();
  await world.read();
  await world.lower(0.5);
  world.turn(0.6);
  assert.equal(world.media.volume, 0.3);
  await world.lower(null);
  assert.equal(world.media.volume, 0.6);
});

test("the next line coming at once does not raise the sound between", async () => {
  const world = load();
  await world.read();
  await world.lower(0.5);
  world.app({ connected: true, current: true, volume: 1, lower: null });
  assert.equal(world.media.volume, 0.4);
  world.app({ connected: true, current: true, volume: 1, lower: 0.5 });
  await new Promise((done) => setImmediate(done));
  assert.equal(world.media.volume, 0.4);
});

test("switching off puts the sound back", async () => {
  const world = load();
  await world.read();
  await world.lower(0.5);
  await world.switch(false);
  assert.equal(world.media.volume, 0.8);
});

test("an advertisement holds the voice, and switching off says so", async () => {
  const world = load();
  await world.read();
  world.player.ad = true;
  world.posted.length = 0;
  await world.tick();
  const held = { type: "clock", position: 2, playing: false, rate: 1, read: true, show: false };
  assert.deepEqual(world.posted, [held]);
  world.posted.length = 0;
  await world.switch(false);
  assert.deepEqual(world.posted, [{ type: "off" }]);
});
