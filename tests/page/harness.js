// Runs the studio page's own script (src/studio_ui.html) under Node and drives its controls, for the Rust tests.
//
//   node harness.js <page.html> <state.json> <steps.json> <out.json>
//
// The page is given a small stand-in for the browser's document: elements that hold their attributes, children,
// listeners and value, and a selector matcher for the simple selectors the page uses. Its `fetch` is answered here:
// GET /api/state with the state the test gave (the studio's own), and POST /api/doc by taking the posted document
// as the new one (the Rust test then posts the final document to the real studio, which compiles it). Nothing of
// the page is replaced but the canvas drawing, which needs a layout engine and is not what is under test.
//
// Steps (each acts as a person would, on what the page has rendered):
//   {"do": "view", "view": "structure"}                     click the view's tab
//   {"do": "add", "group": "World actions"}                 click the "+" of a library group
//   {"do": "pick", "sel": {"kind": "...", "id": "..."}}     click a library item
//   {"do": "set", "fk": "fm.preference", "value": "5"}      change a control in the inspector or the drawer (input,
//                                                           select, checkbox)
//   {"do": "click", "fk": "fm.precondition.add"}            click a control in the inspector or the drawer
//   {"do": "package"}                                       open the project settings (the top bar's project button)
//   {"do": "see", "text": "..."}                            the inspector shows this text (a problem at the definition)
//   {"do": "see", "text": "...", "within": "role.2.id"}     the block (.sect) holding that control shows this text
// Writes {doc, posts, toasts, selected, life, log} to out.json; exits 1 with the reason when a step cannot be done.
"use strict";
const fs = require("fs");
const vm = require("vm");

const [pagePath, statePath, stepsPath, outPath] = process.argv.slice(2);
const html = fs.readFileSync(pagePath, "utf8");
const scripts = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map((m) => m[1]);
let state = JSON.parse(fs.readFileSync(statePath, "utf8"));
const steps = JSON.parse(fs.readFileSync(stepsPath, "utf8"));
const log = [], toasts = [];
let posts = 0, pending = 0;

