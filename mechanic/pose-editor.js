// The pose editor (docs/mechanic-page.md, "The pose editor"): for a theme
// whose figures gp theme generate --enhance makes from the game's own
// frames, POSES lists its poses (api/poses?look=THEME); one opened shows
// its original at 4x, the whole prompt its next call sends (editable), every
// candidate with its round, model, credits and outline score, and the
// picked one at the game's own size. GENERATE keeps the edited prompt as
// the pose's and makes it again alone through gp theme generate (the same
// ledger); APPROVE puts the picked candidate into the theme and locks it.
// The routes are gp serve's (mechanic/server.rs, poses_route).

const $ = (id) => document.getElementById(id);

/** The theme the editor is on: ?look=THEME, else the pictures shown. */
function theme() {
  const q = new URLSearchParams(location.search).get("look");
  if (q && q !== "game") return q;
  const p = $("pictures")?.value;
  return p && p !== "game" && p !== "original" ? p : "";
}

const api = (rest = "") => `api/poses${rest}?look=${encodeURIComponent(theme())}`;
let open = null, picked = null, shown = null;

function say(text) { $("pose-says").textContent = text; }

async function list() {
  const ul = $("pose-list");
  ul.replaceChildren();
  if (!theme()) { say("Pick a theme (THEMES, or ?look=THEME) to see its poses."); return; }
  const r = await fetch(api());
  const v = await r.json().catch(() => ({}));
  if (!r.ok) { say(v.error ?? `api/poses: ${r.status}`); return; }
  const poses = v.poses ?? [];
  say(poses.length ? `${poses.length} poses of ${theme()}` : `${theme()} has no poses yet: its run folder has no sheets (make a first round with gp theme generate --enhance).`);
  for (const p of poses) {
    const li = document.createElement("li");
    const b = document.createElement("button");
    b.type = "button";
    b.dataset.cell = p.cell;
    b.textContent = `${p.cell}${p.label ? ` ${p.label}` : ""}${p.approved ? " (approved)" : ""} · ${p.candidates}`;
    b.title = `${p.slot ?? ""}: ${p.candidates} candidate(s)`;
    b.addEventListener("click", () => void openPose(p.cell));
    li.append(b);
    ul.append(li);
  }
}

/** The picked candidate drawn at the game's size, standing on the bottom. */
function drawResult(v) {
  const box = $("pose-result");
  const [w, h] = Array.isArray(v.size) ? v.size : [32, 32];
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  c.dataset.size = `${w}x${h}`;
  c.style.width = `${w * 4}px`;
  c.style.height = `${h * 4}px`;
  c.style.imageRendering = "pixelated";
  box.querySelector("canvas")?.remove();
  box.append(c);
  const sha = picked ?? v.picked ?? v.candidates?.at(-1)?.sha256;
  if (!sha) return;
  const img = new Image();
  img.onload = () => {
    const g = c.getContext("2d");
    const k = Math.min(w / img.naturalWidth, h / img.naturalHeight);
    const dw = img.naturalWidth * k, dh = img.naturalHeight * k;
    g.imageSmoothingEnabled = true;
    g.drawImage(img, (w - dw) / 2, h - dh, dw, dh);
  };
  img.src = api(`/${encodeURIComponent(v.cell)}/${sha}.png`);
}

function render(v) {
  shown = v;
  $("pose-panel").hidden = false;
  $("pose-cell").textContent = `${v.cell}${v.approved ? ": APPROVED, locked" : ""}`;
  const o = $("pose-original").querySelector("img");
  if (v.original) {
    o.src = `${api(`/${encodeURIComponent(v.cell)}/original.png`)}&t=${Date.now()}`;
    o.hidden = false;
  } else o.hidden = true;
  const p = $("pose-prompt");
  if (document.activeElement !== p) p.value = v.prompt ?? "";
  p.disabled = !!v.approved;
  $("pose-refs").textContent = `model ${v.model || "?"}, references ${(v.refs ?? []).join(", ") || "none"}`;
  const ol = $("pose-candidates");
  ol.replaceChildren();
  for (const c of v.candidates ?? []) {
    const li = document.createElement("li");
    li.dataset.sha = c.sha256;
    li.dataset.round = c.round;
    li.dataset.model = c.model;
    li.dataset.credits = c.credits;
    li.dataset.outline = c.outline ?? "";
    li.tabIndex = 0;
    li.classList.toggle("on", c.sha256 === (picked ?? v.picked));
    const img = new Image();
    img.src = api(`/${encodeURIComponent(v.cell)}/${c.sha256}.png`);
    img.alt = `round ${c.round}`;
    const t = document.createElement("span");
    t.textContent = `round ${c.round} · ${c.model} · ${c.credits} credits · outline ${c.outline == null ? "-" : `${Math.round(c.outline * 100)}%`}`;
    li.append(img, t);
    li.addEventListener("click", () => { picked = c.sha256; render(shown); });
    ol.append(li);
  }
  drawResult(v);
  const m = v.making;
  $("pose-making").textContent = m?.state === "making" ? "MAKING..." : m?.state === "failed" ? `the last GENERATE failed: ${m.why ?? ""}` : "";
  $("pose-generate").disabled = !!v.approved || m?.state === "making";
  $("pose-approve").disabled = !!v.approved || !(v.candidates ?? []).length;
}

async function fetchPose(cell) {
  const r = await fetch(api(`/${encodeURIComponent(cell)}`));
  return r.json();
}

async function openPose(cell) {
  open = cell;
  picked = null;
  render(await fetchPose(cell));
}

/** Follows a GENERATE until it ends, then shows its new candidate. */
async function follow(cell) {
  for (;;) {
    await new Promise((r) => setTimeout(r, 1000));
    if (open !== cell) return;
    const v = await fetchPose(cell);
    render(v);
    if (v.making?.state !== "making") return;
  }
}

async function post(what, body) {
  const r = await fetch(api(`/${encodeURIComponent(open)}/${what}`), {
    method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
  });
  const v = await r.json().catch(() => ({}));
  if (!r.ok) { $("pose-making").textContent = v.error ?? `${what}: ${r.status}`; return null; }
  return v;
}

$("poses-open").addEventListener("click", () => {
  const s = $("poses");
  s.hidden = !s.hidden;
  if (!s.hidden) void list();
});
$("pose-generate").addEventListener("click", async () => {
  if (!open) return;
  const v = await post("generate", { prompt: $("pose-prompt").value });
  if (v) { render(v); void follow(open); }
});
$("pose-approve").addEventListener("click", async () => {
  if (!open) return;
  $("pose-making").textContent = "APPROVING: fitting it into the theme...";
  const v = await post("approve", { sha256: picked ?? shown?.candidates?.at(-1)?.sha256 });
  if (v) { render(v); void list(); }
});
