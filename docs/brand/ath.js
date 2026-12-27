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
    var sw = document.querySelector("#navbar .h-16 > .h-full.relative > div:nth-child(1) > div:has(> button) button");
    if (sw) root.style.setProperty("--ath-switch-w", sw.getBoundingClientRect().width + "px"); /* (the pill's glass ends with the switcher) */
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

/* The audience menu opens as the site's menu does, by growing, as one grouped move (the motion spec's MOVE, 0.5s):
   the frame grows from the switcher's pill to its size (a real resize, never a mask: nothing clips), and the names and
   the arrow grow with it as one group, mapped from the switcher's name: the menu's current name starts exactly on the
   trigger's text (the same face, so the same text scaled) and the rest come with it. The switcher's chevron hands over
   to the menu's arrow, the word joins the mark. Closing runs the same move back onto the pill, on the forward curve. */
(function () {
  if (window.__athCarry) return; window.__athCarry = true;
  var still = matchMedia("(prefers-reduced-motion: reduce)"), O = { duration: 300, easing: "cubic-bezier(.2, .7, .2, 1)" /* (SNAP, the motion spec) */ };
  var SW = "#navbar .h-16 > .h-full.relative > div:nth-child(1) > div > button";
  function text(e) { var r = document.createRange(); r.selectNodeContents(e); return r.getBoundingClientRect(); }
  /* (the middle of a text's lowercase letters: a probe 1ex tall standing on the baseline, its centre) */
  function xmid(e) { var s = document.createElement("span"); s.style.cssText = "display:inline-block;width:0;height:1ex;vertical-align:baseline"; e.appendChild(s); var q = s.getBoundingClientRect(); e.removeChild(s); return q.top + q.height / 2; }
  /* (the group's measure comes from the switcher: its name's start and middle, and the size of the switcher's text to
     the menu's (the same face, so the ratio is exact whichever name is carried); `cur`: the name carried, the current one
     opening, the one picked closing, so the name you choose lands where the switcher will show it) */
  function plan(m, cur) {
    var l = document.querySelector(SW + " > span"), chev = document.querySelector(SW + " > svg"), p = cur && cur.querySelector("p");
    if (!l || !p) return null;
    var A = text(l), B = text(p), k = parseFloat(getComputedStyle(l).fontSize) / parseFloat(getComputedStyle(p).fontSize), ax = A.left, ay = A.top + A.height / 2, bx = B.left, by = B.top + B.height / 2;
    var sw = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--ath-switch-w")) || 130;
    var steps = [];
    steps.push([document.documentElement, { "--ath-in": [0, 1] }]);
    steps.push([m, { width: [42 + sw + 6 + "px", m.offsetWidth + "px"], height: ["50px", m.offsetHeight + "px"] }]);
    if (chev) { /* (the arrow's head starts on the switcher's chevron, the chevron's gap after the carried name, and ends on the arrow: 16px after the name) */
      var c = chev.getBoundingClientRect(), r = cur.getBoundingClientRect(), ex = B.right - r.left, ey = by - r.top, ax0 = ex + 16, xy = xmid(p) - r.top;
      [["--ath-l0", ex + (c.left - A.right) / k], ["--ath-t0", ey + (c.top - ay) / k], ["--ath-s0", c.width / k], ["--ath-l1", ax0 - 3], ["--ath-t1", xy - 10], ["--ath-ax", ax0], ["--ath-ay", xy - 10]].forEach(function (v) { cur.style.setProperty(v[0], v[1] + "px"); });
    }
    m.querySelectorAll('[role="menuitem"]').forEach(function (it) {
      var r = it.getBoundingClientRect(), x = ax + k * (r.left - bx) - r.left, y = ay + k * (r.top - by) - r.top;
      steps.push([it, { transformOrigin: ["0 0", "0 0"], transform: ["translate(" + x + "px," + y + "px) scale(" + k + ")", "none"] }]);
    });
    /* (the carried name itself is a copy drawn as real text at every size: a shrunk transform of the large name draws
       lighter than the bar's own small text, and the swap at the end read as a flash. The copy's size, place and colour
       run from the switcher's to the menu's on the same path as the group; the name under it is hidden while it runs) */
    var ps = getComputedStyle(p), big = parseFloat(ps.fontSize), cl = document.createElement("span");
    cl.className = "ath-carry-copy"; cl.textContent = p.textContent;
    cl.style.cssText = "position:fixed;left:0;top:0;margin:0;padding:0;white-space:nowrap;pointer-events:none;z-index:100;line-height:1;font-family:" + ps.fontFamily + ";font-weight:" + ps.fontWeight + ";letter-spacing:" + (parseFloat(ps.letterSpacing) / big || 0) + "em;font-size:" + big + "px";
    document.body.appendChild(cl); var C = text(cl), dx = -C.left, dy = -C.top; cl.style.visibility = "hidden";
    steps.push([cl, { left: [ax - (B.left - bx) * k + dx * k + "px", B.left + dx + "px"], top: [A.top + dy * k + "px", B.top + dy + "px"], fontSize: [big * k + "px", big + "px"], color: [getComputedStyle(l).color, ps.color] }]);
    steps.copy = { el: cl, p: p };
    return steps;
  }
  function flag(m, name, cur) { m.querySelectorAll('[role="menuitem"]').forEach(function (it) { if (it === cur) it.setAttribute(name, ""); else it.removeAttribute(name); }); } /* (data-ath-cur: the current name, which owns the arrow; data-ath-carry: the name carried to the switcher) */
  function run(steps, back) {
    var show = back ? [{ "--ath-show": 1, offset: 0 }, { "--ath-show": 0, offset: .2 }, { "--ath-show": 0, offset: 1 }] : [{ "--ath-show": 0, offset: 0 }, { "--ath-show": 0, offset: .5 }, { "--ath-show": 1, offset: .7 }, { "--ath-show": 1, offset: 1 }];
    var fade = document.documentElement.animate(show, { duration: O.duration, easing: "linear", fill: back ? "forwards" : "none" }); /* (the side content: out in the first fifth, or in over a fifth from halfway) */
    var cp = steps.copy; if (cp && cp.el.isConnected) { cp.el.style.visibility = ""; cp.p.style.opacity = "0"; }
    var all = [fade].concat(steps.map(function (s) {
      var kf = {}; Object.keys(s[1]).forEach(function (key) { kf[key] = back ? s[1][key].slice().reverse() : s[1][key]; });
      return s[0].animate(kf, Object.assign({}, O, { fill: back ? "forwards" : "none" }, s[2] ? { pseudoElement: s[2] } : {}));
    }));
    if (cp && !back) { var done = function () { cp.el.remove(); cp.p.style.opacity = ""; }; all[all.length - 1].onfinish = done; all[all.length - 1].oncancel = done; } /* (opening: the copy hands back to the name when it lands; closing, it stays at the switcher until the menu is gone) */
    return all;
  }
  var seen = null, held = null;
  new MutationObserver(function () {
    var m = document.querySelector('[role="menu"][data-component-part^="version-select-c"]');
    if (m === seen) {
      if (m && m.hasAttribute("data-ending-style") && !m.__athOut && m.__athPlan && !still.matches) {
        m.__athOut = true; (m.__athRun || []).forEach(function (a) { a.cancel(); });
        var to = m.__athPick || m.querySelector('[role="menuitem"][data-ath-carry]'); flag(m, "data-ath-carry", to); /* (the arrow stays put: only the carried name changes) */
        var back = plan(m, to) || m.__athPlan; if (back) held = run(back, true); /* (held at the pill until the menu is gone, so nothing blinks) */
      }
      return;
    }
    seen = m; if (!m && held) { held.forEach(function (a) { a.cancel(); }); held = null; } if (!m) document.querySelectorAll(".ath-carry-copy").forEach(function (x) { x.remove(); });
    if (m && !m.querySelector(".ath-menu-out")) { var home = document.querySelector("#navbar .h-16 > .h-full.relative > div:nth-child(1) > a"); if (home) { var x = document.createElement("a"); x.className = "ath-menu-out"; x.href = home.href; x.textContent = "ath.fit"; m.appendChild(x); } } /* (the way back to the site, the mark's own link) */
    if (!m) return;
    if (document.documentElement.classList.contains("ath-quiet")) return; /* (opened by the phone menu's inline list: no motion, it is never seen) */
    var now = m.querySelector('[role="menuitem"][data-selected="true"]'); flag(m, "data-ath-cur", now); flag(m, "data-ath-carry", now);
    var pick = function (e) { var it = e.target.closest && e.target.closest('[role="menuitem"]'); if (it && (e.type !== "keydown" || e.key === "Enter" || e.key === " ")) m.__athPick = it; };
    m.addEventListener("pointerup", pick, true); m.addEventListener("click", pick, true); m.addEventListener("keydown", pick, true); /* (the name you choose is the one carried home) */
    if (still.matches) return;
    m.__athPlan = plan(m, now); if (m.__athPlan) m.__athRun = run(m.__athPlan, false);
  }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-ending-style"] });
})();

/* The colour-mode menu grows the same way: its frame grows out of the corner under its button (a real resize, held to
   its right edge), the names grow with it as one group from that corner, all on --ath-in and the motion spec's MOVE;
   closing runs it back into the corner. */
(function () {
  if (window.__athTheme) return; window.__athTheme = true;
  var still = matchMedia("(prefers-reduced-motion: reduce)"), O = { duration: 300, easing: "cubic-bezier(.2, .7, .2, 1)" /* (SNAP, the motion spec) */ }, S = 32;
  function plan(m) {
    var W = m.offsetWidth, H = m.offsetHeight, f = m.getBoundingClientRect(), tx = f.right, ty = f.top, k = S / W, steps = [];
    steps.push([m, { "--ath-in": [0, 1] }]); /* (on the menu itself, not the page root: nothing outside it reads the number, and animating it on the root restyled the whole page every frame) */
    steps.push([m, { width: [S + "px", W + "px"], height: [S + "px", H + "px"] }]);
    m.querySelectorAll('[role="menuitem"]').forEach(function (it) {
      var r = it.getBoundingClientRect();
      steps.push([it, { transformOrigin: ["0 0", "0 0"], transform: ["translate(" + ((tx - r.left) * (1 - k) - (W - S)) + "px," /* (less the frame's own narrowing: the names lay out from its left edge, which moves as it grows) */ + (ty - r.top) * (1 - k) + "px) scale(" + k + ")", "none"] }]);
    });
    return steps;
  }
  function run(steps, back) {
    var show = back ? [{ "--ath-show": 1, offset: 0 }, { "--ath-show": 0, offset: .2 }, { "--ath-show": 0, offset: 1 }] : [{ "--ath-show": 0, offset: 0 }, { "--ath-show": 0, offset: .5 }, { "--ath-show": 1, offset: .7 }, { "--ath-show": 1, offset: 1 }];
    var fade = steps[0][0].animate(show, { duration: O.duration, easing: "linear", fill: back ? "forwards" : "none" }); /* (the side content: out in the first fifth, or in over a fifth from halfway) */
    return [fade].concat(steps.map(function (s) {
      var kf = {}; Object.keys(s[1]).forEach(function (key) { kf[key] = back ? s[1][key].slice().reverse() : s[1][key]; });
      return s[0].animate(kf, Object.assign({}, O, { fill: back ? "forwards" : "none" }));
    }));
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
  /* (an audience starts on its first page, the menu kept open: once the switch has landed and the menu's page list is
     the new audience's, its first page is followed. Home (/) is shared and belongs to the first audience: there the
     other audience's sections would not hold, so it starts on its own first page) */
  function pages() { return Array.prototype.slice.call(document.querySelectorAll("#mobile-nav li[id] > a[href]")); }
  function first(name, before) {
    var t0 = Date.now();
    (function wait() {
      var d = document.querySelector("#mobile-nav"), ls = pages(), now = ls.map(function (a) { return a.getAttribute("href"); }).join("|");
      var settled = d && !d.hasAttribute("data-ending-style") && !d.__athHold && !H.classList.contains("ath-keep") && (!H.__athKeep || Date.now() - t0 > 900);
      if (current() === name && ls.length && now !== before && settled) {
        var lead = (document.querySelector("#mobile-nav .ath-drawer__aud > button") || {}).textContent, to = ls[0];
        if (to.getAttribute("href") === "/" && name !== lead && ls[1]) to = ls[1];
        if (location.pathname !== to.getAttribute("href")) { to.click(); H.__athKeep = Date.now(); } /* (after the click: a page link clears the keep as it is clicked) */
        return;
      }
      if (Date.now() - t0 < 4000) setTimeout(wait, 50);
    })();
  }
  function audience(name) {
    var t = document.querySelector('#mobile-nav [data-component-part="version-select-trigger"]'); if (!t) return;
    H.classList.add("ath-quiet"); t.click();
    var tries = 0; (function find() {
      var it = Array.prototype.find.call(document.querySelectorAll('[role="menu"][data-component-part^="version-select-c"] [role="menuitem"]'), function (i) { return i.textContent.trim() === name; });
      if (it) { var was = pages().map(function (a) { return a.getAttribute("href"); }).join("|"); it.click(); setTimeout(function () { H.classList.remove("ath-quiet"); }, 400); first(name, was); return; } /* (the first page is followed only once the bar's tabs are the new audience's) */
      if (++tries < 30) requestAnimationFrame(find); else H.classList.remove("ath-quiet");
    })();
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
    ["For athletes", "For developers"].forEach(function (n) {
      var b = document.createElement("button"); b.type = "button"; b.textContent = n;
      if (n === cur.trim()) b.setAttribute("aria-current", "true");
      b.addEventListener("click", function () { if (n === current()) return; H.__athKeep = Date.now(); audience(n); }); /* (both always answer: the panel can outlive a switch, so which is current is read at the tap) */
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
  var O = { duration: 300, easing: "cubic-bezier(.2, .7, .2, 1)" }, still = window.matchMedia("(prefers-reduced-motion: reduce)"), seen = null;
  function run(d, back) {
    var list = d.querySelector(":scope > .min-w-0"), glass = d.querySelector(":scope > .ath-slope");
    if (!glass && !back) { glass = document.createElement("div"); glass.className = "ath-slope"; glass.setAttribute("aria-hidden", "true"); glass.innerHTML = "<i></i><i></i><i></i><i></i><i></i>"; d.appendChild(glass); }
    if (glass && !back) glass.animate([{ opacity: 0, offset: 0 }, { opacity: 0, offset: .55 }, { opacity: 1, offset: .8 }, { opacity: 1, offset: 1 }], { duration: 300, easing: "linear" }); /* (the row's glass comes in with the list it blurs, never ahead of the panel) */
    var a = [d.animate({ "--ath-dn": back ? [1, 0] : [0, 1] }, Object.assign({ fill: back ? "forwards" : "none" }, O))];
    if (list) a.push(list.animate(back ? [{ opacity: 1, offset: 0 }, { opacity: 0, offset: .2 }, { opacity: 0, offset: 1 }] : [{ opacity: 0, offset: 0 }, { opacity: 0, offset: .55 }, { opacity: 1, offset: .8 }, { opacity: 1, offset: 1 }], { duration: 300, easing: "linear", fill: back ? "forwards" : "none" }));
    if (back) a.push(d.animate([{ "--ath-fill": 1, offset: 0 }, { "--ath-fill": 1, offset: .45 }, { "--ath-fill": 0, offset: 1 }], { duration: 300, easing: "linear", fill: "forwards" }));
    if (glass && back) a.push(glass.animate([{ opacity: 1, offset: 0 }, { opacity: 0, offset: .2 }, { opacity: 0, offset: 1 }], { duration: 300, easing: "linear", fill: "forwards" })); /* (closing, the glass eases out with the list it blurs: no cut) */
    return a;
  }
  new MutationObserver(function () {
    var d = document.querySelector("#mobile-nav");
    var H = document.documentElement, keep = H.__athKeep && Date.now() - H.__athKeep < 4000;
    if (d !== seen) {
      seen = d;
      if (!d && keep) { requestAnimationFrame(function () { var b = document.querySelector("#navbar button.lg\\:hidden"); if (b) { H.__athBack = true; b.click(); } }); return; } /* (Mintlify closes its menu on every new page: after a section or an audience the menu comes straight back, still, on the new pages) */
      if (d && H.__athBack) { H.__athBack = false; H.__athKeep = 0; H.classList.remove("ath-keep"); return; }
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
    if (d && d.hasAttribute("data-ending-style") && !d.__athOut && !still.matches) { d.__athOut = true; (d.__athRun || []).forEach(function (x) { x.cancel(); }); d.__athShut = run(d, true); }
  }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-ending-style"] });
})();
/* (a page picked in the phone menu closes it: it clears any keep-open left by a section or an audience that changed nothing) */
document.addEventListener("click", function (e) { var a = e.target.closest && e.target.closest("#mobile-nav a"); if (a && !a.closest(".ath-drawer")) document.documentElement.__athKeep = 0; }, true);
/* (Close always closes: a real tap on it clears any keep-open an audience left behind when the switch stayed on the same page; the menu's own reopening click is not a tap and leaves it) */
document.addEventListener("click", function (e) { if (e.isTrusted && e.target.closest && e.target.closest('#mobile-nav button[aria-label="Close navigation"], #navbar button.lg\\:hidden')) { var H = document.documentElement; H.__athKeep = 0; H.classList.remove("ath-keep"); } }, true);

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

/* On this page keeps the section you are reading in view. When the highlighted entry leaves the panel, the panel
   scrolls itself (never the page) to bring it back, a third of the way down. A long list, such as the record fields
   or the JavaScript schema, ran past the foot of the screen, and the entry for the section on screen was out of sight
   with nothing to show that the list scrolls. While the pointer is over the panel it is left alone, so it never
   fights the reader's own scrolling. */
(function () {
  if (window.__athToc) return; window.__athToc = true;
  var still = matchMedia("(prefers-reduced-motion: reduce)"), toc = null, last = null, queued = false, watch = new MutationObserver(later);
  function later() { if (!queued) { queued = true; requestAnimationFrame(follow); } }
  function follow() {
    queued = false;
    var t = document.getElementById("table-of-contents");
    if (t !== toc) { watch.disconnect(); toc = t; last = null; if (t) watch.observe(t, { attributes: true, attributeFilter: ["class"], subtree: true }); }
    if (!t) return;
    var v = t.querySelector(".size-full"), on = t.querySelectorAll("li a.text-primary"), a = on[on.length - 1];
    if (!v || !a || a === last) return;
    last = a;
    if (v.scrollHeight <= v.clientHeight || v.matches(":hover")) return;
    var vr = v.getBoundingClientRect(), ar = a.getBoundingClientRect(), top = vr.top + parseFloat(getComputedStyle(v).paddingTop), bottom = vr.bottom - 16;
    if (ar.top >= top && ar.bottom <= bottom) return;
    v.scrollTo({ top: v.scrollTop + ar.top - (top + (bottom - top) / 3), behavior: still.matches ? "auto" : "smooth" });
  }
  new MutationObserver(later).observe(document.body, { childList: true, subtree: true });
  window.addEventListener("scroll", later, { passive: true });
  later();
})();

/* Inline code: which chips stay whole, and where punctuation touches them. ath.css keeps a chip marked data-ath-whole on
   one line. Outside a table that is a short chip, up to 24 characters, with a space or a hyphen in it (`ath mcp`,
   `ath --update`, `2025-03-26`), when it fits its line: it then moves to the next line whole instead of splitting at
   the space or the hyphen. A longer chip wraps as words do. In a table every chip is a name or a value, so any chip
   that fits its share of the table stays whole: in the first column up to 47% of the table, in another column up to its
   share of half the table, so a row never runs past the screen. A table whose first column holds only names is marked
   data-ath-names, and the longest word of a name too long to keep whole is set as --ath-name-w, so that name wraps at
   its spaces, not at a hyphen. Chips are measured again when the window changes width or a hidden tab opens. The side
   of a chip that a comma, a full stop or a bracket touches is marked data-ath-tight, so ath.css drops its margin there. */
(function () {
  if (window.__athWhole) return; window.__athWhole = true;
  var CHIPS = "#content code, #header code", AFTER = /^[.,;:!?)\]}'"’”…]/, BEFORE = /[(\[{'"‘“]$/, INLINE = /^(A|B|STRONG|EM|I|SPAN|SMALL|MARK|DEL|INS|SUB|SUP)$/;
  var queued = false;
  function set(e, name, v) { if (v) { if (e.getAttribute(name) !== v) e.setAttribute(name, v); } else if (e.hasAttribute(name)) e.removeAttribute(name); }
  /* (the text that touches a chip on one side: its next or previous sibling, climbing out of a link or bold round it) */
  function side(c, after) {
    var n = c;
    while (!(after ? n.nextSibling : n.previousSibling)) { n = n.parentNode; if (!n || n.nodeType !== 1 || !INLINE.test(n.tagName) || n.hasAttribute("data-as")) return ""; }
    return (after ? n.nextSibling : n.previousSibling).textContent || "";
  }
  function inner(e) { var s = getComputedStyle(e); return e.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight); }
  function block(c) { var e = c.parentElement; while (e && e !== document.body) { var d = getComputedStyle(e).display; if (d !== "inline" && d !== "contents") return e; e = e.parentElement; } return null; }
  /* (a table's room is its column's, read from Mintlify's wrapper, which does not grow with the table) */
  function room(t) { var w = t.closest('[class*="[--page-padding:"]'); return w ? w.clientWidth - 2 * (parseFloat(getComputedStyle(w).getPropertyValue("--page-padding")) || 0) : t.parentElement.clientWidth; }
  function share(cell) {
    var t = cell.closest("table"), n = t.rows[0] ? t.rows[0].cells.length : 1, s = getComputedStyle(cell), pad = parseFloat(s.paddingLeft) + parseFloat(s.paddingRight);
    return (n < 2 ? 1 : cell.cellIndex === 0 ? 0.47 : 0.5 / (n - 1)) * room(t) - pad;
  }
  function names(t) {
    var b = t.tBodies[0], rows = b ? [].slice.call(b.rows) : [];
    return rows.length > 0 && t.rows[0].cells.length > 1 && rows.every(function (r) { var c = r.cells[0], x = c && c.textContent.trim(), k = c && c.querySelector("code"); return !!x && (k ? k.textContent.trim() === x : x.length <= 24 && x.split(/\s+/).length <= 3); });
  }
  function longest(x) { return x.split(/\s+/).reduce(function (m, w) { return Math.max(m, w.length); }, 0); }
  function run() {
    queued = false;
    var W = innerWidth, chips = [].filter.call(document.querySelectorAll(CHIPS), function (c) { return !c.closest("pre"); });
    chips.forEach(function (c) { set(c, "data-ath-tight", ((AFTER.test(side(c, true)) ? "end " : "") + (BEFORE.test(side(c, false)) ? "start" : "")).trim()); });
    var tables = [].slice.call(document.querySelectorAll("#content table"));
    tables.forEach(function (t) { set(t, "data-ath-names", names(t) ? "true" : ""); });
    /* (mark every chip that may stay whole, measure them all in one pass, then unmark the ones wider than their room) */
    var todo = chips.filter(function (c) {
      if (c.__athW === W && c.__athT === c.textContent) return false;
      var x = c.textContent.trim(), ok = c.closest("td, th") ? x.length > 0 : x.length <= 24 && /[\s-]/.test(x);
      if (!ok) { set(c, "data-ath-whole", ""); c.__athW = W; c.__athT = c.textContent; }
      return ok;
    });
    var plain = [].filter.call(document.querySelectorAll("#content table[data-ath-names] > tbody > tr > td:first-child"), function (td) { return td.__athW !== W && !td.querySelector("code"); });
    if (!todo.length && !plain.length) return;
    todo.concat(plain).forEach(function (e) { e.setAttribute("data-ath-whole", ""); });
    var fit = todo.map(function (c) {
      var r = c.getBoundingClientRect(); if (!r.width) return null;
      var cell = c.closest("td, th"), b = cell ? null : block(c), s = getComputedStyle(c), box = parseFloat(s.paddingLeft) + parseFloat(s.paddingRight) + parseFloat(s.borderLeftWidth) + parseFloat(s.borderRightWidth);
      var x = c.textContent, word = box + (r.width - box) * longest(x.trim()) / Math.max(1, x.length);
      return { ok: r.width <= (cell ? share(cell) : b ? inner(b) : 0), word: word, cell: cell };
    });
    var fitPlain = plain.map(function (td) {
      var g = document.createRange(); g.selectNodeContents(td); var w = g.getBoundingClientRect().width; if (!w) return null;
      var x = td.textContent.trim(); return { ok: w <= share(td), word: w * longest(x) / Math.max(1, x.length) };
    });
    /* (the longest word of a name kept from staying whole sets its column's least width, up to the name column's share) */
    var need = new Map();
    function want(cell, f) { if (!cell || cell.cellIndex !== 0 || f.ok) return; var t = cell.closest("table"), s = getComputedStyle(cell), pad = parseFloat(s.paddingLeft) + parseFloat(s.paddingRight); need.set(t, Math.max(need.get(t) || 0, Math.min(f.word + pad, share(cell) + pad))); }
    todo.forEach(function (c, i) { if (fit[i]) want(fit[i].cell, fit[i]); });
    plain.forEach(function (td, i) { if (fitPlain[i]) want(td, fitPlain[i]); });
    todo.forEach(function (c, i) { if (!fit[i] || !fit[i].ok) c.removeAttribute("data-ath-whole"); if (fit[i]) { c.__athW = W; c.__athT = c.textContent; } });
    plain.forEach(function (td, i) { if (!fitPlain[i] || !fitPlain[i].ok) td.removeAttribute("data-ath-whole"); if (fitPlain[i]) td.__athW = W; });
    tables.forEach(function (t) { var v = need.has(t) ? Math.ceil(need.get(t)) + "px" : ""; if (t.style.getPropertyValue("--ath-name-w") !== v) { if (v) t.style.setProperty("--ath-name-w", v); else if (t.__athNeedW !== W) t.style.removeProperty("--ath-name-w"); } if (need.has(t)) t.__athNeedW = W; });
  }
  function later() { if (!queued) { queued = true; requestAnimationFrame(run); } }
  new MutationObserver(later).observe(document.body, { childList: true, subtree: true });
  window.addEventListener("resize", later);
  document.addEventListener("click", function () { setTimeout(later, 60); }, true); /* (a tab opened: its chips were hidden, so not yet measured) */
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(function () { [].forEach.call(document.querySelectorAll(CHIPS), function (c) { c.__athW = 0; }); later(); });
  later();
})();

/* Wrapped code (a block marked wrap, and a block of one line, which ath.css wraps): a word with a hyphen in it, such as
   --config, ath-host or a path, up to 30 characters, is held on one line, so a wrapped line never breaks between the two
   hyphens of an option or inside a name. 30 characters fit the narrowest of these blocks on a phone. Only the layout
   changes: the text, and what the copy button copies, stay the same. */
(function () {
  if (window.__athNobr) return; window.__athNobr = true;
  var Q = '#content .code-block:is([wrap="true"], [numberoflines="1"]):not(:is([language="shellscript"], [language="bash"], [language="sh"], [language="powershell"])):not(:has(pre:is([language="shellscript"], [language="bash"], [language="sh"], [language="powershell"]))):not(:has([title="Ask your agent"])) pre code';
  var WORD = /(\S*[^\s-]-+[^\s-]\S*|(?:^|(?<=\s))-+[^\s-]\S*)/, queued = false;
  function hold(code) {
    var w = document.createTreeWalker(code, NodeFilter.SHOW_TEXT), list = [], n;
    while ((n = w.nextNode())) if (!n.parentElement.closest(".ath-nobr") && n.data.split(WORD).some(function (s, i) { return i % 2 && s.length <= 30; })) list.push(n);
    list.forEach(function (t) {
      var f = document.createDocumentFragment();
      t.data.split(WORD).forEach(function (s, i) { if (!s) return; if (i % 2 && s.length <= 30) { var b = document.createElement("span"); b.className = "ath-nobr"; b.textContent = s; f.appendChild(b); } else f.appendChild(document.createTextNode(s)); });
      t.parentNode.replaceChild(f, t);
    });
  }
  function scan() { queued = false; document.querySelectorAll(Q).forEach(hold); }
  new MutationObserver(function () { if (!queued) { queued = true; requestAnimationFrame(scan); } }).observe(document.body, { childList: true, subtree: true });
  scan();
})();

/* The phone menu button is named for a screen reader, Open menu or Close menu as the menu stands: its own label went
   with the icon ath.css replaces. When the menu opens, its list scrolls to the page you are on, a third of the way
   down, if that page would otherwise sit low in the list or under the colour mode at its foot. */
(function () {
  if (window.__athMenuName) return; window.__athMenuName = true;
  var seen = null, queued = false;
  function check() {
    queued = false;
    var d = document.getElementById("mobile-nav"), open = !!d && !d.hasAttribute("data-ending-style"), b = document.querySelector("#navbar button.lg\\:hidden");
    if (b) { var name = open ? "Close menu" : "Open menu"; if (b.getAttribute("aria-label") !== name) b.setAttribute("aria-label", name); }
    if (d === seen) return;
    seen = d; if (!d) return;
    requestAnimationFrame(function () {
      var a = d.querySelector('li[data-active="true"]'), v = a && a.parentElement;
      while (v && v !== d && !/(auto|scroll)/.test(getComputedStyle(v).overflowY)) v = v.parentElement; /* (the list's own scroll area) */
      if (!v || !a) return;
      var top = v.getBoundingClientRect().top, h = innerHeight - 12 - top, y = a.getBoundingClientRect().top - top + v.scrollTop;
      if (y + a.offsetHeight > h - 96) v.scrollTop = Math.max(0, y - h / 3);
    });
  }
  new MutationObserver(function () { if (!queued) { queued = true; requestAnimationFrame(check); } }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-ending-style"] });
  check();
})();