// ---------------------------------------------------------------------------------------- the stand-in document
function parseSelector(sel) {
  // Compound simple selectors only: tag, .class, [attr], [attr="value"]. A descendant selector matches nothing.
  return sel.split(",").map((part) => {
    part = part.trim();
    if (/\s/.test(part.replace(/\[[^\]]*\]/g, ""))) return null;
    const out = { tag: null, classes: [], attrs: [] };
    const re = /^([a-zA-Z][\w-]*)|\.([\w-]+)|\[([\w-]+)(?:="([^"]*)")?\]/g;
    let m, rest = part;
    while ((m = re.exec(part))) {
      if (m[1]) out.tag = m[1].toLowerCase();
      else if (m[2]) out.classes.push(m[2]);
      else out.attrs.push([m[3], m[4]]);
      rest = rest.replace(m[0], "");
    }
    return rest.trim() ? null : out;
  }).filter(Boolean);
}
function matches(el, sel) {
  if (!el || el.nodeType !== 1) return false;
  return parseSelector(sel).some((s) => (!s.tag || el.tagName === s.tag) && s.classes.every((c) => el.className.split(/\s+/).includes(c))
    && s.attrs.every(([k, v]) => { const a = el.getAttribute(k); return a !== null && (v === undefined || a === v); }));
}
class Text { constructor(t) { this.nodeType = 3; this.textContent = String(t); this.parentNode = null; } remove() { detach(this); } }
function detach(n) { if (n.parentNode) { const l = n.parentNode.childNodes; l.splice(l.indexOf(n), 1); n.parentNode = null; } }
class El {
  constructor(tag) {
    this.nodeType = 1; this.tagName = String(tag).toLowerCase(); this.childNodes = []; this.parentNode = null; this.attrs = {}; this.listeners = {};
    this.className = ""; this.value = ""; this.checked = false; this.disabled = false; this.selected = false; this.style = { setProperty() {} };
    this.scrollTop = 0; this.offsetWidth = 0; this.offsetHeight = 0; this.offsetTop = 0; this.offsetLeft = 0; this.offsetParent = null;
    const self = this;
    this.classList = { add: (...c) => { for (const x of c) if (!self.classList.contains(x)) self.className = (self.className + " " + x).trim(); },
      remove: (...c) => { self.className = self.className.split(/\s+/).filter((x) => x && !c.includes(x)).join(" "); },
      contains: (c) => self.className.split(/\s+/).includes(c), toggle: (c, on) => { (on === undefined ? !self.classList.contains(c) : on) ? self.classList.add(c) : self.classList.remove(c); } };
  }
  get dataset() { const d = {}; for (const [k, v] of Object.entries(this.attrs)) if (k.startsWith("data-")) d[k.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase())] = v; return d; }
  get children() { return this.childNodes.filter((n) => n.nodeType === 1); }
  get parentElement() { return this.parentNode; }
  get textContent() { return this.childNodes.map((n) => n.textContent).join(""); }
  set textContent(t) { this.replaceChildren(new Text(t)); }
  setAttribute(k, v) { this.attrs[k] = String(v); if (k === "id") ids[v] = this; }
  getAttribute(k) { return k in this.attrs ? this.attrs[k] : k === "class" && this.className ? this.className : null; }
  removeAttribute(k) { delete this.attrs[k]; }
  hasAttribute(k) { return k in this.attrs; }
  addEventListener(t, f) { (this.listeners[t] = this.listeners[t] || []).push(f); }
  removeEventListener(t, f) { this.listeners[t] = (this.listeners[t] || []).filter((x) => x !== f); }
  append(...kids) { for (const k of kids) { const n = typeof k === "string" ? new Text(k) : k; detach(n); n.parentNode = this; this.childNodes.push(n); } }
  appendChild(k) { this.append(k); return k; }
  prepend(...kids) { for (const k of kids.reverse()) { const n = typeof k === "string" ? new Text(k) : k; detach(n); n.parentNode = this; this.childNodes.unshift(n); } }
  replaceChildren(...kids) { for (const n of this.childNodes) n.parentNode = null; this.childNodes = []; this.append(...kids); }
  remove() { detach(this); }
  before(...kids) { const p = this.parentNode; if (!p) return; for (const k of kids) { detach(k); k.parentNode = p; p.childNodes.splice(p.childNodes.indexOf(this), 0, k); } }
  after(...kids) { const p = this.parentNode; if (!p) return; for (const k of kids.reverse()) { detach(k); k.parentNode = p; p.childNodes.splice(p.childNodes.indexOf(this) + 1, 0, k); } }
  matches(sel) { return matches(this, sel); }
  closest(sel) { let n = this; while (n && n.nodeType === 1) { if (matches(n, sel)) return n; n = n.parentNode; } return null; }
  querySelectorAll(sel) { const out = []; const walk = (n) => { for (const c of n.children) { if (matches(c, sel)) out.push(c); walk(c); } }; walk(this); return out; }
  querySelector(sel) { return this.querySelectorAll(sel)[0] || null; }
  getBoundingClientRect() { return { left: 0, top: 0, right: 0, bottom: 0, width: 0, height: 0, x: 0, y: 0 }; }
  focus() {} blur() {} setSelectionRange() {} scrollIntoView() {} setPointerCapture() {}
  fire(type, extra) { const ev = Object.assign({ type, target: this, currentTarget: this, preventDefault() {}, stopPropagation() {}, button: 0 }, extra || {}); for (const f of this.listeners[type] || []) f(ev); }
  click() { this.fire("click"); }
  dispatchEvent(ev) { this.fire(ev.type, ev); return true; }
}
const ids = {};
const body = new El("body");
const document = {
  createElement: (t) => new El(t), createElementNS: (_, t) => new El(t), createTextNode: (t) => new Text(t),
  getElementById: (id) => ids[id] || (ids[id] = (() => { const e = new El("div"); e.attrs.id = id; body.append(e); return e; })()),
  querySelectorAll: (sel) => body.querySelectorAll(sel), querySelector: (sel) => body.querySelector(sel),
  body, activeElement: null, addEventListener() {},
};

// ---------------------------------------------------------------------------------------- the server, answered here
const clone = (v) => JSON.parse(JSON.stringify(v));
async function fetch(path, opts) {
  pending++;
  try {
    const req = opts && opts.body ? JSON.parse(opts.body) : null;
    let reply = {};
    if (path === "/api/state") reply = clone(state);
    else if (path === "/api/doc") { state = Object.assign({}, state, { doc: clone(req.doc), can_undo: true }); posts++; reply = clone(state); }
    return { ok: true, statusText: "OK", json: async () => reply };
  } finally { pending--; }
}

const sandbox = { document, window: null, fetch, console, setTimeout, clearTimeout, setInterval, clearInterval, CSS: { escape: (s) => String(s) },
  requestAnimationFrame: (f) => setTimeout(f, 0), navigator: { platform: "node" }, Event: class { constructor(t) { this.type = t; } } };
