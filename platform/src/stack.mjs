// Orthographic projection. Geometry is drawn back to front, one layer at a time.
export function scene(canvas, toggle, icon) {
  const ctx = canvas.getContext("2d");
  const mq = matchMedia("(prefers-reduced-motion: reduce)");
  let moving = !mq.matches,
    visible = false,
    frame,
    last = 0,
    t = 0;
  const point = (x, y, z = 0) => [(x - y) * 0.92, (x + y) * 0.445 - z];
  function path(vertices, fill, stroke, width = 1, close = true) {
    ctx.beginPath();
    vertices.forEach((p, i) => ctx[i ? "lineTo" : "moveTo"](...p));
    if (close) ctx.closePath();
    if (fill) {
      ctx.fillStyle = fill;
      ctx.fill();
    }
    if (stroke) {
      ctx.strokeStyle = stroke;
      ctx.lineWidth = width;
      ctx.stroke();
    }
  }
  const line = (a, b, c, w = 1) => path([a, b], null, c, w, false);
  function grad(x, y, X, Y, colors) {
    const g = ctx.createLinearGradient(x, y, X, Y);
    colors.forEach((c, i) => g.addColorStop(i / (colors.length - 1), c));
    return g;
  }
  function glow(x, y, r, color) {
    const g = ctx.createRadialGradient(x, y, 0, x, y, r);
    g.addColorStop(0, color);
    g.addColorStop(1, "transparent");
    ctx.fillStyle = g;
    ctx.fillRect(x - r, y - r, 2 * r, 2 * r);
  }
  const ring = (r, z, cut = 9) =>
    [
      [-r + cut, -r],
      [r - cut, -r],
      [r, -r + cut],
      [r, r - cut],
      [r - cut, r],
      [-r + cut, r],
      [-r, r - cut],
      [-r, -r + cut],
    ].map(([x, y]) => point(x, y, z));
  function block(x, y, z, r) {
    const p = (u, v, w) => point(x + u * r, y + v * r, z + w * r);
    path(
      [p(-1, -1, 1), p(1, -1, 1), p(1, 1, 1), p(-1, 1, 1)],
      "#8dffd6",
      "#dafff1",
      0.7,
    );
    path(
      [p(1, -1, 1), p(1, 1, 1), p(1, 1, -1), p(1, -1, -1)],
      "#168565",
      "#6af1bc",
      0.6,
    );
    path(
      [p(-1, 1, 1), p(1, 1, 1), p(1, 1, -1), p(-1, 1, -1)],
      "#3cc596",
      "#6af1bc",
      0.6,
    );
  }
  function layer(z, r, idx) {
    const upper = ring(r, z),
      lower = ring(r, z - 38);
    const face = grad(-205, 0, 205, 0, [
      "#3ed8b8",
      "#0d5348",
      "#083630",
      "#127667",
      "#085044",
      "#042d2b",
      "#25977f",
    ]);
    path(
      [...upper.slice(2, 7), ...lower.slice(2, 7).reverse()],
      face,
      "#58dfb6",
      1,
    );
    for (let j = 1; j < 9; j++) {
      path(ring(r, z - j * 4).slice(2, 7), null, "#8dfadc41", 0.65, false);
    }
    for (let j = -r + 10; j < r - 9; j += 4) {
      for (const side of [0, 1]) {
        const p = (h) => point(side ? r : j, side ? j : r, z - h);
        line(p(2), p(36), j % 12 === 0 ? "#9afbe757" : "#01161865", 1);
        if ((j + r) % 28 === 10) line(p(7), p(19), "#97ffdf99", 1.6);
      }
    }
    const shine = grad(-210, 0, 210, 0, [
      "#5afaee30",
      "#80ffcd",
      "#c3ffdf",
      "#79fdd1",
      "#68c8cd50",
    ]);
    ctx.shadowBlur = 13;
    ctx.shadowColor = "#30ffc9";
    path(ring(r, z - 32).slice(2, 7), null, shine, 2, false);
    path(lower.slice(2, 7), null, "#45ffc5", 1, false);
    ctx.shadowBlur = 0;
    path(
      upper,
      grad(
        -170,
        -z - 80,
        140,
        80 - z,
        idx === 2
          ? ["#76fac8", "#229a81", "#104b44", "#07352f", "#228972"]
          : ["#0e584b", "#1a8976", "#91ffdb", "#1c826d", "#0a4037"],
      ),
      "#baffec",
      1.35,
    );
    for (let j = 1; j < 6; j++)
      path(ring(r - j * 2, z), null, j === 4 ? "#abffe7" : "#61dbae99", 0.7);
    // Lithography, registration marks and chip contacts.
    ctx.save();
    ctx.beginPath();
    upper.forEach((p) => ctx.lineTo(...p));
    ctx.clip();
    for (let j = -120; j <= 120; j += 10) {
      line(point(j, -120, z), point(j, 120, z), "#9affdc22", 0.7);
      line(point(-120, j, z), point(120, j, z), "#9affdc22", 0.7);
      for (let k = -100; k <= 100; k += 10) {
        const [x, y] = point(j, k, z);
        ctx.fillStyle = "#b2ffed75";
        ctx.fillRect(x, y, 1.2, 1.2);
      }
    }
    for (let side = 0; side < 4; side++)
      for (let i = -72; i <= 72; i += 6) {
        const p = (x, y) =>
          point(
            ...[
              [x, y],
              [y, -x],
              [-x, -y],
              [-y, x],
            ][side],
            z,
          );
        line(p(i, r - 13), p(i, r - 21), "#c0ffed99", 2);
        const shift = i % 4 === 0 ? 4 : -4;
        path(
          [p(i, r - 21), p(i, r - 26), p(i + shift, r - 30), p(i + shift, 61)],
          null,
          "#afffe784",
          0.8,
          false,
        );
      }
    ctx.restore();
    path(
      ring(65, z),
      grad(-95, -z, 85, -z, ["#137f69", "#083831", "#0f6051"]),
      "#a7ffdc",
      1,
    );
    path(ring(59, z), null, "#53c39f", 0.8);
    if (idx === 2) {
      ctx.save();
      ctx.translate(0, -z);
      ctx.scale(1.64, 1.07);
      ctx.translate(-22, -22);
      ctx.shadowBlur = 12;
      ctx.shadowColor = "#4fffc0";
      ctx.fillStyle = "#caffeb";
      ctx.fill(
        new Path2D(
          "M22 1 41 12v20l-6 3.5-6.4-5.9L33 27V16L22 10 11 16v12l11 6 3-1.8 6.4 5.9L22 43 3 32V12z M17 20 6 0 M17 20l6-3.5 19 20-6 3.5z",
        ),
      );
      ctx.restore();
    }
    glow(-3, upper[3][1], 52, "#63ffce55");
    glow(upper[2][0], upper[2][1], 35, "#a8ffd87a");
  }
  function draw() {
    const w = canvas.clientWidth,
      h = canvas.clientHeight;
    if (!w || !h) return;
    const d = Math.min(devicePixelRatio, 2);
    if (
      canvas.width !== Math.round(w * d) ||
      canvas.height !== Math.round(h * d)
    ) {
      canvas.width = Math.round(w * d);
      canvas.height = Math.round(h * d);
    }
    const scale = Math.min(w / 735, h / 555) * d;
    ctx.setTransform(
      scale,
      0,
      0,
      scale,
      canvas.width * 0.51,
      canvas.height * 0.5,
    );
    ctx.clearRect(-900, -700, 1800, 1400);
    ctx.lineJoin = "round";
    glow(0, 5, 310, "#0744398a");
    for (let j = -560; j <= 560; j += 38) {
      for (const sign of [-1, 1])
        line([-480, j + sign * 232], [480, j - sign * 232], "#7efbdd14", 0.7);
    }
    for (let j = 0; j < 36; j++) {
      const x = Math.sin(j * 31.2) * 335,
        y = Math.cos(j * 24.16) * 210;
      line([x - 3, y], [x + 3, y], "#74bfaa80");
      line([x, y - 3], [x, y + 3], "#74bfaa80");
    }
    for (let j = 0; j < 16; j++) {
      const dir = j % 2 === 0 ? 1 : -1,
        y = (j % 8) * 39 - 137,
        x = dir * (180 + (j % 5) * 28);
      path(
        [
          [0, 0],
          [x, y],
          [x + dir * 65, y],
          [x + dir * 123, y + 28],
        ],
        null,
        "#38d2a259",
        0.85,
        false,
      );
      const k = (t * 0.19 + j * 0.73) % 1;
      ctx.fillStyle = "#8dffdc";
      ctx.fillRect(x + k * dir * 65, y - 1, 2, 2);
      ctx.strokeStyle = "#69d6b9";
      ctx.strokeRect(x - 2, y - 2, 4, 4);
    }
    ctx.save();
    ctx.setLineDash([3, 6]);
    path(ring(156, -78), null, "#a2ffe06e", 1);
    for (const [x, y] of ring(132, 0, 1).filter((_, i) => i % 2 === 0))
      line([x, y + 134], [x, y - 143], "#94ffdeb0", 1);
    ctx.restore();
    for (let j = 0; j < 3; j++) {
      const z = (j - 1) * 87 + 18 + Math.sin(t * 1.35 + j * 0.7) * 6;
      layer(z, 116, j);
    }
    for (let j = 0; j < 145; j++) {
      const x = Math.sin(j * 235.78) * 280,
        y = ((((j * 73.3 + 400 - t * (6 + (j % 10))) % 400) + 400) % 400) - 200;
      if (Math.abs(x) < 165 && Math.abs(y) < 162) continue;
      const size = 1 + (j % 3);
      ctx.fillStyle =
        "rgba(115,255,202," + (0.48 + 0.4 * Math.sin(t + j)) + ")";
      ctx.fillRect(x, y, size, size);
    }
    for (const [x, y, z, r] of [
      [-180, 85, 5, 5],
      [94, -186, -3, 7],
      [-190, -1, 89, 7],
      [215, -53, -54, 4],
      [16, 179, -65, 5],
    ]) {
      block(x, y, z + 8 * Math.sin(t + x), r);
    }
  }
  function animate(now) {
    if (now - last > 32) {
      t += Math.min(now - last, 80) / 1000;
      last = now;
      draw();
    }
    if (moving && visible) frame = requestAnimationFrame(animate);
  }
  function sync() {
    cancelAnimationFrame(frame);
    draw();
    toggle.replaceChildren(icon(moving ? "Pause" : "Play", 14));
    toggle.title = moving ? "Pause animation" : "Play animation";
    toggle.setAttribute("aria-label", toggle.title);
    if (moving && visible) frame = requestAnimationFrame(animate);
  }
  toggle.onclick = () => {
    moving = !moving;
    sync();
  };
  mq.onchange = () => {
    moving = !mq.matches;
    sync();
  };
  new ResizeObserver(draw).observe(canvas);
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    sync();
  }).observe(canvas);
  sync();
}
