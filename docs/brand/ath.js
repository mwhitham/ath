/* (every menu moves as the website's main menu (the strip) does: the frame grows on 0.42s, cubic-bezier(.3,.9,.25,1);
   what is in it rides the frame's growing edge down, so nothing flies in, and fades in from 120ms over 0.3s, so the part
   still behind the edge is never seen clipped. The fade follows the contents' place, not a clock: they fade between the
   point the edge has reached at 120ms (77.5% of its travel, P) and their resting place, in, and back over the same stretch,
   out, as they ride the edge back up on the same curve) */
window.__athMenu = {
  FRAME: { duration: 420, easing: "cubic-bezier(.3, .9, .25, 1)" },
  IN: { duration: 300, delay: 120, easing: "ease" },
  OUT: { duration: 160, easing: "ease" },
  P: .775,
  ride: function (d) { var P = window.__athMenu.P; return [{ translate: "0 " + -d + "px", opacity: 0, offset: 0 }, { translate: "0 " + (-d * (1 - P)) + "px", opacity: 0, offset: P }, { translate: "0 0", opacity: 1, offset: 1 }]; }, /* (on the frame's curve, so the offsets are places along the ride) */
  fade: function () { var P = window.__athMenu.P; return [{ opacity: 0, offset: 0 }, { opacity: 0, offset: P }, { opacity: 1, offset: 1 }]; } /* (the top row's pieces: no ride, the same stretch of the frame's move) */
};
/* Search closes Ask AI: one tool open at a time. When Mintlify's search dialog appears (the field, ⌘K, anything), and
   the Assistant panel is open, press the panel's own Close, so Mintlify closes it as usual and it slides out. */
(function () {
  if (window.__athOneTool) return; window.__athOneTool = true;
  var wasOpen = false;
  new MutationObserver(function () {
    var open = !!document.querySelector('[data-component-part="search-modal"]');
    if (open && !wasOpen && document.documentElement.getAttribute("data-assistant-state") === "open") {
      var close = document.querySelector('button[aria-label="Close assistant panel"]');
      if (close) close.click();
    }
    wasOpen = open;
  }).observe(document.body, { childList: true, subtree: true });
})();

/* Escape closes Ask AI, as it closes search: the panel's own Close, so Mintlify closes it and it slides out. Search,
   when open, takes its own Escape first. */
(function () {
  if (window.__athEsc) return; window.__athEsc = true;
  document.addEventListener("keydown", function (e) {
    if (e.key !== "Escape" || e.defaultPrevented) return;
    if (document.querySelector('[data-component-part="search-modal"]')) return;
    if (document.documentElement.getAttribute("data-assistant-state") !== "open") return;
    var close = document.querySelector('button[aria-label="Close assistant panel"]');
    if (close) close.click();
  });
})();

/* On this page waits for Ask AI to leave: while the panel slides out (0.5s, the motion spec's MOVE) the page carries
   ath-closing, so the contents Mintlify puts back at once stay hidden until the panel is off the screen. */
(function () {
  if (window.__athClosing) return; window.__athClosing = true;
  var root = document.documentElement, was = root.getAttribute("data-assistant-state"), timer;
  new MutationObserver(function () {
    var now = root.getAttribute("data-assistant-state");
    if (was === "open" && now !== "open") {
      root.classList.add("ath-closing"); clearTimeout(timer);
      timer = setTimeout(function () { root.classList.remove("ath-closing"); root.classList.add("ath-toc-in"); timer = setTimeout(function () { root.classList.remove("ath-toc-in"); }, 200); }, 250); /* (it fades in, 0.2s, as soon as the panel has cleared it, about 0.25s into the slide) */
    } else if (now === "open") { clearTimeout(timer); root.classList.remove("ath-closing", "ath-toc-in"); }
    was = now;
  }).observe(root, { attributes: true, attributeFilter: ["data-assistant-state"] });
})();

/* The sidebar starts under the sections, however many the audience has (athletes five, developers seven): measure the
   sections block and set its height as --ath-tabs-h; ath.css falls back to five. Mintlify redraws the bar when you
   change page or audience, so watch for that too. */
(function () {
  if (window.__athTabs) return; window.__athTabs = true;
  var root = document.documentElement, seen = null, ro = new ResizeObserver(set), queued = false;
  function set() {
    var t = document.querySelector("#navbar .nav-tabs");
    if (t) root.style.setProperty("--ath-tabs-h", (t.getBoundingClientRect().height + 2) + "px");
    var sw = document.querySelector(".ath-aud__btn") || document.querySelector("#navbar .h-16 > .h-full.relative > div:nth-child(1) > div:has(> button) button");
    if (sw && sw.offsetWidth) root.style.setProperty("--ath-switch-w", sw.getBoundingClientRect().width + "px"); /* (the pill's glass ends with the switcher) */
  }
  function watch() {
    queued = false;
    var t = document.querySelector("#navbar .nav-tabs");
    if (t !== seen) { if (seen) ro.unobserve(seen); seen = t; if (t) ro.observe(t); }
    set();
  }
  new MutationObserver(function () { if (!queued) { queued = true; requestAnimationFrame(watch); } }).observe(document.body, { childList: true, subtree: true });
  watch();
})();

/* The sidebar is one column: the sections (Mintlify's, in its bar) move with the sidebar's own scroll, set as
   --ath-side-scroll; scrolling over them scrolls the sidebar. Rebinds when Mintlify redraws the sidebar. */
(function () {
  if (window.__athSide) return; window.__athSide = true;
  var root = document.documentElement, view = null, tabs = null, queued = false;
  function sync() { root.style.setProperty("--ath-side-scroll", (view ? view.scrollTop : 0) + "px"); }
  function wheel(e) { if (!view) return; view.scrollTop += e.deltaY; e.preventDefault(); }
  function bind() {
    queued = false;
    var v = document.querySelector("#sidebar .size-full"), t = document.querySelector("#navbar div:has(> .nav-tabs)");
    if (v !== view) { if (view) view.removeEventListener("scroll", sync); view = v; if (v) v.addEventListener("scroll", sync, { passive: true }); }
    if (t !== tabs) { if (tabs) tabs.removeEventListener("wheel", wheel); tabs = t; if (t) t.addEventListener("wheel", wheel, { passive: false }); }
    sync();
  }
  new MutationObserver(function () { if (!queued) { queued = true; requestAnimationFrame(bind); } }).observe(document.body, { childList: true, subtree: true });
  bind();
})();

