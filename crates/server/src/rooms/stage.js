// Inside the sandbox only. Share drawing coordinates, never player controls or text.
(() => {
  let canvas;
  let last = "";
  let inside = false;
  const send = data => parent.postMessage({ roomStage: true, ...data }, "*");
  function geometry() {
    const matrix = canvas.getScreenCTM();
    if (!matrix || !matrix.a || !matrix.d) return;
    const { a, d, e, f } = matrix;
    const { left, top, right, bottom } = canvas.getBoundingClientRect();
    const scene = document.querySelector('.lc-chapters [aria-current="step"]')?.dataset.scene || "";
    const box = { a, d, e, f, left, top, right, bottom, scene };
    const key = JSON.stringify(box);
    if (last !== key) {
      last = key;
      send({ box });
    }
  }
  function leave() {
    if (inside) send({ leave: true });
    inside = false;
  }
  function move(event) {
    if (!canvas.contains(event.target)) return leave();
    geometry();
    const matrix = canvas.getScreenCTM();
    if (!matrix) return;
    const { x, y } = new DOMPoint(event.clientX, event.clientY).matrixTransform(matrix.inverse());
    inside = true;
    send({ x, y, ping: event.type === "pointerdown" });
  }
  function start() {
    canvas = document.querySelector(".lc-stage > svg");
    if (!canvas) return;
    ready.disconnect();
    new ResizeObserver(geometry).observe(canvas);
    new MutationObserver(geometry).observe(canvas, { attributes: true, attributeFilter: ["viewBox"] });
    const chapters = document.querySelector(".lc-chapters");
    if (chapters) new MutationObserver(geometry).observe(chapters, { attributes: true, subtree: true, attributeFilter: ["aria-current"] });
    document.addEventListener("pointerleave", leave);
    document.addEventListener("pointermove", move, true);
    document.addEventListener("pointerdown", move, true);
    document.addEventListener("pointercancel", leave);
    geometry();
  }
  const ready = new MutationObserver(start);
  ready.observe(document.body, { childList: true, subtree: true });
  start();
})();
