//! `gp game kit` and `gp game build`: a game's hooks as one Wasm module.
//!
//! The module is the interpreter, the presentation and one game's hook crate
//! compiled together. It is built from the module kit (the tool's sources for
//! those crates and the crates they need) and the package's files, with cargo
//! in a sandbox that can read nothing else and has no network, so
//! `include_bytes!` can only reach files the package ships.
//!
//! The kit lives inside each tool release. A build needs its toolchain and
//! nothing else: same kit, same package and same lock make the same bytes.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
pub(crate) use gp_kit::tree_hash;
use gp_kit::{TARGET, TOP, has_kit_crates, read_all, read_table, run, write_tree};
use serde_json::json;

use crate::Outcome;
use crate::bundle::Carried;

/// The placeholder a game's hook crate replaces.
const SLOT: &str = "gp-ext-game";
/// A hook crate may depend on these and nothing else.
const ALLOWED_DEPS: [&str; 2] = ["gp-sim", "gp-cycles"];
/// The largest memory a module may declare: 256 MB (the loader's limit too).
const MAX_MEMORY: u64 = 256 * 1024 * 1024;
/// Stands in front of rustc for a build, so nothing of the machine reaches the
/// output. Cargo mixes the host and the flags into each crate's identity,
/// which sets symbol names and type ids, so the wrapper names a crate by its
/// name and version alone. Paths are remapped here and not in RUSTFLAGS,
/// which would put this machine's path in that identity.
const WRAPPER: &str = r#"#!/bin/sh
rustc="$1"
shift
n=$#
i=0
while [ "$i" -lt "$n" ]; do
  a="$1"
  shift
  i=$((i + 1))
  case "$a" in
    metadata=*) a="metadata=gp-$CARGO_PKG_NAME-$CARGO_PKG_VERSION" ;;
  esac
  set -- "$@" "$a"
done
exec "$rustc" "--remap-path-prefix=$GP_MODULE_SRC=/gp-module" "--remap-path-prefix=$GP_MODULE_TARGET=/gp-target" "$@"
"#;

/// The tool's source folder to make the kit from: GP_TOOL_SRC when it is
/// set, else the checkout this gp was built from when its crates are
/// still there (a source build). None for an installed gp away from its
/// source (issue 46), and always under crate::repo::hide_built.
pub(crate) fn tool_src() -> Option<PathBuf> {
    if crate::repo::built_hidden() {
        return None;
    }
    if let Some(s) = std::env::var_os("GP_TOOL_SRC").filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(s));
    }
    crate::repo::built().filter(|b| has_kit_crates(b))
}

/// `gp game kit -o OUT`: the module kit in `out`, made from the tool's
/// source when this gp has it (tool_src), else taken from the kit this gp
/// carries.
pub fn kit(out: &Path) -> Result<Outcome> {
    kit_with(out, Carried::own())
}

/// Why there is no module kit to write: what [`kit_with`] tried.
fn no_kit() -> anyhow::Error {
    let built = match crate::repo::built() {
        Some(b) => format!("{} isn't there", b.join("crates").join(TOP).display()),
        None => "the checkout it was built from is hidden".to_owned(),
    };
    anyhow!(
        "no module kit: this gp carries none ({} isn't in its bundle), and there is no source to make one from: GP_TOOL_SRC isn't set and {built}",
        crate::bundle::KIT
    )
}

/// Whether `rel` is a crate's manifest in the kit: crates/NAME/Cargo.toml.
fn is_crate_manifest(rel: &str) -> bool {
    rel.strip_prefix("crates/")
        .and_then(|r| r.strip_suffix("/Cargo.toml"))
        .is_some_and(|c| !c.contains('/'))
}

/// The module kit in `out`, from the tool's source or else from
/// `carried`'s kit. Fails naming what it tried when there is neither.
pub(crate) fn kit_with(out: &Path, carried: Carried<'_>) -> Result<Outcome> {
    if let Some(src) = tool_src() {
        return kit_from_source(&src, out);
    }
    let files = carried.kit_files()?.ok_or_else(no_kit)?;
    write_tree(&files, out)?;
    let out = out.canonicalize()?;
    let crates = files.keys().filter(|rel| is_crate_manifest(rel)).count();
    let hash = tree_hash(&out)?;
    Ok(Outcome {
        json: json!({ "kit": out, "hash": hash, "crates": crates, "from": "bundle", "bundle": carried.id }),
        text: format!(
            "module kit in {} from this gp's bundle {}: {crates} crates, hash {hash}",
            out.display(),
            carried.id
        ),
        exit: 0,
    })
}

/// The module kit in `out`, made from the tool's source in `src`
/// (gp_kit::make, which the release build runs as its own binary).
pub(crate) fn kit_from_source(src: &Path, out: &Path) -> Result<Outcome> {
    let gp_kit::Made { kit, hash, crates } = gp_kit::make(src, out)?;
    Ok(Outcome {
        json: json!({ "kit": kit, "hash": hash, "crates": crates, "from": "source", "source": src }),
        text: format!(
            "module kit in {} from {}: {crates} crates, hash {hash}",
            kit.display(),
            src.display(),
        ),
        exit: 0,
    })
}

