// The small interactions. None of them is needed to use the page.
const still = matchMedia("(prefers-reduced-motion: reduce)");
const clamp = (v) => Math.min(1, Math.max(0, v));
const smooth = (w) => w * w * (3 - 2 * w);

// Each number in the text runs up from zero, with as many decimals as it ends with.
function countUp(el, duration) {
  const whole = el.textContent, from = performance.now();
  const step = (now) => {
    const k = smooth(clamp((now - from) / duration));
    el.textContent = whole.replace(/\d+(\.\d+)?/g, (n, dot) => (n * k).toFixed(dot ? dot.length - 1 : 0));
    if (k < 1) requestAnimationFrame(step);
    else el.textContent = whole;
  };
  requestAnimationFrame(step);
}

// The header gets a ground once scrolled, leaves on the way down and returns on the way up. One
// line travels to the link pointed at, or rests under the section being read.
function header() {
  const bar = document.querySelector(".site-header"), nav = bar.querySelector(".site-nav"), line = nav.querySelector(".nav-line");
  const links = [...nav.querySelectorAll('.nav-link[href^="#"]')];
  const move = (link = nav.querySelector("[aria-current]")) => {
    line.style.opacity = link?.offsetWidth ? 1 : 0;
    if (link) line.style.transform = `translate(${link.offsetLeft + 12}px, ${link.offsetTop + link.offsetHeight - line.offsetTop - 6}px) scaleX(${link.offsetWidth - 24})`;
  };
  for (const a of links) {
    a.addEventListener("pointerenter", () => move(a));
    a.addEventListener("focus", () => move(a));
    a.addEventListener("blur", () => move());
  }
  nav.addEventListener("pointerleave", () => move());
  const seen = new IntersectionObserver((list) => {
    for (const e of list) if (e.isIntersecting) for (const a of links) {
      if (a.hash === "#" + e.target.id) a.setAttribute("aria-current", "true");
      else a.removeAttribute("aria-current");
    }
    move();
  }, { rootMargin: "-45% 0px -54% 0px" });
  for (const s of document.querySelectorAll("main [id]")) if (links.some((a) => a.hash === "#" + s.id) || s.id === "top") seen.observe(s);
  let last = scrollY;
  addEventListener("scroll", () => {
    bar.classList.toggle("is-scrolled", scrollY > 8);
    if (Math.abs(scrollY - last) < 6) return;
    bar.classList.toggle("is-away", scrollY > last && scrollY > innerHeight / 2);
    last = scrollY;
  }, { passive: true });
  bar.classList.toggle("is-scrolled", scrollY > 8);
}

// The checksum gets a copy button; it says "Copied" only once the clipboard has it.
function copy(text) {
  for (const code of document.querySelectorAll(".release-sha code")) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "btn btn-copy";
    b.textContent = text("ui.copyChecksum");
    b.addEventListener("click", async () => {
      // The button keeps its width while its words change.
      b.style.minWidth = `${b.offsetWidth}px`;
      let done = true;
      try { await navigator.clipboard.writeText(code.textContent); } catch { done = false; }
      b.textContent = text(done ? "ui.copied" : "ui.copyFailed");
      if (done) b.dataset.state = "done";
      setTimeout(() => { b.textContent = text("ui.copyChecksum"); delete b.dataset.state; }, done ? 2000 : 6000);
    });
    code.after(b);
  }
}

// The download button leans towards a mouse and answers the press.
function download(text) {
  for (const a of document.querySelectorAll(".btn-primary")) {
    a.addEventListener("pointermove", (e) => {
      if (still.matches || e.pointerType !== "mouse") return;
      const r = a.getBoundingClientRect();
      a.style.translate = `${(e.clientX - r.left - r.width / 2) * 0.08}px ${(e.clientY - r.top - r.height / 2) * 0.15}px`;
    });
    a.addEventListener("pointerleave", () => (a.style.translate = ""));
    if (!a.href.includes("/releases/download/")) continue;
    const label = a.textContent;
    a.addEventListener("click", () => {
      a.style.minWidth = `${a.offsetWidth}px`;
      a.textContent = text("ui.downloading");
      a.dataset.state = "done";
      setTimeout(() => { a.textContent = label; delete a.dataset.state; }, 2500);
    });
  }
}

