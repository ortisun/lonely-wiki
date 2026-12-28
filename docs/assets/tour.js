// The image link remains usable with JavaScript disabled or with a modified click.
for (const link of document.querySelectorAll('article a[href*="assets/tour/"]')) {
  const image = link.querySelector("img");
  if (!image || !window.HTMLDialogElement) continue;
  link.classList.add("tour-image");
  link.setAttribute("aria-haspopup", "dialog");
  link.addEventListener("click", event => {
    if (event.ctrlKey || event.shiftKey || event.altKey || event.metaKey || event.button) return;
    event.preventDefault();
    const dialog = document.createElement("dialog");
    dialog.className = "tour-dialog";
    dialog.setAttribute("aria-label", "Enlarged screenshot");
    const tools = document.createElement("div");
    tools.className = "tour-tools";
    const close = document.createElement("button");
    close.textContent = "Close";
    close.onclick = () => dialog.close();
    const original = document.createElement("a");
    original.href = link.href;
    original.textContent = "Open full size";
    tools.append(close, original);
    dialog.append(tools, image.cloneNode());
    document.body.append(dialog);
    dialog.addEventListener("click", e => { if (e.target === dialog) dialog.close(); });
    dialog.addEventListener("close", () => { dialog.remove(); link.focus({preventScroll: true}); });
    dialog.showModal();
  });
}