/// The rules a hook crate is held to: its code is only what it ships, and it
/// builds the same anywhere. Returns each rule it breaks.
pub fn hook_rules(ext: &Path) -> Result<Vec<String>> {
    let m = read_table(&ext.join("Cargo.toml"))?;
    let mut bad = Vec::new();
    if ext.join("build.rs").exists() || m.get("package").and_then(|p| p.get("build")).is_some() {
        bad.push("it has a build script".to_owned());
    }
    if m.get("lib").and_then(|l| l.get("proc-macro")).is_some()
        || m.get("lib").and_then(|l| l.get("proc_macro")).is_some()
    {
        bad.push("it is a proc macro".to_owned());
    }
    if m.get("target").is_some() {
        bad.push("it has target-specific dependencies".to_owned());
    }
    if m.get("build-dependencies").is_some() {
        bad.push("it has build dependencies".to_owned());
    }
    for (dep, _) in m
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
    {
        if !ALLOWED_DEPS.contains(&dep.as_str()) {
            bad.push(format!(
                "it depends on `{dep}`; a hook crate may depend only on gp-sim and gp-cycles"
            ));
        }
    }
    Ok(bad)
}

/// The hook crate's manifest as the slot in the kit needs it.
fn slot_manifest(ext: &Path) -> Result<String> {
    let mut m = read_table(&ext.join("Cargo.toml"))?;
    m.remove("workspace");
    m.get_mut("package")
        .and_then(toml::Value::as_table_mut)
        .context("the hook crate has no [package]")?
        .insert("name".into(), SLOT.into());
    if let Some(d) = m
        .get_mut("dependencies")
        .and_then(toml::Value::as_table_mut)
    {
        // Each gp crate comes from the kit, whatever the crate's own
        // manifest says of where it is (a path on its author's machine, or
        // a bare version).
        for (dep, v) in d.iter_mut() {
            let path = toml::Value::String(format!("../{dep}"));
            match v.as_table_mut() {
                Some(t) => {
                    t.remove("version");
                    t.remove("git");
                    t.insert("path".into(), path);
                }
                None => {
                    let mut t = toml::Table::new();
                    t.insert("path".into(), path);
                    *v = toml::Value::Table(t);
                }
            }
        }
    }
    Ok(toml::to_string(&m)?)
}

/// The Rust channel the kit builds with.
pub(crate) fn kit_channel(kit: &Path) -> Result<String> {
    Ok(read_table(&kit.join("rust-toolchain.toml"))?
        .get("toolchain")
        .and_then(|t| t.get("channel"))
        .and_then(toml::Value::as_str)
        .context("the kit names no toolchain")?
        .to_owned())
}