/* The audience switcher is ath's own: a list of the audiences, each a plain link to that audience's first page. Mintlify's
   switcher stays in the bar, unseen in use: its name says which audience Mintlify is showing (on the shared home page
   that is the last one picked), and the bar's name is read from it. A pick moves the page as any link does, through
   the browser's history, so Mintlify's own router follows and the audience changes with the address. The menu wears
   the audience menu's look (ath.css styles it by Mintlify's names for its parts), grows from the switcher's pill on
   the motion spec's SNAP, and closes back into it. */
window.__athAudiences = [
  { name: "For athletes", href: "/start/what-is-ath" },
  { name: "For developers", href: "/developers/start/what-you-can-build" }
]; /* (the names are docs.json's navigation.versions; each href is the audience's first page of its own: home is shared by both, so it cannot change the audience) */
window.__athGo = function (href) {
  if (location.pathname === href) return;
  var st = history.state && typeof history.state === "object" ? Object.assign({}, history.state, { key: Math.random().toString(36).slice(2, 10), idx: (history.state.idx || 0) + 1 }) : null;
  history.pushState(st, "", href); window.dispatchEvent(new PopStateEvent("popstate", { state: st })); window.scrollTo(0, 0);
};
(function () {
  if (window.__athAud) return; window.__athAud = true;
  var H = document.documentElement, still = matchMedia("(prefers-reduced-motion: reduce)"), O = window.__athMenu.FRAME; /* (the strip's frame) */
  var TRIG = '#navbar [data-component-part="version-select-trigger"]';
  var layer, box, btn, name, runs = [], isOpen = false;
  function current() { var t = document.querySelector(TRIG); return t ? t.textContent.trim() : ""; }
  function wide() { return window.innerWidth >= 1024; }
  /* (one component for the bar's top-left corner, closed and open: the mark (a link to the site), the audience's name
     and its chevron; opened, the same frame grows into the list) */
  function build() {
    layer = document.createElement("div"); layer.setAttribute("role", "presentation"); layer.className = "ath-aud-layer";
    box = document.createElement("div"); box.setAttribute("role", "menu"); box.setAttribute("aria-label", "Audience"); box.setAttribute("data-component-part", "version-select-content"); box.className = "ath-aud-box"; box.tabIndex = -1;
    var home = document.querySelector("#navbar .h-16 > .h-full.relative > div:nth-child(1) > a"), href = home ? home.href : "https://ath.fit";
    var mk = document.createElement("a"); mk.className = "ath-aud__mark"; mk.href = href; mk.setAttribute("aria-label", "ath.fit"); box.appendChild(mk);
    btn = document.createElement("button"); btn.type = "button"; btn.className = "ath-aud__btn"; btn.setAttribute("aria-haspopup", "menu"); btn.setAttribute("aria-expanded", "false");
    name = document.createElement("span"); name.className = "ath-aud__name"; btn.appendChild(name); var ch = document.createElement("i"); ch.className = "ath-aud__chev"; ch.setAttribute("aria-hidden", "true"); btn.appendChild(ch);
    var hint = document.createElement("span"); hint.className = "ath-aud__hint"; hint.setAttribute("aria-hidden", "true"); hint.innerHTML = "Go to <b>ath.fit</b>"; btn.appendChild(hint);
    /* (hovering the mark says where it goes, with the opening's dance on its curve: the name and its chevron slide on to
       the right and fade, as the hint slides in from the left; leaving, the same keyframes back) */
    var hv = null, D = 16, hk = function () { var out = [{ opacity: 1, translate: "0 -2px", offset: 0 }, { opacity: 0, translate: D + "px -2px", offset: .5 }, { opacity: 0, translate: D + "px -2px", offset: 1 }]; return [[name, out], [ch, out], [hint, [{ opacity: 0, translate: -D + "px -2px", offset: 0 }, { opacity: 0, translate: -D + "px -2px", offset: .15 }, { opacity: 1, translate: "0 -2px", offset: .65 }, { opacity: 1, translate: "0 -2px", offset: 1 }]]]; };
    var dance = function (on) { if (hv) hv.forEach(function (a) { a.cancel(); }); hv = null; if (!box.hasAttribute("data-closed") || still.matches) return; if (!on && !hint.__athOn) return; hint.__athOn = on; hv = hk().map(function (s) { return s[0].animate(on ? tl(s[1]) : flip(s[1]), Object.assign({}, O, { fill: on ? "forwards" : "none" })); }); };
    mk.addEventListener("mouseenter", function () { if (document.documentElement.classList.contains("ath-hov")) dance(true); });
    mk.addEventListener("mouseleave", function () { dance(false); });
    box.__athHint = function () { if (hv) hv.forEach(function (a) { a.cancel(); }); hv = null; hint.__athOn = false; };
    btn.addEventListener("click", function () { if (isOpen) close(); else open(false); });
    btn.addEventListener("keydown", function (e) { if (e.key === "ArrowDown") { e.preventDefault(); open(true); } });
    box.appendChild(btn);
    window.__athAudiences.forEach(function (a) {
      var it = document.createElement("a"); it.href = a.href; it.setAttribute("role", "menuitem"); it.className = "ath-aud-item"; it.tabIndex = -1; it.__athName = a.name;
      var p = document.createElement("p"); p.textContent = a.name; it.appendChild(p);
      it.addEventListener("click", function (e) { if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button) return; e.preventDefault(); close(); window.__athGo(a.href); });
      box.appendChild(it);
    });
    var out = document.createElement("a"); out.className = "ath-menu-out"; out.href = href; out.textContent = "ath.fit"; out.tabIndex = -1; box.appendChild(out); /* (the way back to the site) */
    box.addEventListener("keydown", function (e) {
      if (!isOpen) return;
      var items = [].slice.call(box.querySelectorAll('[role="menuitem"]')), i = items.indexOf(document.activeElement);
      if (i < 0) i = items.indexOf(box.querySelector("[data-ath-cur]"));
      if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); var n = items.length; items[(i + (e.key === "ArrowDown" ? 1 : -1) + n) % n].focus(); }
      if (e.key === "Tab") close();
    });
    layer.appendChild(box); document.body.appendChild(layer);
    shut(); sync();
    document.documentElement.classList.add("ath-aud-on"); /* (built and dressed: now Mintlify's own corner steps aside, in the same frame) */
  }
  /* (the closed frame: just round the mark and the name, clear, no edge; the names inside it out of reach) */
  function shut() { box.setAttribute("data-closed", ""); box.style.setProperty("--ath-in", "0"); box.style.width = (btn.offsetLeft + btn.offsetWidth + 8) + "px"; box.style.height = "56px"; }
  function sync() {
    if (!box) return; var n = current(); if (!n) return;
    if (name.textContent !== n) name.textContent = n;
    if (!isOpen) box.querySelectorAll('[role="menuitem"]').forEach(function (it) { var on = it.__athName === n; it.toggleAttribute("data-ath-cur", on); it.toggleAttribute("data-selected", on); if (on) it.setAttribute("aria-current", "true"); else it.removeAttribute("aria-current"); });
    if (!isOpen && !box.__athRun && !box.hasAttribute("data-ending-style")) box.style.width = (btn.offsetLeft + btn.offsetWidth + 8) + "px";
    H.style.setProperty("--ath-switch-w", btn.offsetWidth + "px");
  }
  /* (the arrow stands 16px after the current name, its head on the middle of the name's lowercase letters) */
  function arrow(it) {
    var p = it.querySelector("p"), rg = document.createRange(); rg.selectNodeContents(p); var B = rg.getBoundingClientRect(), r = it.getBoundingClientRect();
    var sp = document.createElement("span"); sp.style.cssText = "display:inline-block;width:0;height:1ex;vertical-align:baseline"; p.appendChild(sp); var q = sp.getBoundingClientRect(); p.removeChild(sp);
    var x = B.right - r.left + 16, y = q.top + q.height / 2 - r.top - 10;
    [["--ath-ax", x], ["--ath-ay", y], ["--ath-l1", x - 3], ["--ath-t1", y]].forEach(function (v) { it.style.setProperty(v[0], v[1] + "px"); });
  }
  /* (opening, on SNAP, 0.3s: the frame grows from the closed corner and fills in; the name and its chevron slide on to
     the right and fade, making room, as the word "ath" slides in from the left beside the mark; the names, the arrow
     and ath.fit come in over the second half. Closing runs the same keyframes backwards on the same curve: the list
     leaves first, the word slides back out and the name slides back in) */
  function tl(k) { return k.map(function (f) { return Object.assign({}, f); }); }
  function flip(k) { var n = k.length; return k.map(function (f, i) { var g = Object.assign({}, f); g.offset = 1 - (f.offset == null ? i / (n - 1) : f.offset); return g; }).reverse(); }
  function pieces(w0, h0, W, Hh) {
    var cur = box.querySelector("[data-ath-cur]"), steps = [], D = 16;
    steps.push([box, [{ "--ath-in": 0, width: w0 + "px", height: h0 + "px", offset: 0 }, { "--ath-in": 1, width: W + "px", height: Hh + "px", offset: 1 }]]);
    var out = [{ opacity: 1, translate: "0 -2px", offset: 0 }, { opacity: 0, translate: D + "px -2px", offset: .5 }, { opacity: 0, translate: D + "px -2px", offset: 1 }]; /* (the name's and the chevron's own lift kept; the chevron is turned, so it moves by translate, not inside its turn) */
    steps.push([name, out]); steps.push([box.querySelector(".ath-aud__chev"), out]);
    steps.push([box, [{ opacity: 0, transform: "translateX(" + -D + "px)", offset: 0 }, { opacity: 0, transform: "translateX(" + -D + "px)", offset: .15 }, { opacity: 1, transform: "translateX(0)", offset: .65 }, { opacity: 1, transform: "translateX(0)", offset: 1 }], "::after"]); /* (the word, beside the mark) */
    var F = window.__athMenu; /* (the names ride the frame's bottom edge down, fading over the ride's last stretch) */
    box.querySelectorAll('[role="menuitem"]').forEach(function (x) { steps.push([x, F.ride(Hh - h0)]); });
    steps.push([box.querySelector(".ath-menu-out"), F.fade()]); /* (ath.fit is on the top row: the same stretch, no ride) */
    return steps;
  }
  function play(steps, back, done) {
    (box.__athRun || []).forEach(function (x) { x.cancel(); }); box.__athRun = null;
    if (still.matches) { done(); return; }
    var runs = steps.map(function (s) { return s[0].animate(back ? flip(s[1]) : tl(s[1]), Object.assign({}, O, { fill: "forwards" }, s[2] ? { pseudoElement: s[2] } : {})); });
    box.__athRun = runs; runs[0].onfinish = function () { done(); };
  }
  function open(byKey) {
    if (isOpen || !box) return; isOpen = true;
    var w0 = box.offsetWidth, h0 = box.offsetHeight;
    box.removeAttribute("data-closed"); box.removeAttribute("data-ending-style"); box.style.width = ""; box.style.height = ""; box.style.setProperty("--ath-in", "1");
    var W = box.offsetWidth, Hh = box.offsetHeight, cur = box.querySelector("[data-ath-cur]"); if (cur) arrow(cur);
    btn.setAttribute("aria-expanded", "true");
    box.querySelectorAll('[role="menuitem"], .ath-menu-out').forEach(function (x) { x.tabIndex = 0; });
    if (box.__athHint) box.__athHint(); /* (a hint showing gives way to the menu's own move) */
    box.__athSteps = pieces(w0, h0, W, Hh);
    play(box.__athSteps, false, function () {});
    if (byKey) (cur || box.querySelector('[role="menuitem"]')).focus({ preventScroll: true }); else box.focus({ preventScroll: true }); /* (keys land on the current name; a click only gives the menu the keys) */
  }
  function close() {
    if (!isOpen) return; isOpen = false;
    btn.setAttribute("aria-expanded", "false"); box.setAttribute("data-ending-style", "");
    box.querySelectorAll('[role="menuitem"], .ath-menu-out').forEach(function (x) { x.tabIndex = -1; });
    if (box.contains(document.activeElement)) btn.focus({ preventScroll: true });
    play(box.__athSteps || [], true, function () { if (isOpen) return; (box.__athRun || []).forEach(function (x) { x.cancel(); }); box.__athRun = null; box.removeAttribute("data-ending-style"); shut(); sync(); });
  }
  document.addEventListener("pointerdown", function (e) { if (isOpen && !box.contains(e.target)) close(); }, true);
  document.addEventListener("keydown", function (e) { if (isOpen && e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); } }, true);
  window.addEventListener("popstate", function () { if (isOpen) close(); });
  window.addEventListener("resize", function () { if (isOpen && !wide()) close(); });
  var queued = false;
  new MutationObserver(function () { if (queued) return; queued = true; requestAnimationFrame(function () { queued = false; if (!box && document.querySelector(TRIG)) build(); sync(); }); }).observe(document.body, { childList: true, subtree: true, characterData: true });
  if (document.querySelector(TRIG)) build();
})();