// The filter: rows that match stay and open, with the match marked. A mouse opens the row it
// rests on and closes the others, without moving that row from under it.
function formats(text) {
  const filter = document.getElementById("format-filter"), rows = [...document.querySelectorAll(".format-row")];
  const count = document.getElementById("format-count"), empty = document.getElementById("format-empty");
  const apply = () => {
    const raw = filter.value.trim(), q = raw.toLowerCase(), marks = [];
    let n = 0;
    for (const row of rows) {
      const hit = !q || row.textContent.toLowerCase().includes(q);
      row.parentElement.classList.toggle("is-hidden", !hit);
      // Without a search the first row is the open one.
      row.open = q ? hit : row === rows[0];
      if (hit) n++;
      if (!q || !hit) continue;
      const walk = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
      for (let node = walk.nextNode(); node; node = walk.nextNode()) {
        const lower = node.data.toLowerCase();
        for (let at = lower.indexOf(q); at >= 0; at = lower.indexOf(q, at + q.length)) {
          const range = new Range();
          range.setStart(node, at);
          range.setEnd(node, at + q.length);
          marks.push(range);
        }
      }
    }
    if (globalThis.Highlight) CSS.highlights.set("match", new Highlight(...marks));
    count.textContent = text("ui.filterCount", { shown: n, total: rows.length });
    empty.textContent = !n && q ? text("ui.filterEmpty", { query: raw }) : "";
    empty.classList.toggle("is-hidden", !(!n && q));
  };
  // A closed row still shows what it takes, in one line.
  for (const row of rows) {
    const peek = document.createElement("span");
    peek.className = "format-peek";
    peek.setAttribute("aria-hidden", "true");
    peek.textContent = row.querySelector("dd").textContent;
    row.querySelector("summary").append(peek);
  }
  filter.addEventListener("input", apply);
  apply();

  let wait = 0;
  for (const row of rows) {
    const summary = row.querySelector("summary");
    summary.addEventListener("pointerenter", (e) => {
      if (e.pointerType !== "mouse" || filter.value) return;
      wait = setTimeout(() => {
        const was = summary.getBoundingClientRect().top;
        for (const other of rows) other.open = other === row;
        scrollBy({ top: summary.getBoundingClientRect().top - was, behavior: "instant" });
      }, 140);
    });
    summary.addEventListener("pointerleave", () => clearTimeout(wait));
    // A press on a row the mouse has already opened must not close it again.
    summary.addEventListener("click", (e) => { if (e.pointerType === "mouse" && row.open) e.preventDefault(); });
  }
}

// The settings picture lies back in the depth and rises upright as it comes near.
function rise() {
  const frame = document.querySelector(".settings-frame");
  let queued = false;
  const draw = () => {
    queued = false;
    const far = still.matches ? 0 : 1 - smooth(clamp((innerHeight - frame.parentElement.getBoundingClientRect().top) / (innerHeight * 0.75)));
    frame.style.transform = far ? `perspective(1400px) rotateX(${40 * far}deg)` : "";
  };
  addEventListener("scroll", () => { if (!queued) { queued = true; requestAnimationFrame(draw); } }, { passive: true });
  draw();
}

// The numbers count up once, as they are reached.
function numbers() {
  if (still.matches) return;
  const duration = 2 * parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--reveal-ms"));
  const reach = new IntersectionObserver((list) => {
    for (const e of list) {
      if (!e.isIntersecting) continue;
      reach.unobserve(e.target);
      countUp(e.target, duration);
    }
  });
  for (const el of document.querySelectorAll(".metric-val")) if (el.getBoundingClientRect().top > innerHeight) reach.observe(el);
}

// A thin line from each part's words to the point of the model that the stage names: data-part is
// there while it does, and --px and --py count from the element's corner.
function leaders() {
  const lines = document.querySelectorAll("#leaders line");
  document.querySelectorAll("[data-part-line]").forEach((item, i) => {
    const line = lines[i];
    new MutationObserver(() => {
      const r = item.getBoundingClientRect();
      const x = r.left + parseFloat(item.style.getPropertyValue("--px")), y = r.top + parseFloat(item.style.getPropertyValue("--py"));
      const shown = item.dataset.part !== undefined && Number.isFinite(x + y);
      line.style.display = shown ? "inline" : "none";
      if (!shown) return;
      line.setAttribute("x1", x < r.left ? r.left - 8 : r.right + 8);
      line.setAttribute("y1", r.top + r.height / 2);
      line.setAttribute("x2", x);
      line.setAttribute("y2", y);
    }).observe(item, { attributes: true, attributeFilter: ["style", "data-part"] });
  });
}

// The four live settings, handed to the model as the app names them.
function look(setLook) {
  const form = document.getElementById("look"), roll = document.getElementById("places-roll");
  const send = (e) => {
    const { name, value } = e.target;
    if (name === "places") roll.style.transform = `translateY(${-1.4 * (value - 4)}em)`;
    setLook({ [name]: name === "weight" ? value : Number(value) });
  };
  form.addEventListener("input", send);
  form.addEventListener("submit", (e) => e.preventDefault());
  roll.style.transform = `translateY(${-1.4 * (form.elements.places.value - 4)}em)`;
}

export function interactions({ text, setLook }) {
  header();
  copy(text);
  download(text);
  formats(text);
  rise();
  numbers();
  leaders();
  look(setLook);
}
