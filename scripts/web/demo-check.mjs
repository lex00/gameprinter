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
/** A picture held this long, in seconds, between two of the file's frames
 * is a stall: the page stood still while the sound went on. */
export const STALL_S = 0.25;
/** The page is ready to record once it has drawn this long, in ms, with no
 * gap between two drawn frames over SMOOTH_GAP_MS: a page held by the
 * model's start stands still 500 ms and more, while a busy machine's page
 * draws every 60 to 120 ms and is no steadier for being waited for. */
export const SMOOTH_MS = 1000;
export const SMOOTH_GAP_MS = 150;

/** The stretches the picture stands still: [from, to] in seconds, from the
 * times of the file's video frames, each gap of STALL_S or more. */
export function stalls(times) {
  const out = [];
  for (let i = 1; i < times.length; i++) if (times[i] - times[i - 1] >= STALL_S) out.push([times[i - 1], times[i]]);
  return out;
}

/** Whether a page that drew frames at `times` (ms, the page's clock, in
 * order) is drawing smoothly now: SMOOTH_MS of them up to the last, none
 * more than SMOOTH_GAP_MS after the one before. The screen page's model
 * starts again at a clip's first frame (its board's sound booted, 240
 * frames and more of the model run at once), which holds the page for
 * half a second or more: a recording started in that hold lost the clip's
 * first frames (GitHub issue 255, item 1). */
export function settled(times) {
  if (times.length < 2) return false;
  const end = times[times.length - 1];
  if (end - times[0] < SMOOTH_MS) return false;
  for (let i = times.length - 1; i > 0 && times[i] > end - SMOOTH_MS; i--) if (times[i] - times[i - 1] > SMOOTH_GAP_MS) return false;
  return true;
}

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

/** Whether a recording is whole, from what was asked (`{ frames, seconds }`)
 * and what the file holds: `{ whole, says }`, `says` one line for each
 * fault, or one line that it is whole. `got`: `{ frames, first, length, sound, soundFirst,
 * silent, stalls }`, the video frames in the file, the first one's time,
 * the file's length in seconds, whether it has a sound track, the time of
 * its first sound (a browser's sound track has nothing before the page
 * first plays a sound, which silencedetect can't see), its silences, and
 * the stretches its picture stands still (stalls()). */
export function verdict(asked, got) {
  const says = [];
  if (got.frames < asked.frames * (1 - SHORT)) says.push(`${asked.frames - got.frames} of ${asked.frames} frames are missing (${got.frames} in the file)`);
  if (asked.seconds && got.length < asked.seconds - STALL_S) says.push(`it ends at ${got.length.toFixed(2)} s of the ${asked.seconds.toFixed(2)} s asked`);
  const heard = got.sound ? got.soundFirst ?? 0 : 0;
  if (got.first - heard > LATE_S) says.push(`the picture starts ${(got.first - heard).toFixed(2)} s after the sound`);
  if (heard - got.first > LATE_S) says.push(`the sound starts ${(heard - got.first).toFixed(2)} s after the picture`);
  for (const [a, b] of got.stalls ?? []) says.push(`the picture stands still from ${a.toFixed(2)} to ${b.toFixed(2)} s`);
  if (!got.sound) says.push("it has no sound track");
  // The stretch before the first sound joins a silence that starts there.
  const silent = got.sound ? got.silent.map((x) => [...x]) : [];
  if (got.sound && heard > 0) {
    if (silent.length && silent[0][0] <= heard + 0.1) silent[0][0] = 0;
    else silent.unshift([0, heard]);
  }
  for (const [a, b] of silent) {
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
  // Each video frame's time, in the order they are shown.
  const times = probe(["-select_streams", "v:0", "-show_entries", "packet=pts_time"])
    .split("\n")
    .filter((l) => /\d/.test(l))
    .map((l) => Number(l.replace(/,$/, "")))
    .filter((t) => Number.isFinite(t))
    .sort((a, b) => a - b);
  const frames = times.length;
  const first = times[0] ?? 0;
  const length = Number(probe(["-show_entries", "format=duration"])) || ms / 1000;
  const sound = probe(["-select_streams", "a", "-show_entries", "stream=index"]) !== "";
  const soundFirst = sound ? Number(probe(["-select_streams", "a:0", "-read_intervals", "%+#1", "-show_entries", "packet=pts_time"]).split("\n")[0].replace(/,$/, "")) || 0 : 0;
  // silencedetect writes what it finds to ffmpeg's log, on stderr.
  const log = sound
    ? spawnSync("ffmpeg", ["-v", "info", "-i", out, "-af", `silencedetect=n=${SILENT_DB}dB:d=${SILENT_S}`, "-vn", "-f", "null", "-"], { encoding: "utf8", maxBuffer: 1 << 26 }).stderr ?? ""
    : "";
  return verdict({ frames: Math.round((ms / 1000) * fps), seconds: ms / 1000 }, { frames, first, length, sound, soundFirst, silent: silences(log), stalls: stalls(times) });
}
