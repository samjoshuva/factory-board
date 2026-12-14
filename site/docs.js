// Copy buttons for the commands and file samples.
for (const pre of document.querySelectorAll(".doc pre")) {
  const box = document.createElement("div");
  box.className = "sample";
  pre.replaceWith(box);
  const copy = document.createElement("button");
  copy.type = "button";
  copy.textContent = "Copy";
  copy.setAttribute("aria-live", "polite");
  copy.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(pre.textContent.trimEnd());
      copy.textContent = "Copied";
    } catch {
      copy.textContent = "Select and copy";
      getSelection().selectAllChildren(pre);
    }
    setTimeout(() => (copy.textContent = "Copy"), 2000);
  });
  box.append(pre, copy);
}

// Marks the section being read in "On this page".
const links = new Map([...document.querySelectorAll(".toc a")].map((a) => [a.hash.slice(1), a]));
if (links.size) {
  const seen = new IntersectionObserver(
    (entries) => {
      for (const { isIntersecting, target } of entries) {
        if (!isIntersecting) continue;
        links.forEach((a) => a.removeAttribute("aria-current"));
        links.get(target.id).setAttribute("aria-current", "true");
      }
    },
    { rootMargin: "-80px 0px -70% 0px" },
  );
  links.forEach((_, id) => seen.observe(document.getElementById(id)));
}