fn toolchain_dir(kit: &Path) -> Result<PathBuf> {
    let channel = kit_channel(kit)?;
    let out = Command::new("rustup")
        .args(["which", "--toolchain", &channel, "cargo"])
        .output()
        .with_context(|| {
            format!(
                "building a game's code needs Rust, and rustup isn't on PATH: install it from https://rustup.rs, then run `rustup toolchain install {channel} --target {TARGET}` (gp self check says what else is missing)"
            )
        })?;
    if !out.status.success() {
        bail!(
            "toolchain {channel} isn't installed: run `rustup toolchain install {channel} --target {TARGET}`. rustup said: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let cargo = PathBuf::from(String::from_utf8(out.stdout)?.trim());
    Ok(cargo
        .ancestors()
        .nth(2)
        .context("cargo isn't in a toolchain folder")?
        .canonicalize()?)
}

/// `args` in the sandbox: it reads the work folder, the toolchain and the
/// system's own tools, writes only the work folder, and has no network.
/// There's no build without a sandbox.
fn sandboxed(work: &Path, toolchain: &Path, args: &[&str]) -> Result<Command> {
    sandboxed_program(work, toolchain, &toolchain.join("bin/cargo"), args)
}

fn sandboxed_program(
    work: &Path,
    toolchain: &Path,
    cargo: &Path,
    args: &[&str],
) -> Result<Command> {
    let cmd = if cfg!(target_os = "macos") {
        let quote = |p: &Path| format!("{:?}", p.display().to_string());
        let (w, t) = (quote(work), quote(toolchain));
        let profile = format!(
            r#"(version 1)
(allow default)
(deny network*)
(deny file-write*)
(deny file-read-data (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/tmp") (subpath "/private/var/folders") (subpath "/opt") (subpath "/usr/local"))
(allow file-read-data (subpath {w}) (subpath {t}))
(allow file-write* (subpath {w}) (literal "/dev/null") (literal "/dev/dtracehelper"))
"#
        );
        let mut c = Command::new("/usr/bin/sandbox-exec");
        c.args(["-p", &profile]).arg(cargo);
        c
    } else if which("bwrap") {
        let mut c = Command::new("bwrap");
        c.args([
            "--unshare-all",
            "--die-with-parent",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--tmpfs",
            "/tmp",
        ]);
        c.args([
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/bin",
            "/bin",
        ]);
        // The system's `cc` is a link through here on Debian and Ubuntu.
        if Path::new("/etc/alternatives").exists() {
            c.args(["--ro-bind", "/etc/alternatives", "/etc/alternatives"]);
        }
        if Path::new("/lib64").exists() {
            c.args(["--symlink", "usr/lib64", "/lib64"]);
        }
        c.arg("--ro-bind").arg(toolchain).arg(toolchain);
        c.arg("--bind").arg(work).arg(work);
        // The sandbox's own working folder; a build runs in its source.
        let start = work.join("src");
        c.arg("--chdir")
            .arg(if start.is_dir() {
                start.as_path()
            } else {
                work
            })
            .arg(cargo);
        c
    } else {
        bail!("no build sandbox here: gp game build needs sandbox-exec (macOS) or bwrap (Linux)");
    };
    let mut cmd = cmd;
    cmd.args(args).current_dir(work).env_clear();
    cmd.env(
        "PATH",
        format!("{}:/usr/bin:/bin", toolchain.join("bin").display()),
    )
    .env("HOME", work.join("home"))
    .env("CARGO_HOME", work.join("cargo-home"))
    .env("TMPDIR", work.join("tmp"))
    .env("RUSTC", toolchain.join("bin/rustc"))
    .env("RUSTDOC", toolchain.join("bin/rustdoc"))
    .env("CARGO_NET_OFFLINE", "true")
    .env("CARGO_INCREMENTAL", "0")
    .env("SOURCE_DATE_EPOCH", "0");
    Ok(cmd)
}

fn which(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

/// Where a build works: a fixed folder per game, so a rebuild reuses cargo's
/// output for what didn't change.
fn work_dir(name: &str) -> Result<PathBuf> {
    let home = std::env::var_os("GP_HOME").map_or_else(
        || {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| Path::new(&h).join(".gameprinter"))
        },
        |h| Some(PathBuf::from(h)),
    );
    let work = home
        .context("no GP_HOME or HOME")?
        .join("work/module-build")
        .join(name.replace('/', "-"));
    for d in ["home", "cargo-home", "tmp"] {
        fs::create_dir_all(work.join(d))?;
    }
    Ok(work.canonicalize()?)
}

/// How a module is compiled. Both make the same game of the same code: what
/// differs is how the compiler spends its time, so only [`Make::Release`]
/// is scored, attested, shared and published.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Make {
    /// Sized for download: the interpreter, the presentation and the hook
    /// crate optimized as one program, so a line of hook code compiles all
    /// of it again (25 s, GitHub issue 332).
    Release,
    /// For the person's PLAY tab while a game is tuned: each crate on its
    /// own, so a line of hook code compiles the hook crate and the two
    /// that name it, and links. A larger file.
    Tuning,
}

impl Make {
    /// Its name in an answer, a key and a manifest.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Make::Release => "release",
            Make::Tuning => "tuning",
        }
    }

    /// Cargo's output for it, in the game's work folder: one each, so
    /// neither build throws away what the other made.
    fn target(self) -> &'static str {
        match self {
            Make::Release => "target",
            Make::Tuning => "target-tuning",
        }
    }

    /// The settings of cargo's release profile it changes.
    fn profile(self) -> [&'static str; 5] {
        let [lto, units] = match self {
            Make::Release => [
                "profile.release.lto=true",
                "profile.release.codegen-units=1",
            ],
            Make::Tuning => [
                "profile.release.lto=\"off\"",
                "profile.release.codegen-units=16",
            ],
        };
        [
            lto,
            "profile.release.opt-level=\"s\"",
            units,
            "profile.release.strip=true",
            "profile.release.debug=false",
        ]
    }
}

/// Where a build's Cargo.lock comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LockFrom {
    /// The package's own, as committed (`--locked`).
    Package,
    /// The kit's, trimmed to what the build uses and written back to the
    /// package (`--update-lock`).
    Update,
    /// The kit's, trimmed, for this build only: the package's lock is left
    /// as it is.
    Kit,
}

pub fn build(dir: &Path, kit_dir: &Path, out: &Path, update_lock: bool) -> Result<Outcome> {
    build_with(
        dir,
        kit_dir,
        out,
        if update_lock {
            LockFrom::Update
        } else {
            LockFrom::Package
        },
        Make::Release,
    )
}

