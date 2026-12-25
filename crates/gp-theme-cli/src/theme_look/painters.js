// `gp theme look painters`: the page's half. The page's painter
// (scripts/web/page/art-depth.js, with resample.js for a look drawn smaller
// than it was made) paints the frames gp hands it, on a canvas as the page
// has one. Both files are read before this one, their `export` words taken
// out. The order things are painted in is preview.js's `drawArt`.
const gpPainters = (() => {
  const bytes = (b64) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
  const pics = { art: [], own: [], stage: [] };
  const letters = new Map();
  const tints = new Map();
  const copies = new Map();

  const canvas = (w, h) => new OffscreenCanvas(w, h).getContext("2d");

  // A picture made smaller whole, as the page's `small` makes it.
  const small = (img, tw, th) => {
    if (tw < 1 || th < 1 || tw > img.width || th > img.height || (tw === img.width && th === img.height)) return img;
    if (!copies.has(img)) copies.set(img, new Map());
    const by = copies.get(img);
    const key = `${tw}x${th}`;
    if (!by.has(key)) {
      const from = canvas(img.width, img.height);
      from.drawImage(img, 0, 0);
      const out = lanczos(from.getImageData(0, 0, img.width, img.height), tw, th);
      const to = canvas(tw, th);
      to.putImageData(new ImageData(out.data, tw, th), 0, 0);
      by.set(key, to.canvas);
    }
    return by.get(key);
  };

  const tint = (n, [r, g, b]) => {
    const key = `${n}:${r},${g},${b}`;
    const m = pics.own[n];
    if (m && !tints.has(key)) {
      const x = canvas(m.width, m.height);
      x.fillStyle = `rgb(${r},${g},${b})`;
      x.fillRect(0, 0, m.width, m.height);
      x.globalCompositeOperation = "destination-in";
      x.drawImage(m, 0, 0);
      tints.set(key, x.canvas);
    }
    return tints.get(key);
  };

  const letter = ([, font, ch, size, color]) => {
    const { w, h, rgba } = letterPixels(letters.get(`${font}:${ch}:${size}`), color);
    const c = canvas(w, h);
    c.putImageData(new ImageData(rgba, w, h), 0, 0);
    return c.canvas;
  };

  return {
    async picture(kind, n, b64) {
      pics[kind][n] = await createImageBitmap(new Blob([bytes(b64)], { type: "image/png" }));
    },
    // A stage the look built, once its pieces are here.
    stage(n, st) {
      pics.stage[n] = paintStage(st, pics.art);
    },
    letter(font, ch, size, b64) {
      letters.set(`${font}:${ch}:${size}`, bytes(b64));
    },
    // A frame's draws painted at `k` canvas pixels to a game pixel, as a PNG.
    async paint({ size, scale, k, clear, backdrop, draws }) {
      const less = k < scale;
      const u = k / 16;
      const ctx = canvas(size[0] * k, size[1] * k);
      ctx.fillStyle = `rgb(${clear.join(",")})`;
      ctx.fillRect(0, 0, size[0] * k, size[1] * k);
      for (const d of draws) {
        const [src, x, y, w, h, , , alpha, , clip] = d;
        ctx.globalAlpha = alpha / 255;
        const box = (i) => (less ? small(i, Math.round(w * u), Math.round(h * u)) : i);
        if (src[0] === "fill") paintFill(ctx, d, k);
        else if (src[0] === "backdrop") {
          ctx.fillStyle = gradient(ctx, backdrop.slice(0, 2), backdrop[2] * u, backdrop[3] * u);
          ctx.fillRect(x * u, y * u, w * u, h * u);
        } else if (src[0] === "letter") paintLetter(ctx, letter(src), d, k);
        else if (src[0] === "part") {
          const img = pics.art[src[1]];
          if (img) paintPart(ctx, less ? small(img, ...src[3].map((v) => Math.round((v * k) / 1024))) : img, d, k);
        } else if (src[0] === "stage") {
          const room = pics.stage[src[1]];
          if (!room) continue;
          ctx.imageSmoothingEnabled = true;
          ctx.save();
          if (clip) {
            ctx.beginPath();
            ctx.rect(clip[0] * u, clip[1] * u, clip[2] * u, clip[3] * u);
            ctx.clip();
          }
          ctx.drawImage(box(room), x * u, y * u, w * u, h * u);
          ctx.restore();
        } else {
          const img = src[0] === "tint" ? tint(src[1], src[2]) : pics[src[0]][src[1]];
          if (!img) continue;
          ctx.imageSmoothingEnabled = src[0] === "art";
          paintPicture(ctx, img, d, k, src[0] === "art" ? box : (i) => i);
        }
      }
      const png = new Uint8Array(await (await ctx.canvas.convertToBlob({ type: "image/png" })).arrayBuffer());
      let s = "";
      for (let i = 0; i < png.length; i += 0x8000) s += String.fromCharCode(...png.subarray(i, i + 0x8000));
      return btoa(s);
    },
  };
})();
