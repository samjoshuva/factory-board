// The header menus are <details>, so they open without this. It closes them the way people expect.
const menus = [...document.querySelectorAll(".menu")];
const closeAll = (except) => menus.forEach((m) => m !== except && (m.open = false));
document.addEventListener("click", (e) => closeAll(e.target.closest(".menu a") ? null : e.target.closest(".menu")));
for (const menu of menus) {
  menu.addEventListener("focusout", (e) => {
    if (e.relatedTarget && !menu.contains(e.relatedTarget)) menu.open = false;
  });
  menu.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || !menu.open) return;
    menu.open = false;
    menu.querySelector("summary").focus();
  });
}