pub(crate) fn build_with(
    dir: &Path,
    kit_dir: &Path,
    out: &Path,
    from: LockFrom,
    make: Make,
) -> Result<Outcome> {
    let update_lock = from == LockFrom::Update;
    let kit_lock_only = from == LockFrom::Kit;
    let dir = dir
        .canonicalize()
        .with_context(|| dir.display().to_string())?;
    let kit_dir = kit_dir
        .canonicalize()
        .with_context(|| format!("the module kit {}", kit_dir.display()))?;
    let manifest = read_table(&dir.join("package.toml"))?;
    let name = manifest
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(toml::Value::as_str)
        .context("package.toml names no package")?
        .to_owned();
    let hooks = manifest
        .get("hooks")
        .context("this package has no [hooks], so no module")?;
    let krate = hooks
        .get("crate")
        .and_then(toml::Value::as_str)
        .context("[hooks] names no crate")?;
    let models: Vec<&str> = hooks
        .get("models")
        .and_then(toml::Value::as_array)
        .context("[hooks] names no models")?
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    let ext = dir.join(krate);
    let broken = hook_rules(&ext)?;
    if !broken.is_empty() {
        return Ok(Outcome {
            json: json!({ "refused": broken }),
            text: format!("{} refused: {}", ext.display(), broken.join("; ")),
            exit: 1,
        });
    }
    let lock_file = dir.join("Cargo.lock");
    if from == LockFrom::Package && !lock_file.exists() {
        bail!(
            "{} is missing; make it once with --update-lock and commit it",
            lock_file.display()
        );
    }

    let toolchain = toolchain_dir(&kit_dir)?;
    let work = work_dir(&name)?;
    let src = work.join("src");
    let mut files = read_all(&kit_dir)?;
    let kit_lock = files
        .remove("Cargo.lock")
        .context("the kit has no Cargo.lock")?;
    files.retain(|rel, _| !rel.starts_with(&format!("crates/{SLOT}/")));
    for (rel, bytes) in read_all(&dir)? {
        // What a package may reach: its own files, and none is a ROM's.
        files.insert(format!("package/{rel}"), bytes);
    }
    for (rel, bytes) in read_all(&ext)? {
        if rel != "Cargo.toml" && rel != "Cargo.lock" {
            files.insert(format!("crates/{SLOT}/{rel}"), bytes);
        }
    }
    files.insert(
        format!("crates/{SLOT}/Cargo.toml"),
        slot_manifest(&ext)?.into_bytes(),
    );
    let lock = if update_lock || kit_lock_only {
        kit_lock
    } else {
        fs::read(&lock_file)?
    };
    files.insert("Cargo.lock".into(), lock);
    write_tree(&files, &src)?;

    if update_lock || kit_lock_only {
        resolve(&work, &toolchain, &src, false)?;
        if update_lock {
            fs::write(&lock_file, fs::read(src.join("Cargo.lock"))?)?;
        }
    }

    let bytes = compile(&work, &toolchain, &src, &models.join(","), make)?;
    if let Some(p) = out.parent() {
        fs::create_dir_all(p)?;
    }
    fs::write(out, &bytes)?;
    let hash = blake3::hash(&bytes).to_hex().to_string();
    Ok(Outcome {
        json: json!({ "module": out, "hash": hash, "bytes": bytes.len(), "kit": tree_hash(&kit_dir)? }),
        text: format!("{}: {} bytes, hash {hash}", out.display(), bytes.len()),
        exit: 0,
    })
}

/// Cargo's own reading of the tree in `src`, in the sandbox: it trims a
/// kit's lock to what the build uses, or, `locked`, fails when the lock
/// there doesn't fit.
fn resolve(work: &Path, toolchain: &Path, src: &Path, locked: bool) -> Result<()> {
    let mut args = vec!["metadata", "--format-version", "1", "--offline"];
    args.extend(locked.then_some("--locked"));
    let mut c = sandboxed(work, toolchain, &args)?;
    c.current_dir(src);
    run(&mut c, "cargo metadata in the sandbox")?;
    Ok(())
}

/// The module the kit in `kit_dir` makes as it is, with its own empty
/// game slot: what a game without hook code (Moss Hop) plays with. Built
/// as `gp game build` builds, in the sandbox, in its own work folder.
/// Returns its size and hash. `gp self check` builds it.
pub(crate) fn build_kit_alone(kit_dir: &Path) -> Result<(usize, String)> {
    let kit_dir = kit_dir
        .canonicalize()
        .with_context(|| format!("the module kit {}", kit_dir.display()))?;
    let toolchain = toolchain_dir(&kit_dir)?;
    let work = work_dir("self-check-kit")?;
    let src = work.join("src");
    write_tree(&read_all(&kit_dir)?, &src)?;
    let bytes = compile(&work, &toolchain, &src, "", Make::Release)?;
    Ok((bytes.len(), blake3::hash(&bytes).to_hex().to_string()))
}

/// The browser module of the tree in `src`, built in the sandbox, with
/// `models` (comma-separated) as the hook crate's models.
fn compile(work: &Path, toolchain: &Path, src: &Path, models: &str, make: Make) -> Result<Vec<u8>> {
    let flags = format!("-Clink-arg=--max-memory={MAX_MEMORY}");
    let wrapper = work.join("rustc-wrapper.sh");
    fs::write(&wrapper, WRAPPER)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755))?;
    }
    let target_dir = work.join(make.target());
    let mut args = vec![
        "rustc",
        "-q",
        "--locked",
        "--offline",
        "-p",
        TOP,
        "--lib",
        "--release",
        "--target",
        TARGET,
        "--crate-type",
        "cdylib",
    ];
    for setting in make.profile() {
        args.extend(["--config", setting]);
    }
    let mut c = sandboxed(work, toolchain, &args)?;
    c.current_dir(src)
        .env("RUSTFLAGS", flags)
        .env("RUSTC_WRAPPER", &wrapper)
        .env("GP_MODULE_SRC", src)
        .env("GP_MODULE_TARGET", &target_dir)
        .env("CARGO_TARGET_DIR", &target_dir)
        .env("GP_HOOK_MODELS", models);
    run(&mut c, "the sandboxed build")?;

    let built = target_dir.join(format!("{TARGET}/release/gp_web.wasm"));
    fs::read(&built).with_context(|| built.display().to_string())
}

