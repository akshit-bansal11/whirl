// The small interactions. None of them is needed to read the page.
const still = matchMedia("(prefers-reduced-motion: reduce)");
const clamp = (v) => Math.min(1, Math.max(0, v));

function header() {
  const bar = document.querySelector(".site-header");
  const draw = () => bar.classList.toggle("is-scrolled", scrollY > 40);
  addEventListener("scroll", draw, { passive: true });
  draw();
}

// The checksum gets a copy button; it says "Copied" only once the clipboard has it.
function copy(text) {
  for (const code of document.querySelectorAll(".release-sha code")) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "btn";
    b.textContent = text("ui.copyChecksum");
    b.addEventListener("click", async () => {
      // The button keeps its width while its words change.
      b.style.minWidth = `${b.offsetWidth}px`;
      let done = true;
      try { await navigator.clipboard.writeText(code.textContent); } catch { done = false; }
      b.textContent = text(done ? "ui.copied" : "ui.copyFailed");
      setTimeout(() => (b.textContent = text("ui.copyChecksum")), done ? 2000 : 6000);
    });
    code.after(b);
  }
}

function download(text) {
  for (const a of document.querySelectorAll('.btn-primary[href*="/releases/download/"]')) {
    const label = a.innerHTML;
    a.addEventListener("click", () => {
      a.style.minWidth = `${a.offsetWidth}px`;
      a.textContent = text("ui.downloading");
      setTimeout(() => (a.innerHTML = label), 2500);
    });
  }
}

// The outputs' drawings come in one file, after the page: each plate points at its own.
async function drawings() {
  const response = await fetch(new URL("icons.svg", import.meta.url));
  if (!response.ok) throw new Error("icons.svg: " + response.status);
  const sprite = new DOMParser().parseFromString(await response.text(), "image/svg+xml").documentElement;
  sprite.setAttribute("class", "visually-hidden");
  sprite.setAttribute("aria-hidden", "true");
  document.body.append(sprite);
  for (const li of document.querySelectorAll("li[data-icon]")) {
    const icon = document.createElementNS(sprite.namespaceURI, "svg"), use = document.createElementNS(sprite.namespaceURI, "use");
    icon.setAttribute("class", "icon");
    icon.setAttribute("viewBox", "0 0 24 24");
    use.setAttribute("href", "#" + li.dataset.icon);
    icon.append(use);
    li.prepend(icon);
  }
}

// The shelf: one group in the panel, a tab for each. The filter dims what does not match.
function formats(text) {
  const tabs = document.getElementById("tabs"), filter = document.getElementById("format-filter");
  const count = document.getElementById("format-count"), empty = document.getElementById("format-empty");
  const groups = [...document.querySelectorAll(".group")];
  let on = 0;
  const buttons = groups.map((group, i) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `hue-${i}`;
    const head = group.querySelector("h3");
    b.append(head.querySelector("svg").cloneNode(true), head.dataset.tab);
    b.addEventListener("click", () => show(i));
    tabs.append(b);
    return b;
  });
  function show(i) {
    on = i;
    groups.forEach((g, n) => (g.hidden = n !== i));
    buttons.forEach((b, n) => b.setAttribute("aria-pressed", n === i));
  }
  const apply = () => {
    const raw = filter.value.trim(), q = raw.toLowerCase();
    const hits = groups.map((group, i) => {
      let any = !q || group.querySelector("h3").textContent.toLowerCase().includes(q);
      for (const li of group.querySelectorAll("li")) {
        const hit = li.textContent.toLowerCase().includes(q);
        any ||= hit;
        li.classList.toggle("is-match", Boolean(q) && hit);
        li.classList.toggle("is-dim", !hit);
      }
      buttons[i].classList.toggle("is-dim", !any);
      return any;
    });
    const first = hits.indexOf(true);
    if (first >= 0 && !hits[on]) show(first);
    count.textContent = text("ui.filterCount", { shown: hits.filter(Boolean).length, total: groups.length });
    empty.textContent = first < 0 ? text("ui.filterEmpty", { query: raw }) : "";
    empty.classList.toggle("is-hidden", first >= 0);
  };
  filter.addEventListener("input", apply);
  show(0);
  apply();
}

// The settings window lies on the floor and stands up as it comes in.
function rise() {
  const frame = document.querySelector(".settings-frame");
  let queued = false;
  const draw = () => {
    queued = false;
    const far = still.matches ? 0 : 1 - clamp((innerHeight - frame.parentElement.getBoundingClientRect().top) / (innerHeight * 0.75));
    frame.style.transform = far ? `perspective(1400px) rotateX(${(58 * far).toFixed(2)}deg) rotateZ(${(-32 * far).toFixed(2)}deg)` : "";
  };
  addEventListener("scroll", () => { if (!queued) { queued = true; requestAnimationFrame(draw); } }, { passive: true });
  draw();
}

// The live settings, handed to the wheel as the app names them.
function look(setLook) {
  const form = document.getElementById("look");
  const send = ({ name, value }) => setLook({ [name]: name === "weight" ? value : Number(value) });
  form.addEventListener("change", (e) => send(e.target));
  form.addEventListener("submit", (e) => e.preventDefault());
  send(form.querySelector('[name="size"]:checked'));
}

// A feature leans to the pointer.
function lean() {
  if (still.matches) return;
  document.querySelector(".feature-list").addEventListener("pointermove", (e) => {
    const plate = e.target.closest(".feature");
    if (!plate || e.pointerType !== "mouse") return;
    const r = plate.getBoundingClientRect();
    plate.style.setProperty("--rx", `${(((e.clientX - r.left) / r.width - 0.5) * 8).toFixed(1)}deg`);
    plate.style.setProperty("--ry", `${((0.5 - (e.clientY - r.top) / r.height) * 8).toFixed(1)}deg`);
  });
}

export function interactions({ text, setLook }) {
  header();
  copy(text);
  download(text);
  formats(text);
  drawings().catch((error) => console.warn(error));
  rise();
  look(setLook);
  lean();
}
