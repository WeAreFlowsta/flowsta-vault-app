// What goes wrong on the page is written to the app's own log on this
// device, so a fault can be found afterwards: an error, a promise nobody
// caught, a handler the page could not run, and a press on a button that
// set nothing off. Never what was typed, and never sent anywhere.
(function () {
  var sent = 0;
  function say(what) {
    if (sent >= 40) return;
    sent += 1;
    try {
      var t = window.__TAURI_INTERNALS__;
      if (t && t.invoke) t.invoke("page_problem", { says: String(what).slice(0, 600) }).catch(function () {});
    } catch (e) { /* nothing to tell it to */ }
  }
  function where(el) {
    var parts = [];
    for (var n = el; n && n.nodeType === 1 && parts.length < 4; n = n.parentElement) {
      var id = n.getAttribute("data-testid");
      parts.push(id ? n.tagName.toLowerCase() + "[" + id + "]" : n.tagName.toLowerCase());
      if (id) break;
    }
    return parts.join(" < ");
  }
  window.addEventListener("error", function (e) {
    say("error: " + e.message + " at " + String(e.filename || "").split("/").pop() + ":" + e.lineno);
  });
  window.addEventListener("unhandledrejection", function (e) {
    var r = e.reason;
    say("not caught: " + (r && r.message ? r.message : r));
  });
  document.addEventListener("qerror", function (e) {
    var d = e.detail || {};
    say("handler failed: " + (d.error && d.error.message ? d.error.message : d.error) + " (" + (d.symbol || "") + ")");
  });
  // A press on a button that has a handler, after which no handler ran.
  var ran = 0;
  document.addEventListener("qsymbol", function () { ran += 1; });
  document.addEventListener("click", function (e) {
    var el = e.target && e.target.closest ? e.target.closest("button, a, [role=button]") : null;
    if (!el || el.disabled || el.getAttribute("aria-disabled") === "true") return;
    if (!el.hasAttribute("on:click") && !el.hasAttribute("href")) return;
    var before = ran;
    var top = document.elementFromPoint(e.clientX, e.clientY);
    setTimeout(function () {
      if (ran === before) say("a press set nothing off: " + where(el) + (top && !el.contains(top) ? ", under " + where(top) : ""));
    }, 1500);
  }, true);
  // A press that never reached a button: something lies over the page.
  document.addEventListener("pointerdown", function (e) {
    var top = e.target;
    if (top && top.nodeType === 1 && getComputedStyle(top).position === "fixed" && !top.closest("[role=menu], [role=dialog], button, a")) {
      say("a press landed on a layer over the page: " + where(top) + " " + (top.className || ""));
    }
  }, true);
})();