/// The tests of a game's hook crate, run as `gp game build` builds it: in
/// the kit's tree, in the sandbox, offline and with the package's lock (the
/// kit's when it has none or one that doesn't fit, as [`built_for`]), for
/// this machine rather than for the browser. The game gate runs them for a
/// patch that changes the hook code. Exits 1 when a test fails, with
/// cargo's last lines.
pub fn test_hooks(dir: &Path, kit_dir: &Path) -> Result<Outcome> {
    let dir = dir
        .canonicalize()
        .with_context(|| dir.display().to_string())?;
    let kit_dir = kit_dir
        .canonicalize()
        .with_context(|| format!("the module kit {}", kit_dir.display()))?;
    let manifest = read_table(&dir.join("package.toml"))?;
    let name = manifest
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(toml::Value::as_str)
        .context("package.toml names no package")?
        .to_owned();
    let krate = manifest
        .get("hooks")
        .and_then(|h| h.get("crate"))
        .and_then(toml::Value::as_str)
        .context("this package has no [hooks] crate")?;
    let ext = dir.join(krate);
    let toolchain = toolchain_dir(&kit_dir)?;
    // A folder of its own, so the build's cargo output is left alone.
    let work = work_dir(&format!("{name}-test"))?;
    let src = work.join("src");
    let mut files = read_all(&kit_dir)?;
    let kit_lock = files
        .remove("Cargo.lock")
        .context("the kit has no Cargo.lock")?;
    files.retain(|rel, _| !rel.starts_with(&format!("crates/{SLOT}/")));
    for (rel, bytes) in read_all(&dir)? {
        files.insert(format!("package/{rel}"), bytes);
    }
    for (rel, bytes) in read_all(&ext)? {
        if rel != "Cargo.toml" && rel != "Cargo.lock" {
            files.insert(format!("crates/{SLOT}/{rel}"), bytes);
        }
    }
    files.insert(
        format!("crates/{SLOT}/Cargo.toml"),
        slot_manifest(&ext)?.into_bytes(),
    );
    let own_lock = fs::read(dir.join("Cargo.lock")).ok();
    let has_lock = own_lock.is_some();
    files.insert(
        "Cargo.lock".into(),
        own_lock.unwrap_or_else(|| kit_lock.clone()),
    );
    write_tree(&files, &src)?;
    let lock_note = if has_lock && resolve(&work, &toolchain, &src, true).is_ok() {
        ""
    } else {
        fs::write(src.join("Cargo.lock"), kit_lock)?;
        resolve(&work, &toolchain, &src, false)?;
        if has_lock {
            " (with the kit's Cargo.lock: the package's doesn't fit this gp's kit)"
        } else {
            " (with the kit's Cargo.lock: the package has none)"
        }
    };
    let mut c = sandboxed(
        &work,
        &toolchain,
        &["test", "-q", "--locked", "--offline", "-p", SLOT],
    )?;
    c.current_dir(&src)
        .env("CARGO_TARGET_DIR", work.join("target"));
    let o = c.output().context("starting cargo test in the sandbox")?;
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let passed: u64 = all
        .lines()
        .filter_map(|l| l.strip_prefix("test result: ")?.split("; ").next())
        .filter_map(|p| p.split_whitespace().nth(1)?.parse::<u64>().ok())
        .sum();
    if o.status.success() {
        return Ok(Outcome::ok(
            json!({ "passed": passed }),
            format!("{krate}: {passed} tests pass{lock_note}"),
        ));
    }
    let tail: Vec<&str> = all.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = tail[tail.len().saturating_sub(20)..].join("\n");
    Ok(Outcome {
        json: json!({ "passed": passed, "failed": crate::tool_preflight::failed_tests(&all) }),
        text: format!("{krate}: the tests fail{lock_note}:\n{tail}"),
        exit: 1,
    })
}

/// A short hash of the running gp's binary: what names its kit.
fn own_exe_key() -> Result<String> {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    if let Some(k) = KEY.get() {
        return Ok(k.clone());
    }
    let exe = std::env::current_exe().context("finding gp's own binary")?;
    let k = exe_key(&exe)?;
    Ok(KEY.get_or_init(|| k).clone())
}

/// A short hash of the gp at `exe`.
fn exe_key(exe: &Path) -> Result<String> {
    let bytes = fs::read(exe).with_context(|| exe.display().to_string())?;
    Ok(blake3::hash(&bytes).to_hex()[..16].to_owned())
}

/// Where the module kit of the gp published in `home` is; None when none is
/// published. `gp self publish` makes it, from the commit's own sources.
pub(crate) fn published_kit_dir(home: &Path) -> Option<PathBuf> {
    let key = exe_key(&home.join("bin").join("gp")).ok()?;
    Some(home.join("work").join("module-kit").join(key))
}

/// Where the running gp's module kit is: `home/work/module-kit/<gp's hash>`.
pub(crate) fn own_kit_dir(home: &Path) -> Result<PathBuf> {
    Ok(home.join("work").join("module-kit").join(own_exe_key()?))
}

