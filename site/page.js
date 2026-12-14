// "Use the app here": swaps the picture for the real app, running in this page on sample data.
const tryIt = document.getElementById("try");
tryIt.addEventListener("click", () => {
  const app = document.createElement("iframe");
  app.src = "/demo";
  app.title = "Factory, running with sample cards";
  app.addEventListener("load", () => app.focus());
  tryIt.replaceWith(app);
});

// "Say how you work": each sentence switches the parts of the steps that come from it.
for (const box of document.querySelectorAll("[data-way]")) {
  const parts = document.querySelectorAll(`#steps [data-for="${box.dataset.way}"]`);
  const apply = () => {
    for (const part of parts) {
      part.classList.toggle("off", !box.checked);
      part.toggleAttribute("aria-hidden", !box.checked);
      if (!box.checked) part.setAttribute("aria-hidden", "true");
    }
  };
  box.addEventListener("change", apply);
  apply(); // A reload can bring back unticked boxes.
}
