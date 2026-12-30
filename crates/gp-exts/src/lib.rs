//! The hook crates the tool's own builds run, by model. It holds only the
//! tests' own hooks: the demo hook, and the scratch games' (scratch/own_rule;
//! scratch/aim, which is played with a stick and a pointer; and
//! scratch/trail, whose hook keeps a list in the game's own block: whole game
//! packages whose hook crates are also built into modules, so the same
//! code runs both ways and the two are compared). A game's hook crate lives with the game, and the page's build
//! is given one as a build input in phase 2.1.

#[path = "../scratch/aim/ext/src/lib.rs"]
mod aim;
#[path = "../scratch/cheer/ext/src/lib.rs"]
mod cheer;
mod demo;
#[path = "../scratch/glide/ext/src/lib.rs"]
mod glide;
#[cfg(test)]
mod hashing;
#[path = "../scratch/own_rule/ext/src/lib.rs"]
mod own_rule;
#[path = "../scratch/routine/ext/src/lib.rs"]
mod routine;
#[path = "../scratch/station/ext/src/lib.rs"]
mod station;
#[path = "../scratch/trail/ext/src/lib.rs"]
mod trail;
#[path = "../scratch/words/ext/src/lib.rs"]
mod words;

use gp_sim::Exts;

include!(concat!(env!("OUT_DIR"), "/hashes.rs"));

/// One model's hooks: the model's `model.name`, the key of its crate in
/// the build's hash table (the template directory's name), and the crate's
/// registry.
pub struct Entry {
    pub model: &'static str,
    pub key: &'static str,
    pub exts: fn() -> Exts,
}

/// Every model with hooks.
pub const ENTRIES: &[Entry] = &[
    Entry {
        model: "hooks_demo",
        key: "demo",
        exts: demo::exts,
    },
    Entry {
        model: "own_rule",
        key: "own_rule",
        exts: own_rule::exts,
    },
    Entry {
        model: "aim",
        key: "aim",
        exts: aim::exts,
    },
    Entry {
        model: "trail",
        key: "trail",
        exts: trail::exts,
    },
    Entry {
        model: "cheer",
        key: "cheer",
        exts: cheer::exts,
    },
    Entry {
        model: "words",
        key: "words",
        exts: words::exts,
    },
    Entry {
        model: "glide",
        key: "glide",
        exts: glide::exts,
    },
    Entry {
        model: "station",
        key: "station",
        exts: station::exts,
    },
    Entry {
        model: "routine",
        key: "routine",
        exts: routine::exts,
    },
];

/// The scratch game's folder in a checkout, from the checkout's top: a
/// game with its own hook code and no ROM, for the tests and `just check`.
pub const SCRATCH: &str = "crates/gp-exts/scratch/own_rule";

/// A model's hooks and the label recordings store for them.
pub struct Hooks {
    pub exts: Exts,
    /// The crate's path, its version and the first 12 hex digits of its
    /// code's hash, such as `templates/rooftop-ntsc-prg0/ext 0.1.0 1f2e3d4c5b6a`.
    pub label: String,
}

/// The hooks registered for a model, by its `model.name`.
pub fn for_model(model: &str) -> Option<Hooks> {
    // The page's build names the models its hook crate runs.
    if option_env!("GP_HOOK_MODELS").is_some_and(|m| m.split(',').any(|x| x == model)) {
        let (_, path, version, hash) = CRATES.iter().find(|c| c.0 == "game")?;
        return Some(Hooks {
            exts: gp_ext_game::exts(),
            label: format!("{path} {version} {}", &hash[..12]),
        });
    }
    let e = ENTRIES.iter().find(|e| e.model == model)?;
    let label = CRATES
        .iter()
        .find(|c| c.0 == e.key)
        .map(|(_, path, version, hash)| format!("{path} {version} {}", &hash[..12]))
        .unwrap_or_else(|| {
            panic!(
                "gp-exts: model `{}` has no hook crate `{}` hashed (crates/gp-exts/src/lib.rs)",
                e.model, e.key
            )
        });
    Some(Hooks {
        exts: (e.exts)(),
        label,
    })
}

