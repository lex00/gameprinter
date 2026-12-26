// `gp theme look painters`: the page's half. The page's painter
// (scripts/web/page/art-depth.js, with resample.js for a look drawn smaller
// than it was made) paints the frames gp hands it, on a canvas as the page
// has one. Both files are read before this one, their `export` words taken
// out. The order things are painted in is the page's own: art-depth.js's
// `paintFrame`, which preview.js's `drawArt` paints by too.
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
      // A PNG, or a theme's WebP (UklGR is "RIFF" in base64).
      const type = b64.startsWith("UklGR") ? "image/webp" : "image/png";
      pics[kind][n] = await createImageBitmap(new Blob([bytes(b64)], { type }));
    },
    // A stage the look built, once its pieces are here.
    stage(n, st) {
      pics.stage[n] = paintStage(st, pics.art);
    },
    letter(font, ch, size, b64) {
      letters.set(`${font}:${ch}:${size}`, bytes(b64));
    },
    // A frame's draws painted at `k` canvas pixels to a game pixel, as a PNG.
    async paint(frame) {
      const ctx = canvas(frame.size[0] * frame.k, frame.size[1] * frame.k);
      paintFrame(ctx, frame, frame.k, {
        art: (n) => pics.art[n],
        own: (n) => pics.own[n],
        tint,
        letter,
        stage: (n) => pics.stage[n],
        small,
      });
      const png = new Uint8Array(await (await ctx.canvas.convertToBlob({ type: "image/png" })).arrayBuffer());
      let s = "";
      for (let i = 0; i < png.length; i += 0x8000) s += String.fromCharCode(...png.subarray(i, i + 0x8000));
      return btoa(s);
    },
  };
})();
