// The chosen look, applied before the first paint so the window never
// flashes the other one. Dark unless the person chose otherwise in Settings.
(function () {
  var KEY = "vault-theme";
  var system = window.matchMedia ? window.matchMedia("(prefers-color-scheme: light)") : null;
  function apply() {
    var choice = "dark";
    try { choice = localStorage.getItem(KEY) || "dark"; } catch (e) { /* no storage: dark */ }
    var light = choice === "light" || (choice === "system" && !!system && system.matches);
    document.documentElement.dataset.theme = light ? "light" : "dark";
  }
  apply();
  window.__vaultApplyTheme = apply;
  if (system && system.addEventListener) system.addEventListener("change", apply);
})();

// Nothing moves while the window is hidden or not in front: <html> carries
// data-hidden then, and the theme pauses what turns (src/theme.css).
(function () {
  function mark() {
    var away = document.hidden || !document.hasFocus();
    if (away) document.documentElement.dataset.hidden = "1";
    else delete document.documentElement.dataset.hidden;
  }
  document.addEventListener("visibilitychange", mark);
  window.addEventListener("blur", mark);
  window.addEventListener("focus", mark);
  // Not marked at the start: a window that opens behind another is told by its first blur or hide.
  if (document.hidden) mark();
})();