/// A model's hooks and their label, or no hooks and an empty label for a
/// model with no hook crate: what the interpreter in gp runs and what its
/// recordings store.
pub fn registry(model: &str) -> (Exts, String) {
    match for_model(model) {
        Some(h) => (h.exts, h.label),
        None => (Exts::new(), String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_hooks_are_registered_with_a_label() {
        let h = for_model("hooks_demo").unwrap();
        assert!(h.exts.contains_key("demo_turn"));
        assert!(h.label.starts_with("gp-exts demo "), "{}", h.label);
        assert_eq!(h.label.split(' ').next_back().unwrap().len(), 12);
        assert!(for_model("mosshop").is_none());
    }

    /// Each scratch game's model names the hook its crate has, and the
    /// model's name is its row's.
    #[test]
    fn the_scratch_games_name_their_own_hooks() {
        for name in [
            "own_rule", "aim", "trail", "cheer", "words", "glide", "station", "routine",
        ] {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("scratch")
                .join(name);
            let model = std::fs::read_to_string(dir.join("model.toml")).unwrap();
            assert!(model.contains(&format!("name = \"{name}\"")));
            let h = for_model(name).unwrap();
            for hook in h.exts.keys() {
                assert!(model.contains(&format!("ext = \"{hook}\"")), "{hook}");
            }
            let label = format!("gp-exts {name} ");
            assert!(h.label.starts_with(&label), "{}", h.label);
        }
    }

    /// Every row names a crate build.rs hashed, and every hook crate under
    /// templates/ has a row.
    #[test]
    fn rows_and_hook_crates_match() {
        for e in ENTRIES {
            assert!(
                CRATES.iter().any(|c| c.0 == e.key),
                "{} has no crate",
                e.key
            );
        }
        for c in CRATES {
            assert!(ENTRIES.iter().any(|e| e.key == c.0), "{} has no row", c.1);
        }
        // A template's row names the model its model.toml names, or the
        // model of a template derived from it (template.toml's [derive]).
        let templates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates");
        let name_of = |dir: &std::path::Path| {
            let text = std::fs::read_to_string(dir.join("model.toml")).unwrap();
            text.lines()
                .find_map(|l| l.strip_prefix("name = "))
                .map(|v| v.trim_matches('"').to_owned())
                .unwrap()
        };
        for e in ENTRIES.iter().filter(|e| {
            ![
                "demo", "own_rule", "aim", "trail", "cheer", "words", "glide", "station", "routine",
            ]
            .contains(&e.key)
        }) {
            let own = name_of(&templates.join(e.key));
            let derived = std::fs::read_dir(&templates).unwrap().flatten().any(|d| {
                let manifest =
                    std::fs::read_to_string(d.path().join("template.toml")).unwrap_or_default();
                manifest.contains(&format!("from = \"../{}\"", e.key))
                    && name_of(&d.path()) == e.model
            });
            assert!(
                own == e.model || derived,
                "templates/{}: {} isn't {}",
                e.key,
                own,
                e.model
            );
        }
    }

    #[test]
    fn the_hash_covers_code_and_nothing_else() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_owned();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"x\"\nversion = \"0.2.0\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
        let hash = || hashing::hook_hash(&dir, &hashing::hook_files(&dir));
        let first = hash();
        std::fs::write(dir.join(".DS_Store"), "junk").unwrap();
        std::fs::write(dir.join("src/.lib.rs.swp"), "junk").unwrap();
        std::fs::write(dir.join("notes.txt"), "junk").unwrap();
        assert_eq!(hash(), first, "untracked files leave the hash alone");
        std::fs::write(dir.join("src/lib.rs"), "pub fn b() {}\n").unwrap();
        assert_ne!(hash(), first, "a code change changes it");
        assert_eq!(
            hashing::package_version(
                "[package]\nversion.workspace = true\n[dependencies.y]\nversion = \"9\"\n",
                "[workspace.package]\nversion = \"0.1.0\"\n"
            ),
            "0.1.0"
        );
        // The module kit's manifests say the same thing as a table.
        assert_eq!(
            hashing::package_version(
                "[package]\nname = \"x\"\n\n[package.rust-version]\nworkspace = true\n\n[package.version]\nworkspace = true\n",
                "[workspace.package]\nversion = \"0.1.0\"\n"
            ),
            "0.1.0"
        );
    }
}