/// The running gp's module kit, made once (`gp game kit`) into
/// [`own_kit_dir`] and reused after. Each use touches its Cargo.lock (its
/// time only: tree_hash reads the bytes), so gp loop clean keeps a kit in
/// use and clears one no gp used in a day (crate::builds::idle_module_kits).
pub(crate) fn own_kit(home: &Path) -> Result<PathBuf> {
    let dir = own_kit_dir(home)?;
    let lock = dir.join("Cargo.lock");
    if lock.is_file() {
        let _ = fs::File::options()
            .write(true)
            .open(&lock)
            .and_then(|f| f.set_modified(std::time::SystemTime::now()));
        return Ok(dir);
    }
    let tmp = dir.with_extension(format!("tmp{}", std::process::id()));
    // One built in a checkout makes it from the sources it was built from;
    // a released gp carries its kit (src/bundle.rs).
    kit(&tmp).context("making this gp's module kit")?;
    // Another gp may have made it meanwhile; theirs is the same.
    if fs::rename(&tmp, &dir).is_err() && !dir.join("Cargo.lock").is_file() {
        bail!("couldn't move the kit to {}", dir.display());
    }
    Ok(dir)
}

/// What [`built_for`] found for a package folder in this run of gp, with the
/// hook code it was for: a folder whose hook code has changed since is
/// built again (until 2026-11-24 it was kept by the folder alone, so a
/// long-running gp never saw a game's new hook code).
static DONE: std::sync::Mutex<BTreeMap<(PathBuf, Make), (String, Found)>> =
    std::sync::Mutex::new(BTreeMap::new());

/// A built module and what was done to have it.
type Found = (PathBuf, String);

/// The module for the game package in `dir`, built from this gp's kit
/// whenever the hook code, the package's lock or the kit changed, and kept
/// as `home/work/modules/<key>.wasm`. A package whose Cargo.lock no longer
/// fits the kit is built with the kit's lock, and says so. `None` for a
/// package without hook code. Returns the module and what was done.
pub(crate) fn built_for(home: &Path, dir: &Path) -> Result<Option<(PathBuf, String)>> {
    made_for(home, dir, Make::Release)
}

/// [`built_for`], compiled as `make` says. A tuning module is kept under a
/// key and a name of its own (`<key>.tuning.wasm`), so no caller of
/// [`built_for`] is ever given one.
pub(crate) fn made_for(home: &Path, dir: &Path, make: Make) -> Result<Option<Found>> {
    let dir = dir
        .canonicalize()
        .with_context(|| dir.display().to_string())?;
    let has_hooks = read_table(&dir.join("package.toml"))
        .ok()
        .is_some_and(|m| m.get("hooks").is_some());
    if !has_hooks {
        return Ok(None);
    }
    let Some(code) = crate::package::hook_code(&dir)? else {
        return Ok(None);
    };
    if let Some((_, d)) = DONE
        .lock()
        .map_err(|_| anyhow!("poisoned"))?
        .get(&(dir.clone(), make))
        .filter(|(c, _)| *c == code)
    {
        return Ok(Some(d.clone()));
    }
    let kit_dir = own_kit(home)?;
    let kit_hash = tree_hash(&kit_dir)?;
    let lock = fs::read(dir.join("Cargo.lock")).unwrap_or_default();
    let key = blake3::hash(
        format!(
            "module 1\n{code}\n{kit_hash}\n{}",
            blake3::hash(&lock).to_hex()
        )
        .as_bytes(),
    )
    .to_hex()[..24]
        .to_owned();
    let out = home.join("work").join("modules").join(match make {
        Make::Release => format!("{key}.wasm"),
        Make::Tuning => format!("{key}.tuning.wasm"),
    });
    let of = match make {
        Make::Release => "module",
        Make::Tuning => "tuning module",
    };
    let note_file = out.with_extension("txt");
    let found = if out.is_file() {
        let said = fs::read_to_string(&note_file).unwrap_or_default();
        (out, format!("{of} {key} reused{said}"))
    } else {
        let tmp = out.with_extension(format!("tmp{}", std::process::id()));
        let built = build_with(&dir, &kit_dir, &tmp, LockFrom::Package, make);
        let said = match built {
            Ok(o) if o.exit == 0 => String::new(),
            Ok(o) => bail!("{}", o.text),
            Err(e) => {
                let first = format!("{e:#}");
                if !first.contains("lock") {
                    return Err(e);
                }
                let o = build_with(&dir, &kit_dir, &tmp, LockFrom::Kit, make)
                    .with_context(|| format!("with the package's lock: {first}"))?;
                if o.exit != 0 {
                    bail!("{}", o.text);
                }
                if dir.join("Cargo.lock").is_file() {
                    "; the package's Cargo.lock doesn't fit this gp's kit, so it was built with the kit's (gp game build --update-lock writes it)".to_owned()
                } else {
                    "; the package has no Cargo.lock, so it was built with the kit's (gp game build --update-lock writes one, to commit with a game that is published)".to_owned()
                }
            }
        };
        fs::rename(&tmp, &out)?;
        fs::write(&note_file, &said)?;
        (out, format!("{of} {key} built from this gp's kit{said}"))
    };
    DONE.lock()
        .map_err(|_| anyhow!("poisoned"))?
        .insert((dir, make), (code, found.clone()));
    Ok(Some(found))
}