sandbox.window = { addEventListener() {}, removeEventListener() {}, innerWidth: 1280, innerHeight: 800, devicePixelRatio: 1 };
const ctx = vm.createContext(sandbox);
for (const s of scripts) vm.runInContext(s, ctx, { filename: "studio_ui.html" });
// The canvas is drawn from measured boxes; the stand-in measures nothing, so its drawing is left out.
for (const name of ["renderCanvas", "drawWires", "applyZoom", "markSelection"]) ctx[name] = () => {};
ctx.toast = (m) => { toasts.push(String(m)); };

// ---------------------------------------------------------------------------------------- driving it
const run = (js) => vm.runInContext(js, ctx);
async function settle() { for (let i = 0; i < 50; i++) { await new Promise((r) => setImmediate(r)); if (!pending) { await new Promise((r) => setImmediate(r)); if (!pending) return; } } }
function fail(why) { fs.writeFileSync(outPath, JSON.stringify({ error: why, log, toasts })); console.error(why); process.exit(1); }
// A control is looked for in the inspector, then in the drawer (a trial's form is in the drawer).
function inInspector(fk) {
  const el = [ids.insp, ids.drawer].map((p) => p && p.querySelector('[data-fk="' + fk + '"]')).find(Boolean);
  if (!el) fail("no control " + fk + " in the inspector or the drawer; they have: " + [ids.insp, ids.drawer].map((p) => (p ? p.querySelectorAll("[data-fk]").map((e) => e.attrs["data-fk"]).join(", ") : "nothing")).join(" | "));
  return el;
}

(async () => {
  await settle();
  for (const [i, st] of steps.entries()) {
    const where = "step " + i + " " + JSON.stringify(st);
    if (st.do === "view") {
      const tab = ids.viewbar.querySelectorAll("button").find((b) => b.textContent === st.label);
      if (!tab) fail(where + ": no tab " + st.label);
      tab.click();
    } else if (st.do === "package") {
      const b = ids.top.querySelector(".pkg"); if (!b) fail(where + ": no project button"); b.click();
    } else if (st.do === "add") {
      const grp = ids.palette.querySelectorAll(".grp2").find((g) => (g.querySelector(".gt") || {}).textContent === st.group);
      const plus = grp && grp.querySelector(".plus");
      if (!plus) fail(where + ": no + for " + st.group + "; groups: " + ids.palette.querySelectorAll(".gt").map((g) => g.textContent).join(", "));
      plus.click();
    } else if (st.do === "pick") {
      const item = ids.palette.querySelectorAll(".item").find((e) => { const sel = JSON.parse(e.getAttribute("data-sel")); return sel.kind === st.sel.kind && sel.id === st.sel.id; });
      if (!item) fail(where + ": no library item " + JSON.stringify(st.sel));
      item.click();
    } else if (st.do === "set") {
      const el = inInspector(st.fk);
      if (el.tagName === "select") {
        const values = el.children.map((o) => o.value);
        if (!values.includes(st.value)) fail(where + ": " + st.fk + " does not offer " + st.value + "; it offers " + values.join(", "));
        el.value = st.value;
      } else if (el.getAttribute("type") === "checkbox") el.checked = !!st.value;
      else el.value = st.value;
      el.fire("change");
    } else if (st.do === "see") {
      const block = st.within ? inInspector(st.within).closest(".sect") : ids.insp;
      if (!block) fail(where + ": the control " + st.within + " is in no block of its own");
      const shown = block ? block.textContent : "";
      if (!shown.includes(st.text)) fail(where + ": the inspector does not show " + JSON.stringify(st.text) + "; it shows " + JSON.stringify(shown.slice(0, 600)));
    } else if (st.do === "click") {
      inInspector(st.fk).click();
    } else fail(where + ": unknown step");
    await settle();
    log.push({ step: i, selected: run("JSON.stringify(UI.sel)") });
  }
  // The forms the page defines itself (LIFE: offers, holds, reports, fading beliefs, collectives, promotions, runs),
  // as {kind: {section, view, fields: [{key, type, cols}]}}, for the tests that hold them to an engine's own schema.
  const life = JSON.parse(run("JSON.stringify(Object.fromEntries(Object.entries(LIFE).map(([k, d]) => [k, { section: d.section, view: d.view, "
    + "fields: d.fields.map((f) => ({ key: f.key, type: f.type, cols: (f.cols || []).map((c) => c.key) })) }])))"));
  fs.writeFileSync(outPath, JSON.stringify({ doc: run("S.doc"), posts, toasts, selected: JSON.parse(run("JSON.stringify(UI.sel)")), life, log }));
})().catch((e) => fail("the page threw: " + (e && e.stack || e)));
