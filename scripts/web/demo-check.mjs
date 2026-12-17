// The demo recorder's last step (scripts/web/demo-record.mjs): the file is
// written again with its length in it, and checked for whether it is whole.
// GitHub issue 255: a recording's pieces are written as they come, so the
// file had no duration (ffprobe said N/A, ffmpeg -sseof read from the
// start), and a recording with frames missing, a late first picture or a
// silent stretch was written and reported like a good one. Checked without
// ffmpeg by scripts/web/demo-check.test.mjs.
import { execFileSync, spawnSync } from "node:child_process";
import { renameSync } from "node:fs";

/** A stretch of silence this long, in seconds, is a missing tune. */
export const SILENT_S = 5;
/** Below this, in dB, the sound is silence. */
export const SILENT_DB = -60;
/** The first picture may come this late, in seconds, and the frames be this
 * share short, before the recording is called not whole. */
export const LATE_S = 0.1;
export const SHORT = 0.01;

/** The silences ffmpeg's silencedetect names in its log: [start, end] in
 * seconds, an end of null for one still silent at the end. */
export function silences(log) {
  const out = [];
  for (const line of String(log).split("\n")) {
    const s = line.match(/silence_start:\s*(-?[\d.]+)/);
    if (s) out.push([Math.max(0, Number(s[1])), null]);
    const e = line.match(/silence_end:\s*([\d.]+)/);
    if (e && out.length && out[out.length - 1][1] === null) out[out.length - 1][1] = Number(e[1]);
  }
  return out;
}

/** Whether a recording is whole, from what was asked and what the file
 * holds: `{ whole, says }`, `says` one line for each fault, or one line
 * that it is whole. `got`: `{ frames, first, length, sound, silent }`, the
 * video frames in the file, the first one's time, the file's length in
 * seconds, whether it has a sound track, and its silences. */
export function verdict(asked, got) {
  const says = [];
  if (got.frames < asked.frames * (1 - SHORT)) says.push(`${asked.frames - got.frames} of ${asked.frames} frames are missing (${got.frames} in the file)`);
  if (got.first > LATE_S) says.push(`the picture starts ${got.first.toFixed(2)} s after the sound`);
  if (!got.sound) says.push("it has no sound track");
  for (const [a, b] of got.sound ? got.silent : []) {
    const end = b ?? got.length;
    if (end - a >= SILENT_S) says.push(`silent from ${a.toFixed(1)} to ${end.toFixed(1)} s`);
  }
  return says.length ? { whole: false, says } : { whole: true, says: [`whole: ${got.frames} frames, picture from ${got.first.toFixed(2)} s, sound throughout`] };
}

const run = (cmd, args) => execFileSync(cmd, args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 1 << 26 });

/** The file written again with its length (a copy of its streams, nothing
 * encoded again), then checked against `ms` of recording at `fps` frames a
 * second. Returns the verdict; null when there is no ffmpeg to ask. */
export function finish(out, ms, fps) {
  try {
    run("ffmpeg", ["-version"]);
  } catch {
    return null;
  }
  const tmp = `${out}.whole.webm`;
  run("ffmpeg", ["-v", "error", "-y", "-i", out, "-c", "copy", tmp]);
  renameSync(tmp, out);
  const probe = (args) => run("ffprobe", ["-v", "error", ...args, "-of", "csv=p=0", out]).trim();
  const frames = Number(probe(["-select_streams", "v:0", "-count_packets", "-show_entries", "stream=nb_read_packets"])) || 0;
  const first = Number(probe(["-select_streams", "v:0", "-read_intervals", "%+#1", "-show_entries", "packet=pts_time"]).split("\n")[0]) || 0;
  const length = Number(probe(["-show_entries", "format=duration"])) || ms / 1000;
  const sound = probe(["-select_streams", "a", "-show_entries", "stream=index"]) !== "";
  // silencedetect writes what it finds to ffmpeg's log, on stderr.
  const log = sound
    ? spawnSync("ffmpeg", ["-v", "info", "-i", out, "-af", `silencedetect=n=${SILENT_DB}dB:d=${SILENT_S}`, "-vn", "-f", "null", "-"], { encoding: "utf8", maxBuffer: 1 << 26 }).stderr ?? ""
    : "";
  return verdict({ frames: Math.round((ms / 1000) * fps) }, { frames, first, length, sound, silent: silences(log) });
}
