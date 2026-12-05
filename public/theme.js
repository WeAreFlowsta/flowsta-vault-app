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
