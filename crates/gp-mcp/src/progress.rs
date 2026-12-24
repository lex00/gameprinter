//! A long command's own account of its progress (GitHub issue 386).
//!
//! gp_run gives each command it runs a file to say it in ([`FILE_ENV`]). A
//! command that works through a list holds a [`Progress`] while it does and
//! says each thing it finishes; gp_run ends one that then says nothing new
//! for as long as it promised ([`Watch`]). The same words again are no
//! progress. A command that holds none, or has let it go, has only its time
//! limit: silence alone is no sign of a hang (a build prints nothing for
//! minutes).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// Names the file, in the environment of a command gp_run runs.
pub const FILE_ENV: &str = "GP_PROGRESS";

/// How long a command may go without a new word when its items are short.
pub const FEW_MINUTES: Duration = Duration::from_secs(300);

/// Held by a command while it works through its list; let go (dropped), it
/// promises nothing more.
pub struct Progress {
    file: Option<PathBuf>,
    within: Duration,
}

impl Progress {
    /// Starts the account: from now on a new word comes within `within`.
    /// Does nothing outside gp_run.
    pub fn start(within: Duration) -> Self {
        let file = std::env::var_os(FILE_ENV)
            .filter(|f| !f.is_empty())
            .map(PathBuf::from);
        Self::in_file(file, within)
    }

    fn in_file(file: Option<PathBuf>, within: Duration) -> Self {
        let p = Progress { file, within };
        p.at("nothing finished yet");
        p
    }

    /// Says what is done now ("3 of 7 clips").
    pub fn at(&self, says: &str) {
        if let Some(f) = &self.file {
            let v = json!({"says": says, "within_ms": self.within.as_millis() as u64});
            let _ = crate::whole::write(f, v.to_string());
        }
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        if let Some(f) = &self.file {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// A command that made no progress for as long as it promised.
#[derive(Debug, Clone, PartialEq)]
pub struct Stall {
    /// The last thing it said.
    pub says: String,
    /// How long ago, in seconds.
    pub seconds: u64,
}

/// Reads a running command's account.
pub(crate) struct Watch {
    file: PathBuf,
    last: Option<String>,
    since: Instant,
    looked: Option<Instant>,
}

impl Watch {
    /// How often the file is read.
    const EVERY: Duration = Duration::from_millis(500);

    pub(crate) fn new(file: &Path) -> Self {
        Watch {
            file: file.to_owned(),
            last: None,
            since: Instant::now(),
            looked: None,
        }
    }

    /// The stall, once the command's last new word is older than it
    /// promised the next by.
    pub(crate) fn stalled(&mut self) -> Option<Stall> {
        if self.looked.is_some_and(|t| t.elapsed() < Self::EVERY) {
            return None;
        }
        self.looked = Some(Instant::now());
        let now = std::fs::read_to_string(&self.file).ok();
        if now != self.last {
            self.last = now;
            self.since = Instant::now();
            return None;
        }
        let v: Value = serde_json::from_str(self.last.as_deref()?).ok()?;
        let within = Duration::from_millis(v["within_ms"].as_u64()?);
        (self.since.elapsed() >= within).then(|| Stall {
            says: v["says"].as_str().unwrap_or("").to_owned(),
            seconds: self.since.elapsed().as_secs(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// New words keep a command going, the same ones don't, and one that
    /// has let its account go has promised nothing.
    #[test]
    fn a_command_stalls_by_its_own_words() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("p.json");
        let mut w = Watch::new(&f);
        let mut look = |within: &Progress, words: &str| {
            within.at(words);
            w.looked = None;
            w.stalled()
        };
        let p = Progress::in_file(Some(f.clone()), Duration::ZERO);
        assert_eq!(look(&p, "1 of 3"), None);
        assert_eq!(look(&p, "2 of 3"), None);
        assert_eq!(look(&p, "2 of 3").unwrap().says, "2 of 3");
        let long = Progress::in_file(Some(f.clone()), FEW_MINUTES);
        assert_eq!(look(&long, "2 of 3"), None);
        assert_eq!(look(&long, "2 of 3"), None);
        drop(p);
        w.looked = None;
        assert_eq!((w.stalled(), f.exists()), (None, false));
        w.looked = None;
        assert_eq!(w.stalled(), None);
    }
}
