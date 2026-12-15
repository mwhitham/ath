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
    steps.push([document.documentElement, { "--ath-in": [0, 1] }]);
    steps.push([m, { width: [S + "px", W + "px"], height: [S + "px", H + "px"] }]);
    m.querySelectorAll('[role="menuitem"]').forEach(function (it) {
      var r = it.getBoundingClientRect();
      steps.push([it, { transformOrigin: ["0 0", "0 0"], transform: ["translate(" + ((tx - r.left) * (1 - k) - (W - S)) + "px," /* (less the frame's own narrowing: the names lay out from its left edge, which moves as it grows) */ + (ty - r.top) * (1 - k) + "px) scale(" + k + ")", "none"] }]);
    });
    return steps;
  }
  function run(steps, back) {
    var show = back ? [{ "--ath-show": 1, offset: 0 }, { "--ath-show": 0, offset: .2 }, { "--ath-show": 0, offset: 1 }] : [{ "--ath-show": 0, offset: 0 }, { "--ath-show": 0, offset: .5 }, { "--ath-show": 1, offset: .7 }, { "--ath-show": 1, offset: 1 }];
    var fade = document.documentElement.animate(show, { duration: O.duration, easing: "linear", fill: back ? "forwards" : "none" }); /* (the side content: out in the first fifth, or in over a fifth from halfway) */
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
  function audience(name) {
    var t = document.querySelector('#mobile-nav [data-component-part="version-select-trigger"]'); if (!t) return;
    H.classList.add("ath-quiet"); t.click();
    var tries = 0; (function find() {
      var it = Array.prototype.find.call(document.querySelectorAll('[role="menu"][data-component-part^="version-select-c"] [role="menuitem"]'), function (i) { return i.textContent.trim() === name; });
      if (it) { it.click(); setTimeout(function () { H.classList.remove("ath-quiet"); }, 400); return; }
      if (++tries < 30) requestAnimationFrame(find); else H.classList.remove("ath-quiet");
    })();
  }
  function build(nav) {
    var box = document.createElement("div"); box.className = "ath-drawer";
    var aud = document.createElement("div"); aud.className = "ath-drawer__aud";
    var cur = (nav.querySelector('[data-component-part="version-select-trigger"]') || {}).textContent || "";
    ["For athletes", "For developers"].forEach(function (n) {
      var b = document.createElement("button"); b.type = "button"; b.textContent = n;
      if (n === cur.trim()) b.setAttribute("aria-current", "true"); else b.addEventListener("click", function () { H.__athKeep = Date.now(); audience(n); });
      aud.appendChild(b);
    });
    var sec = document.createElement("nav"); sec.className = "ath-drawer__sec"; sec.setAttribute("aria-label", "Sections");
    var here = (nav.querySelector('.flex-wrap.gap-2 > button[aria-haspopup="menu"]') || {}).textContent || "";
    Array.prototype.forEach.call(document.querySelectorAll("#navbar .nav-tabs a"), function (o) {
      var a = document.createElement("a"); a.href = o.getAttribute("href"); a.textContent = o.textContent.trim();
      if (a.textContent === here.trim()) a.setAttribute("aria-current", "page");
      a.addEventListener("click", function (e) { e.preventDefault(); H.__athKeep = Date.now(); o.click(); }); /* (a section keeps the menu open, on its pages: only a page closes it) */
      sec.appendChild(a);
    });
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
  function check() { queued = false; label(); var d = document.querySelector("#mobile-nav"); if (d && !d.querySelector(":scope > .ath-slope")) { var g = document.createElement("div"); g.className = "ath-slope"; g.setAttribute("aria-hidden", "true"); g.innerHTML = "<i></i><i></i><i></i><i></i><i></i>"; d.appendChild(g); } /* (the top row's glass, a slope of blur) */ var nav = document.querySelector("#mobile-nav #navigation-items"); if (nav && !nav.querySelector(".ath-drawer")) build(nav); }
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
    if (d && d.__athHold && !d.hasAttribute("data-ending-style")) { d.__athHold.cancel(); d.__athHold = null; H.classList.remove("ath-keep"); H.__athKeep = 0; return; } /* (open again, the same panel: it never left) */
    if (d && d.hasAttribute("data-ending-style") && !d.__athOut && !d.__athHold && keep) { /* (a section or an audience: Mintlify closes on the new page; the panel is held open (Mintlify waits on its animations) and opened again in place, so only its list changes) */
      (d.__athRun || []).forEach(function (x) { x.cancel(); }); d.__athHold = d.animate({ "--ath-dn": [1, 1] }, { duration: 4000 }); H.classList.add("ath-keep");
      requestAnimationFrame(function () { var b = document.querySelector("#navbar button.lg\\:hidden"); if (b) b.click(); });
      return;
    }
    if (d && d.hasAttribute("data-ending-style") && !d.__athOut && !still.matches) { d.__athOut = true; (d.__athRun || []).forEach(function (x) { x.cancel(); }); run(d, true); }
  }).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-ending-style"] });
})();
/* (a page picked in the phone menu closes it: it clears any keep-open left by a section or an audience that changed nothing) */
document.addEventListener("click", function (e) { var a = e.target.closest && e.target.closest("#mobile-nav a"); if (a && !a.closest(".ath-drawer")) document.documentElement.__athKeep = 0; }, true);

/* (with the menu open, the bar's button is its Close: the press never reaches Mintlify as a tap outside (which would close
   and reopen it), and the tap closes the menu through Mintlify's own Close) */
(function () {
  if (window.__athBarClose) return; window.__athBarClose = true;
  function open() { var d = document.querySelector("#mobile-nav"); return d && !d.hasAttribute("data-ending-style") ? d : null; }
  function onBar(e) { return e.target.closest && e.target.closest("#navbar button.lg\\:hidden"); }
  ["pointerdown", "mousedown", "touchstart"].forEach(function (t) { window.addEventListener(t, function (e) { if (open() && onBar(e)) e.stopImmediatePropagation(); }, true); });
  window.addEventListener("click", function (e) { var d = open(); if (d && onBar(e)) { e.preventDefault(); e.stopImmediatePropagation(); var x = d.querySelector('button[aria-label="Close navigation"]'); if (x) x.click(); } }, true);
})();

/* (hovers only with a real pointer: ath.css asks every :hover for html.ath-hov; a phone's taps and swipes never set it) */
(function () {
  var m = window.matchMedia("(hover: hover) and (pointer: fine)");
  function set() { document.documentElement.classList.toggle("ath-hov", m.matches); }
  set(); if (m.addEventListener) m.addEventListener("change", set);
})();
