// Run: node --test "browser-extension/tests/*.test.js"
"use strict";

const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.join(__dirname, "..", "sites", "captions.js"), "utf8");

/** captions.js on a player 800 wide and 450 high; a letter is 10 wide, a line 30 high. */
const load = (mode = "below", random = 0.5) => {
  const flying = [];
  const element = (tag) => ({
    tag,
    style: {},
    dataset: {},
    children: [],
    textContent: "",
    append(...nodes) {
      for (const node of nodes) node.parent = this;
      this.children.push(...nodes);
    },
    remove() {
      this.parent.children = this.parent.children.filter((child) => child !== this);
    },
    get offsetWidth() {
      return Math.min(this.textContent.length * 10, 352);
    },
    get offsetHeight() {
      return 30 * Math.max(1, Math.ceil((this.textContent.length * 10) / 352));
    },
    animate(frames, options) {
      const animation = {
        text: this.textContent,
        top: this.style.top,
        frames,
        duration: options.duration,
        currentTime: 0,
        playbackRate: 1,
        paused: false,
        pause: () => (animation.paused = true),
        play: () => (animation.paused = false),
      };
      flying.push(animation);
      return animation;
    },
  });
  const classes = new Set();
  const player = Object.assign(element("div"), {
    clientWidth: 800,
    clientHeight: 450,
    classList: {
      toggle: (name, on) => (on ? classes.add(name) : classes.delete(name)),
    },
  });
  // Chance is the test's to set: a height is chosen by it.
  const chance = Object.assign(Object.create(Math), { random: () => random });
  const context = { document: { createElement: element, head: element("head") }, Math: chance };
  vm.runInNewContext(source, context);
  const captions = context.LuminaCaptions(player);
  const look = { mode, size: "medium", background: "dim", colour: "white" };
  captions.set(look);
  const layer = player.children[0];
  const find = (node, name) =>
    node.className === name ? node : node.children.map((child) => find(child, name)).find(Boolean);
  return {
    captions,
    layer,
    flying,
    look,
    own: () => classes.has("lumina-own-captions"),
    below: () => find(layer, "lumina-line").textContent,
    flyers: () => layer.children.filter((child) => child.className === "lumina-fly"),
    at: (position, more = {}) =>
      captions.tick({ position, playing: true, rate: 1, hidden: false, ...more }),
  };
};

const line = (start, end, text) => ({ start, end, text });

test("below, the sentence of the moment is shown and none between two", () => {
  const world = load();
  world.captions.add([line(1, 3, "một"), line(2.5, 4, "hai"), line(6, 7, "ba")]);
  world.at(0.5);
  assert.equal(world.below(), "");
  world.at(1.2);
  assert.equal(world.below(), "một");
  world.at(2.7);
  assert.equal(world.below(), "hai");
  world.at(5);
  assert.equal(world.below(), "");
  // Translated late: shown as soon as it is there.
  world.captions.add([line(4.5, 5.5, "muộn")]);
  world.at(5);
  assert.equal(world.below(), "muộn");
});

test("flying, each sentence crosses the picture once, from the right, all at one speed", () => {
  const world = load("fly");
  world.captions.add([line(1, 3, "abcd"), line(1.5, 3, "abcdefgh")]);
  world.at(0.8);
  assert.equal(world.flying.length, 0);
  world.at(1.1);
  world.at(1.6);
  world.at(1.9);
  assert.equal(world.flying.length, 2);
  const [first, second] = world.flying;
  assert.deepEqual(
    first.frames.map((frame) => frame.transform),
    ["translateX(800px)", "translateX(-40px)"],
  );
  // 800 wide in 8 seconds: 100 a second.
  assert.equal(first.duration, 8400);
  assert.equal(second.duration, 8800);
  assert.notEqual(first.top, second.top, "the first has not yet come in: another height");
  assert.ok(parseFloat(first.top) < 300 && parseFloat(second.top) < 300, "the upper two thirds");
  assert.equal(world.below(), "");
});

test("flying follows the video: pause, rate, a move", () => {
  const world = load("fly");
  world.captions.add([line(1, 3, "abcd")]);
  world.at(1.1);
  world.at(1.2, { playing: false });
  assert.ok(world.flying[0].paused);
  world.at(1.3, { rate: 2 });
  assert.ok(!world.flying[0].paused);
  assert.equal(world.flying[0].playbackRate, 2);
  world.at(60);
  assert.equal(world.flyers().length, 0, "a move clears the picture");
  world.at(1.1);
  assert.equal(world.flying.length, 2, "and it flies anew when come to again");
});

test("long sentences fly whole, over several lines, clear of each other", () => {
  // Whatever chance says.
  for (const random of [0, 0.25, 0.5, 0.75, 0.999]) {
  const world = load("fly", random);
  const long = "mot hai ba bon nam ".repeat(6).trim();
  world.captions.add([line(10, 16, long), line(10.5, 16, long), line(11, 16, "ngan")]);
  world.at(10.1);
  world.at(10.6);
  world.at(11.1);
  world.at(13.1);
  assert.deepEqual(
    world.flying.map((flight) => flight.text),
    [long, long, "ngan"],
  );
  // 114 letters are four lines of 30.
  const high = [120, 120, 30];
  const spans = world.flying.map((flight, i) => {
    const top = parseFloat(flight.top);
    return [top, top + high[i]];
  });
  for (const [top, bottom] of spans) {
    assert.ok(top >= 0 && bottom <= 300, "the upper two thirds");
  }
  // Two of that height fit; a third beside them may find only pieces too small for it.
  const [[top, bottom], [otherTop, otherBottom]] = spans;
  assert.ok(bottom <= otherTop || otherBottom <= top, JSON.stringify(spans));
}
});

test("YouTube's captions are put out of sight only while there is something in their place", () => {
  const world = load();
  assert.ok(!world.own(), "nothing to show yet");
  world.captions.add([line(1, 3, "một")]);
  assert.ok(world.own());
  world.captions.set({ ...world.look, mode: "off" });
  assert.ok(!world.own());
  world.captions.set(world.look);
  assert.ok(world.own());
  world.captions.clear();
  assert.ok(!world.own());
});

test("a sentence that comes late still flies while it is being said", () => {
  const world = load("fly");
  world.at(5);
  world.captions.add([line(1, 8, "muon"), line(0, 2, "da qua")]);
  world.at(5.2);
  assert.deepEqual(
    world.flying.map((flight) => flight.text),
    ["muon"],
  );
});

test("the look is the viewer's, an advertisement hides it, and off shows nothing", () => {
  const world = load();
  world.captions.add([line(1, 3, "một")]);
  world.captions.set({ ...world.look, size: "large", background: "none", colour: "yellow" });
  assert.deepEqual({ ...world.layer.dataset }, { size: "large", background: "none", colour: "yellow" });
  world.at(1.2, { hidden: true });
  assert.equal(world.layer.style.display, "none");
  world.at(1.3);
  assert.equal(world.layer.style.display, "");
  world.captions.set({ ...world.look, mode: "off" });
  world.at(1.4);
  assert.equal(world.below(), "");
  world.captions.set({ ...world.look, mode: "below" });
  world.at(1.5);
  assert.equal(world.below(), "một");
  world.captions.clear();
  world.at(1.6);
  assert.equal(world.below(), "");
});