/* The colour-mode menu grows the same way: its frame grows out of the corner under its button (a real resize, held to
   its right edge), the names grow with it as one group from that corner, all on --ath-in and the motion spec's MOVE;
   closing runs it back into the corner. */
(function () {
  if (window.__athTheme) return; window.__athTheme = true;
  var still = matchMedia("(prefers-reduced-motion: reduce)"), O = window.__athMenu.FRAME /* (the strip's frame) */, S = 32;
  function plan(m) { return { m: m, W: m.offsetWidth, H: m.offsetHeight }; }
  function run(pl, back) {
    var m = pl.m, F = window.__athMenu, f = { fill: back ? "forwards" : "none" };
    var g = { "--ath-in": [0, 1], width: [S + "px", pl.W + "px"], height: [S + "px", pl.H + "px"] }; /* (the frame from the button's square) */
    if (back) Object.keys(g).forEach(function (x) { g[x] = g[x].slice().reverse(); });
    var rv = function (k) { return back ? k.map(function (q) { var c = Object.assign({}, q); c.offset = 1 - q.offset; return c; }).reverse() : k; }, gt = Object.assign({}, O, { fill: "forwards" });
    var a = [m.animate(g, Object.assign({}, O, f))];
    m.querySelectorAll('[role="menuitem"]').forEach(function (it) { a.push(it.animate(rv(F.ride(pl.H - S)), gt)); }); /* (the names ride its bottom edge, fading over the ride's last stretch) */
    ["::before", "::after"].forEach(function (pe) { a.push(m.animate(rv(F.fade()), Object.assign({ pseudoElement: pe }, gt))); }); /* (the label and the key, on the top row: the same stretch, no ride) */
    return a;
  }
  var seen = null, held = null;
  new MutationObserver(function () {
    var m = document.querySelector('[role="menu"][data-component-part="theme-preference-menu-content"]');
    if (m === seen) {
      if (m && m.hasAttribute("data-ending-style") && !m.__athOut && m.__athPlan && !still.matches) { m.__athOut = true; (m.__athRun || []).forEach(function (a) { a.cancel(); }); held = run(m.__athPlan, true); }
      return;
    }
    seen = m; if (!m && held) { held.forEach(function (a) { a.cancel(); }); held = null; }
    if (!m || still.matches) return;
    m.__athPlan = plan(m); m.__athRun = run(m.__athPlan, false);
  }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-ending-style"] });
})();

/* (the phone menu lists inline what Mintlify nests in two dropdowns: the audiences, as the site's menu lists its routes
   (the current one neon, with the arrow), then the sections, then GitHub. Each row works through Mintlify's own control:
   an audience opens Mintlify's switcher unseen and picks the name; a section is Mintlify's own tab link in the bar) */
(function () {
  if (window.__athDrawer) return; window.__athDrawer = true;
  var H = document.documentElement;
  try { var kept = sessionStorage.getItem("ath-aud"); if (kept) H.style.setProperty("--ath-aud", kept); } catch (e) {}
  /* (an audience goes to its first page, the menu kept open: Mintlify closes its menu on every new page, and the keep
     brings it straight back on the new audience's pages) */
  function audience(name) {
    var a = window.__athAudiences.filter(function (x) { return x.name === name; })[0]; if (!a) return;
    H.__athKeep = Date.now(); window.__athGo(a.href);
  }
  /* (the sections are the current audience's: read from the bar's tabs, so after a switch the list is the new
     audience's, with the current section marked; rebuilt whenever the tabs or the current section change) */
  function sig() { var here = (document.querySelector('#mobile-nav .flex-wrap.gap-2 > button[aria-haspopup="menu"]') || {}).textContent || ""; return Array.prototype.map.call(document.querySelectorAll("#navbar .nav-tabs a"), function (o) { return o.textContent.trim() + ">" + o.getAttribute("href"); }).join("|") + "@" + here.trim(); }
  function fill(sec) {
    var here = (document.querySelector('#mobile-nav .flex-wrap.gap-2 > button[aria-haspopup="menu"]') || {}).textContent || "";
    sec.textContent = "";
    Array.prototype.forEach.call(document.querySelectorAll("#navbar .nav-tabs a"), function (o) {
      var a = document.createElement("a"); a.href = o.getAttribute("href"); a.textContent = o.textContent.trim();
      if (a.textContent === here.trim()) a.setAttribute("aria-current", "page");
      a.addEventListener("click", function (e) { e.preventDefault(); H.__athKeep = Date.now(); o.click(); }); /* (a section keeps the menu open, on its pages: only a page closes it) */
      sec.appendChild(a);
    });
    sec.__athSig = sig();
  }
  function build(nav) {
    var box = document.createElement("div"); box.className = "ath-drawer";
    var aud = document.createElement("div"); aud.className = "ath-drawer__aud";
    var cur = (nav.querySelector('[data-component-part="version-select-trigger"]') || {}).textContent || "";
    window.__athAudiences.map(function (x) { return x.name; }).forEach(function (n) {
      var b = document.createElement("button"); b.type = "button"; b.textContent = n;
      if (n === cur.trim()) b.setAttribute("aria-current", "true");
      b.addEventListener("click", function () { if (n === current()) return; audience(n); }); /* (both always answer: the panel can outlive a switch, so which is current is read at the tap) */
      aud.appendChild(b);
    });
    var sec = document.createElement("nav"); sec.className = "ath-drawer__sec"; sec.setAttribute("aria-label", "Sections");
    fill(sec);
    var gh = document.querySelector('#navbar a[href*="github.com"]');
    box.appendChild(aud); box.appendChild(sec);
    nav.insertBefore(box, nav.firstChild);
    if (gh) { var g = document.createElement("a"); g.className = "ath-drawer__more"; g.href = gh.href; g.target = "_blank"; g.rel = "noopener"; g.textContent = "GitHub"; nav.appendChild(g); }
    /* (under GitHub, the site: the bar's mark link, "ath.fit", in the same style) */
    var site = document.querySelector('#navbar .h-16 > .h-full.relative > div:nth-child(1) > a[href]');
    var su = site && /^https?:/.test(site.href) && site.host !== location.host ? site.href : "https://ath.fit";
    var w = document.createElement("a"); w.className = "ath-drawer__more ath-drawer__site"; w.href = su; w.target = "_blank"; w.rel = "noopener"; w.textContent = "ath.fit"; nav.appendChild(w);
  }
  var queued = false;
  function label() { var t = document.querySelector('#navbar .h-16 > .h-full.relative > div:nth-child(1) > div > button > span, [data-component-part="version-select-trigger"] > span'), n = t && t.textContent.trim(); if (!n) return; /* (only ever a name read from Mintlify's switcher: never a stand-in word, so nothing swaps on load) */ var v = JSON.stringify(n); if (H.style.getPropertyValue("--ath-aud") !== v) { H.style.setProperty("--ath-aud", v); try { sessionStorage.setItem("ath-aud", v); } catch (e) {} } } /* (the phone's menu button names the current audience) */
  function current() { var t = document.querySelector('[data-component-part="version-select-trigger"]'); return t ? t.textContent.trim() : ""; }
  function mark() { var n = current(); if (!n) return; Array.prototype.forEach.call(document.querySelectorAll("#mobile-nav .ath-drawer__aud > button"), function (b) { if (b.textContent === n) b.setAttribute("aria-current", "true"); else b.removeAttribute("aria-current"); }); } /* (the neon and the arrow follow the audience, also in a panel kept open across the switch) */
  function check() { queued = false; label(); mark(); var sc = document.querySelector("#mobile-nav .ath-drawer__sec"); if (sc && sc.__athSig !== sig()) fill(sc); var d = document.querySelector("#mobile-nav"); if (d && !d.querySelector(":scope > .ath-slope")) { var g = document.createElement("div"); g.className = "ath-slope"; g.setAttribute("aria-hidden", "true"); g.innerHTML = "<i></i><i></i><i></i><i></i><i></i>"; d.appendChild(g); } /* (the top row's glass, a slope of blur) */ var nav = document.querySelector("#mobile-nav #navigation-items"); if (nav && !nav.querySelector(".ath-drawer")) build(nav); }
  new MutationObserver(function () { if (!queued) { queued = true; requestAnimationFrame(check); } }).observe(document.body, { childList: true, subtree: true });
})();

/* (the phone menu grows down from the bar and back up into it, the desktop menus' move (SNAP 0.3s): --ath-dn draws the
   frame; the list waits for the frame and comes in quick (as the menus' small pieces do), and leaves first on close) */
(function () {
  if (window.__athDrawerMove) return; window.__athDrawerMove = true;
  var O = window.__athMenu.FRAME, still = window.matchMedia("(prefers-reduced-motion: reduce)"), seen = null;
  function run(d, back) {
    var list = d.querySelector(":scope > .min-w-0"), glass = d.querySelector(":scope > .ath-slope");
    if (!glass && !back) { glass = document.createElement("div"); glass.className = "ath-slope"; glass.setAttribute("aria-hidden", "true"); glass.innerHTML = "<i></i><i></i><i></i><i></i><i></i>"; d.appendChild(glass); }
    /* (the list's and the glass's fade: CSS, on --ath-dn, the ride's own place) */
    if (list) d.classList.add("ath-riding"); /* (while it moves the list stays under the top row, never over it) */ /* (the row's glass comes in with the list it blurs, never ahead of the panel) */
    var a = [d.animate({ "--ath-dn": back ? [1, 0] : [0, 1] }, Object.assign({ fill: back ? "forwards" : "none" }, O))];

    if (back) a.push(d.animate([{ "--ath-fill": 1, offset: 0 }, { "--ath-fill": 1, offset: .45 }, { "--ath-fill": 0, offset: 1 }], { duration: 420, easing: "linear", fill: "forwards" }));
 /* (closing, the glass eases out with the list it blurs: no cut) */
    if (!back && a[0]) a[0].finished.then(function () { d.classList.remove("ath-riding"); }, function () {});
    return a;
  }
  new MutationObserver(function () {
    var d = document.querySelector("#mobile-nav");
    var H = document.documentElement, keep = H.__athKeep && Date.now() - H.__athKeep < 4000;
    if (d !== seen) {
      seen = d;
      if (!d && keep) { requestAnimationFrame(function () { var b = document.querySelector("#navbar button.lg\\:hidden"); if (b) { H.__athBack = true; b.click(); } }); return; } /* (Mintlify closes its menu on every new page: after a section or an audience the menu comes straight back, still, on the new pages) */
      if (d && H.__athBack) { H.__athBack = false; H.__athKeep = 0; H.classList.remove("ath-keep"); return; }
      if (d && H.classList.contains("ath-warm")) { requestAnimationFrame(function () { var x = d.querySelector('button[aria-label="Close navigation"]'); if (x) x.click(); }); return; }
      if (!d) H.classList.remove("ath-warm");
      if (d && !still.matches && window.innerWidth < 1024) d.__athRun = run(d, false);
      return;
    }
    if (d && d.__athOut && !d.hasAttribute("data-ending-style")) { (d.__athShut || []).forEach(function (x) { x.cancel(); }); d.__athShut = null; d.__athOut = false; return; } /* (Mintlify opened the same panel again while it was closing (an audience's new pages close it twice): the close is called off and the panel stands open, never left shrunk into the bar) */
    if (d && d.__athHold && !d.hasAttribute("data-ending-style")) { d.__athHold.cancel(); d.__athHold = null; H.classList.remove("ath-keep"); H.__athKeep = 0; return; } /* (open again, the same panel: it never left) */
    if (d && d.hasAttribute("data-ending-style") && !d.__athOut && !d.__athHold && keep) { /* (a section or an audience: Mintlify closes on the new page; the panel is held open (Mintlify waits on its animations) and opened again in place, so only its list changes) */
      (d.__athRun || []).forEach(function (x) { x.cancel(); }); d.__athHold = d.animate({ "--ath-dn": [1, 1] }, { duration: 4000 }); H.classList.add("ath-keep");
      requestAnimationFrame(function () { var b = document.querySelector("#navbar button.lg\\:hidden"); if (b) b.click(); });
      return;
    }
    if (H.classList.contains("ath-warm")) return;
    if (d && d.hasAttribute("data-ending-style") && !d.__athOut && !still.matches) { d.__athOut = true; (d.__athRun || []).forEach(function (x) { x.cancel(); }); d.__athShut = run(d, true); }
  }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-ending-style"] });
})();
/* (a page picked in the phone menu closes it: it clears any keep-open left by a section or an audience that changed nothing) */
document.addEventListener("click", function (e) { var a = e.target.closest && e.target.closest("#mobile-nav a"); if (a && !a.closest(".ath-drawer")) document.documentElement.__athKeep = 0; }, true);
/* (Close always closes: a real tap on it clears any keep-open an audience left behind when the switch stayed on the same page; the menu's own reopening click is not a tap and leaves it) */
document.addEventListener("click", function (e) { if (e.isTrusted && e.target.closest && e.target.closest('#mobile-nav button[aria-label="Close navigation"], #navbar button.lg\\:hidden')) { var H = document.documentElement; H.__athKeep = 0; H.classList.remove("ath-keep"); } }, true);

/* (Mintlify loads its phone menu on the first open (about 0.3s): it is opened once, unseen, after the page settles, so
   the first tap opens it as quickly as every later one) */
(function () {
  if (window.__athWarm) return; window.__athWarm = true;
  function warm() { var H = document.documentElement, b = document.querySelector("#navbar button.lg\\:hidden"); if (!b || window.innerWidth >= 1024 || window.scrollY > 40 || document.querySelector("#mobile-nav")) return; H.classList.add("ath-warm"); b.click(); setTimeout(function () { H.classList.remove("ath-warm"); }, 2000); }
  window.addEventListener("load", function () { setTimeout(function () { (window.requestIdleCallback || setTimeout)(warm); }, 1200); });
})();
/* (a reload goes to one place: the browser's own scroll restore is off, so a link to a section lands on the section
   alone, not first on where you were and then on the section) */
try { if ("scrollRestoration" in history) history.scrollRestoration = "manual"; } catch (e) {}

/* (with the menu open, the bar's button is its Close: the press never reaches Mintlify as a tap outside (which would close
   and reopen it), and the tap closes the menu through Mintlify's own Close) */
(function () {
  if (window.__athBarClose) return; window.__athBarClose = true;
  function open() { var d = document.querySelector("#mobile-nav"); return d && !d.hasAttribute("data-ending-style") ? d : null; }
  function onBar(e) { return e.target.closest && e.target.closest("#navbar button.lg\\:hidden"); }
  ["pointerdown", "mousedown", "touchstart"].forEach(function (t) { window.addEventListener(t, function (e) { if (open() && onBar(e)) e.stopImmediatePropagation(); }, true); });
  window.addEventListener("click", function (e) { var d = open(); if (d && onBar(e)) { e.preventDefault(); e.stopImmediatePropagation(); var H = document.documentElement; if (e.isTrusted) { H.__athKeep = 0; H.classList.remove("ath-keep"); } var x = d.querySelector('button[aria-label="Close navigation"]'); if (x) x.click(); } }, true); /* (a real tap on the bar's Close clears any keep-open an audience left) */
})();

/* (hovers only with a real pointer: ath.css asks every :hover for html.ath-hov; a phone's taps and swipes never set it) */
(function () {
  var m = window.matchMedia("(hover: hover) and (pointer: fine)");
  function set() { document.documentElement.classList.toggle("ath-hov", m.matches); }
  set(); if (m.addEventListener) m.addEventListener("change", set);
})();

/* (questions to ask your agent, typed: over each question (a code block titled Ask your agent) ath.js lays a copy that
   types the line in once, word by word, over the motion spec's 1.8s, when it first comes into view; the real text
   stays under it (transparent) for readers and copying, so the layout never moves. Reduced motion: the line is there
   at once, the caret still) */
(function () {
  var TYPE = 1800, still = matchMedia("(prefers-reduced-motion: reduce)");
  var Q = '#content .code-block:has([data-component-part="code-block-header-filename"] [title="Ask your agent"])';
  var io = "IntersectionObserver" in window ? new IntersectionObserver(function (es) {
    es.forEach(function (e) { if (e.isIntersecting) { io.unobserve(e.target); type(e.target); } });
  }, { threshold: 0.6 }) : null;
  function type(q) {
    var s = q.__athSaid; if (!s) return;
    if (still.matches) { s.typed.textContent = s.full; s.rest.textContent = ""; return; }
    q.classList.add("ath-typing"); var t0 = performance.now();
    (function tick(now) {
      var w = Math.min(s.words.length, Math.floor(s.words.length * (now - t0) / TYPE) + 1), n = s.words.slice(0, w).join("").length;
      s.typed.textContent = s.full.slice(0, n); s.rest.textContent = s.full.slice(n);
      if (w < s.words.length) requestAnimationFrame(tick); else q.classList.remove("ath-typing");
    })(t0);
  }
  function prep(q) {
    if (q.__athSaid || !q.isConnected) return;
    var pre = q.querySelector("pre"), code = pre && pre.querySelector("code"); if (!code) return;
    var full = code.textContent.replace(/\s+$/, ""); if (!full) return;
    var said = document.createElement("div"); said.className = "ath-said"; said.setAttribute("aria-hidden", "true");
    var typed = document.createElement("span"), caret = document.createElement("span"), rest = document.createElement("span");
    caret.className = "ath-caret"; rest.className = "ath-rest";
    said.appendChild(typed); said.appendChild(caret); said.appendChild(rest);
    rest.textContent = full;
    q.__athSaid = { full: full, words: full.match(/\S+\s*/g), typed: typed, rest: rest };
    pre.appendChild(said); q.classList.add("ath-ask");
    if (io && !still.matches) io.observe(q); else type(q);
  }
  var queued = false;
  function scan() { queued = false; document.querySelectorAll(Q).forEach(prep); }
  new MutationObserver(function () { if (!queued) { queued = true; requestAnimationFrame(scan); } }).observe(document.body, { childList: true, subtree: true });
  scan();
})();

/* (terminals: a line that carries on the command above it (that line ends in a backslash) is marked, so ath.css gives
   it no "$" prompt and no white command word: it is the same command, running on) */
(function () {
  var queued = false, T = '#content :is(.code-block[language="shellscript"], .code-block[language="bash"], .code-block[language="sh"], .code-block[language="powershell"]) .line, #content .code-group pre:is([language="shellscript"], [language="bash"], [language="sh"], [language="powershell"]) .line';
  function mark() {
    queued = false;
    document.querySelectorAll(T).forEach(function (l) {
      var p = l.previousElementSibling; while (p && !p.classList.contains("line")) p = p.previousElementSibling;
      var on = !!p && /\\\s*$/.test(p.textContent);
      if (on !== l.hasAttribute("data-ath-cont")) l.toggleAttribute("data-ath-cont", on);
    });
  }
  new MutationObserver(function () { if (!queued) { queued = true; requestAnimationFrame(mark); } }).observe(document.body, { childList: true, subtree: true });
  mark();
})();

/* (a link that is only a code chip is marked, so ath.css draws its link line inside the chip, under the code, not
   under the chip's padding; a link that mixes words and code keeps its own line) */
(function () {
  var queued = false;
  function mark() {
    queued = false;
    document.querySelectorAll("#content a:has(> code)").forEach(function (a) {
      var c = a.querySelector(":scope > code"), only = !!c && a.textContent.trim() === c.textContent.trim();
      if (only !== a.hasAttribute("data-ath-chip")) a.toggleAttribute("data-ath-chip", only);
    });
  }
  new MutationObserver(function () { if (!queued) { queued = true; requestAnimationFrame(mark); } }).observe(document.body, { childList: true, subtree: true });
  mark();
})();

/* A note is set as a beat of the stories: a hairline over it, a small kicker (the note's pixel face and its kind in
   mono, as the stories pair a small icon with a label), then the note's first sentence as the statement, large, and
   whatever follows it as the quiet line under. The first sentence is split off in the page's own text, so links and
   chips keep working. */
(function () {
  if (window.__athBeat) return; window.__athBeat = true;
  var KIND = { note: "Remember", info: "Remember", warning: "Warning", danger: "Warning", tip: "Tip", check: "Tip" };
  function split(block) {
    var w = document.createTreeWalker(block, NodeFilter.SHOW_TEXT), n, m;
    while ((n = w.nextNode())) {
      if (n.parentElement.closest("code, a")) continue;
      m = /[.!?](?=\s+\S)/.exec(n.data);
      if (m) { var r = document.createRange(); r.setStart(block, 0); r.setEnd(n, m.index + 1); var lead = document.createElement("span"); lead.className = "ath-lead"; lead.appendChild(r.extractContents()); block.insertBefore(lead, block.firstChild); var rest = block.childNodes[1]; if (rest && rest.nodeType === 3) rest.data = rest.data.replace(/^\s+/, ""); var tail = document.createElement("span"); tail.className = "ath-rest"; while (lead.nextSibling) tail.appendChild(lead.nextSibling); if (tail.textContent.trim()) block.appendChild(tail); return; } /* (what follows the statement is the thing to do: wrapped so it can take the arrow) */
    }
    var all = document.createElement("span"); all.className = "ath-lead"; while (block.firstChild) all.appendChild(block.firstChild); block.appendChild(all);
  }
  function scan() {
    document.querySelectorAll("#content .callout:not([data-ath-beat])").forEach(function (c) {
      var body = c.querySelector('[data-component-part="callout-content"]'); if (!body) return;
      c.setAttribute("data-ath-beat", "");
      var k = document.createElement("div"); k.className = "ath-kick"; k.innerHTML = '<i aria-hidden="true"></i>' + (KIND[c.getAttribute("data-callout-type")] || "Remember"); body.insertBefore(k, body.firstChild);
      /* the face is Mintlify's own icon for the note (its default per type, or the icon an author names): one icon set, no pixel faces */
      var ic = c.querySelector('[data-component-part="callout-icon"]'); if (ic && ic.firstElementChild) k.firstChild.appendChild(ic.firstElementChild.cloneNode(true));
      var first = [].find.call(body.children, function (e) { return e !== k && e.textContent.trim(); });
      if (first && first.children.length && !/^(SPAN|P|DIV)$/.test(first.tagName)) first = null;
      if (first) { var inner = first.matches('span[data-as="p"], p') ? first : first.querySelector('span[data-as="p"], p') || first; split(inner); }
    });
  }
  var queued = false;
  new MutationObserver(function () { if (queued) return; queued = true; requestAnimationFrame(function () { queued = false; scan(); }); }).observe(document.body, { childList: true, subtree: true });
  scan();
})();

/* A note opens on a divider of grid cells (ath.css): one full row of the grid's 48px block across the top, then shorter
   rows stepping in from the right, ragged, set from the note's own words so each note keeps its own steps. The face
   sits in the inset they leave at the left. A phone keeps one short row. */
(function () {
  if (window.__athCells) return; window.__athCells = true;
  function hash(t) { var h = 2166136261; for (var i = 0; i < t.length; i++) { h ^= t.charCodeAt(i); h = Math.imul(h, 16777619); } return h >>> 0; }
  function build(c) {
    /* toned down for how often notes appear: one row of the grid's 16px cell, at every size */
    var C = 16;
    var w = c.getBoundingClientRect().width, cols = Math.floor(w / C); if (cols < 3) return;
    var key = C + "|" + cols + "|" + (c.textContent || "").length; if (c.getAttribute("data-ath-cells") === key) return;
    c.setAttribute("data-ath-cells", key);
    var old = c.querySelector(":scope > .ath-band"); if (old) old.remove();
    var rows = [{ n: cols, off: 0 }];
    /* drawn as one picture: every cell edge once, one pixel, so no line is drawn twice where rows meet, every cell is
       closed on four sides, and every row sits on the top row's cells */
    var E = {}, NS = "http://www.w3.org/2000/svg";
    rows.forEach(function (r, y) { var x0 = cols - r.off - r.n; for (var x = x0; x < x0 + r.n; x++) { E["h" + x + "," + y] = 1; E["h" + x + "," + (y + 1)] = 1; E["v" + x + "," + y] = 1; E["v" + (x + 1) + "," + y] = 1; } });
    var d = Object.keys(E).map(function (k) { var p = k.slice(1).split(","), x = +p[0] * C + 0.5, y = +p[1] * C + 0.5; return k[0] === "h" ? "M" + (x - 0.5) + " " + y + "h" + (C + 1) : "M" + x + " " + (y - 0.5) + "v" + (C + 1); }).join("");
    var band = document.createElementNS(NS, "svg"); band.setAttribute("class", "ath-band"); band.setAttribute("aria-hidden", "true");
    band.setAttribute("width", cols * C + 1); band.setAttribute("height", rows.length * C + 1); band.setAttribute("shape-rendering", "crispEdges");
    var path = document.createElementNS(NS, "path"); path.setAttribute("d", d); path.setAttribute("fill", "none"); path.setAttribute("stroke", "currentColor"); path.setAttribute("stroke-width", "1");
    band.appendChild(path);
    c.insertBefore(band, c.firstChild);
  }
  var ro = new ResizeObserver(function (es) { es.forEach(function (e) { build(e.target); }); });
  function scan() { document.querySelectorAll("#content .callout[data-ath-beat]:not([data-ath-seen])").forEach(function (c) { c.setAttribute("data-ath-seen", ""); c.style.height = ""; ro.observe(c); build(c); }); }
  var queued = false;
  new MutationObserver(function () { if (queued) return; queued = true; requestAnimationFrame(function () { queued = false; scan(); }); }).observe(document.body, { childList: true, subtree: true });
  scan();
})();

/* Search, phone: a close at the end of the search row (the phone menu's close, the same 24px cross), since without a
   scrim nothing shows that tapping the page closes it. It closes as Escape does. Hidden on desktop, where Esc is
   named in the modal. */
(function () {
  if (window.__athSearchX) return; window.__athSearchX = true;
  function add() {
    var row = document.querySelector('[data-component-part="search-modal"] [data-component-part="search-input-container"]');
    if (!row || row.querySelector(".ath-search-x")) return;
    var x = document.createElement("button"); x.type = "button"; x.className = "ath-search-x"; x.setAttribute("aria-label", "Close search");
    x.addEventListener("click", function () {
      var t = row.querySelector("input") || document.activeElement || document.body;
      t.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", keyCode: 27, bubbles: true, cancelable: true }));
    });
    row.appendChild(x);
  }
  var queued = false;
  new MutationObserver(function () { if (queued) return; queued = true; requestAnimationFrame(function () { queued = false; add(); }); }).observe(document.body, { childList: true, subtree: true });
})();

/* D: switch light and dark, directly: Mintlify keeps the choice in three places (the isDarkMode setting, the html's
   dark/light class and its data-theme-preference), reads them back on every page and on reload, and its own theme menu
   shows the same choice. Setting the three is the switch: no menu opened, nothing faded, each press its own. Not while
   typing, nor over an open menu or dialog. */
(function () {
  if (window.__athDKey) return; window.__athDKey = true;
  var H = document.documentElement;
  document.addEventListener("keydown", function (e) {
    if (e.key !== "d" && e.key !== "D") return;
    if (e.metaKey || e.ctrlKey || e.altKey || e.repeat || e.defaultPrevented) return;
    var t = e.target; if (t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))) return;
    if (document.querySelector('body > div:not(#root) :is([role="menu"], [role="dialog"], [data-component-part="search-modal"]):not([hidden], [data-closed], [data-ending-style], [hidden] *, [data-closed] *, [data-ending-style] *)')) return;
    var want = H.classList.contains("dark") ? "light" : "dark";
    try { localStorage.setItem("isDarkMode", want); } catch (x) {}
    H.classList.remove(want === "dark" ? "light" : "dark"); H.classList.add(want);
    H.setAttribute("data-theme-preference", want); H.style.colorScheme = want;
  });
})();


