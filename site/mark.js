// The header logo's lenses, while the pointer is over the logo and name: they
// lean toward it, the front one most, as if stacked in depth, and spread a
// little (style.css); they settle back when it leaves. Still with reduced motion.
(function () {
  if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  document.querySelectorAll(".brand").forEach(function (host) {
    var mark = host.querySelector(".mark");
    if (!mark) return;
    function set(x, y) {
      mark.style.setProperty("--mx", x.toFixed(3));
      mark.style.setProperty("--my", y.toFixed(3));
    }
    var frame = 0;
    host.addEventListener("pointermove", function (e) {
      if (frame) return;
      frame = requestAnimationFrame(function () {
        frame = 0;
        var r = host.getBoundingClientRect();
        // -1 to 1 across what's under the pointer.
        var x = ((e.clientX - r.left) / r.width) * 2 - 1;
        var y = ((e.clientY - r.top) / r.height) * 2 - 1;
        set(Math.max(-1, Math.min(1, x)), Math.max(-1, Math.min(1, y)));
      });
    });
    host.addEventListener("pointerleave", function () {
      if (frame) cancelAnimationFrame(frame), (frame = 0);
      set(0, 0);
    });
  });
})();
