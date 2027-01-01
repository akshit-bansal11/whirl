(function () {
  "use strict";
  const D = document, M = Math, $ = (id) => D.getElementById(id), on = (e, ev, fn, o) => e.addEventListener(ev, fn, o);
  const I18N = JSON.parse($("whirl-i18n").textContent), DATA = JSON.parse($("whirl-data").textContent);
  const G = DATA.geometry, C = G.c, R = G.r, HUB = G.hub, RIN = G.g, OUT = G.outer, SZ = G.size, IO = G.icon;
  const COL = DATA.colors, HUES = COL.hues, TIM = DATA.timing;
  const RIM = "rgba(255,255,255,0.141)", GRV = "rgba(255,255,255,0.059)", FOC = { preventScroll: true };
  const OFF = [], LOW = G.g + (G.outer - G.g) * 0.75;
  for (let y = -20; y <= 20; y++) for (let x = -20; x <= 20; x++) OFF.push([x, y, x * x + y * y]);
  OFF.sort((a, b) => a[2] - b[2]);
  const CACHE = new Map(), RED = matchMedia("(prefers-reduced-motion: reduce)");
  const clamp = (v, a, b) => M.min(M.max(v, a), b), strip = (k) => (k ? k.replace(/^app\./, "") : "");
  const rect = (e) => e.getBoundingClientRect(), has = (r, x, y) => x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
  const sa = (e, k, v) => e.setAttribute(k, String(v));

  function t(key, vars) {
    let v = key.split(".").reduce((o, k) => (o ? o[k] : undefined), I18N), s = typeof v === "string" ? v : "";
    if (vars) for (const [k, val] of Object.entries(vars)) s = s.replaceAll("{" + k + "}", String(val));
    return s;
  }

  function mapItem(r) {
    return r ? { id: r.id, label: r.labelKey ? t(strip(r.labelKey)) : "", icon: r.icon, hold: !!r.hold, choose: !!r.choose, out: r.out || null, descKey: strip(r.descKey), children: r.children ? r.children.map(mapItem) : null } : null;
  }
  const mapSets = (s) => s.map((x) => ({ id: x.id, name: t(strip(x.nameKey)), slots: x.slots.map(mapItem) }));

  function pt(r, d) {
    const a = ((d - 90) * M.PI) / 180, f = (v) => M.floor(v * 10 + 0.5) / 10;
    return [f(C + r * M.cos(a)), f(C + r * M.sin(a))];
  }

  function sector(r0, r1, a0, a1, g) {
    const p = (r) => ((g / r) * 57.3) / 2, l = a1 - a0 > 180 ? 1 : 0, arc = (r, a, b) => ({ r, s: pt(r, a), e: pt(r, b), l });
    return { o: arc(r1, a0 + p(r1), a1 - p(r1)), i: arc(r0, a1 - p(r0), a0 + p(r0)), rim: arc(r1 - 1, a0 + p(r1), a1 - p(r1)) };
  }
  const secPath = (s) => `M ${s.o.s[0]} ${s.o.s[1]} A ${s.o.r} ${s.o.r} 0 ${s.o.l} 1 ${s.o.e[0]} ${s.o.e[1]} L ${s.i.s[0]} ${s.i.s[1]} A ${s.i.r} ${s.i.r} 0 ${s.i.l} 0 ${s.i.e[0]} ${s.i.e[1]} Z`;
  const rimPath = (a) => `M ${a.s[0]} ${a.s[1]} A ${a.r} ${a.r} 0 ${a.l} 1 ${a.e[0]} ${a.e[1]}`;
  const childArc = (sl, cnt, n) => { const w = M.min(360 / n, 36); return { width: w, start: (sl * 360) / cnt - ((n - 1) / 2) * w }; };

  const clip = (s, max) => { const c = Array.from(s); return c.length > max ? c.slice(0, max - 1).join("") + "\u2026" : s; };

  function inSec(b, a0, a1, out) {
    if (M.hypot(clamp(C, b[0], b[2]) - C, clamp(C, b[1], b[3]) - C) < RIN + 2) return false;
    const past = (dx, dy, d) => dx * M.cos((d * M.PI) / 180) + dy * M.sin((d * M.PI) / 180);
    for (const [x, y] of [[b[0], b[1]], [b[2], b[1]], [b[0], b[3]], [b[2], b[3]]]) {
      const dx = x - C, dy = y - C;
      if (M.hypot(dx, dy) > out - 2 || past(dx, dy, a0) < 5.5 || past(dx, dy, a1) > -5.5) return false;
    }
    return true;
  }

  function placeO(x, y, f) { const top = y - (IO + 4 + f) / 2, tt = top + IO + 4; return { x, iY: top + IO / 2, tt, tY: tt + f * 0.8, f }; }
  function outerLbl(a0, a1, ch, out) {
    const k = `${a0}|${a1}|${ch}|${out}`;
    if (CACHE.has(k)) return CACHE.get(k);
    const [px, py] = pt((RIN + out) / 2, (a0 + a1) / 2);
    for (const f of [13, 12, 11]) {
      const hw = (ch * G.charWidth * f) / 2;
      for (const [dx, dy] of OFF) {
        const p = placeO(px + dx, py + dy, f);
        if (inSec([p.x - hw, p.tt, p.x + hw, p.tt + f], a0, a1, out) && inSec([p.x - IO / 2, p.iY - IO / 2, p.x + IO / 2, p.iY + IO / 2], a0, a1, out)) return CACHE.set(k, p), p;
      }
    }
    const fb = placeO(px, py, 11); return CACHE.set(k, fb), fb;
  }

  function slots(st) {
    if (!st.sets.length) return [];
    if (!st.q) return (st.sets[st.set] && st.sets[st.set].slots) || [];
    const q = st.q.toLowerCase(), o = [];
    for (const s of st.sets) for (const it of s.slots) for (const x of it.children || [it]) if (o.length < 10 && x.label.toLowerCase().includes(q)) o.push(x);
    return o;
  }

  const paged = (st) => st.sets.length > 1 && st.conv && st.sets.every((s) => /^(convert|edit)2?$/.test(s.id));

  // The open ring: a slot's children, or one child (full height) followed by its options (lower),
  // starting where that child was.
  function fan(st) {
    const list = slots(st), kids = st.ring !== null && list[st.ring] && list[st.ring].children;
    if (!kids || !kids.length) return { items: [], width: 0, start: 0 };
    const arc = childArc(st.ring, list.length, kids.length), at = st.sub;
    return at === null ? { items: kids, ...arc } : { items: [kids[at], ...kids[at].children], width: arc.width, start: arc.start + at * arc.width };
  }

  function curItem(st) {
    if (st.kid !== null) return fan(st).items[st.kid] || null;
    return st.on !== null ? slots(st)[st.on] || null : null;
  }

  function pageMarks(count) {
    if (count < 2) return [];
    const gap = M.min(18, 84 / (count - 1)), first = C - ((count - 1) * gap) / 2;
    return Array.from({ length: count }, (_, i) => [first + i * gap, C + 46]);
  }
  const markCount = (st) => (st.sets.length > 1 && !st.q ? st.sets.length : 0);

  function hitAt(st, x, y) {
    const dx = x - C, dy = y - C, r = M.hypot(dx, dy);
    const mc = markCount(st);
    if (mc > 1 && r < HUB && y >= C + 34) {
      let best = 0, dist = Infinity;
      pageMarks(mc).forEach(([mx], i) => { const d = M.abs(x - mx); if (d < dist) { dist = d; best = i; } });
      return { kind: "page", index: best };
    }
    if (r < HUB) return { kind: "hub" };
    const a = ((M.atan2(dy, dx) * 180) / M.PI + 450) % 360, n = slots(st).length;
    if (r <= R && n > 0) { const step = 360 / n; return { kind: "slot", index: M.floor(((a + step / 2) % 360) / step) }; }
    if (st.ring !== null && r >= R && r <= OUT + 30) {
      const f = fan(st);
      if (f.items.length) {
        const i = M.floor((((a - f.start + f.width / 2) % 360 + 360) % 360) / f.width);
        if (i < f.items.length) return { kind: "child", index: i };
      }
    }
    return r > RIN ? { kind: "outside" } : { kind: "none" };
  }

  function el(tag, attrs, txt) {
    const node = D.createElementNS("http://www.w3.org/2000/svg", tag);
    if (attrs) for (const [k, v] of Object.entries(attrs)) sa(node, k, v);
    if (txt != null) node.textContent = txt;
    return node;
  }
  const circ = (cx, cy, r, fill, stroke, sw) => el("circle", { cx, cy, r, fill: fill || "none", ...(stroke ? { stroke, "stroke-width": sw || 1 } : {}) });

  // The app's own drawings on a 24 grid: lines with round ends, then filled shapes.
  function drawIcon(name, x, y, side, ink) {
    const g = el("g", { transform: `translate(${(x - side / 2).toFixed(2)} ${(y - side / 2).toFixed(2)}) scale(${(side / 24).toFixed(4)})` });
    const [line, ...fills] = DATA.icons[name] || DATA.icons.circle;
    if (line) g.appendChild(el("path", { d: line, fill: "none", stroke: ink, "stroke-width": 1.5, "stroke-linecap": "round", "stroke-linejoin": "round" }));
    for (const d of fills) g.appendChild(el("path", { d, fill: ink, "fill-rule": "evenodd" }));
    return g;
  }

  function hubLines(st) {
    if (!st.sets.length) return ["", t("ui.hubBrand"), ""];
    const set = st.sets[st.set], list = slots(st), picked = curItem(st), count = { n: st.set + 1, total: st.sets.length };
    const top = st.q ? t("ui.find") : st.ttl || (set ? set.name : "");
    const idle = st.q ? (list.length ? st.q : t("ui.noMatch")) : paged(st) ? t("ui.pageOf", count) : t("ui.hubBrand");
    const low = picked && picked.hold ? t("ui.hold") : "";
    return [clip(top, 14), clip(picked ? picked.label : idle, 11), low];
  }

  function createWheel(opts) {
    const { svg, anchor, anim, stage } = opts;
    const st = { sets: opts.sets || [], set: 0, on: null, ring: null, sub: null, kid: null, mark: null, q: "", open: opts.startOpen !== false, conv: !!opts.converter, ttl: "", hr: 0, ht: null, hs: 0, dt: 0, di: null, lp: null };
    let spinG = null, hArc = null;
    const seen = {};
    // The wheel is redrawn on every change, so an animation resumes where it was.
    function tween(node, slot, key, ms, from) {
      const now = performance.now(), was = seen[slot];
      if (!was || was[0] !== key) seen[slot] = [key, now];
      const at = now - seen[slot][1];
      if (RED.matches || key === null || at >= ms || !node) return;
      node.style.transformOrigin = `${C}px ${C}px`;
      node.animate([from, {}], { duration: ms, easing: TIM.ease }).currentTime = at;
    }
    const note = (k, v) => opts.onNote && opts.onNote(t(k, v));
    const clrSel = () => (st.on = st.ring = st.sub = st.kid = null);

    function stopDwell() { if (st.dt) clearTimeout(st.dt); st.dt = 0; st.di = null; }
    function stopHold(cancel) {
      if (st.hr) cancelAnimationFrame(st.hr);
      const had = st.ht; st.hr = 0; st.ht = null;
      if (hArc) sa(hArc, "d", "");
      if (had && cancel) note("ui.holdCancelled", { label: had.label });
    }
    function setArc(f) {
      if (!hArc) return;
      if (f <= 0) return sa(hArc, "d", "");
      const r = HUB - 6, a = pt(r, 0), deg = f * 360, b = pt(r, f >= 0.999 ? 359.9 : deg);
      sa(hArc, "d", `M ${a[0]} ${a[1]} A ${r} ${r} 0 ${f >= 0.999 || deg > 180 ? 1 : 0} 1 ${b[0]} ${b[1]}${f >= 0.999 ? " Z" : ""}`);
    }
    function startHold(item) {
      stopHold(false); st.ht = item; st.hs = performance.now(); note("ui.holdHint", { label: item.label });
      const tick = (now) => {
        if (!st.ht) return;
        const f = M.min(1, (now - st.hs) / TIM.holdMs); setArc(f);
        if (f >= 1) { const done = st.ht; st.ht = null; st.hr = 0; setArc(0); return opts.onActivate(done, st); }
        st.hr = requestAnimationFrame(tick);
      };
      st.hr = requestAnimationFrame(tick);
    }
    function runOrHold(it, key) { if (it.hold) { if (key) startHold(it); } else opts.onActivate(it, st); }
    // Names are white on every level; the icon and the rim carry the colour.
    function drawSec(p, it, hue, key, sel, r0, r1, a0, a1, gap, outer) {
      const s = sector(r0, r1, a0, a1, gap), g = el("g", { class: "wheel-sector" });
      g.append(el("path", { d: secPath(s), fill: sel ? `color-mix(in oklab, ${hue} 42%, ${COL.disc})` : COL.disc }), el("path", { d: rimPath(s.rim), fill: "none", stroke: hue, "stroke-width": sel ? 5 : 2 }));
      let pos, lbl, iSz;
      if (outer) { lbl = clip(it.label, G.labelMax); pos = outerLbl(a0, a1, lbl.length, r1); iSz = IO; }
      else { const [px, py] = pt((r0 + r1) / 2 + r1 * 0.03, (a0 + a1) / 2); pos = { x: px, iY: py - 10, tY: py + 18, f: 13 }; lbl = clip(it.label, 11); iSz = 24; }
      g.append(drawIcon(it.icon, pos.x, pos.iY, iSz, sel ? COL.text : hue), el("text", { x: pos.x.toFixed(1), y: pos.tY.toFixed(1), "text-anchor": "middle", fill: COL.text, "font-size": pos.f, class: "wheel-label" }, lbl));
      p.appendChild(g);
      if (sel) {
        tween(g.firstChild, "hi", `${st.set}:${key}`, 80, { fill: COL.disc });
        tween(g.children[1], "rim", `${st.set}:${key}`, 80, { strokeWidth: 2 });
      }
    }

    function render() {
      svg.replaceChildren();
      const v = st.ring === null && innerWidth < 600 ? 80 : 0;
      sa(svg, "viewBox", `${v} ${v} ${SZ - 2 * v} ${SZ - 2 * v}`);
      svg.dataset.open = String(st.open);
      anchor.classList.toggle("is-closed", !st.open);
      sa(svg, "aria-hidden", !st.open); svg.tabIndex = st.open ? 0 : -1;
      spinG = svg.appendChild(el("g", { class: "wheel-spin" }));
      spinG.appendChild(circ(C, C, R, COL.disc));
      const list = slots(st), cnt = list.length;
      if (cnt > 0) {
        const w = 360 / cnt, sv = cnt > 1 ? 0 : 0.05;
        for (let i = 0; i < cnt; i++) drawSec(spinG, list[i], HUES[i % HUES.length], i, i === st.ring || (i === st.on && st.kid === null), HUB + 4, R, (i - 0.5) * w, (i + 0.5) * w - sv, cnt > 1 ? 1.5 : 0, false);
      }
      for (let i = 1; i <= 8; i++) spinG.appendChild(circ(C, C, (HUB + ((R - HUB) * i) / 9).toFixed(2), 0, GRV));
      const f = fan(st), n = f.items.length;
      if (n > 0) {
        const ringG = el("g", { class: "wheel-ring" }), first = st.sub === null ? 0 : 1, hue = HUES[st.ring % HUES.length];
        spinG.appendChild(ringG);
        for (let i = 0; i < n; i++) {
          // Shades of the slot's colour, light to dark.
          const at = i - first, many = n - first;
          const ink = at < 0 || many < 2 ? hue : `oklch(from ${hue} ${(0.92 - (0.27 * at) / (many - 1)).toFixed(3)} c h)`;
          const anchored = first && i === 0;
          drawSec(ringG, f.items[i], ink, `${st.ring}:${st.sub}:${i}`, i === st.kid || anchored, RIN, first && i > 0 ? LOW : OUT, f.start + (i - 0.5) * f.width, f.start + (i + 0.5) * f.width - (n > 1 ? 0 : 0.05), 5, true);
        }
      }
      if (st.ring === null) spinG.appendChild(el("circle", { cx: C, cy: C, r: OUT - 1, fill: "none", stroke: RIM, "stroke-dasharray": "2 8" }));
      const hubG = el("g", { class: "wheel-hub" });
      hArc = el("path", { d: "", fill: "none", stroke: COL.text, "stroke-width": 5, "stroke-linecap": "round" });
      const [tT, mT, lT] = hubLines(st);
      hubG.append(
        circ(C, C, HUB, COL.hub, RIM), hArc,
        el("text", { x: C, y: C - 16, "text-anchor": "middle", fill: COL.sub, "font-size": 13, class: "hub-top" }, tT),
        el("text", { x: C, y: C + 6, "text-anchor": "middle", fill: COL.text, "font-size": 18, "font-weight": 500, class: "hub-mid" }, mT),
        ...(lT ? [el("text", { x: C, y: C + 27, "text-anchor": "middle", fill: COL.sub, "font-size": 13, class: "hub-low" }, lT)] : []),
        ...pageMarks(markCount(st)).flatMap(([mx, my], i) => {
          const col = i === st.set ? COL.text : "#7a7a80";
          return st.mark === i ? [circ(mx, my, 3.5, col), circ(mx, my, 7, 0, col, 1)] : [circ(mx, my, 3.5, col)];
        })
      );
      svg.append(circ(C, C, R, 0, RIM), hubG);
      tween(spinG.querySelector(".wheel-ring"), "ring", st.ring === null ? null : `${st.set}:${st.ring}`, 130, { transform: "scale(.68) rotate(-8deg)", opacity: 0 });
      tween(spinG, "page", `${st.ttl}:${st.set}`, 150, { transform: "rotate(-30deg) scale(.96)", opacity: 0.2 });
      if (opts.onRender) opts.onRender(st);
    }

    // The wheel grows out of the point it was opened at.
    function playEnter(x, y) {
      if (RED.matches) return;
      const r = rect(anim);
      anim.style.transformOrigin = x == null ? "50% 50%" : `${x - r.left}px ${y - r.top}px`;
      anim.animate([{ opacity: 0, transform: "scale(.82)" }, {}], { duration: TIM.enterMs, easing: TIM.ease });
    }
    function posAt(x, y) {
      if (!stage || x == null || y == null) return (anchor.style.transform = "");
      const sr = rect(stage), aw = anchor.offsetWidth, ah = anchor.offsetHeight;
      if (!sr.width || !aw) return;
      const mx = M.max(0, (sr.width - aw) / 2 - 8), my = M.max(0, (sr.height - ah) / 2 - 8);
      anchor.style.transform = `translate(${clamp(x - sr.left - sr.width / 2, -mx, mx).toFixed(1)}px, ${clamp(y - sr.top - sr.height / 2, -my, my).toFixed(1)}px)`;
    }
    function openWheel(x, y, focusIt) {
      st.open = true; clrSel(); st.mark = null; st.q = "";
      if (x != null && y != null) posAt(x, y); else if (st.lp) posAt(st.lp[0], st.lp[1]); else anchor.style.transform = "";
      render(); playEnter(x, y);
      if (focusIt) svg.focus(FOC);
      if (opts.onOpenChange) opts.onOpenChange(true);
    }
    function closeWheel() {
      stopDwell(); stopHold(false); st.open = false; clrSel(); st.mark = null; st.q = "";
      render(); if (opts.onOpenChange) opts.onOpenChange(false);
    }
    function switchSet(d, exact) {
      if (st.sets.length < 2 || st.q) return false;
      const cnt = st.sets.length, next = exact != null ? clamp(exact, 0, cnt - 1) : (st.set + (d > 0 ? 1 : cnt - 1)) % cnt;
      if (next === st.set) return false;
            st.set = next; clrSel(); stopDwell(); render();
      if (opts.onSetChange) opts.onSetChange(st);
      return true;
    }
    function openRing(idx, label, kidIdx, noteKey) {
      st.ring = idx; st.sub = null; st.kid = kidIdx; render(); note(noteKey || "ui.ringOpened", { label });
    }
    // The options of the ring's child take the ring's place, from where that child was.
    function openSub(idx, kidIdx) {
      const it = fan(st).items[idx];
      st.on = null; st.sub = idx; st.kid = kidIdx; render(); note("ui.ringOpened", { label: it.label });
    }
    const deeper = (i) => st.sub === null && !!(fan(st).items[i] || {}).children;
    function pick(fromKey) {
      const list = slots(st); let p = curItem(st);
      if (!p && fromKey) { if (!list.length) return; st.on = 0; st.kid = null; p = list[0]; }
      if (!p) return;
      if (st.kid === null && p.children) return openRing(st.on, p.label, fromKey ? 0 : null);
      if (st.kid !== null && deeper(st.kid)) return openSub(st.kid, fromKey ? 1 : 0);
      runOrHold(p, fromKey);
    }
    function step(fwd) {
      const turn = (from, n) => (from + (fwd ? 1 : n - 1)) % n;
      if (st.kid !== null) {
        const n = fan(st).items.length;
        if (n) { st.kid = turn(st.kid, n); render(); }
        return;
      }
      const n = slots(st).length;
      if (!n) return;
      st.on = st.on === null ? 0 : turn(st.on, n);
      st.ring = st.sub = st.kid = null; render();
    }
    function handleHover(hit, imm) {
      if (st.ht) {
        const it = hit.kind === "slot" ? slots(st)[hit.index] : hit.kind === "child" ? fan(st).items[hit.index] : null;
        if (it !== st.ht) stopHold(true);
      }
      // Moving inward is the way back from the third level.
      const back = st.sub !== null && (hit.kind === "slot" || hit.kind === "hub" || hit.kind === "page");
      if (back) st.sub = null;
      const nO = hit.kind === "slot" ? hit.index : null, nK = hit.kind === "child" ? hit.index : null, nM = hit.kind === "page" ? hit.index : null;
      if (back || nO !== st.on || nK !== st.kid || nM !== st.mark) { st.on = nO; st.kid = nK; st.mark = nM; render(); }
      let open = null, key = null, ms = TIM.dwellMs;
      if (nO !== null && (slots(st)[nO] || {}).children && st.ring !== nO) {
        key = "s" + nO; open = () => { if (st.on === nO) { st.ring = nO; st.sub = st.kid = null; render(); } };
      } else if (nK !== null && deeper(nK)) {
        key = "k" + nK; open = () => { if (st.kid === nK && st.sub === null) { st.sub = nK; st.kid = 0; render(); } };
      } else if (nM !== null && nM !== st.set) {
        key = "p" + nM; ms = 300; open = () => { if (st.mark === nM) switchSet(0, nM); };
      }
      if (!open) return stopDwell();
      if (imm) return open();
      if (st.di === key) return;
      stopDwell(); st.di = key;
      st.dt = setTimeout(() => { st.dt = 0; st.di = null; if (st.open) open(); }, ms);
    }
    function svgCoords(cx, cy) { const r = rect(svg), v = svg.viewBox.baseVal; return r.width && r.height ? [v.x + ((cx - r.left) * v.width) / r.width, v.y + ((cy - r.top) * v.height) / r.height] : [-1, -1]; }

    on(svg, "pointermove", (e) => { if (st.open) handleHover(hitAt(st, ...svgCoords(e.clientX, e.clientY)), false); });
    on(svg, "pointerleave", () => {
      if (!st.open) return;
      stopDwell(); if (st.ht) stopHold(true);
      if (st.on !== null || st.kid !== null || st.mark !== null) { st.on = st.kid = st.mark = null; render(); }
    });
    on(svg, "pointerdown", (e) => {
      if (!st.open || e.button !== 0) return;
      e.stopPropagation(); svg.focus(FOC);
      const hit = hitAt(st, ...svgCoords(e.clientX, e.clientY));
      if (hit.kind === "page") return switchSet(0, hit.index);
      if (hit.kind === "hub") {
        if (st.ring !== null) { st.on = st.ring; st.ring = st.sub = st.kid = null; render(); return note("ui.ringClosed"); }
        return opts.closable && closeWheel();
      }
      if (hit.kind === "outside") return opts.closable && stage && openWheel(e.clientX, e.clientY, true);
      const list = slots(st);
      if (hit.kind === "slot") {
        const it = list[hit.index]; if (!it) return;
        st.on = hit.index; st.kid = null;
        if (it.children && it.children.length && (it.choose || !it.out || opts.alwaysOpenRing)) return openRing(hit.index, it.label, null, it.choose ? "ui.convertChoose" : "ui.ringOpened");
        render(); runOrHold(it, true);
      } else if (hit.kind === "child" && st.ring !== null) {
        const ch = fan(st).items[hit.index]; if (!ch) return;
        if (deeper(hit.index) && (ch.choose || !ch.out || opts.alwaysOpenRing)) return openSub(hit.index, 0);
        st.kid = hit.index; render(); runOrHold(ch, true);
      }
    });
    on(svg, "pointerup", () => { if (st.ht) stopHold(true); });
    on(svg, "wheel", (e) => { if (st.open && st.sets.length >= 2) { e.preventDefault(); st.mark = null; switchSet(e.deltaY > 0 ? 1 : -1); } }, { passive: false });
    on(svg, "keydown", (e) => {
      if (!st.open || e.altKey || e.ctrlKey || e.metaKey) return;
      const k = e.key;
      if (k === "ArrowRight" || k === "ArrowLeft") { e.preventDefault(); step(k === "ArrowRight"); }
      else if (k === "ArrowUp") { e.preventDefault(); const it = curItem(st); if (it && it.children && (st.kid === null || deeper(st.kid))) pick(true); }
      else if (k === "ArrowDown" && st.sub !== null) { e.preventDefault(); st.on = null; st.kid = st.sub; st.sub = null; render(); note("ui.ringClosed"); }
      else if (k === "ArrowDown" && st.ring !== null) { e.preventDefault(); st.on = st.ring; st.ring = st.sub = st.kid = null; render(); note("ui.ringClosed"); }
      else if (k === "PageUp" || k === "PageDown") { e.preventDefault(); switchSet(k === "PageDown" ? 1 : -1); }
      else if (k === "Enter" || k === " ") { e.preventDefault(); if (!e.repeat) pick(true); }
      else if (k === "Backspace" && st.q) { e.preventDefault(); st.q = st.q.slice(0, -1); clrSel(); st.mark = null; render(); }
      else if (!st.q && /^[0-9]$/.test(k)) {
        e.preventDefault(); if (e.repeat) return;
        // 1 to 9, and 0 for the tenth. Among the options of a child, 1 is the first option.
        const idx = (+k + 9) % 10, inRing = idx + (st.sub === null ? 0 : 1), ch = fan(st).items[inRing];
        if (ch) { st.kid = inRing; render(); if (deeper(inRing)) openSub(inRing, 1); else runOrHold(ch, true); }
        else if (slots(st)[idx]) { st.on = idx; st.ring = st.sub = st.kid = null; pick(true); }
      } else if (k.length === 1 && !/\s/.test(k) && !e.repeat) { e.preventDefault(); st.q += k; clrSel(); st.mark = null; render(); }
    });
    on(svg, "keyup", (e) => { if ((e.key === "Enter" || e.key === " ") && st.ht) stopHold(true); });
    render();
    return {
      state: st, render, openWheel, closeWheel, switchSet, handleHover, stopDwell, svgCoords,
      setSets(sets, ttl) { st.sets = sets; st.set = 0; clrSel(); st.mark = null; st.q = ""; st.ttl = ttl || ""; stopDwell(); stopHold(false); render(); },
      recordPointer(x, y) { st.lp = [x, y]; },
    };
  }

  const hStage = $("hero-stage"), hSvg = $("hero-wheel"), hTog = $("hero-toggle"), hOut = $("hero-output");
  const hero = createWheel({
    svg: hSvg, anchor: $("hero-anchor"), anim: $("hero-anim"), stage: hStage, sets: mapSets(DATA.defaultSets),
    startOpen: true, closable: true, alwaysOpenRing: true,
    onNote(m) { hOut.textContent = m; },
    onSetChange(s) { const x = s.sets[s.set]; if (x) hOut.textContent = t("ui.setSwitched", { name: x.name, n: s.set + 1, total: s.sets.length }); },
    onOpenChange(open) {
      sa(hTog, "aria-expanded", open); hTog.textContent = t(open ? "ui.closeWheelBtn" : "ui.openWheelBtn");
      if (!open && D.activeElement === hSvg) hTog.focus(FOC);
      hOut.textContent = t(open ? "ui.openedAtPointer" : "ui.wheelClosed");
    },
    onActivate(it) { if (it.descKey) hOut.textContent = t(it.descKey); },
  });
  on(hStage, "pointermove", (e) => hero.recordPointer(e.clientX, e.clientY));
  on(hStage, "pointerdown", (e) => { if (e.button === 0) { hero.recordPointer(e.clientX, e.clientY); hero.openWheel(e.clientX, e.clientY, true); } });
  on(hTog, "click", () => (hero.state.open ? hero.closeWheel() : hero.openWheel(null, null, true)));
  on(window, "keydown", (e) => {
    if (e.altKey && !e.ctrlKey && !e.metaKey && (e.code === "KeyQ" || e.key.toLowerCase() === "q")) {
      e.preventDefault(); return hero.state.open ? hero.closeWheel() : hero.openWheel(null, null, true);
    }
    if (e.key === "Escape" && hero.state.open) { e.preventDefault(); hero.closeWheel(); }
  });

  const cStage = $("convert-stage"), cSvg = $("convert-wheel"), cPages = $("convert-pages"), cOut = $("convert-result"), ghost = $("drag-ghost");
  const chips = Array.from(D.querySelectorAll(".file-chip"));
  let curPre = null, drag = null, skipClk = false;
  function renderPills(s) {
    cPages.replaceChildren();
    s.sets.forEach((x, i) => {
      const b = D.createElement("button"); b.type = "button"; b.className = "page-pill"; b.textContent = x.name;
      sa(b, "aria-pressed", i === s.set); on(b, "click", () => conv.switchSet(0, i)); cPages.appendChild(b);
    });
  }
  function showConv(it) {
    const f = it.out || [];
    if (f.length) cOut.textContent = f.length === 1 ? t("ui.convertSavedOne", { files: f[0] }) : t("ui.convertSavedMany", { files: f.join(", ") });
  }
  const conv = createWheel({
    svg: cSvg, anchor: $("convert-anchor"), anim: $("convert-anim"), stage: cStage,
    sets: [], startOpen: true, closable: false, converter: true,
    onRender: renderPills, onSetChange: renderPills, onNote(m) { cOut.textContent = m; }, onActivate: showConv,
  });
  function loadPreset(k, ann) {
    const raw = DATA.convertPresets[k]; if (!raw) return;
    curPre = k; const ttl = t(strip(raw.titleKey));
    conv.setSets(mapSets(raw.pages), ttl);
    chips.forEach((c) => sa(c, "aria-pressed", c.dataset.preset === k));
    if (ann) cOut.textContent = t("ui.convertActive", { title: ttl });
  }
  on($("convert-reset"), "click", () => { curPre = null; chips.forEach((c) => sa(c, "aria-pressed", false)); conv.setSets([], ""); cOut.textContent = t("ui.convertReset"); });
  chips.forEach((c) => {
    on(c, "click", () => { if (skipClk) return (skipClk = false); loadPreset(c.dataset.preset, true); cSvg.focus(FOC); });
    on(c, "pointerdown", (e) => { if (e.button === 0) drag = { preset: c.dataset.preset, label: c.querySelector(".chip-name").textContent, x: e.clientX, y: e.clientY, on: false }; });
  });
  on(window, "pointermove", (e) => {
    if (!drag) return;
    if (!drag.on && M.hypot(e.clientX - drag.x, e.clientY - drag.y) > 4) {
      drag.on = true; conv.state.dragging = true; ghost.textContent = drag.label; ghost.classList.remove("is-hidden"); cStage.classList.add("is-drop-ready");
      if (curPre !== drag.preset) loadPreset(drag.preset, false); else conv.render();
    }
    if (!drag.on) return;
    ghost.style.left = e.clientX + "px"; ghost.style.top = e.clientY + "px";
    if (has(rect(cSvg), e.clientX, e.clientY)) conv.handleHover(hitAt(conv.state, ...conv.svgCoords(e.clientX, e.clientY)), false);
    else conv.stopDwell();
  });
  on(window, "pointerup", (e) => {
    if (!drag) return;
    const cur = drag; drag = null; if (!cur.on) return;
    ghost.classList.add("is-hidden"); cStage.classList.remove("is-drop-ready");
    skipClk = true; setTimeout(() => { skipClk = false; }, 0);
    if (has(rect(cSvg), e.clientX, e.clientY)) {
      const hit = hitAt(conv.state, ...conv.svgCoords(e.clientX, e.clientY)), list = slots(conv.state);
      conv.state.dragging = false; conv.render();
      if (hit.kind === "page") {
        conv.switchSet(0, hit.index);
      } else if (hit.kind === "slot" && list[hit.index]) {
        const it = list[hit.index]; conv.state.on = hit.index;
        if (it.choose && it.children && it.children.length) {
          conv.state.ring = hit.index; conv.state.sub = conv.state.kid = null; conv.render(); cOut.textContent = t("ui.convertChoose", { label: it.label });
        } else { conv.render(); showConv(it); }
      } else if (hit.kind === "child" && conv.state.ring !== null) {
        const ch = fan(conv.state).items[hit.index];
        if (ch) { conv.state.kid = hit.index; conv.render(); showConv(ch); }
      }
    } else {
      conv.state.dragging = false; conv.render();
      if (has(rect(cStage), e.clientX, e.clientY)) loadPreset(cur.preset, true);
    }
  });
  on(window, "pointercancel", () => { if (drag) { drag = null; ghost.classList.add("is-hidden"); cStage.classList.remove("is-drop-ready"); conv.state.dragging = false; conv.stopDwell(); conv.render(); } });

  const fIn = $("format-filter"), fRows = Array.from(D.querySelectorAll(".format-row")), fCnt = $("format-count"), fEmpty = $("format-empty");
  function applyFilter() {
    const raw = fIn.value.trim(), q = raw.toLowerCase();
    let n = 0;
    for (const r of fRows) { const m = !q || r.textContent.toLowerCase().includes(q); r.classList.toggle("is-hidden", !m); if (m) n++; }
    fCnt.textContent = t("ui.filterCount", { shown: n, total: fRows.length });
    fEmpty.textContent = !n && q ? t("ui.filterEmpty", { query: raw }) : "";
    fEmpty.classList.toggle("is-hidden", !(!n && q));
  }
  on(fIn, "input", applyFilter);
  applyFilter();
  loadPreset("photo", false);
})();