/* Phone: the bar's mark opens the menu, as the audience name beside it does; only desktop's mark goes to ath.fit. */
(function () {
  if (window.__athMarkMenu) return; window.__athMarkMenu = true;
  var CORNER = "#navbar .h-16 > .h-full.relative > div:nth-child(1)";
  document.addEventListener("click", function (e) {
    if (!matchMedia("(max-width: 1023px)").matches) return;
    var a = e.target.closest && e.target.closest(CORNER + " > a"); if (!a) return;
    var btn = document.querySelector("#navbar button.lg\\:hidden:has(> div)"); if (!btn) return; /* (the menu button: the name opens the same menu) */
    e.preventDefault(); e.stopPropagation(); btn.click();
  }, true);
})();

/* Phone: the bar's lockup one step up at the top of the page, down to the reading size over the first 40px of scroll,
   driven by GSAP's ScrollTrigger with a short scrub, so it follows the finger smoothly. --ath-b (1 at the top, 0 from 40px)
   is written only on the bar and the menu, never the page's root, so only they restyle; nothing is measured while
   scrolling. */
(function () {
  if (window.__athBig) return; window.__athBig = true;
  var V = "https://cdn.jsdelivr.net/npm/gsap@3.13.0/dist/", mq = matchMedia("(max-width: 1023px)"), st = { b: 1 };
  function put() { var v = mq.matches ? Math.min(1, Math.max(0, st.b)).toFixed(3) : "0"; /* (clamped: the rubber band past the top never grows it further) */ ["navbar", "mobile-nav"].forEach(function (id) { var e = document.getElementById(id); if (e && e.style.getPropertyValue("--ath-b") !== v) e.style.setProperty("--ath-b", v); }); }
  function load(src, then) { var s = document.createElement("script"); s.src = src; s.onload = then; document.head.appendChild(s); }
  function go() {
    var gsap = window.gsap; gsap.registerPlugin(window.ScrollTrigger);
    st.b = Math.min(1, Math.max(0, 1 - scrollY / 40)); put();
    gsap.fromTo(st, { b: 1 }, { b: 0, ease: "none", onUpdate: put, scrollTrigger: { start: 0, end: 40, scrub: 0.25 } });
    addEventListener("resize", put);
    /* (Mintlify can re-render the bar or the menu: the value goes back on the new ones, a cheap check, no measuring) */
    var q = false; new MutationObserver(function () { if (q) return; q = true; requestAnimationFrame(function () { q = false; put(); }); }).observe(document.body, { childList: true, subtree: true });
  }
  if (window.gsap && window.ScrollTrigger) go(); else load(V + "gsap.min.js", function () { load(V + "ScrollTrigger.min.js", go); });
})();

