//! Running an element record's `script` step (docs/formats/element.md,
//! "A script step"; GitHub issue 101, the owner 2026-12-02: if items are
//! to be reproducible, gp runs the script that made them).
//!
//! The script is a file kept under the theme's source folder, named in the
//! step's `run` words. gp makes a fresh folder and runs it there:
//!
//! | In the folder | What |
//! |---|---|
//! | `in/` | A copy of each declared input, by its name. `GP_ELEMENT_IN` names it |
//! | `out/` | Empty; the script's working folder, where it writes its outputs. `GP_ELEMENT_OUT` names it |
//! | `script/` | A copy of the folder the script is kept in, read-only; the script is run from this copy |
//!
//! The environment is PATH as gp has it, HOME set to the folder, the
//! step's own `env`, and the two names above; nothing else of gp's
//! environment is passed. There is no stdin. It is stopped at its time
//! limit. A non-zero exit, a missing output or the time limit is an error
//! with the end of its stderr.
//!
//! This is isolation by folder and environment, to keep a script from
//! reading by accident what its record does not declare. It is not a
//! security sandbox: the script runs as the person, and can read or write
//! anything they can by an absolute path, and use the network. Its pixels
//! depend on the interpreter and the libraries installed, which no record
//! holds; `gp theme element check` running it again is what says they
//! have drifted.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use gp_mcp::element::{SCRIPT_TIMEOUT_S, ScriptOutput, sha_of};
use gp_theme::pix::Rgba;

/// The most a script's own folder may hold to be copied: files, and
/// bytes.
const FOLDER_FILES: usize = 2000;
const FOLDER_BYTES: u64 = 64 << 20;
/// How much of a script's stderr an error carries: its last lines.
const STDERR_LINES: usize = 20;

/// Which word of `run` is the script: the first that is a file under the
/// source folder, by its path from there. Gives its place in `run` and
/// that path.
pub(crate) fn script_word(src: &Path, run: &[String]) -> Result<(usize, PathBuf), String> {
    let found = run.iter().enumerate().find(|(_, w)| {
        !w.is_empty()
            && !w.starts_with('/')
            && !w.starts_with('-')
            && !w.split(['/', '\\']).any(|p| p == "..")
            && src.join(w).is_file()
    });
    match found {
        Some((i, w)) => Ok((i, PathBuf::from(w))),
        None => Err(format!(
            "none of its `run` words ({}) is a file under {}: the script is kept in the theme's source folder and named by its path from there",
            run.join(" "),
            src.display()
        )),
    }
}

/// The script's path from the source folder and its sha256 now.
pub(crate) fn script_now(src: &Path, run: &[String]) -> Result<(String, String), String> {
    let (_, rel) = script_word(src, run)?;
    let p = src.join(&rel);
    let bytes = fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok((rel.to_string_lossy().replace('\\', "/"), sha_of(&bytes)))
}

/// A path's write permission taken away or given back.
fn set_writable(p: &Path, writable: bool) {
    let Ok(meta) = fs::symlink_metadata(p) else {
        return;
    };
    if meta.file_type().is_symlink() {
        return;
    }
    let mut perm = meta.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = perm.mode();
        perm.set_mode(if writable {
            mode | 0o200
        } else {
            mode & !0o222
        });
    }
    #[cfg(not(unix))]
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(!writable);
    let _ = fs::set_permissions(p, perm);
}

/// Every folder and file under `dir`, the deepest first.
fn all_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(p.clone());
            }
            out.push(p);
        }
        out.push(d);
    }
    out.reverse();
    out
}

/// `from` copied to `to`, folders and files; a link is left out. Refused
/// past [`FOLDER_FILES`] or [`FOLDER_BYTES`].
fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    let (mut files, mut bytes) = (0usize, 0u64);
    let mut stack = vec![(from.to_owned(), to.to_owned())];
    while let Some((a, b)) = stack.pop() {
        fs::create_dir_all(&b).map_err(|e| format!("{}: {e}", b.display()))?;
        let rd = fs::read_dir(&a).map_err(|e| format!("{}: {e}", a.display()))?;
        for e in rd.flatten() {
            let t = e.file_type().map_err(|e| e.to_string())?;
            let (p, q) = (e.path(), b.join(e.file_name()));
            if t.is_dir() {
                stack.push((p, q));
            } else if t.is_file() {
                files += 1;
                bytes += fs::copy(&p, &q).map_err(|e| format!("{}: {e}", p.display()))?;
                if files > FOLDER_FILES || bytes > FOLDER_BYTES {
                    return Err(format!(
                        "the script's folder {} holds more than {FOLDER_FILES} files or {} MB, and gp copies all of it for the script: keep the script in a folder of its own",
                        from.display(),
                        FOLDER_BYTES >> 20
                    ));
                }
            }
        }
    }
    Ok(())
}

