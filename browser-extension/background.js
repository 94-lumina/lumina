// The connection to Lumina. It is made here so that it carries the extension's origin, the only
// one Lumina listens to. Of the tabs switched on, the one that started playing last is read.
"use strict";

const ADDRESS = "ws://127.0.0.1:47813";
const PROBE = "http://127.0.0.1:47813/";
const AGAIN = 2000;
// Of the messages; Lumina does not hear an extension of another (rust/feed).
const VERSION = 2;

const tabs = new Map();
let current = null;
let socket = null;
let tried = 0;
// Null until it is known whether Lumina is there.
let connected = null;
let volume = null;
// False when Lumina says its voice does not load.
let ready = true;
// Lumina closed the connection without a word: it is of another version.
let outdated = false;
// The share of its sound the video read is to keep; null for all of it.
let lower = null;
// False when Lumina says it could not translate a line.
let translation = true;

const send = (message) => {
  if (socket?.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message));
};

/** Tells each switched-on tab what its panel shows, when that changes. */
const tellTabs = () => {
  for (const [id, tab] of tabs) {
    if (!tab.on) continue;
    const read = id === current;
    const state = { connected, outdated, current: read, volume, ready, translation, lower: read ? lower : null };
    const told = JSON.stringify(state);
    if (tab.told === told) continue;
    tab.told = told;
    tab.port.postMessage(state);
  }
};

// Tried again while a switched-on tab keeps talking: Lumina may be started later.
const connect = async () => {
  if (socket || Date.now() - tried < AGAIN) return;
  tried = Date.now();
  // Asked first: a refused WebSocket is listed among the extension's errors.
  try {
    await fetch(PROBE, { mode: "no-cors" });
  } catch {
    connected = false;
    outdated = false;
    tellTabs();
    return;
  }
  if (socket) return;
  const made = new WebSocket(ADDRESS);
  socket = made;
  // Until it says something, it is not known to have taken the greeting.
  let opened = false;
  let answered = false;
  made.onopen = () => {
    opened = true;
    send({ type: "hello", version: VERSION, name: "YouTube" });
  };
  made.onmessage = (event) => {
    const message = JSON.parse(event.data);
    // The tab read sends its track when it hears that Lumina is there: after the greeting.
    answered = true;
    connected = true;
    outdated = false;
    if (message.type === "volume") volume = message.value;
    else if (message.type === "voice") ready = message.ready;
    else if (message.type === "lower") lower = message.level;
    else if (message.type === "translation") translation = message.ready;
    else if (message.type === "lines") return tabs.get(current)?.port.postMessage(message);
    tellTabs();
  };
  made.onclose = () => {
    if (opened) outdated = !answered;
    socket = null;
    connected = false;
    ready = true;
    lower = null;
    translation = true;
    tellTabs();
  };
};

const switchTo = (id) => {
  // What was told of the other tab's video no longer holds.
  if (current !== null) send({ type: "gone" });
  current = id;
  tellTabs();
};

/** A tab switched off or closed. */
const drop = (id) => {
  const tab = tabs.get(id);
  if (tab) {
    tab.on = false;
    tab.playing = false;
    tab.told = "";
  }
  if (current !== id) return;
  current = null;
  send({ type: "gone" });
};

const heard = (id, tab, message) => {
  if (message.type === "off") return drop(id);
  tab.on = true;
  connect();
  if (message.type === "volume") {
    volume = message.value;
    send(message);
    return tellTabs();
  }
  if (message.type === "clock") {
    const started = message.playing && !tab.playing;
    tab.playing = message.playing;
    const idle = !tabs.get(current)?.playing;
    if (current === null || (id !== current && message.playing && (started || idle))) {
      switchTo(id);
    }
  } else if (message.type === "gone") {
    tab.playing = false;
  }
  if (id === current) send(message);
  // Of another video, nothing is known yet.
  if (message.type === "track") translation = true;
  tellTabs();
};

chrome.runtime.onConnect.addListener((port) => {
  const id = port.sender.tab.id;
  const tab = { port, on: false, playing: false, told: "" };
  tabs.set(id, tab);
  port.onDisconnect.addListener(() => {
    if (tabs.get(id) !== tab) return;
    drop(id);
    tabs.delete(id);
  });
  port.onMessage.addListener((message) => heard(id, tab, message));
});