/* Focus rings follow the hand: after a pointer (mouse, touch, pen) no ring shows, also when a key like Escape hands focus
   back; Tab or an arrow key turns them on again. */
(function () {
  if (window.__athPtr) return; window.__athPtr = true;
  var H = document.documentElement;
  addEventListener("pointerdown", function () { H.classList.add("ath-ptr"); }, true);
  addEventListener("keydown", function (e) { if (/^(Tab|Arrow)/.test(e.key)) H.classList.remove("ath-ptr"); }, true);
})();

/* Phone: Ask AI shows at the top of the page and while scrolling up; it steps out while scrolling down. Direction is
   taken over 12px of travel, so small jitters change nothing; only the class changes, nothing is measured. */
(function () {
  if (window.__athAskHide) return; window.__athAskHide = true;
  var H = document.documentElement, mq = matchMedia("(max-width: 1023px)"), last = scrollY, q = false;
  function step() {
    q = false; var y = Math.max(0, scrollY), d = y - last;
    if (!mq.matches || y < 40) { H.classList.remove("ath-ask-out"); last = y; return; }
    if (d > 12) { H.classList.add("ath-ask-out"); last = y; } else if (d < -12) { H.classList.remove("ath-ask-out"); last = y; }
  }
  addEventListener("scroll", function () { if (!q) { q = true; requestAnimationFrame(step); } }, { passive: true });
})();
