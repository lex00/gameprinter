// A pose as the game draws it (GitHub issue 91). The editor showed a
// figure's pose as one whole picture, but the game draws the figure from
// its parts (sheets.json's cells: parts [{at, picture, flip?}]), and a part
// can be another part's picture flipped. gp theme fit keeps the part drawn
// as it is and mirrors it into the flipped part's place, so the pose's own
// pixels there are never shown. Four poses approved from the whole picture
// had a body "shifted around the shoulder" in the game: their flipped
// quarter differed from the mirror of its twin in a quarter of its pixels.
// compose() cuts a picture into its parts and draws each as the game will.

/**
 * For each part, the part its pixels come from (`from`, an index) and
 * whether they are drawn mirrored left to right. Parts with one picture
 * share the first's pixels, a part drawn as it is before one drawn flipped,
 * as the fit cuts them; a part is mirrored when its flip isn't its
 * source's.
 */
export function sources(parts) {
  const order = parts.map((_, i) => i).sort((a, b) => (!!parts[a].flip - !!parts[b].flip) || a - b);
  const first = new Map();
  for (const i of order) if (!first.has(parts[i].picture)) first.set(parts[i].picture, i);
  return parts.map((p) => {
    const from = first.get(p.picture);
    return { from, mirrored: !!parts[from].flip !== !!p.flip };
  });
}

/** Whether two pixels differ: one clear and one not, or a channel `tol` apart. */
function differs(a, i, b, j, tol) {
  const ca = a[i + 3] < 128, cb = b[j + 3] < 128;
  if (ca || cb) return ca !== cb;
  return Math.abs(a[i] - b[j]) > tol || Math.abs(a[i + 1] - b[j + 1]) > tol || Math.abs(a[i + 2] - b[j + 2]) > tol;
}

/**
 * The picture `px` (RGBA bytes, `width` by `height`) as the game draws it
 * from `parts`: each part a box `side` game pixels square at `at`, `k`
 * picture pixels to a game pixel. A part whose pixels come from another
 * part is drawn from that part's box, mirrored where the board flips it.
 * Returns the new pixels and, for each such part, the share of its box
 * where the picture's own pixels differ from what the game draws (`share`,
 * 0 to 1) and whether that is over `least` (`mismatch`).
 */
export function compose(px, width, height, parts, side, k = 1, { tol = 24, least = 0.02 } = {}) {
  const out = new Uint8ClampedArray(px);
  const s = side * k;
  const from = sources(parts);
  const derived = [];
  parts.forEach((p, i) => {
    const src = from[i];
    if (src.from === i) return;
    const [x0, y0] = [p.at[0] * k, p.at[1] * k];
    const [sx0, sy0] = [parts[src.from].at[0] * k, parts[src.from].at[1] * k];
    let differ = 0, all = 0;
    for (let y = 0; y < s; y++) {
      for (let x = 0; x < s; x++) {
        const [tx, ty] = [x0 + x, y0 + y];
        if (tx < 0 || ty < 0 || tx >= width || ty >= height) continue;
        const [sx, sy] = [sx0 + (src.mirrored ? s - 1 - x : x), sy0 + y];
        const t = (ty * width + tx) * 4;
        const inside = sx >= 0 && sy >= 0 && sx < width && sy < height;
        const f = (sy * width + sx) * 4;
        const want = inside ? [px[f], px[f + 1], px[f + 2], px[f + 3]] : [0, 0, 0, 0];
        all++;
        if (differs(px, t, want, 0, tol)) differ++;
        out.set(want, t);
      }
    }
    const share = all ? differ / all : 0;
    derived.push({ part: i, from: src.from, picture: p.picture, mirrored: src.mirrored, share, mismatch: share > least });
  });
  return { pixels: out, derived };
}

/**
 * What the editor says under the picture: nothing for a figure of one
 * part, how it is cut for one with no shared part, and for each part drawn
 * from another, that the picture's own pixels there aren't shown, with how
 * far they are from what is.
 */
export function words(parts, derived) {
  if (!parts || parts.length < 2) return "";
  if (!derived.length) return `AS THE GAME DRAWS IT: cut into its ${parts.length} parts, each its own pixels.`;
  const at = (i) => `the part at ${parts[i].at[0]},${parts[i].at[1]}`;
  const each = derived.map((d) => {
    const how = d.mirrored ? "mirrored" : "again";
    const pct = Math.round(d.share * 100);
    return d.mismatch
      ? `${at(d.part)} is ${at(d.from)} ${how}, and THE PICTURE DOES NOT MATCH THERE: ${pct < 1 ? "under 1" : pct}% of its own pixels differ and none of them is shown`
      : `${at(d.part)} is ${at(d.from)} ${how} (the picture matches there)`;
  });
  return `AS THE GAME DRAWS IT: ${each.join("; ")}.`;
}