/// Where `gp game build` writes a module it was given no file for:
/// `home/work/modules/NAME.wasm`, NAME the package folder's.
pub(crate) fn named_out(home: &Path, dir: &Path) -> PathBuf {
    let name = dir
        .canonicalize()
        .ok()
        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "module".to_owned());
    home.join("work")
        .join("modules")
        .join(format!("{name}.wasm"))
}

/// Why the game in `dir` has no module to build, with what gives it one:
/// what `gp game build` says of a folder [`built_for`] answers None for.
pub(crate) fn why_no_module(dir: &Path) -> String {
    let has_hooks = read_table(&dir.join("package.toml"))
        .ok()
        .is_some_and(|m| m.get("hooks").is_some());
    let has_crate = dir
        .join(crate::game_hooks::CRATE)
        .join("Cargo.toml")
        .is_file();
    let d = dir.display();
    match (has_hooks, has_crate) {
        (false, true) => format!(
            "{d} has a hook crate (ext/) and no [hooks] in a package.toml, which names the crate and its models, so no module is built: gp game hooks {d} writes it"
        ),
        (false, false) => format!(
            "{d} has no code of its own (no hook crate), so it needs no module and plays in gp's own build: gp game hooks {d} gives it one"
        ),
        (true, _) => format!(
            "{d}: its package.toml has [hooks] and the crate it names holds no code: gp game hooks {d} says what is there"
        ),
    }
}

/// The module [`built_for`] made for the package in `dir` as its hook code
/// now is, without building one: `None` when that code has no module yet
/// in this run of gp (or the package has no hook code). For a caller that
/// can't wait minutes on a build, such as a page's status.
pub(crate) fn built_already(dir: &Path) -> Option<PathBuf> {
    let dir = dir.canonicalize().ok()?;
    let code = crate::package::hook_code(&dir).ok()??;
    DONE.lock()
        .ok()?
        .get(&(dir, Make::Release))
        .filter(|(c, _)| *c == code)
        .map(|(_, d)| d.0.clone())
}