/// The folder a script runs in. Its read-only copy is made writable again
/// when this goes, so the folder can be removed.
struct Folder(tempfile::TempDir);

impl Drop for Folder {
    fn drop(&mut self) {
        for p in all_under(self.0.path()) {
            set_writable(&p, true);
        }
    }
}

/// The last lines of a script's stderr, for an error.
fn tail(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return "it wrote nothing to stderr".to_owned();
    }
    let from = lines.len().saturating_sub(STDERR_LINES);
    format!(
        "its stderr ends:\n{}",
        lines[from..]
            .iter()
            .map(|l| format!("    {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

/// One script step's own words.
pub(crate) struct Script<'a> {
    pub run: &'a [String],
    pub timeout_s: Option<u32>,
    pub env: &'a BTreeMap<String, String>,
    pub outputs: &'a [ScriptOutput],
}

/// Runs a script step in a folder of its own and reads the pictures it
/// wrote, by their names in the outputs' order. `inputs` are the declared
/// inputs, each a file name and its bytes. `limit` stands in for the
/// step's time limit when given (the tests' own, in parts of a second).
pub(crate) fn run_script(
    src: &Path,
    s: &Script,
    inputs: &[(String, Vec<u8>)],
    limit: Option<Duration>,
) -> Result<Vec<(String, Rgba)>, String> {
    let (at, rel) = script_word(src, s.run)?;
    let own = match rel.parent() {
        Some(p) if !p.as_os_str().is_empty() => src.join(p),
        _ => {
            return Err(format!(
                "the script {} is kept in the source folder itself, and gp copies the script's folder for it: keep it in a folder of its own (scripts/{})",
                rel.display(),
                rel.display()
            ));
        }
    };
    let made = tempfile::Builder::new()
        .prefix("gp-element-")
        .tempdir()
        .map_err(|e| format!("making a folder for the script: {e}"))?;
    let folder = Folder(made);
    // The folder's own path, whole: a script may print or compare it.
    let top = fs::canonicalize(folder.0.path()).map_err(|e| e.to_string())?;
    let (in_dir, out_dir, copy) = (top.join("in"), top.join("out"), top.join("script"));
    for d in [&in_dir, &out_dir] {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    for (name, bytes) in inputs {
        let f = in_dir.join(name);
        fs::write(&f, bytes).map_err(|e| format!("{}: {e}", f.display()))?;
    }
    copy_folder(&own, &copy)?;
    for p in all_under(&copy) {
        set_writable(&p, false);
    }
    let Some(file) = rel.file_name() else {
        return Err(format!("{} names no file", rel.display()));
    };
    let mut words: Vec<std::ffi::OsString> = s.run.iter().map(Into::into).collect();
    words[at] = copy.join(file).into_os_string();

    let stderr_file = tempfile::tempfile().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(&words[0]);
    cmd.args(&words[1..])
        .current_dir(&out_dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", &top)
        .envs(s.env)
        .env("GP_ELEMENT_IN", &in_dir)
        .env("GP_ELEMENT_OUT", &out_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr_file.try_clone().map_err(|e| e.to_string())?);
    let mut child = cmd.spawn().map_err(|e| {
        format!(
            "can't start {}: {e} (its first word is looked up on PATH)",
            s.run.join(" ")
        )
    })?;
    let limit = limit
        .unwrap_or_else(|| Duration::from_secs(u64::from(s.timeout_s.unwrap_or(SCRIPT_TIMEOUT_S))));
    let began = Instant::now();
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(st) => break Some(st),
            None if began.elapsed() >= limit => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    let stderr = {
        use std::io::{Read as _, Seek as _};
        let mut f = stderr_file;
        let mut buf = Vec::new();
        let _ = f.rewind();
        let _ = f.read_to_end(&mut buf);
        buf
    };
    let script = rel.display();
    match status {
        None => {
            return Err(format!(
                "the script {script} ran past its time limit of {} s and was stopped; {}",
                limit.as_secs_f64(),
                tail(&stderr)
            ));
        }
        Some(st) if !st.success() => {
            return Err(format!(
                "the script {script} failed ({st}); {}",
                tail(&stderr)
            ));
        }
        Some(_) => {}
    }
    let mut out = Vec::new();
    for o in s.outputs {
        let f = out_dir.join(&o.file);
        let bytes = fs::read(&f).map_err(|_| {
            format!(
                "the script {script} ended well and wrote no {} (its output {:?}); {}",
                o.file,
                o.name,
                tail(&stderr)
            )
        })?;
        let img = Rgba::from_png(&bytes).map_err(|e| {
            format!(
                "the script {script}'s output {} can't be read as a PNG: {e}",
                o.file
            )
        })?;
        out.push((o.name.clone(), img));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [200, 0, 0, 255];

    fn png(c: [u8; 4]) -> Vec<u8> {
        let mut img = Rgba::new(3, 2);
        img.pixels.fill(c);
        img.png()
    }

    /// A source folder with `scripts/NAME` holding `body`, run by /bin/sh.
    fn kept(src: &Path, name: &str, body: &str) -> Vec<String> {
        fs::create_dir_all(src.join("scripts")).unwrap();
        fs::write(src.join("scripts").join(name), body).unwrap();
        vec!["/bin/sh".to_owned(), format!("scripts/{name}")]
    }

    fn step<'a>(
        run: &'a [String],
        env: &'a BTreeMap<String, String>,
        outputs: &'a [ScriptOutput],
    ) -> Script<'a> {
        Script {
            run,
            timeout_s: None,
            env,
            outputs,
        }
    }

    fn output(name: &str, file: &str) -> ScriptOutput {
        ScriptOutput {
            name: name.to_owned(),
            file: file.to_owned(),
        }
    }

    /// A script's declared output is read as a picture by its name: here
    /// one that copies its input from the input folder to its working
    /// folder, by the names gp gives it and by its own place.
    #[test]
    fn a_scripts_output_is_read_as_a_picture_by_its_name() {
        let d = tempfile::tempdir().unwrap();
        let run = kept(
            d.path(),
            "copy.sh",
            "cp \"$GP_ELEMENT_IN/base.png\" made.png\nmkdir -p deep\ncp \"$GP_ELEMENT_IN/base.png\" \"$GP_ELEMENT_OUT/deep/two.png\"\n",
        );
        let env = BTreeMap::new();
        let outs = [output("made", "made.png"), output("second", "deep/two.png")];
        let got = run_script(
            d.path(),
            &step(&run, &env, &outs),
            &[("base.png".to_owned(), png(RED))],
            None,
        )
        .unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].0, "made");
        assert_eq!(got[1].0, "second");
        for (_, img) in &got {
            assert_eq!((img.width, img.height), (3, 2));
            assert!(img.pixels.iter().all(|p| *p == RED));
        }
        // The script's words and its hash now.
        assert_eq!(script_word(d.path(), &run).unwrap().0, 1);
        assert_eq!(
            script_now(d.path(), &run).unwrap(),
            (
                "scripts/copy.sh".to_owned(),
                sha_of(&fs::read(d.path().join("scripts/copy.sh")).unwrap())
            )
        );
    }

    /// A script that ends well and writes nothing fails with the output
    /// it owed and the end of its stderr; one that exits with a code
    /// fails with that; a word that is no program can't start.
    #[test]
    fn a_script_that_writes_nothing_or_fails_is_an_error_with_its_stderr() {
        let d = tempfile::tempdir().unwrap();
        let env = BTreeMap::new();
        let outs = [output("made", "made.png")];
        let run = kept(
            d.path(),
            "idle.sh",
            "echo first line >&2\necho no paint today >&2\n",
        );
        let e = run_script(d.path(), &step(&run, &env, &outs), &[], None).unwrap_err();
        assert_eq!(
            e,
            "the script scripts/idle.sh ended well and wrote no made.png (its output \"made\"); its stderr ends:\n    first line\n    no paint today"
        );
        let run = kept(d.path(), "bad.sh", "echo it broke >&2\nexit 3\n");
        let e = run_script(d.path(), &step(&run, &env, &outs), &[], None).unwrap_err();
        assert!(
            e.starts_with("the script scripts/bad.sh failed (exit"),
            "{e}"
        );
        assert!(e.ends_with("its stderr ends:\n    it broke"), "{e}");
        let run = kept(d.path(), "quiet.sh", "exit 1\n");
        let e = run_script(d.path(), &step(&run, &env, &outs), &[], None).unwrap_err();
        assert!(e.ends_with("it wrote nothing to stderr"), "{e}");
        // What it wrote is no picture.
        let run = kept(d.path(), "text.sh", "echo hello > made.png\n");
        let e = run_script(d.path(), &step(&run, &env, &outs), &[], None).unwrap_err();
        assert!(e.contains("output made.png can't be read as a PNG"), "{e}");
        // No such program, and no script among the words.
        let mut none = run.clone();
        none[0] = "gp-no-such-program-here".into();
        let e = run_script(d.path(), &step(&none, &env, &outs), &[], None).unwrap_err();
        assert!(
            e.starts_with("can't start gp-no-such-program-here scripts/text.sh"),
            "{e}"
        );
        let gone = vec!["/bin/sh".to_owned(), "scripts/gone.sh".to_owned()];
        let e = run_script(d.path(), &step(&gone, &env, &outs), &[], None).unwrap_err();
        assert!(e.contains("is a file under"), "{e}");
        // A script kept in the source folder itself is refused: its
        // folder would be the whole source folder. So is a path that
        // climbs out of the source folder, though the file is there.
        fs::write(d.path().join("top.sh"), "exit 0\n").unwrap();
        let up = vec!["/bin/sh".to_owned(), "../top.sh".to_owned()];
        assert!(d.path().join("scripts/../top.sh").is_file());
        assert!(script_word(&d.path().join("scripts"), &up).is_err());
        let top = vec!["/bin/sh".to_owned(), "top.sh".to_owned()];
        let e = run_script(d.path(), &step(&top, &env, &outs), &[], None).unwrap_err();
        assert!(e.contains("keep it in a folder of its own"), "{e}");
    }

    /// A script that runs past its time limit is stopped, and the error
    /// says so; the wait is the limit's, not the script's.
    #[test]
    fn a_script_past_its_time_limit_is_stopped() {
        let d = tempfile::tempdir().unwrap();
        let env = BTreeMap::new();
        let outs = [output("made", "made.png")];
        let run = kept(d.path(), "slow.sh", "echo started >&2\nexec sleep 30\n");
        let began = Instant::now();
        let e = run_script(
            d.path(),
            &step(&run, &env, &outs),
            &[],
            Some(Duration::from_millis(300)),
        )
        .unwrap_err();
        assert!(
            began.elapsed() < Duration::from_secs(10),
            "{:?}",
            began.elapsed()
        );
        assert_eq!(
            e,
            "the script scripts/slow.sh ran past its time limit of 0.3 s and was stopped; its stderr ends:\n    started"
        );
        // The step's own limit, in whole seconds.
        let s = Script {
            timeout_s: Some(1),
            ..step(&run, &env, &outs)
        };
        let e = run_script(d.path(), &s, &[], None).unwrap_err();
        assert!(e.contains("its time limit of 1 s"), "{e}");
    }

    /// What a script can see: its folder holds the declared inputs, its
    /// empty working folder and a read-only copy of the script's own
    /// folder, and nothing else of the source folder; its environment is
    /// PATH, HOME, the step's own names and gp's two.
    #[test]
    fn a_script_sees_only_its_declared_inputs_and_a_clean_environment() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path();
        // Things of the source folder the step does not declare.
        fs::create_dir_all(src.join("elements/kept")).unwrap();
        fs::write(src.join("elements/kept/secret.png"), png(RED)).unwrap();
        fs::write(src.join("notes.txt"), "not an input\n").unwrap();
        fs::create_dir_all(src.join("scripts/lib")).unwrap();
        fs::write(src.join("scripts/lib/shared.sh"), "# shared\n").unwrap();
        // It says where it starts and what is there, lists its folder and
        // its environment's names to stderr, says whether its own copy
        // can be written, and fails so all of it comes back.
        let run = kept(
            src,
            "look.sh",
            "echo \"cwd $(pwd -P)\" | sed \"s|$HOME||\" >&2\n\
             echo \"here $(ls | wc -l | tr -d ' ')\" >&2\n\
             cd \"$HOME\" && find . | sort >&2\n\
             env | sed 's/=.*//' | grep -v -e '^_$' -e '^PWD$' -e '^OLDPWD$' -e '^SHLVL$' | sort | tr '\\n' ' ' >&2\n\
             echo >&2\n\
             echo \"mode $MODE\" >&2\n\
             echo \"write bits $(ls -ld script/look.sh | cut -c3)$(ls -ld script | cut -c3)\" >&2\n\
             exit 7\n",
        );
        let env: BTreeMap<String, String> = [("MODE".to_owned(), "dusk".to_owned())]
            .into_iter()
            .collect();
        let outs = [output("made", "made.png")];
        let inputs = [
            ("base.png".to_owned(), png(RED)),
            ("mask.png".to_owned(), png([0, 0, 0, 255])),
        ];
        let e = run_script(src, &step(&run, &env, &outs), &inputs, None).unwrap_err();
        let lines: Vec<&str> = e.lines().map(str::trim).collect();
        assert!(
            lines[0].starts_with("the script scripts/look.sh failed"),
            "{e}"
        );
        assert_eq!(
            lines[1..],
            [
                // It starts in its working folder, out/, which is empty.
                "cwd /out",
                "here 0",
                ".",
                "./in",
                "./in/base.png",
                "./in/mask.png",
                "./out",
                "./script",
                "./script/lib",
                "./script/lib/shared.sh",
                "./script/look.sh",
                // Nothing of gp's own environment but PATH.
                "GP_ELEMENT_IN GP_ELEMENT_OUT HOME MODE PATH",
                "mode dusk",
                // Neither the copy of the script nor its folder can be
                // written.
                "write bits --",
            ],
            "{e}"
        );
        // The source folder's own script is as it was.
        assert!(
            fs::read_to_string(src.join("scripts/look.sh"))
                .unwrap()
                .starts_with("echo \"cwd")
        );
    }
}
