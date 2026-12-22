// The frames file on the page (crates/gp-runtime/src/frames.rs): a header,
// then a frame a line. `gp-frames 1` holds controller 1's bits in hex, then
// controller 2's when it holds any, then `r` on a reset. `gp-frames 2` adds
// the axes (`a:52,0,0,0,0,0`) and the pointer (`p:120,88`, `!` after it
// while pressed), and is written only when a frame has one of them.
//
// A frame here is `[buttons, reset, analog]`: the buttons with controller
// 2's in the high byte, and `analog` null or `{axes, pointer}`, `axes` six
// whole numbers or null and `pointer` `[x, y, down]` or null.

const WHOLE = /^-?\d+$/;

export function parseFrames(s) {
  const lines = s.trim().split("\n");
  const head = lines.shift();
  if (head !== "gp-frames 1" && head !== "gp-frames 2") throw new Error("not a frames file");
  return lines.map((l) => {
    const [b, ...rest] = l.split(/\s+/);
    let bits = parseInt(b, 16);
    let axes = null;
    let pointer = null;
    for (const w of rest) {
      if (!w || w === "r") continue;
      if (/^[ap]:/.test(w)) {
        if (head === "gp-frames 1") throw new Error("a frame with an axis or a pointer needs gp-frames 2");
        const down = w.endsWith("!");
        const n = w.slice(2, down ? -1 : undefined).split(",");
        if (!n.every((v) => WHOLE.test(v)) || n.length !== (w[0] === "a" ? 6 : 2)) throw new Error(`not an axis or a pointer: ${w}`);
        if (w[0] === "a") axes = n.map(Number);
        else pointer = [...n.map(Number), down];
      } else bits |= (parseInt(w, 16) & 0xff) << 8;
    }
    return [bits, rest.includes("r"), axes || pointer ? { axes, pointer } : null];
  });
}

/** Frames as parseFrames reads them, back to a frames file's text. */
export function framesText(steps) {
  const hex = (b) => b.toString(16).padStart(2, "0");
  const line = ([b, r, n]) =>
    [
      hex(b & 0xff),
      ...(b >> 8 ? [hex(b >> 8)] : []),
      ...(n?.axes ? [`a:${n.axes.join(",")}`] : []),
      ...(n?.pointer ? [`p:${n.pointer[0]},${n.pointer[1]}${n.pointer[2] ? "!" : ""}`] : []),
      ...(r ? ["r"] : []),
    ].join(" ") + "\n";
  return `gp-frames ${steps.some(([, , n]) => n) ? 2 : 1}\n` + steps.map(line).join("");
}