/// The bytes of each data segment and custom section of a Wasm file, by name.
pub fn data_parts(wasm: &[u8]) -> Result<Vec<(String, &[u8])>> {
    fn leb(b: &[u8], at: &mut usize) -> Result<u64> {
        let (mut v, mut s) = (0u64, 0);
        loop {
            let x = *b
                .get(*at)
                .ok_or_else(|| anyhow!("the file ends inside a number"))?;
            *at += 1;
            v |= u64::from(x & 0x7f) << s;
            if x & 0x80 == 0 {
                return Ok(v);
            }
            s += 7;
            if s > 63 {
                bail!("a number is too long");
            }
        }
    }
    /// Skips a constant expression, up to and including its `end`.
    fn skip_expr(b: &[u8], at: &mut usize) -> Result<()> {
        loop {
            let op = *b
                .get(*at)
                .ok_or_else(|| anyhow!("the file ends inside an expression"))?;
            *at += 1;
            match op {
                0x0b => return Ok(()),
                0x41 | 0x42 | 0x23 => {
                    leb(b, at)?;
                }
                _ => bail!(
                    "a data segment's offset uses instruction {op:#x}, which this scan doesn't read"
                ),
            }
        }
    }
    if wasm.get(..8) != Some(b"\0asm\x01\0\0\0") {
        bail!("not a Wasm module");
    }
    let mut out = Vec::new();
    let mut at = 8;
    while at < wasm.len() {
        let id = wasm[at];
        at += 1;
        let len = usize::try_from(leb(wasm, &mut at)?)?;
        let end = at
            .checked_add(len)
            .filter(|e| *e <= wasm.len())
            .context("a section runs past the file")?;
        let body = &wasm[at..end];
        match id {
            0 => {
                let mut p = 0;
                let n = usize::try_from(leb(body, &mut p)?)?;
                let name = body
                    .get(p..p + n)
                    .context("a custom section's name runs past it")?;
                out.push((
                    format!("custom section {}", String::from_utf8_lossy(name)),
                    &body[p + n..],
                ));
            }
            11 => {
                let mut p = 0;
                let count = leb(body, &mut p)?;
                for i in 0..count {
                    match leb(body, &mut p)? {
                        0 => skip_expr(body, &mut p)?,
                        1 => {}
                        2 => {
                            leb(body, &mut p)?;
                            skip_expr(body, &mut p)?;
                        }
                        k => bail!("a data segment of kind {k}"),
                    }
                    let n = usize::try_from(leb(body, &mut p)?)?;
                    let bytes = body
                        .get(p..p + n)
                        .context("a data segment runs past its section")?;
                    out.push((format!("data segment {i}"), bytes));
                    p += n;
                }
            }
            _ => {}
        }
        at = end;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_kit::browser_manifest;

    /// gp-exts' build script's reader, which every module build runs.
    #[allow(dead_code)]
    mod hashing {
        include!("../../gp-exts/src/hashing.rs");
    }

    /// docs/release.md, the check of the built archive: the kit's manifests are written back
    /// by the `toml` crate, which turns `version.workspace = true` into a
    /// `[package.version]` table, and gp-exts' build script panicked on
    /// it, so no module built from the kit. The hook crate's manifest and
    /// the workspace's, as the kit writes them, give the workspace's
    /// version to the script's reader. It needs no toolchain, so it runs
    /// where gp self check skips its module build.
    #[test]
    fn the_kits_manifests_give_the_hook_crate_its_version() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let ext = browser_manifest(&root.join("crates/gp-ext-game/Cargo.toml")).unwrap();
        assert!(ext.contains("[package.version]"), "{ext}");
        let root_toml = read_table(&root.join("Cargo.toml")).unwrap();
        let version = root_toml["workspace"]["package"]["version"]
            .as_str()
            .unwrap()
            .to_owned();
        let ws = toml::to_string(&root_toml).unwrap();
        assert_eq!(hashing::package_version(&ext, &ws), version);
    }

    /// The tuning build is fast because no crate is optimized with another
    /// and its output is kept apart; the module that is scored and shipped
    /// keeps its own settings (GitHub issue 332).
    #[test]
    fn a_tuning_build_never_optimizes_the_crates_as_one_program() {
        let of = |m: Make| m.profile().join(" ");
        assert!(of(Make::Tuning).contains("lto=\"off\""));
        assert!(of(Make::Release).contains("lto=true"));
        assert!(of(Make::Release).contains("codegen-units=1 "));
        // What could change play is the same in both.
        assert!(
            Make::Tuning.profile()[1] == Make::Release.profile()[1]
                && Make::Tuning.profile()[3..] == Make::Release.profile()[3..]
        );
        assert_ne!(Make::Tuning.target(), Make::Release.target());
    }

    fn wasm_with(data: &[u8]) -> Vec<u8> {
        let mut w = b"\0asm\x01\0\0\0".to_vec();
        // A custom section named "n" holding `abc`, then one active segment.
        w.extend([0, 5, 1, b'n', b'a', b'b', b'c']);
        let mut seg = vec![1, 0, 0x41, 0, 0x0b, data.len() as u8];
        seg.extend(data);
        w.push(11);
        w.push(seg.len() as u8);
        w.extend(seg);
        w
    }

    #[test]
    fn data_parts_reads_segments_and_custom_sections() {
        let w = wasm_with(b"hello");
        let parts = data_parts(&w).unwrap();
        assert_eq!(parts[0].1, b"abc");
        assert_eq!(parts[1].1, b"hello");
    }

    #[test]
    fn data_parts_refuses_a_cut_file_and_other_files() {
        let w = wasm_with(b"hello");
        assert!(data_parts(&w[..w.len() - 2]).is_err());
        assert!(data_parts(b"not wasm").is_err());
    }

    fn crate_with(toml_text: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("Cargo.toml"), toml_text).unwrap();
        d
    }

    /// What the sandbox lets a build reach: its work folder, and not a file
    /// beside it in the home folder, nor the network.
    #[test]
    fn the_sandbox_reads_only_its_folder_and_has_no_network() {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let outer = tempfile::tempdir_in(&home).unwrap();
        let outer = outer.path().canonicalize().unwrap();
        let work = outer.join("work");
        fs::create_dir_all(&work).unwrap();
        let toolchain = outer.join("toolchain");
        fs::create_dir_all(&toolchain).unwrap();
        fs::write(work.join("inside"), "yes").unwrap();
        fs::write(outer.join("outside"), "secret").unwrap();
        let try_it = |program: &str, arg: &str| {
            sandboxed_program(&work, &toolchain, Path::new(program), &[arg])
                .unwrap()
                .output()
                .unwrap()
        };
        let cat = "/bin/cat";
        let inside = try_it(cat, work.join("inside").to_str().unwrap());
        assert!(inside.status.success(), "{inside:?}");
        assert_eq!(inside.stdout, b"yes");
        let outside = try_it(cat, outer.join("outside").to_str().unwrap());
        assert!(
            !outside.status.success(),
            "read a file outside: {outside:?}"
        );
        let net = try_it("/usr/bin/curl", "https://example.com/");
        assert!(!net.status.success(), "reached the network: {net:?}");
    }

    const OK: &str = "[package]\nname = \"x\"\n[dependencies]\ngp-sim = { path = \"../gp-sim\" }\n";

    #[test]
    fn a_plain_hook_crate_passes() {
        assert!(hook_rules(crate_with(OK).path()).unwrap().is_empty());
    }

    #[test]
    fn each_broken_rule_is_named() {
        for (extra, word) in [
            ("reqwest = \"1\"\n", "reqwest"),
            ("[build-dependencies]\ncc = \"1\"\n", "build dependencies"),
            (
                "[target.'cfg(unix)'.dependencies]\nlibc = \"1\"\n",
                "target-specific",
            ),
            ("[lib]\nproc-macro = true\n", "proc macro"),
        ] {
            let bad = hook_rules(crate_with(&format!("{OK}{extra}")).path()).unwrap();
            assert!(bad.iter().any(|b| b.contains(word)), "{extra}: {bad:?}");
        }
        let d = crate_with(OK);
        fs::write(d.path().join("build.rs"), "fn main() {}").unwrap();
        assert!(hook_rules(d.path()).unwrap()[0].contains("build script"));
    }
}
