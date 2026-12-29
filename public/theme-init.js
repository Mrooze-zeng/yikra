(function () {
  try {
    var paramTheme = new URLSearchParams(window.location.search).get("theme");
    var mode =
      paramTheme === "light" || paramTheme === "dark" || paramTheme === "system"
        ? paramTheme
        : localStorage.getItem("yike-theme") || "system";
    if (mode !== "light" && mode !== "dark" && mode !== "system") {
      mode = "system";
    }
    var prefersDark =
      window.matchMedia &&
      window.matchMedia("(prefers-color-scheme: dark)").matches;
    var isDark = mode === "dark" || (mode === "system" && prefersDark);
    document.documentElement.classList.toggle("dark", isDark);
  } catch (_) {}
})();
