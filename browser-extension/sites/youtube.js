// Runs in the page itself: only there can the player be asked, and its subtitle requests seen.
// It puts Lumina's button on the player, and while that is on, tells the video's subtitles and
// clock. What it finds goes to bridge.js, and from there only to Lumina on this computer.
(() => {
  "use strict";

  const TICK = 500;
  // The video's own events come several times a second; this many are enough.
  const SOONEST = 250;
  const TRIES = 3;
  const TRY_AGAIN = 5000;
  // The sound is raised again only after this long without a line, not between two.
  const RELEASE = 600;

  // The panel's look: dark whatever the page's theme, as the player's own menu is.
  const LOOK = `
.lumina-panel {
  position: absolute; right: 12px; bottom: 72px; z-index: 70; width: 300px;
  max-height: calc(100% - 84px); overflow-y: auto; box-sizing: border-box;
  padding: 6px 16px 10px; border-radius: 14px; cursor: default; text-align: left;
  font: 13px/1.4 Roboto, Arial, sans-serif;
  box-shadow: 0 8px 28px rgba(0, 0, 0, .35);
  background: rgba(0, 0, 0, .6); color: #eee; --lumina-accent: #fdd55f;
}
.lumina-row {
  display: flex; align-items: center; justify-content: space-between; gap: 16px;
  min-height: 40px; margin: 2px 0; cursor: pointer;
}
.lumina-switch {
  appearance: none; flex: none; position: relative; margin: 0; cursor: pointer;
  width: 36px; height: 20px; border-radius: 10px; background: rgba(128, 128, 128, .45);
  transition: background .15s;
}
.lumina-switch::after {
  content: ""; position: absolute; top: 2px; left: 2px; width: 16px; height: 16px;
  border-radius: 50%; background: #fff; box-shadow: 0 1px 3px rgba(0, 0, 0, .35);
  transition: transform .15s;
}
.lumina-switch:checked { background: var(--lumina-accent); }
.lumina-switch:checked::after { transform: translateX(16px); }
.lumina-slider {
  appearance: none; flex: 1; min-width: 0; height: 4px; margin: 0; border-radius: 2px;
  cursor: pointer;
  background: linear-gradient(to right, var(--lumina-accent) var(--fill, 100%),
    rgba(128, 128, 128, .35) var(--fill, 100%));
}
.lumina-slider::-webkit-slider-thumb {
  appearance: none; width: 14px; height: 14px; border: 0; border-radius: 50%;
  background: #fff; box-shadow: 0 1px 4px rgba(0, 0, 0, .45); transition: transform .1s;
}
.lumina-slider:hover::-webkit-slider-thumb { transform: scale(1.15); }
.lumina-slider:disabled { opacity: .4; cursor: default; }
.lumina-switch:focus-visible, .lumina-slider:focus-visible {
  outline: 2px solid var(--lumina-accent); outline-offset: 3px;
}
.lumina-status {
  margin-top: 6px; padding-top: 10px; font-size: 12px; opacity: .72;
  border-top: 1px solid rgba(128, 128, 128, .28);
}
.lumina-part {
  margin-top: 6px; padding-top: 4px; border-top: 1px solid rgba(128, 128, 128, .28);
}
.lumina-part .lumina-row { cursor: default; gap: 10px; }
.lumina-choices { display: flex; gap: 2px; padding: 2px; border-radius: 9px;
  background: rgba(255, 255, 255, .1); }
.lumina-choice {
  border: 0; border-radius: 7px; padding: 4px 9px; cursor: pointer; font: inherit; font-size: 12px;
  color: inherit; background: transparent; white-space: nowrap;
}
.lumina-choice[aria-pressed="true"] { background: var(--lumina-accent); color: #16181d; }
.lumina-choice[data-value] {
  width: 18px; height: 18px; padding: 0; border-radius: 50%; border: 0; cursor: pointer;
  margin: 0 3px;
}
.lumina-choice[data-value][aria-pressed="true"] { outline: 2px solid #fff; outline-offset: 2px; }
.lumina-choice[data-value="white"] { background: #fff; }
.lumina-choice[data-value="yellow"] { background: #ffe066; }
.lumina-choice[data-value="green"] { background: #7ee787; }
.lumina-choice[data-value="blue"] { background: #7cc7ff; }
.lumina-choice:focus-visible { outline: 2px solid var(--lumina-accent); }
.lumina-choice:disabled { opacity: .35; cursor: default; }
.lumina-button { display: inline-flex !important; align-items: center; justify-content: center; }
`;

  // What the panel offers for the subtitles on the picture: [value, name].
  const MODES = [["off", "Tắt"], ["below", "Bên dưới"], ["fly", "Chạy ngang"]];
  const SIZES = [["small", "Nhỏ"], ["medium", "Vừa"], ["large", "Lớn"]];
  const BACKGROUNDS = [["none", "Không"], ["dim", "Mờ"], ["strong", "Đậm"]];
  const COLOURS = [["white", "Trắng"], ["yellow", "Vàng"], ["green", "Xanh lá"], ["blue", "Xanh dương"]];
  const KEPT = "lumina-captions";

  // The app's icon (rust/app/icons/icon.svg): shape, then its attributes.
  const ICON = [
    ["rect", { width: "64", height: "64", rx: "14", fill: "#161a23" }],
    ["path", { d: "M14 17V47H27", stroke: "#fff" }],
    ["path", { d: "M36 28V39.5a7 7 0 0 0 14 0V28M50 39.5V47", stroke: "#fdd55f" }],
  ];

  // Answers of the player's subtitle requests, by video and track.
  const seen = new Map();
  let lastUrl = null;

  const keyOf = (video, language, asr, translated) =>
    [video, language, asr ? "asr" : "", translated || ""].join("|");

  const remember = (url, status, body) => {
    const address = new URL(url, location.origin);
    if (!address.pathname.includes("/api/timedtext")) return;
    const q = address.searchParams;
    const key = keyOf(q.get("v"), q.get("lang"), q.get("kind") === "asr", q.get("tlang"));
    // A good answer is not replaced by a later bad one.
    if (status === 200 && body) {
      seen.set(key, body);
      lastUrl = address.toString();
    } else if (!seen.get(key)) {
      seen.set(key, "");
    }
  };

  const open = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (method, url, ...rest) {
    this.addEventListener("load", () => {
      try {
        const text = this.responseType === "" || this.responseType === "text";
        remember(String(url), this.status, text ? this.responseText : JSON.stringify(this.response));
      } catch {
        // Not a request of ours to read.
      }
    });
    return open.call(this, method, url, ...rest);
  };

  const fetched = window.fetch;
  window.fetch = async function (input, ...rest) {
    const response = await fetched.call(this, input, ...rest);
    const url = typeof input === "string" ? input : input.url || String(input);
    if (url.includes("/api/timedtext")) {
      response
        .clone()
        .text()
        .then((body) => remember(url, response.status, body))
        .catch(() => {});
    }
    return response;
  };

  const wait = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));

  /** Lines of a json3 answer, in the order they start. */
  const linesOf = (body) => {
    if (!body || !body.trim().startsWith("{")) return [];
    return (JSON.parse(body).events || [])
      .map((event) => ({
        start: event.tStartMs / 1000,
        length: (event.dDurationMs || 0) / 1000,
        text: (event.segs || [])
          .map((seg) => seg.utf8 || "")
          .join("")
          .replace(/\s+/g, " ")
          .trim(),
      }))
      .filter((line) => line.text)
      .sort((a, b) => a.start - b.start);
  };

  /** Has the player load a track; if it asks for nothing, its last address is used again. */
  const take = async (player, video, track, translated) => {
    const asr = track.kind === "asr";
    const key = keyOf(video, track.languageCode, asr, translated);
    if (!seen.get(key)) {
      seen.delete(key);
      const wanted = { languageCode: track.languageCode, kind: track.kind || "", vss_id: track.vssId };
      if (translated) wanted.translationLanguage = { languageCode: translated };
      player.loadModule("captions");
      player.setOption("captions", "track", {});
      await wait(400);
      player.setOption("captions", "track", wanted);
      for (let i = 0; i < 40 && !seen.has(key); i++) await wait(200);
    }
    if (!seen.get(key) && lastUrl) {
      const address = new URL(lastUrl);
      const q = address.searchParams;
      if (q.get("v") === video) {
        q.set("lang", track.languageCode);
        asr ? q.set("kind", "asr") : q.delete("kind");
        translated ? q.set("tlang", translated) : q.delete("tlang");
        q.set("fmt", "json3");
        const response = await fetched(address.toString(), { credentials: "include" });
        remember(address.toString(), response.status, await response.text());
      }
    }
    return linesOf(seen.get(key));
  };

  /**
   * The best subtitles there are for reading aloud in Vietnamese: Vietnamese made by a person,
   * Vietnamese made by YouTube, YouTube's translation, and the original as a last resort.
   */
  const bestLines = async (player, video, list) => {
    const tracks = list?.captionTracks || [];
    const manual = tracks.filter((t) => t.kind !== "asr");
    const auto = tracks.filter((t) => t.kind === "asr");
    const first = (among, language) => among.find((t) => t.languageCode.startsWith(language));
    const source = first(manual, "en") || first(auto, "en") || manual[0] || auto[0];
    const translatable = (list?.translationLanguages || []).some((t) => t.languageCode === "vi");
    const choices = [
      [first(manual, "vi"), null],
      [first(auto, "vi"), null],
      [translatable ? source : null, "vi"],
      [source, null],
    ];
    for (const [track, translated] of choices) {
      if (!track) continue;
      const lines = await take(player, video, track, translated);
      if (lines.length) return { language: translated || track.languageCode, lines };
    }
    return { language: "", lines: [] };
  };

  // The switch of reading in this tab, kept from video to video.
  let read = false;
  // The subtitles on the picture. Their look is remembered; whether there are any, per tab.
  const look = { mode: "off", size: "medium", background: "dim", colour: "white" };
  try {
    Object.assign(look, JSON.parse(localStorage.getItem(KEPT) || "{}"), { mode: "off" });
  } catch {
    // Not kept, or not ours: the usual look.
  }
  let captions = null;
  // What background.js last said: whether Lumina is there, and whether this tab is read.
  let app = { connected: null, current: false, volume: null };
  let video = null;
  // Of the current video, once taken.
  let track = null;
  let tries = 0;
  let nextTry = 0;
  let taking = false;
  let position = 0;
  let playing = false;
  let ticked = 0;
  let panel = null;
  // The slider's value while the viewer holds it: nothing else moves it then.
  let held = null;

  // While the video's sound is lowered: what it was, what it was set to, and the share kept.
  let lowered = null;
  let releasing = null;

  // The video element's own volume: the player's control is not moved, and nothing is saved.
  const apply = () => {
    const { media } = lowered;
    // Changed by the viewer or the player meanwhile: that is what is lowered now.
    if (Math.abs(media.volume - lowered.to) > 0.005) lowered.from = media.volume;
    lowered.to = lowered.from * lowered.level;
    media.volume = lowered.to;
  };

  const restore = () => {
    releasing = null;
    if (!lowered) return;
    const { media, from, to } = lowered;
    if (Math.abs(media.volume - to) <= 0.005) media.volume = from;
    lowered = null;
  };

  const lower = (level) => {
    if (level == null) {
      if (lowered && !releasing) releasing = setTimeout(restore, RELEASE);
      return;
    }
    clearTimeout(releasing);
    releasing = null;
    const media = document.getElementById("movie_player")?.querySelector("video");
    if (!media) return;
    lowered ??= { media, from: media.volume, to: media.volume };
    lowered.level = level;
    apply();
  };

  const tell = (message) => window.postMessage({ lumina: "page", message }, location.origin);

  /** Something of Lumina is wanted for this tab. */
  const active = () => read || look.mode !== "off";
  /** Lumina can send subtitles to the page; one not connected is not known to lack it. */
  const subtitling = () => !app.connected || ["read-switch", "lines"].every((name) => app.can?.includes(name));
  /** Lumina is there and serves this tab. */
  const served = () => app.connected === true && app.current;

  const takeTrack = async (player, answer) => {
    taking = true;
    const wanted = video;
    const shown = player.getOption("captions", "track");
    const list = answer.captions?.playerCaptionsTracklistRenderer;
    let found = { language: "", lines: [] };
    try {
      found = await bestLines(player, wanted, list);
    } catch {
      // The player was not ready; it is tried again.
    }
    // What the viewer had on screen is put back.
    player.setOption("captions", "track", shown || {});
    taking = false;
    if (wanted !== video) return;
    tries += 1;
    nextTry = Date.now() + TRY_AGAIN;
    const expected = (list?.captionTracks || []).length > 0;
    if (!found.lines.length && expected && tries < TRIES) return;
    const title = answer.videoDetails.title || "";
    track = { type: "track", video: wanted, title, ...found };
    if (active() && served()) tell(track);
    show();
  };

  const status = () => {
    if (!active()) return "Đang tắt";
    if (app.connected === null) return "Đang nối…";
    if (!app.connected) return "Chưa mở Lumina";
    if (!app.current) return "Đang đọc ở tab khác";
    if (look.mode !== "off" && !subtitling()) return "Cập nhật Lumina để dùng phụ đề";
    if (read && app.ready === false) return "Lumina không đọc được, xem app";
    if (!track) return "Đang lấy phụ đề…";
    if (!track.lines.length) return "Video này không có phụ đề";
    // Lumina translates English itself.
    const english = track.language.startsWith("en");
    if (!english && !track.language.startsWith("vi")) return "Không có phụ đề tiếng Việt hay tiếng Anh";
    if (english && app.translation === false) return "Lumina không dịch được, xem app";
    if (!playing) return "Đang tạm dừng";
    if (!read) return english ? "Đang dịch phụ đề" : "Đang hiện phụ đề";
    return english ? "Đang dịch và đọc" : "Đang đọc";
  };

  const show = () => {
    if (!panel) return;
    panel.status.textContent = status();
    panel.toggle.checked = read;
    for (const [key, button] of panel.choices) {
      button.setAttribute("aria-pressed", String(look[key] === button.value));
      // They can always be switched off.
      button.disabled = key === "mode" && button.value !== "off" && !subtitling();
    }
    panel.look.style.display = look.mode === "off" ? "none" : "";
    panel.volume.disabled = app.volume === null || !app.connected;
    const volume = held ?? (app.volume === null ? null : String(Math.round(app.volume * 100)));
    if (volume !== null) panel.volume.value = volume;
    filled(panel.volume);
    // Grey while nothing is wanted of Lumina.
    panel.icon.style.filter = active() ? "" : "grayscale(1)";
    panel.icon.style.opacity = active() ? "1" : ".8";
  };

  /** After a switch or a choice; `was`: something was wanted before it. */
  const changed = (was) => {
    if (active() && !was) {
      // A track that failed is tried again.
      if (track && !track.lines.length) track = null;
      tries = 0;
      nextTry = 0;
    } else if (!active() && was) {
      app = { ...app, current: false, lower: null };
      clearTimeout(releasing);
      restore();
      tell({ type: "off" });
    }
    if (!read) lower(null);
    tick(true);
  };

  const switched = (value) => {
    const was = active();
    read = value;
    changed(was);
  };

  const choose = (key, value) => {
    const was = active();
    look[key] = value;
    try {
      localStorage.setItem(KEPT, JSON.stringify(look));
    } catch {
      // The page keeps nothing: it is chosen again next time.
    }
    captions?.set(look);
    changed(was);
  };

  const make = (tag, properties) => Object.assign(document.createElement(tag), properties);

  /** Colours the slider up to its thumb. */
  const filled = (slider) => slider.style.setProperty("--fill", `${slider.value || 0}%`);

  // Built node by node: the page forbids markup written as text.
  const iconOf = () => {
    const draw = (shape, attributes) => {
      const node = document.createElementNS("http://www.w3.org/2000/svg", shape);
      for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
      return node;
    };
    const icon = draw("svg", { width: "20", height: "20", viewBox: "0 0 64 64" });
    const letters = { fill: "none", "stroke-width": "8" };
    const round = { "stroke-linecap": "round", "stroke-linejoin": "round" };
    for (const [shape, attributes] of ICON) {
      icon.append(draw(shape, shape === "path" ? { ...letters, ...round, ...attributes } : attributes));
    }
    return icon;
  };

  /** Lumina's button among the player's controls, and the panel it opens. */
  const build = (player) => {
    const controls = player.querySelector(".ytp-right-controls");
    if (!controls) return;
    const button = make("button", {
      type: "button",
      className: "ytp-button lumina-button",
      title: "Lumina: đọc phụ đề",
    });
    const icon = iconOf();
    button.append(icon);
    const box = make("div", { className: "lumina-panel" });
    box.style.display = "none";
    const label = make("label", { className: "lumina-row" });
    const toggle = make("input", { type: "checkbox", className: "lumina-switch" });
    label.append(make("span", { textContent: "Đọc tiếng Việt" }), toggle);
    const volumeRow = make("label", { className: "lumina-row" });
    const volume = make("input", { type: "range", min: "0", max: "100", className: "lumina-slider" });
    volumeRow.append(make("span", { textContent: "Âm lượng" }), volume);
    const statusLine = make("div", { className: "lumina-status" });
    const choices = [];
    /** A row of which one is pressed, for `look[key]`. */
    const row = (name, key, values, kind = "lumina-choice") => {
      const line = make("div", { className: "lumina-row" });
      const group = make("div", { className: kind === "lumina-dot" ? "" : "lumina-choices" });
      for (const [value, title] of values) {
        const dot = kind === "lumina-dot";
        const choice = make("button", { type: "button", className: "lumina-choice", title, value });
        if (dot) choice.setAttribute("data-value", value);
        else choice.textContent = title;
        if (dot) choice.setAttribute("aria-label", title);
        choice.addEventListener("click", () => choose(key, value));
        choices.push([key, choice]);
        group.append(choice);
      }
      line.append(make("span", { textContent: name }), group);
      return line;
    };
    const part = make("div", { className: "lumina-part" });
    const looks = make("div", { className: "lumina-look" });
    looks.append(
      row("Cỡ chữ", "size", SIZES),
      row("Nền chữ", "background", BACKGROUNDS),
      row("Màu chữ", "colour", COLOURS, "lumina-dot"),
    );
    part.append(row("Phụ đề", "mode", MODES), looks);
    box.append(label, volumeRow, part, statusLine);
    // The player takes clicks and keys for its own: they stop here.
    for (const kind of ["click", "dblclick", "keydown", "mousedown"]) {
      box.addEventListener(kind, (event) => event.stopPropagation());
    }
    button.addEventListener("click", (event) => {
      event.stopPropagation();
      box.style.display = box.style.display === "none" ? "block" : "none";
      // The player closes its settings menu by a click it does not get: it is closed here.
      player.querySelector('.ytp-settings-button[aria-expanded="true"]')?.click();
      show();
    });
    toggle.addEventListener("change", () => switched(toggle.checked));
    volume.addEventListener("input", () => {
      held = volume.value;
      filled(volume);
    });
    const letGo = () => {
      if (held === null) return;
      app = { ...app, volume: Number(held) / 100 };
      held = null;
      tell({ type: "volume", value: app.volume });
    };
    // Both: a slider let go where it was taken up tells of no change.
    for (const kind of ["change", "pointerup", "pointercancel", "blur"]) {
      volume.addEventListener(kind, letGo);
    }
    // In the group of the captions button, so that it is spaced and centred as the rest.
    const beside = controls.querySelector(".ytp-subtitles-button");
    if (beside) beside.before(button);
    else controls.prepend(button);
    document.head.append(make("style", { textContent: LOOK }));
    player.append(box);
    panel = { button, icon, box, toggle, volume, status: statusLine, choices, look: looks };
  };

  // The click of a press that closed the panel on the picture is not the player's: it would
  // pause the video.
  let closing = false;

  // A press anywhere else closes the panel. Seen before the player, which keeps presses.
  const pressed = (event) => {
    closing = false;
    if (!panel || panel.box.style.display === "none") return;
    if (panel.box.contains(event.target) || panel.button.contains(event.target)) return;
    panel.box.style.display = "none";
    closing = event.target.tagName?.toLowerCase() === "video";
  };

  const clicked = (event) => {
    if (closing) event.stopPropagation();
    closing = false;
  };

  /** The player's clock, and what is wanted of Lumina for it. */
  const clock = (playing, rate) => ({
    type: "clock",
    position,
    // One that cannot send subtitles may not know of the switch either: without reading, the
    // video is not played to it, or it would read aloud.
    playing: playing && (read || subtitling()),
    rate,
    read,
    show: look.mode !== "off" && subtitling(),
  });

  const tick = (now) => {
    if (!now && Date.now() - ticked < SOONEST) return;
    ticked = Date.now();
    const player = document.getElementById("movie_player");
    if (!player?.getPlayerResponse) return;
    if (!panel) build(player);
    if (!captions) {
      captions = LuminaCaptions(player);
      captions.set(look);
    }
    const answer = player.getPlayerResponse();
    const current = answer?.videoDetails?.videoId || null;
    // An advertisement has a time of its own, which is not the video's: the voice waits.
    if (player.classList.contains("ad-showing")) {
      captions.tick({ position, playing: false, rate: 1, hidden: true });
      if (active() && video) tell(clock(false, 1));
      return show();
    }
    if (current !== video) {
      video = current;
      track = null;
      tries = 0;
      nextTry = 0;
      for (const key of seen.keys()) if (!key.startsWith(`${current}|`)) seen.delete(key);
      captions.clear();
      if (active()) tell({ type: "gone" });
    }
    const state = video ? player.getPlayerState() : -1;
    playing = state === 1;
    if (video) {
      position = player.getCurrentTime();
      captions.tick({ position, playing, rate: player.getPlaybackRate(), hidden: false });
    }
    if (active() && video) {
      tell(clock(playing, player.getPlaybackRate()));
      // Subtitles are only loaded by a player that has started: playing, paused or buffering.
      const started = state === 1 || state === 2 || state === 3;
      if (served() && !track && !taking && started && Date.now() >= nextTry) {
        takeTrack(player, answer);
      }
    }
    show();
  };

  window.addEventListener("message", (event) => {
    if (event.source !== window || !active()) return;
    if (event.data?.lumina === "lines") {
      if (event.data.video === video) captions?.add(event.data.lines);
      return;
    }
    if (event.data?.lumina !== "app") return;
    const was = served();
    app = event.data.state;
    lower(served() && read ? app.lower : null);
    // Lumina may be new to this tab's video.
    if (!was && served() && track) tell(track);
    show();
  });

  // A hidden, silent tab's timers are slowed to once a minute; the video's events are not.
  for (const kind of ["timeupdate", "play", "pause", "seeked"]) {
    document.addEventListener(kind, () => tick(kind !== "timeupdate"), true);
  }
  document.addEventListener("volumechange", () => lowered && apply(), true);
  document.addEventListener("pointerdown", pressed, true);
  document.addEventListener("click", clicked, true);
  setInterval(() => tick(false), TICK);
})();
