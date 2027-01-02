// Draws the sentences Lumina sends back over a video's picture: one below, or each flying across.
// It knows only the player's size and what the video's clock is; youtube.js tells it both.
(() => {
  "use strict";

  // A flying sentence crosses the picture's width in this many seconds of the video.
  const CROSSING = 8;
  // A sentence whose time is this long past is no longer sent flying.
  const LATE = 2;
  // A change of position beyond these is the viewer moving about.
  const BACK = 1;
  const AHEAD = 5;
  // Between two that fly at one height, in pixels.
  const GAP = 40;

  const LOOK = `
.lumina-captions {
  position: absolute; inset: 0; overflow: hidden; pointer-events: none; z-index: 40;
  container-type: size; font: 500 16px/1.35 Roboto, Arial, sans-serif; text-align: center;
  color: #fff;
}
.lumina-captions[data-size="small"] { --lumina-size: 3.4cqh; }
.lumina-captions[data-size="medium"] { --lumina-size: 4.4cqh; }
.lumina-captions[data-size="large"] { --lumina-size: 5.8cqh; }
.lumina-captions[data-colour="yellow"] { color: #ffe066; }
.lumina-captions[data-colour="green"] { color: #7ee787; }
.lumina-captions[data-colour="blue"] { color: #7cc7ff; }
.lumina-line, .lumina-fly {
  font-size: var(--lumina-size); padding: .08em .4em; border-radius: .25em;
  text-shadow: 0 0 3px #000, 0 1px 3px #000;
}
.lumina-captions[data-background="dim"] :is(.lumina-line, .lumina-fly) {
  background: rgba(0, 0, 0, .45);
}
.lumina-captions[data-background="strong"] :is(.lumina-line, .lumina-fly) {
  background: rgba(0, 0, 0, .8);
}
.lumina-below { position: absolute; left: 8%; right: 8%; bottom: 7%; }
.html5-video-player:not(.ytp-autohide) .lumina-below { bottom: max(7%, 84px); }
.lumina-line { -webkit-box-decoration-break: clone; box-decoration-break: clone; }
.lumina-line:empty { display: none; }
.lumina-fly {
  position: absolute; left: 0; width: max-content; max-width: 44cqw; will-change: transform;
}
/* The player's own captions, while Lumina has its words to show. */
.lumina-own-captions .ytp-caption-window-container { display: none !important; }
`;

  globalThis.LuminaCaptions = (player) => {
    const make = (tag, className) => Object.assign(document.createElement(tag), { className });
    const layer = make("div", "lumina-captions");
    const below = make("div", "lumina-below");
    const text = make("span", "lumina-line");
    below.append(text);
    layer.append(below);
    document.head.append(Object.assign(document.createElement("style"), { textContent: LOOK }));
    player.append(layer);

    // By start: a sentence told again takes its own place.
    const lines = new Map();
    let sorted = [];
    let mode = "off";
    let last = null;
    // Those that have been sent flying, and those in the air with their height and width.
    const sent = new Set();
    let flights = [];

    const land = (flight) => {
      flight.node.remove();
      flights = flights.filter((other) => other !== flight);
    };

    // Only with words of Lumina's own to show are the player's put out of sight.
    const own = () => player.classList.toggle("lumina-own-captions", mode !== "off" && lines.size > 0);

    const empty = () => {
      for (const flight of [...flights]) land(flight);
      sent.clear();
    };

    /**
     * A height for a block `high`, by chance among those clear of every block that has not yet
     * come in wholly: at one speed, no later one catches an earlier.
     */
    const heightFor = (high, speed) => {
      const area = (player.clientHeight * 2) / 3;
      const step = Math.max(8, Math.round(player.clientHeight * 0.03));
      // How far beyond its own width each block in the way has flown.
      const roomAt = (top) => {
        let room = Infinity;
        for (const flight of flights) {
          if (top + high <= flight.top || flight.top + flight.high <= top) continue;
          const flown = (flight.animation.currentTime / 1000) * speed - flight.width;
          room = Math.min(room, flown);
        }
        return room;
      };
      const tops = [0];
      for (let top = step; top + high <= area; top += step) tops.push(top);
      const free = tops.filter((top) => roomAt(top) > GAP);
      // Of those, the ones that do not split what is left into pieces too small for another.
      const roomy = free.filter((top) => top >= high || top + 2 * high + step <= area);
      const chosen = roomy.length ? roomy : free;
      if (chosen.length) return chosen[Math.floor(Math.random() * chosen.length)];
      // None is clear: where the block in the way has come furthest.
      return tops.reduce((best, top) => (roomAt(top) > roomAt(best) ? top : best));
    };

    const fly = (words, rate) => {
      const node = make("div", "lumina-fly");
      node.textContent = words;
      layer.append(node);
      const across = player.clientWidth;
      const width = node.offsetWidth;
      const speed = across / CROSSING;
      const high = node.offsetHeight;
      const top = heightFor(high, speed);
      node.style.top = `${top}px`;
      const frames = [{ transform: `translateX(${across}px)` }, { transform: `translateX(${-width}px)` }];
      const animation = node.animate(frames, { duration: ((across + width) / speed) * 1000, fill: "forwards" });
      animation.playbackRate = rate;
      const flight = { node, animation, top, high, width };
      animation.onfinish = () => land(flight);
      flights.push(flight);
    };

    const flyDue = (position, rate) => {
      for (const line of sorted) {
        if (line.start > position) break;
        // Long past, unless it is still being said, as one that was translated late.
        const past = line.start <= position - LATE && position >= line.end;
        if (past || sent.has(line.start)) continue;
        sent.add(line.start);
        fly(line.text, rate);
      }
    };

    return {
      add(more) {
        for (const line of more) lines.set(line.start, line);
        sorted = [...lines.values()].sort((a, b) => a.start - b.start);
        own();
      },
      clear() {
        lines.clear();
        sorted = [];
        last = null;
        empty();
        text.textContent = "";
        own();
      },
      set(look) {
        if (look.mode !== mode) empty();
        mode = look.mode;
        own();
        Object.assign(layer.dataset, {
          size: look.size,
          background: look.background,
          colour: look.colour,
        });
        if (mode !== "below") text.textContent = "";
      },
      tick({ position, playing, rate, hidden }) {
        layer.style.display = hidden ? "none" : "";
        if (hidden) return;
        if (last !== null && (position < last - BACK || position > last + AHEAD)) empty();
        last = position;
        if (mode === "below") {
          const now = sorted.findLast((line) => line.start <= position);
          const words = now && position < now.end ? now.text : "";
          if (text.textContent !== words) text.textContent = words;
        }
        if (mode !== "fly") return;
        flyDue(position, rate);
        for (const { animation } of flights) {
          animation.playbackRate = rate;
          if (playing) animation.play();
          else animation.pause();
        }
      },
    };
  };
})();
