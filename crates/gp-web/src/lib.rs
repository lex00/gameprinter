//! The model interpreter as a browser preview, for Milestone 3's playable
//! web build (docs/web.md).
//!
//! [`Preview`] holds one running model, loaded from a model bundle (the
//! bytes `gp record --model` stores), and steps it a frame at a time. Built
//! for `wasm32-unknown-unknown`, the [`abi`] module exports it to
//! JavaScript as a handful of plain functions over linear memory, with no
//! bindings generator, so the module needs no JavaScript glue beyond
//! `scripts/web/page/preview.js`.

use std::fmt::Write as _;

use gp_interp::Interp;
use gp_interp::lifted::Bundle;
use gp_runtime::InputFrame;

/// A running model, and what it shows: the presentation, once loaded,
/// and its animation state, stepped after every frame.
pub struct Preview {
    interp: Interp,
    /// The sound offset in ms ([`Preview::set_sound_offset`]).
    sound_offset_ms: i32,
    /// The hooks' label, as `gp` records it (`gp_exts::registry`), empty
    /// for a model with no hook crate.
    hooks: String,
    present: Option<gp_present::Present>,
    anim: gp_present::Animator,
    /// The picture options (`gp_present::view`) and their memory.
    viewer: gp_present::view::Viewer,
    sound: Option<Sound>,
    /// The rewind ring, the runtime shell standard's (`gp_present::shell`,
    /// docs/shell.md): it keeps nothing until [`Preview::ring_reset`] gives
    /// the frame rate.
    ring: gp_present::shell::Ring,
    /// Whether the last tick started a level, so the shell autosaves
    /// (`gp_present::shell::autosaves`).
    autosave_due: bool,
    /// A large-art look's rules (`gp_present::art`) as loaded, and
    /// resolved against the presentation; None draws the scene as it is.
    art_text: Option<String>,
    art: Option<gp_present::art::Art>,
    /// The look's font files as given ([`Preview::set_font`]), by name, and
    /// the scale the page draws at ([`Preview::set_canvas`]): kept for the
    /// look resolved again.
    fonts: Vec<(String, gp_present::font::Font)>,
    canvas: Option<u32>,
    /// The level pictures' pixels the look's stages were built from
    /// (picture, width, height, RGBA), kept to build them again when the
    /// presentation is loaded afresh.
    stage_px: Vec<(u32, usize, usize, Vec<[u8; 4]>)>,
    /// What the large-art look keeps from frame to frame.
    painter: gp_present::art::Painter,
    /// The regions of the stage the game's level kit names (preview.json's
    /// `regions`), given to every large-art look as it is resolved
    /// ([`Preview::set_regions`]).
    regions: Vec<gp_present::art::Region>,
    /// The start rules of the look's scenes (`#+ scene_when`), when the
    /// page gave some ([`Preview::set_scene_rules`]), with the game frame
    /// they were last tested on and the scene they say starts now, until
    /// the page asks ([`Preview::scene_due`]). Presentation only: they
    /// read the counters after a tick and write nothing the game reads.
    starter: gp_present::scene::Starter,
    starter_at: Option<u64>,
    scene_due: Option<String>,
    /// The counters the model keeps from one play to the next (feature
    /// `counter.kept`, docs/shell.md "High scores"), which the page keeps
    /// in its storage: a reset leaves them as they are.
    kept: gp_present::shell::Kept,
}

/// The model's sound, played live: the cues say what plays when, gp-sound's
/// player writes the APU registers and its synthesizer makes the samples,
/// the same code and numbers the Bevy build's WAV files were rendered with
/// (docs/sound.md, "Playback"). A model whose hooks keep a game's sound
/// driver as state gives the register writes itself ([`gp_sim::ext::hook_apu`]):
/// once a frame has any, those play and the cues' player stands down.
pub struct Sound {
    cues: gp_present::sound::Cues,
    director: gp_present::sound::Director,
    player: gp_sound::player::Player,
    synth: gp_sound::synth::Synth,
    /// Whether the hooks have given APU writes.
    driven: bool,
    /// A theme's sound per role (`gp_present::sound::RolePlayer`, the code
    /// the Bevy build plays it with): while it holds any, the model's own
    /// sound is silent and the hooks' APU writes aren't worked out.
    pub roles: gp_present::sound::RolePlayer,
    /// The last frame's samples, 16-bit mono at
    /// [`gp_sound::synth::SAMPLE_RATE`].
    pub samples: Vec<i16>,
}

impl Sound {
    /// Reads `assets/sound.json` (`gp_look::sound::web_bundle`).
    pub fn load(text: &str) -> Result<Self, String> {
        let v: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("sound.json: {e}"))?;
        let cues =
            gp_present::sound::Cues::read(v["cues"].as_str().ok_or("sound.json has no cues")?)?;
        let mut sets = Vec::new();
        if let Some(o) = v["sets"].as_object() {
            for (slot, set) in o {
                let set = gp_sound::song::SongSet::parse(&set.to_string())?;
                sets.push((slot.clone(), set));
            }
        }
        let refs: Vec<(String, &gp_sound::song::SongSet)> =
            sets.iter().map(|(k, s)| (k.clone(), s)).collect();
        let set = gp_sound::song::SongSet::merged(&refs);
        let synth = gp_sound::synth::Synth::new(
            set.region,
            gp_sound::synth::SAMPLE_RATE,
            set.samples.clone(),
        );
        let mut roles = gp_present::sound::RolePlayer::new(&cues);
        // Which take of each role started when, for the page's checks
        // (`gp_sound_role_log`).
        roles.keep_log = true;
        Ok(Self {
            roles,
            cues,
            director: gp_present::sound::Director::new(),
            player: gp_sound::player::Player::new(set),
            synth,
            driven: false,
            samples: Vec::new(),
        })
    }

    /// Sets a sound role's file (a 16-bit PCM WAV); false when the cues
    /// have no such role.
    pub fn set_role(&mut self, role: &str, wav: &[u8]) -> Result<bool, String> {
        let s = gp_present::sound::read_wav(wav)?;
        Ok(self.roles.set(&self.cues, role, s))
    }

    /// Sets take `take` of a sound role (1 is its own file, `set_role`'s;
    /// a large-art look's `sound/takes/<role>.<take>.wav` the others):
    /// each start of the role plays its next take in turn. False when the
    /// cues have no such role.
    pub fn set_role_take(&mut self, role: &str, take: u32, wav: &[u8]) -> Result<bool, String> {
        let s = gp_present::sound::read_wav(wav)?;
        Ok(self.roles.set_take(&self.cues, role, take, s))
    }

    /// Steps after a tick with its events and the hooks' APU writes for
    /// it: the cues, then one frame of register writes and its samples.
    pub fn step(
        &mut self,
        world: &gp_sim::World,
        events: &[gp_sim::systems::Event],
        hooks: &[(u8, u8)],
    ) {
        if self.roles.is_on() {
            self.samples = self
                .roles
                .frame(&self.cues, world, gp_present::sound::ROLE_FRAME);
            return;
        }
        if !hooks.is_empty() {
            self.driven = true;
        }
        if self.driven {
            let w: Vec<(u32, u8, u8)> = hooks.iter().map(|&(r, v)| (0, r, v)).collect();
            self.samples = self.synth.frame(&w);
            return;
        }
        let c = self.director.step(&self.cues, world, events);
        if let Some(m) = c.music {
            self.player.play_music(m.as_deref());
        }
        for e in c.sfx {
            self.player.play_effect(&e);
        }
        let w = self.player.frame();
        self.samples = self.synth.frame(&w);
    }
}

/// A model bundle in a profile (docs/model.md, "Profiles"): the base
/// bundle's model with the switches `name` turns on, from the text of the
/// model's `profiles.toml`, and the same assets. `retro` is the bundle as
/// it is. Any set of switches works, such as `more_lives+no_timer`, so the
/// page needs no bundle for each. A value's number out of its range, as a
/// setting kept before the range changed has, is held to it.
pub fn profile_bundle(bundle: &[u8], profiles: &str, name: &str) -> Result<Vec<u8>, String> {
    let b = Bundle::from_bytes(bundle)?;
    let p = gp_model::profile::Profiles::parse(profiles)?;
    let m = p.apply(&b.parse_model()?, &p.hold(name))?;
    Ok(Bundle::new(&m, b.assets).to_bytes())
}

/// A profile's name as it is played: each value's number moved to the
/// nearest its range takes ([`profile_bundle`]). The page compares it with
/// the name a link asked for, to say when a number was held.
pub fn profile_held(profiles: &str, name: &str) -> Result<String, String> {
    Ok(gp_model::profile::Profiles::parse(profiles)?.hold(name))
}

/// What a save record is to a game played in `profile`, before it is
/// loaded: Ok(None) when it is of the same profile, Ok(Some) with the
/// save's own profile when that is another mode or set of switches, which
/// the page starts the game again in, and the sentence for the player when
/// it doesn't load: another game's, an older record, or one made with a
/// value at another number ([`gp_sim::save::OTHER_VALUES`]).
pub fn save_profile(bytes: &[u8], model: &str, profile: &str) -> Result<Option<String>, String> {
    use gp_sim::save::{OTHER_BUILD, OTHER_GAME, OTHER_VALUES, Record, VERSION, values};
    let r = Record::read(bytes)?;
    // Another game or an older record is refused before the profile is
    // looked at: switching profile wouldn't make it load.
    if r.model != model {
        return Err(OTHER_GAME.to_owned());
    }
    if r.version != VERSION {
        return Err(OTHER_BUILD.to_owned());
    }
    if values(&r.profile) != values(profile) {
        return Err(OTHER_VALUES.to_owned());
    }
    Ok((r.profile != profile).then_some(r.profile))
}

/// The settings screen over a game running in `profile`, from the text of
/// the model's `profiles.toml`. A number out of its value's range opens at
/// the one it is held to ([`profile_bundle`]).
pub fn settings_screen(
    profiles: &str,
    profile: &str,
) -> Result<gp_present::settings::Screen, String> {
    let held = gp_model::profile::Profiles::parse(profiles)?.hold(profile);
    Ok(gp_present::settings::Screen::open(
        settings_catalog(profiles)?,
        &held,
    ))
}

/// The standard settings screen's catalog (docs/settings.md) from the text
/// of the model's `profiles.toml`: every group and switch with its
/// description, and the presets. The preview draws the screen with the
/// same `gp_present::settings` code as the generated game.
pub fn settings_catalog(profiles: &str) -> Result<gp_present::settings::Catalog, String> {
    use gp_present::settings as standard;
    let p = gp_model::profile::Profiles::parse(profiles)?;
    Ok(standard::Catalog {
        groups: p
            .groups
            .iter()
            .map(|g| standard::Group {
                title: g.heading().to_owned(),
                description: g.description.clone().unwrap_or_default(),
                switches: g
                    .switches
                    .iter()
                    .map(|s| standard::Switch {
                        name: s.name.clone(),
                        description: s.description.clone(),
                    })
                    .collect(),
                values: g
                    .values
                    .iter()
                    .map(|v| standard::Value {
                        name: v.name.clone(),
                        description: v.description.clone(),
                        choices: v.choices().map(|n| n.to_string()).collect(),
                        start: v.choices().position(|n| n == v.start).unwrap_or(0),
                    })
                    .collect(),
            })
            .collect(),
        presets: p
            .presets
            .iter()
            .map(|(name, pr)| standard::Preset {
                name: name.clone(),
                description: pr.description.clone().unwrap_or_default(),
                switches: p.resolve(name).unwrap_or_else(|_| pr.switches.clone()),
            })
            .collect(),
    })
}

/// A key of the settings screen by the number `gp_settings_key` takes: 0
/// up, 1 down, 2 left, 3 right, 4 choose, 5 back, 6 the settings key.
pub fn settings_key(code: u32) -> Option<gp_present::settings::Key> {
    use gp_present::settings::Key;
    Some(match code {
        0 => Key::Up,
        1 => Key::Down,
        2 => Key::Left,
        3 => Key::Right,
        4 => Key::Choose,
        5 => Key::Back,
        6 => Key::Open,
        _ => return None,
    })
}

impl Preview {
    /// Compiles the model in a bundle and powers it on, with the `ext`
    /// hooks `gp` registers for its model (crates/gp-exts), so the preview
    /// runs the same hooks as the native interpreter that scores it. A
    /// model naming a hook this build has no crate for is refused, as
    /// `gp interp run` refuses it: its entities would do only what their
    /// components say, and nothing would say so.
    pub fn load(bundle: &[u8]) -> Result<Self, String> {
        let bundle = Bundle::from_bytes(bundle)?;
        let model = bundle.parse_model()?;
        let interp = Interp::load(&model, &bundle.assets)?;
        let names: Vec<String> = model
            .counters
            .iter()
            .filter(|(_, c)| c.kept)
            .map(|(n, _)| n.clone())
            .collect();
        let kept = gp_present::shell::Kept::of(interp.spec(), &names)?;
        let (exts, hooks) = gp_exts::registry(&interp.spec().name);
        let interp = interp
            .with_exts(std::sync::Arc::new(exts))
            .keeping_on_reset(kept.counters().to_vec());
        let missing = interp.ext_hooks();
        if !missing.is_empty() {
            return Err(format!(
                "this build of `{}` is missing part of the game's own code ({}). It plays once the game is built again",
                interp.spec().name,
                missing.join(", ")
            ));
        }
        Ok(Self {
            interp,
            sound_offset_ms: 0,
            hooks,
            present: None,
            anim: gp_present::Animator::new(),
            viewer: gp_present::view::Viewer::default(),
            sound: None,
            ring: gp_present::shell::Ring::new(gp_present::shell::REWIND_EVERY, 0),
            autosave_due: false,
            art_text: None,
            art: None,
            fonts: Vec::new(),
            canvas: None,
            stage_px: Vec::new(),
            painter: gp_present::art::Painter::new(),
            regions: Vec::new(),
            starter: gp_present::scene::Starter::default(),
            starter_at: None,
            scene_due: None,
            kept,
        })
    }

    /// The storage name the model's kept counters are kept under
    /// (`gp_present::shell::Kept::file`), or None when it keeps none.
    pub fn kept_file(&self) -> Option<String> {
        (!self.kept.is_empty()).then(|| self.kept.file(self.interp.spec()))
    }

    /// The kept counters' values now, as their file holds them; empty when
    /// the model keeps none.
    pub fn kept_text(&self) -> String {
        self.kept.text(self.interp.spec(), self.interp.world())
    }

    /// Puts kept values back (`gp_present::shell::Kept::apply`): the page
    /// does it at the game's start, before the first frame, and after it
    /// puts a state back, so a load never takes a high score away. Returns
    /// how many counters were set.
    pub fn kept_load(&mut self, text: &str) -> usize {
        let (spec, world) = self.interp.spec_and_world_mut();
        self.kept.apply(spec, world, text)
    }

    /// The game's start as the page's shell does it, with its storage
    /// (`gp_present::shell::Kept::start`): the values it starts with.
    pub fn kept_start(
        &mut self,
        settings: gp_present::shell::Settings,
        store: &mut dyn gp_present::shell::Storage,
    ) -> String {
        let (spec, world) = self.interp.spec_and_world_mut();
        self.kept.start(spec, world, settings, store)
    }

    /// After a frame, as the page's shell does it
    /// (`gp_present::shell::Kept::keep`): true when the values were written.
    pub fn kept_keep(
        &self,
        settings: gp_present::shell::Settings,
        last: &mut String,
        store: &mut dyn gp_present::shell::Storage,
    ) -> Result<bool, String> {
        self.kept.keep(
            self.interp.spec(),
            self.interp.world(),
            settings,
            last,
            store,
        )
    }

    /// Puts every kept counter back at its start: the high scores cleared.
    pub fn kept_clear(&mut self) {
        let (spec, world) = self.interp.spec_and_world_mut();
        self.kept.clear(spec, world);
    }

    /// Empties the rewind ring and sizes it for the standard's seconds at
    /// `rate` frames a second (`gp_present::shell::Ring::standard`).
    pub fn ring_reset(&mut self, rate: f64) {
        self.ring = gp_present::shell::Ring::standard(rate);
    }

    /// Empties the rewind ring: after a load, or a restart in other
    /// settings.
    pub fn ring_clear(&mut self) {
        self.ring.clear();
    }

    /// Keeps the game's state in the rewind ring when the standard's step
    /// says so. Called after each frame.
    pub fn ring_note(&mut self) {
        self.ring.note(self.interp.world(), "");
    }

    /// Puts back the newest state in the ring before this frame, as one
    /// step of held rewind. False when the ring has none.
    pub fn ring_back(&mut self) -> Result<bool, String> {
        match self.ring.back(self.interp.world().frame) {
            Some(s) => self.load_state(&s.state).map(|()| true),
            None => Ok(false),
        }
    }

    /// Whether the last tick started a level: the shell's autosave policy
    /// (`gp_present::shell::autosaves`), which writes slot 0 then.
    pub fn autosave_due(&self) -> bool {
        self.autosave_due
    }

    /// A save slot's line for the settings screen's Saves line, from what
    /// the page's storage keeps: the record, if any, and when it was saved.
    /// `profile` is the one the page runs the game in: a record of it with
    /// another digest is from another version.
    pub fn slot_line(
        &self,
        slot: usize,
        bytes: Option<&[u8]>,
        saved_at: Option<u64>,
        profile: &str,
    ) -> gp_present::shell::SlotLine {
        let digest = self.spec_digest();
        let mut line = gp_present::shell::SlotLine::read(
            slot,
            bytes,
            saved_at,
            self.model(),
            Some((profile, &digest)),
            Some(self.interp.spec()),
        );
        // The digest is the model's: a save whose block another version of
        // the game's own code wrote is told by the block.
        if let Some(s) = &mut line.save
            && s.refused.is_none()
            && let Some(r) = bytes.and_then(|b| gp_sim::save::Record::read(b).ok())
            && let Ok(w) = gp_sim::World::from_canonical(self.interp.spec(), &r.state)
            && gp_sim::block::check(&w, self.interp.exts()).is_err()
        {
            s.refused = Some(gp_sim::save::OTHER_CODE);
        }
        line
    }

    /// The hooks' label, as `gp` records it: the crate's path, version and
    /// code hash, or empty for a model without hooks.
    pub fn hooks(&self) -> &str {
        &self.hooks
    }

    /// Loads the model's sound (`assets/sound.json`), for [`Preview::audio`].
    pub fn load_sound(&mut self, text: &str) -> Result<(), String> {
        self.sound = Some(Sound::load(text)?);
        Ok(())
    }

    /// Sets a theme's sound for a role (a 16-bit PCM WAV file), played on
    /// the role's cue in place of the model's own sound.
    pub fn set_sound_role(&mut self, role: &str, wav: &[u8]) -> Result<bool, String> {
        match &mut self.sound {
            Some(s) => s.set_role(role, wav),
            None => Err("no sound is loaded".into()),
        }
    }

    /// Sets a further take of a sound role ([`Sound::set_role_take`]).
    pub fn set_sound_role_take(
        &mut self,
        role: &str,
        take: u32,
        wav: &[u8],
    ) -> Result<bool, String> {
        match &mut self.sound {
            Some(s) => s.set_role_take(role, take, wav),
            None => Err("no sound is loaded".into()),
        }
    }

    /// Each start of a sound role so far, a line each: `FRAME ROLE TAKE`
    /// (`gp_present::sound::RolePlayer::log_text`).
    pub fn sound_role_log(&self) -> String {
        self.sound
            .as_ref()
            .map(|s| s.roles.log_text())
            .unwrap_or_default()
    }

    /// Takes every role's sound away: the model's own sound plays again.
    pub fn clear_sound_roles(&mut self) {
        if let Some(s) = &mut self.sound {
            s.roles.clear();
        }
    }

    /// The last frame's samples, empty without sound.
    pub fn audio(&self) -> &[i16] {
        self.sound.as_ref().map_or(&[], |s| &s.samples)
    }

    /// The sound requests the hooks made on the last frame, each the latch
    /// and the byte ([`gp_sim::ext::hook_sound_requests`]): what an arcade
    /// game's page feeds the board's sound CPU.
    pub fn sound_requests(&self) -> Vec<(u8, u8)> {
        gp_sim::ext::hook_sound_requests(
            self.interp.spec(),
            self.interp.world(),
            self.interp.exts(),
        )
    }

    /// Loads the presentation `gp gen bevy` and `gp-web-prep` write
    /// (`assets/present.txt`), for [`Preview::scene`].
    pub fn load_present(&mut self, text: &str) -> Result<(), String> {
        let p = gp_present::text::read(text)?;
        // A large-art look loaded before stays, resolved against this
        // presentation (a restart in new settings loads it afresh).
        let mut art = match &self.art_text {
            Some(t) => Some(gp_present::art::Art::new(
                gp_present::art::ArtRules::read(t)?,
                &p,
            )?),
            None => None,
        };
        if let Some(a) = &mut art {
            a.canvas = self.canvas;
            for (name, font) in &self.fonts {
                a.set_font(name, font.clone())?;
            }
            a.set_regions(&p, &self.regions);
            for (pic, w, h, px) in &self.stage_px {
                a.build_stage(&p, *pic, *w, *h, px)?;
            }
        }
        self.present = Some(p);
        self.art = art;
        self.painter = gp_present::art::Painter::new();
        self.anim = gp_present::Animator::new();
        Ok(())
    }

    /// Loads a large-art look's rules (`gp_present::art`, the file its
    /// `look.txt` names with `art`), after the presentation; an empty text
    /// takes them away. Returns the art files, in the numbers
    /// [`Preview::art_frame`] names them by, as JSON.
    pub fn load_art(&mut self, text: &str) -> Result<String, String> {
        self.stage_px.clear();
        self.fonts.clear();
        if text.trim().is_empty() {
            self.art_text = None;
            self.art = None;
            return Ok(r#"{"files": [], "stages": []}"#.into());
        }
        let p = self.present.as_ref().ok_or("no presentation loaded")?;
        let mut art = gp_present::art::Art::new(gp_present::art::ArtRules::read(text)?, p)?;
        art.set_regions(p, &self.regions);
        art.canvas = self.canvas;
        let scenes: Vec<serde_json::Value> = art
            .rules
            .scenes
            .iter()
            .map(|s| serde_json::json!([s.name, s.file, s.settings]))
            .collect();
        let mut out = serde_json::json!({
            "files": art.files, "stages": art.stage_levels(p), "scenes": scenes
        });
        // Where the page makes the levels' own pictures clear (`clearSky`,
        // art-depth.js), only of a look that says so.
        let skies: Vec<serde_json::Value> = (art.skies(p).iter())
            .map(|s| serde_json::json!([s.pic, s.color, s.boxes]))
            .collect();
        if !skies.is_empty() {
            out["skies"] = skies.into();
        }
        // The font files, only of a look that has some.
        let fonts = &art.rules.typeface.fonts;
        if !fonts.is_empty() {
            // What a page picks the scale it draws at from, which the
            // letters are made for (`set_canvas`).
            out["scales"] = serde_json::json!([art.rules.scale, art.rules.drawn_scale()]);
            out["fonts"] = fonts
                .iter()
                .map(|f| serde_json::json!([f.name, f.file]))
                .collect();
        }
        let out = out.to_string();
        self.art_text = Some(text.to_owned());
        self.art = Some(art);
        self.painter = gp_present::art::Painter::new();
        Ok(out)
    }

    /// Gives the look the bytes of the font file its rules name `name`
    /// (`#+ font`), from its folder. A look given none draws as one with no
    /// font.
    pub fn set_font(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let font = gp_present::font::Font::read(bytes)?;
        let art = self.art.as_mut().ok_or("no large-art look loaded")?;
        art.set_font(name, font.clone())?;
        self.fonts.retain(|f| f.0 != name);
        self.fonts.push((name.to_owned(), font));
        Ok(())
    }

    /// The canvas pixels to a game pixel the page draws at: the letters of
    /// a frame are made for it. 0: the look's own scale.
    pub fn set_canvas(&mut self, scale: u32) {
        self.canvas = (scale > 0).then_some(scale);
        if let Some(a) = &mut self.art {
            a.canvas = self.canvas;
        }
    }

    /// The picture of a letter a frame's draw names (`["letter", font,
    /// letter, size, color]`): its width and height, two little-endian
    /// u32s, then how much of each pixel it covers, a byte each, row by row.
    pub fn letter(&self, font: u32, ch: u32, size: u32) -> Result<Vec<u8>, String> {
        let f = self.art.as_ref().and_then(|a| a.font(font));
        let f = f.ok_or_else(|| format!("the look has no font {font}"))?;
        let ch = char::from_u32(ch).ok_or_else(|| format!("{ch} is no letter"))?;
        let l = f.letter(ch, size);
        let mut out = Vec::with_capacity(8 + l.cover.len());
        out.extend(l.w.to_le_bytes());
        out.extend(l.h.to_le_bytes());
        out.extend(l.cover);
        Ok(out)
    }

    /// Gives the start rules of the look's scenes: a look's rules, or its
    /// `#+ scene` and `#+ scene_when` lines alone under the `gp-art 1`
    /// line (`gp_present::art::ArtRules::read`); an empty text takes them
    /// away. From then each tick tests them on the model's counters
    /// (`gp_present::scene::Starter`), and [`Preview::scene_due`] says
    /// when one fires. A scene whose `once` rule fired before stays fired
    /// through new rules. Returns how many rules there are. The page gives
    /// them for keyboard and gamepad play only, so no rule is tested in
    /// test, `run=` or control mode.
    pub fn set_scene_rules(&mut self, text: &str) -> Result<usize, String> {
        let rules = if text.trim().is_empty() {
            Vec::new()
        } else {
            gp_present::art::ArtRules::read(text)?.scene_when
        };
        self.starter = gp_present::scene::Starter::new(&rules).keeping(&self.starter);
        self.starter_at = None;
        self.scene_due = None;
        Ok(rules.len())
    }

    /// The scene a start rule said starts, once: the page plays it and the
    /// game holds. None when no rule fired since the last ask.
    pub fn scene_due(&mut self) -> Option<String> {
        self.scene_due.take()
    }

    /// The scenes' start rules, for a module loaded afresh (`gp_load`): a
    /// restart in new settings keeps them, and what fired `once`.
    pub fn take_starter(&mut self) -> gp_present::scene::Starter {
        std::mem::take(&mut self.starter)
    }

    /// Puts back start rules taken from the module this one replaces.
    pub fn keep_starter(&mut self, starter: gp_present::scene::Starter) {
        self.starter = starter;
        self.starter_at = None;
    }

    /// Tests the scenes' start rules after a tick. A rule is an edge from
    /// the frame before, so a frame that doesn't follow the one last
    /// tested (power-on, a reset, a load, a rewind) fires nothing.
    fn step_starter(&mut self, reset: bool) {
        if self.starter.is_empty() {
            return;
        }
        let (spec, world) = (self.interp.spec(), self.interp.world());
        if reset || self.starter_at.map(|f| f + 1) != Some(world.frame) {
            self.starter.forget();
        }
        self.starter_at = Some(world.frame);
        let holds = |c: &str, cmp: &str, v: i64| {
            let at = spec.counters.names().position(|n| n == c);
            at.and_then(|i| world.counters.get(i))
                .is_some_and(|x| gp_present::art::cmp_holds(cmp, *x, v))
        };
        if let Some(name) = self.starter.step(&holds) {
            self.scene_due = Some(name);
        }
    }

    /// Takes the text of a scene the look's rules name (`#+ scene`,
    /// `gp_present::scene`), which the page read from the look's files.
    /// Returns every art file of the look as JSON, the scene's own after
    /// the ones [`Preview::load_art`] listed, in the numbers
    /// [`Preview::scene_frame`] names them by.
    pub fn add_scene(&mut self, name: &str, text: &str) -> Result<String, String> {
        let art = self.art.as_mut().ok_or("no large-art look loaded")?;
        art.add_scene(name, text)?;
        Ok(gp_present::scene::files_json(&art.files))
    }

    /// Frame `frame` of the scene `name` as JSON in [`Preview::art_frame`]'s
    /// shape, on the game's visible screen; None for a scene not given and
    /// once it is over. It reads nothing of the game.
    pub fn scene_frame(&self, name: &str, frame: u64) -> Result<Option<String>, String> {
        let Some(art) = &self.art else {
            return Ok(None);
        };
        let p = self.present.as_ref().ok_or("no presentation loaded")?;
        let [_, _, w, h] = p.screen.visible();
        Ok(art
            .scene_frame(name, frame, [w, h])
            .map(|f| gp_present::scene::frame_json(&f)))
    }

    /// Gives the regions of the stage the game's level kit names, as
    /// preview.json's `regions` holds them: JSON `[[name, level picture,
    /// x, y, w, h], ...]`, the box in the level's pixels and the level by
    /// its picture's file name (`level-main.png`). A large-art look's
    /// `#+ in REGION` lines hold only in a region given here
    /// (`gp_present::art::Art::set_regions`); the regions stay for every
    /// look loaded after, and `[]` takes them away.
    pub fn set_regions(&mut self, json: &str) -> Result<(), String> {
        let rows: Vec<(String, String, i64, i64, i64, i64)> =
            serde_json::from_str(json).map_err(|e| format!("regions: {e}"))?;
        self.regions = rows
            .into_iter()
            .map(|(name, level, x, y, w, h)| gp_present::art::Region {
                name,
                level,
                rect: [x, y, w, h],
            })
            .collect();
        if let (Some(a), Some(p)) = (&mut self.art, &self.present) {
            a.set_regions(p, &self.regions);
        }
        Ok(())
    }

    /// The regions given, for a module loaded afresh (`gp_load`).
    pub fn take_regions(&mut self) -> Vec<gp_present::art::Region> {
        std::mem::take(&mut self.regions)
    }

    /// Puts back regions taken from the module this one replaces.
    pub fn keep_regions(&mut self, regions: Vec<gp_present::art::Region>) {
        self.regions = regions;
    }

    /// Builds the large-art look's stage over level picture `pic` from its
    /// pixels (`w` by `h`, RGBA row by row: the picture the runtime has,
    /// lifted from the player's ROM for a ROM build) and returns it as
    /// JSON (`gp_present::art::stage`): `size` (game pixels), `scale`
    /// (stage pixels to a game pixel), `backdrop` (two colors, top and
    /// bottom) and `draws`, each `[src, part, x, y, w, h, flip_x, shade,
    /// clip]` in stage pixels, `src` `["piece", file]` or `["backdrop"]`,
    /// `part` `[x, w]` of the piece in thousandths of its width, `shade` a
    /// brightness in thousandths.
    pub fn art_stage(
        &mut self,
        pic: u32,
        w: usize,
        h: usize,
        rgba: &[u8],
    ) -> Result<String, String> {
        use gp_present::art::stage::StageSrc;
        let p = self.present.as_ref().ok_or("no presentation loaded")?;
        let art = self.art.as_mut().ok_or("no large-art look loaded")?;
        let px: Vec<[u8; 4]> = rgba.as_chunks::<4>().0.to_vec();
        let st = art.build_stage(p, pic, w, h, &px)?;
        let draws: Vec<serde_json::Value> = st
            .draws
            .iter()
            .map(|d| {
                let src = match d.src {
                    StageSrc::Piece(i) => serde_json::json!(["piece", i]),
                    StageSrc::Backdrop => serde_json::json!(["backdrop"]),
                };
                serde_json::json!([src, d.part, d.x, d.y, d.w, d.h, d.flip_x, d.shade, d.clip])
            })
            .collect();
        let out = serde_json::json!({
            "size": st.size, "scale": st.scale, "backdrop": st.backdrop, "draws": draws,
        })
        .to_string();
        self.stage_px.retain(|x| x.0 != pic);
        self.stage_px.push((pic, w, h, px));
        Ok(out)
    }

    /// The picture options a frame is drawn with: the page's, less the
    /// sprite limit where a large-art look says so (its pictures aren't
    /// the console's 8-pixel sprites).
    fn draw_options(&self) -> gp_present::view::Options {
        let mut o = self.viewer.options;
        if self.art.as_ref().is_some_and(|a| !a.rules.limit) {
            o.sprite_limit = false;
        }
        o
    }

    /// A frame of a large-art look as JSON (`gp_present::art::Painter::frame`):
    /// `size` (the window in game pixels), `scale` (canvas pixels to a
    /// game pixel), `clear`, and `draws`, each `[src, x, y, w, h, flip_x,
    /// flip_y, alpha, cut, clip]` in the order painted, where `src` is
    /// `["own", picture]`, `["art", file]`, `["tint", picture, [r, g, b]]`
    /// or `["fill", [r, g, b]]`, or `["letter", font, letter, size, [r, g,
    /// b]]` ([`Preview::letter`]'s picture in a color, put down one pixel to
    /// one at the place rounded down to a canvas pixel), places and sizes in sixteenths of a game
    /// pixel from the window's corner, `cut` the parts not painted (game
    /// pixels from the picture's corner, before any flip) and `clip` null
    /// or the only box painted (`[x, y, w, h]` like the place). Null when
    /// no large-art look is loaded.
    pub fn art_frame(&self) -> Result<String, String> {
        use gp_present::art::Src;
        let Some(art) = &self.art else {
            return Ok("null".into());
        };
        let p = self.present.as_ref().ok_or("no presentation loaded")?;
        let (spec, world) = (self.interp.spec(), self.interp.world());
        let scene = self.anim.scene(p, spec, world);
        let mut viewer = self.viewer.clone();
        viewer.options = self.draw_options();
        let f = viewer.frame(p, spec, world, &scene, gp_present::view::SUB);
        let height = p.screen.visible()[3];
        // A `#+ when` line's test, on the model's counters by name.
        let holds = |c: &str, cmp: &str, v: i64| {
            let at = spec.counters.names().position(|n| n == c);
            at.and_then(|i| world.counters.get(i))
                .is_some_and(|x| gp_present::art::cmp_holds(cmp, *x, v))
        };
        // A place's field of a body (GitHub issue 305), by its number.
        let fields = |i: usize, name: &str| gp_interp::state::body_field(spec, world, i, name);
        let a = self.painter.frame_by(art, p, &f, height, &holds, &fields);
        let draws: Vec<serde_json::Value> = a
            .draws
            .iter()
            .map(|d| {
                let src = match d.src {
                    Src::Own(i) => serde_json::json!(["own", i]),
                    Src::Art(i) => serde_json::json!(["art", i]),
                    Src::Tint(i, c) => serde_json::json!(["tint", i, c]),
                    Src::Fill(c) => serde_json::json!(["fill", c]),
                    Src::Stage(l) => serde_json::json!(["stage", l]),
                    Src::Backdrop => serde_json::json!(["backdrop"]),
                    Src::Letter {
                        font,
                        ch,
                        size,
                        color,
                    } => serde_json::json!(["letter", font, ch as u32, size, color]),
                    Src::Part { art, part, whole } => {
                        serde_json::json!(["part", art, part, whole])
                    }
                };
                let mut v = serde_json::json!([
                    src, d.x, d.y, d.w, d.h, d.flip_x, d.flip_y, d.alpha, d.cut, d.clip
                ]);
                // A transform and a per-line layer's lines, only on a draw
                // that has one (GitHub issue 297).
                let turned = !d.slants.is_empty();
                if (d.transform.is_some() || !d.lines.is_empty() || turned)
                    && let Some(a) = v.as_array_mut()
                {
                    a.push(serde_json::json!(d.transform));
                    a.push(serde_json::json!(d.lines));
                    // A turned layer's (GitHub issue 341).
                    if turned {
                        a.push(serde_json::json!(d.slants));
                    }
                }
                // How far toward white, the fourteenth, only on a draw of
                // a body in a burst of light (GitHub issue 447).
                if d.white > 0
                    && let Some(a) = v.as_array_mut()
                {
                    let empty: [i64; 0] = [];
                    for at in a.len()..13 {
                        a.push(if at == 10 {
                            serde_json::Value::Null
                        } else {
                            serde_json::json!(empty)
                        });
                    }
                    a.push(serde_json::json!(d.white));
                }
                v
            })
            .collect();
        let mut out = serde_json::json!({
            "size": a.size, "scale": a.scale, "clear": a.clear, "draws": draws,
            "backdrop": a.backdrop.map(|(t, b, y0, y1)| serde_json::json!([t, b, y0, y1])),
        });
        // The scale drawn when none is picked, when the look asks for a
        // smaller one than its own (`#+ draw_scale`).
        if a.draw >= 1 && a.draw < a.scale {
            out["draw"] = serde_json::json!(a.draw);
        }
        Ok(out.to_string())
    }

    /// The pose sequences the game shows now or starts within `frames`
    /// frames, as far as its hooks say ([`gp_sim::ext::hook_plays_ahead`]),
    /// as JSON: each once as `"ENTITY NAME"`, the words of a look's `#+
    /// play` lines. The page reads those sequences' pictures ahead of the
    /// frame that shows them and lets go of the rest, so a look of
    /// thousands of pictures is never held whole (GitHub issue 448).
    pub fn art_ahead(&self, frames: u64) -> String {
        let (spec, world) = (self.interp.spec(), self.interp.world());
        let names: Vec<String> =
            gp_sim::ext::hook_plays_ahead(spec, world, self.interp.exts(), frames)
                .into_iter()
                .filter_map(|(kind, n)| {
                    let has = spec.plays.iter().find(|p| p.kind == kind)?;
                    Some(format!("{} {}", spec.kinds[kind].name, has.names.get(n)?))
                })
                .collect();
        serde_json::json!(names).to_string()
    }

    /// The sound offset in ms, from now on: a song that follows its
    /// counter plays that far ahead of it
    /// (`gp_present::sound::RolePlayer::set_lead_ms`). Heard, never played
    /// by: no state holds it.
    pub fn set_sound_offset(&mut self, ms: i32) {
        self.sound_offset_ms = ms;
    }

    /// What made the newest press, from now on (`Interp::set_input_kind`):
    /// shown, never played by.
    pub fn set_input_kind(&mut self, kind: gp_sim::input::Kind) {
        self.interp.set_input_kind(kind);
    }

    /// Runs one frame with controller 1's bits (A, B, Select, Start, Up,
    /// Down, Left, Right from bit 0). A reset starts the game over.
    pub fn step(&mut self, buttons: u8, reset: bool) -> Result<(), String> {
        self.step_pads(u16::from(buttons), reset)
    }

    /// [`Preview::step`] with controller 1's bits in the low byte and
    /// controller 2's in the high byte, as the interpreter takes them
    /// (`Interp::advance`): a model with core `input.turn` reads the turn's
    /// player's controller.
    pub fn step_pads(&mut self, buttons: u16, reset: bool) -> Result<(), String> {
        self.step_input(&InputFrame {
            buttons: u32::from(buttons),
            reset,
            ..InputFrame::default()
        })
    }

    /// The game's place under a spot of the picture as it stands, `x` and
    /// `y` in [`pointer::PLACE_ONE`]ths of its width and height, for the
    /// next frame's pointer; `None` for a model that reads no pointer, and
    /// for a spot that is no place of the game under a look whose view
    /// places what it draws.
    pub fn place(&self, x: u32, y: u32) -> Option<[i32; 2]> {
        let (spec, world) = (self.interp.spec(), self.interp.world());
        let plane = spec.analog.as_ref()?.pointer?;
        let p = self.present.as_ref()?;
        let scene = self.anim.scene(p, spec, world);
        let mut viewer = self.viewer.clone();
        viewer.options = self.draw_options();
        let f = viewer.frame(p, spec, world, &scene, gp_present::view::SUB);
        // A look whose view places what it draws says what is under the
        // spot (`gp_present::art::ground`).
        if let Some(art) = &self.art {
            use gp_present::art::ground::Under;
            let holds = |c: &str, cmp: &str, v: i64| {
                let at = spec.counters.names().position(|n| n == c);
                at.and_then(|i| world.counters.get(i))
                    .is_some_and(|x| gp_present::art::cmp_holds(cmp, *x, v))
            };
            let fields = |i: usize, name: &str| gp_interp::state::body_field(spec, world, i, name);
            let at = pointer::spot_in([f.window.w, f.window.h], [x, y]);
            match self.painter.under(art, p, &f, at, &holds, &fields) {
                Under::Flat => {}
                Under::Off => return None,
                Under::At(at) => return Some(pointer::placed(plane, &f.window, at)),
            }
        }
        Some(pointer::place(&pointer::seen(plane, &f.window), [x, y]))
    }

    /// [`Preview::step_pads`] with everything a frame of input holds: the
    /// axes and the pointer too, for a model that declares them.
    pub fn step_input(&mut self, input: &InputFrame) -> Result<(), String> {
        let reset = input.reset;
        let hooks = if self.sound.as_ref().is_some_and(|s| !s.roles.is_on()) {
            gp_sim::ext::hook_apu(self.interp.spec(), self.interp.world(), self.interp.exts())
        } else {
            Vec::new()
        };
        let events = self.interp.advance(input)?;
        if let Some(s) = &mut self.sound {
            s.roles.set_lead_ms(self.sound_offset_ms);
            s.step(self.interp.world(), &events, &hooks);
        }
        self.step_view(&events);
        self.autosave_due = gp_present::shell::autosaves(&events);
        self.step_starter(reset);
        Ok(())
    }

    /// Steps the animation and the picture options' memory after a tick
    /// or a state put back.
    fn step_view(&mut self, events: &[gp_sim::Event]) {
        if let Some(p) = &self.present {
            self.anim.step(p, self.interp.spec(), self.interp.world());
            self.anim
                .fired(p, self.interp.spec(), self.interp.world(), events);
            let scene = self.anim.scene(p, self.interp.spec(), self.interp.world());
            // Removed bodies a level drops (core `level.drop_removed`):
            // what is kept by body follows them.
            let gone = self.anim.dropped();
            if !gone.is_empty() {
                self.viewer.drop_bodies(gone);
                self.painter.drop_bodies(gone);
            }
            self.viewer.step(p, self.interp.world(), &scene);
            if let Some(a) = &self.art {
                let (spec, world) = (self.interp.spec(), self.interp.world());
                let holds = |c: &str, cmp: &str, v: i64| {
                    let at = spec.counters.names().position(|n| n == c);
                    at.and_then(|i| world.counters.get(i))
                        .is_some_and(|x| gp_present::art::cmp_holds(cmp, *x, v))
                };
                let fields =
                    |i: usize, name: &str| gp_interp::state::body_field(spec, world, i, name);
                self.painter.step_by(a, p, &scene, &holds, &fields);
            }
        }
    }

    /// Sets the picture and sound options from a list, as the Bevy build's
    /// `play --picture` takes it: `wide` (16:9) or `wide=16:10`,
    /// `side=ahead|center|front`, `limit=on|off`, `dim`, `mute=a+b`
    /// (`pulse1`, `pulse2`, `triangle`, `noise`, `dmc`), `off`. The page
    /// draws no smooth motion, since its canvas is the game's pixels.
    pub fn set_view(&mut self, list: &str) -> Result<(), String> {
        use gp_present::view::{ASPECTS, Options, Side, Wide};
        let mut o = self.viewer.options;
        let mut mute = None;
        for item in list.split(',').map(str::trim).filter(|i| !i.is_empty()) {
            let (k, v) = item
                .split_once('=')
                .map_or((item, None), |(k, v)| (k, Some(v)));
            let on = || match v {
                None | Some("on") => Ok(true),
                Some("off") => Ok(false),
                Some(x) => Err(format!("{k}={x}: give on or off")),
            };
            match k {
                "off" => {
                    o = Options::default();
                    mute = Some([false; 5]);
                }
                "wide" => {
                    let side = o.wide.map_or(Side::Ahead, |w| w.side);
                    o.wide = match v {
                        None => Some(Wide {
                            aspect: ASPECTS[ASPECTS.len() - 1],
                            side,
                        }),
                        Some("off") => None,
                        Some(a) => {
                            let aspect = ASPECTS
                                .into_iter()
                                .find(|x| format!("{}:{}", x[0], x[1]) == a)
                                .ok_or_else(|| format!("wide={a}: give off, 16:10 or 16:9"))?;
                            Some(Wide { aspect, side })
                        }
                    };
                }
                "side" => {
                    let side =
                        Side::parse(v.unwrap_or("")).ok_or("side: give ahead, center or front")?;
                    if let Some(w) = &mut o.wide {
                        w.side = side;
                    }
                }
                "limit" => o.sprite_limit = on()?,
                "dim" => o.dim_flashes = on()?,
                "mute" => {
                    let mut m = [false; 5];
                    for c in v.unwrap_or("").split('+').filter(|c| !c.is_empty()) {
                        let ch = gp_sound::apu::Channel::parse(c)
                            .ok_or_else(|| format!("mute={c}: not a channel"))?;
                        m[ch.index()] = true;
                    }
                    mute = Some(m);
                }
                _ => return Err(format!("{item}: give wide, side, limit, dim, mute or off")),
            }
        }
        self.viewer.options = o;
        if let (Some(m), Some(snd)) = (mute, &mut self.sound) {
            snd.synth.gains = m.map(|x| if x { 0.0 } else { 1.0 });
        }
        Ok(())
    }

    /// Loads a canonical model state (`gp_sim::World::canonical`, the
    /// bytes the runtime protocol's `load-state` takes): the original's
    /// state translated into the model's, so the game view starts the
    /// model where the original is (docs/inspector.md, "The same commands
    /// to both"). A state of another model is refused.
    pub fn load_state(&mut self, state: &[u8]) -> Result<(), String> {
        use gp_runtime::Runtime as _;
        // As the tools' runtime loads it: a draws script starts there.
        self.interp.load_state(state)?;
        // A sound that follows a counter is where the loaded one is.
        if let Some(s) = self.sound.as_mut() {
            s.roles.jumped();
        }
        self.anim = gp_present::Animator::new();
        self.viewer.reset();
        self.step_view(&[]);
        // A scene's start rule fires on nothing a state put back changed.
        self.starter_at = None;
        self.scene_due = None;
        Ok(())
    }

    /// Takes the original's random draws from a draws script
    /// (docs/formats/draws.md's text form) in place of the model's own
    /// generator, from the next state loaded on, which stands for the
    /// original's frame `base`: as a lockstep gives a clip's draws to the
    /// model it scores. An empty text with no draws is a script still to
    /// be filled ([`Preview::add_draws`]), as live play is.
    pub fn set_draws(&mut self, script: &str, base: u64) -> Result<(), String> {
        let mut d = gp_sim::DrawScript::parse(script)?;
        d.base = base;
        self.interp.set_draws(Some(d));
        Ok(())
    }

    /// Adds draws to the script [`Preview::set_draws`] gave, in its text
    /// form's lines (`frame site value`, the header optional): the
    /// original's draws as it makes them, before the model steps the frame.
    pub fn add_draws(&mut self, lines: &str) -> Result<(), String> {
        let text = if lines.trim_start().starts_with(gp_sim::draws::DRAWS_HEADER) {
            lines.to_owned()
        } else {
            format!("{}\n{lines}", gp_sim::draws::DRAWS_HEADER)
        };
        let more = gp_sim::DrawScript::parse(&text)?;
        let d = self
            .interp
            .draws_mut()
            .ok_or("no draws script: give one first (set_draws)")?;
        d.extend(more.draws);
        Ok(())
    }

    /// How the model took the original's draws, as JSON: `taken` and `of`
    /// (the script's), and the first `desync` (`[frame, why]`) or null.
    /// Null without a script.
    pub fn draws_report(&self) -> String {
        match self.interp.draws() {
            None => "null".into(),
            Some(d) => serde_json::json!({
                "taken": d.next,
                "of": d.draws.len(),
                "desync": d.desync.as_ref().map(|(f, why)| serde_json::json!([f, why])),
                "desyncs": d.desyncs.len(),
            })
            .to_string(),
        }
    }

    /// What to draw this frame, as JSON, from the presentation
    /// (`gp_present::Animator::scene`): `clear`, `camera`, `level` (a
    /// picture number or null), `tints` (`[picture, [r, g, b]]`),
    /// `cells` (the cells the game changed, `[picture, x, y, flip_x,
    /// flip_y]`, drawn over the level and its tints), `bodies` (`[picture,
    /// x, y, flip_x, flip_y]` or null), `order` (the bodies' numbers in
    /// the order to paint them, the last on top: `Scene::paint_order`,
    /// the console's sprite table, as the native picture and the Bevy
    /// build paint them), `behind` (by
    /// body: drawn before the level picture), `front` (by body: drawn after
    /// every other body), `cut` (by body: the parts the console's sprite
    /// limit drops, `[x, y, w, h]` from the picture's top left on the
    /// screen, before any flip), `hud` and
    /// `hud_tints` in screen pixels (the last `hud_sprites` of `hud` are
    /// sprites, drawn over the bodies; the rest is background, under
    /// them), drawn with the picture options
    /// ([`Preview::set_view`]): `window` (`x`, `y`, `w`, `h` in world
    /// pixels, `view_x`, `wall`, and `hud`, the HUD's screen corner in
    /// world pixels), `alpha` (each body's opacity, 0 to 255) and
    /// `ghosts` (`[picture, x, y, flip_x, flip_y, alpha]`). A look with
    /// `particles` effects has `particles`, each a draw as
    /// [`Preview::art_frame`] gives one (`[["fill", [r, g, b]], x, y, w, h,
    /// ...]`, in sixteenths of a game pixel from the window's corner),
    /// painted over everything but the theme's overlay.
    pub fn scene(&self) -> Result<String, String> {
        let p = self.present.as_ref().ok_or("no presentation loaded")?;
        let (spec, world) = (self.interp.spec(), self.interp.world());
        let scene = self.anim.scene(p, spec, world);
        let f = self
            .viewer
            .frame(p, spec, world, &scene, gp_present::view::SUB);
        let s = &f.scene;
        let w = f.window;
        let draw = |d: &gp_present::Draw| serde_json::json!([d.pic, d.x, d.y, d.flip_x, d.flip_y]);
        let particles: Vec<_> = gp_present::particles::drawn(p, spec, world, s.camera, &w)
            .into_iter()
            .filter_map(|d| match d.src {
                gp_present::art::Src::Fill(c) => Some(serde_json::json!([
                    ["fill", c],
                    d.x,
                    d.y,
                    d.w,
                    d.h,
                    false,
                    false,
                    d.alpha,
                    [],
                    null
                ])),
                _ => None,
            })
            .collect();
        let mut out = serde_json::json!({
            "window": {"x": w.x, "y": w.y, "w": w.w, "h": w.h, "view_x": w.view_x, "wall": w.wall, "hud": w.hud},
            "alpha": f.alpha,
            "ghosts": f.ghosts.iter().map(|(d, a)| serde_json::json!([d.pic, d.x, d.y, d.flip_x, d.flip_y, a])).collect::<Vec<_>>(),
            "clear": s.clear,
            "camera": s.camera,
            "level": s.level,
            "tints": s.tints.iter().map(|(p, c)| serde_json::json!([p, c])).collect::<Vec<_>>(),
            "cells": s.cells.iter().map(draw).collect::<Vec<_>>(),
            "bodies": s.bodies.iter().map(|d| d.as_ref().map(draw)).collect::<Vec<_>>(),
            "order": s.paint_order(),
            "behind": s.behind,
            "front": s.front,
            "cut": s.cut,
            "split": s.split,
            "hud": s.hud.iter().map(draw).collect::<Vec<_>>(),
            "hud_sprites": s.hud_sprites,
            "hud_tints": s.hud_tints.iter().map(|(p, c)| serde_json::json!([p, c])).collect::<Vec<_>>(),
        });
        if !particles.is_empty() {
            out["particles"] = serde_json::Value::Array(particles);
        }
        Ok(out.to_string())
    }

    /// BLAKE3 of the compiled spec's debug form, in hex: the digest
    /// `gp gen bevy` writes into a generated game (`gp_look::spec_digest`).
    pub fn spec_digest(&self) -> String {
        gp_sim::save::spec_digest(self.interp.spec())
    }

    /// The model's name, as a save record names its game.
    pub fn model(&self) -> &str {
        &self.interp.spec().name
    }

    /// The game as a save record (`gp_sim::save`): the model's name, this
    /// build's digest, the profile the page runs it in (the page knows its
    /// name) and the canonical state. The generated game writes the same
    /// record (docs/web.md, "The shell").
    pub fn save_record(&self, profile: &str) -> Vec<u8> {
        gp_sim::save::Record::new(
            &self.interp.spec().name,
            &self.spec_digest(),
            profile,
            self.state(),
        )
        .to_bytes()
    }

    /// Loads a save record [`Preview::save_record`] made, refusing one of
    /// another game or another build (`gp_sim::save::OTHER_BUILD`). The
    /// page compares the record's profile with its own first, so the
    /// digest asked for is this preview's.
    pub fn load_record(&mut self, bytes: &[u8]) -> Result<(), String> {
        let digest = self.spec_digest();
        let name = self.interp.spec().name.clone();
        let r = gp_sim::save::Record::load(bytes, &name, |_| Ok(digest))?;
        self.load_state(&r.state)
    }

    /// The canonical state's BLAKE3 hash, as `headless --hashes` writes it.
    pub fn hash(&self) -> [u8; 32] {
        self.interp.world().hash()
    }

    /// The canonical model state (`gp_sim::World::canonical`), which
    /// [`Preview::load_state`] puts back: the page keeps it for save slots
    /// and rewinding (docs/web.md, "The shell").
    pub fn state(&self) -> Vec<u8> {
        self.interp.world().canonical()
    }

    /// What a renderer needs this frame, as JSON: the frame, the level's
    /// name, the first camera's top left corner in whole pixels, and each
    /// body's kind name, position in whole pixels, facing and whether it's
    /// alive.
    pub fn draw_state(&self) -> String {
        let spec = self.interp.spec();
        let w = self.interp.world();
        let [cx, cy] = w.cameras.first().copied().unwrap_or_default();
        let bodies: Vec<serde_json::Value> = w
            .bodies
            .iter()
            .map(|b| {
                serde_json::json!([
                    spec.kinds
                        .get(b.kind)
                        .map(|k| k.name.as_str())
                        .unwrap_or(""),
                    b.x.raw() >> 16,
                    b.y.raw() >> 16,
                    b.facing_left,
                    b.alive,
                ])
            })
            .collect();
        let mut out = serde_json::json!({
            "frame": w.frame,
            "level": spec.levels.get(w.level).map(|l| l.name.as_str()).unwrap_or(""),
            "camera": [cx.raw() >> 16, cy.raw() >> 16],
            "bodies": bodies,
        });
        let b = &w.block;
        if b.is_there() {
            out["block"] = serde_json::json!({
                "bytes": b.bytes().len(),
                "hash": b.hash(),
                "version": b.version(),
            });
        }
        out.to_string()
    }

    /// Runs a frames file ([`gp_runtime::frames`]) from this
    /// state and returns the hash lines `headless --hashes` would write:
    /// this state's first, then one per frame.
    pub fn run_frames(&mut self, frames: &str) -> Result<String, String> {
        let mut out = String::new();
        hash_line(&mut out, &self.hash());
        for f in gp_runtime::frames::parse(frames)? {
            self.step_input(&f)?;
            hash_line(&mut out, &self.hash());
        }
        Ok(out)
    }
}

/// One hash in hex and a newline.
pub fn hash_line(out: &mut String, hash: &[u8; 32]) {
    for b in hash {
        let _ = write!(out, "{b:02x}");
    }
    out.push('\n');
}

/// The preview as the runtime shell standard's check drives it
/// (`gp_present::shell::check`, docs/shell.md): its own save record and
/// load (the page's slots run them through `gp_save_record` and
/// `gp_load_record`) and its state put back, as a rewind does. `gp gen
/// conform` runs the check on it beside the generated game.
pub struct ShellTarget<'a> {
    pub preview: &'a mut Preview,
    /// The profile the page runs the game in, which its saves name.
    pub profile: String,
}

impl gp_present::shell::Target for ShellTarget<'_> {
    fn step(&mut self, (pads, reset): gp_present::shell::Input) -> Result<(), String> {
        self.preview.step_pads(pads, reset)
    }

    fn hash(&self) -> [u8; 32] {
        self.preview.hash()
    }

    fn frame(&self) -> u64 {
        self.preview.interp.world().frame
    }

    fn snapshot(&self) -> gp_present::shell::Snapshot {
        gp_present::shell::Snapshot {
            profile: self.profile.clone(),
            state: self.preview.state(),
        }
    }

    fn put(&mut self, snap: &gp_present::shell::Snapshot) -> Result<(), String> {
        self.preview.load_state(&snap.state)
    }

    fn save_record(&mut self) -> Result<Vec<u8>, String> {
        Ok(self.preview.save_record(&self.profile))
    }

    fn load_record(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.preview.load_record(bytes)
    }
}

pub mod pointer;
pub mod rt;

#[cfg(target_arch = "wasm32")]
pub mod abi;

#[cfg(test)]
mod settings_tests {
    use super::*;
    use gp_present::settings::{Key, Outcome, Screen};

    /// A made-up profiles file with a timing group first: the screen lists
    /// it first, every switch, and normal turns them all on.
    const PROFILES: &str = r#"format = "0.2.0"

[[groups]]
name = "timing"
title = "Timing"
description = "The frame's timing"

[[groups.switches]]
name = "no_lag"
description = "No lag frames"

[groups.switches.set]
"entities.slug.patrol.period" = 4

[[groups.switches]]
name = "steady"
description = "Steady steps"

[groups.switches.set]
"entities.slug.contact.stomp_depth" = 12

[[groups]]
name = "assist"
title = "Assist"
description = "Easier play"

[[groups.switches]]
name = "slow"
description = "Slower enemies"

[groups.switches.set]
"entities.slug.patrol.period" = 8

[presets.normal]
description = "Every switch on"
switches = ["no_lag", "steady", "slow"]
"#;

    #[test]
    fn the_preview_screen_reads_a_templates_profiles() {
        let c = settings_catalog(PROFILES).unwrap();
        assert_eq!(c.groups[0].title, "Timing");
        assert_eq!(c.groups.iter().map(|g| g.switches.len()).sum::<usize>(), 3);
        assert_eq!(c.modes()[..2], ["retro", "normal"]);
        let mut s = Screen::open(c, "retro");
        assert_eq!(s.key(settings_key(3).unwrap()), Outcome::Redraw);
        assert_eq!(s.on.len(), 3);
        assert_eq!(
            s.key(Key::Open),
            Outcome::Closed {
                profile: "normal".into(),
                restart: true,
                theme: None,
            }
        );
        assert_eq!(settings_key(7), None);
        // Drawn at the game's visible size (256 by 224 on the NES with its
        // overscan), every line in reach.
        let px = s.draw(256, 224);
        assert_eq!(px.len(), 256 * 224 * 4);
    }

    /// Every template's file makes a screen with retro and normal.
    #[test]
    fn every_templates_screen_has_retro_and_normal() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates");
        for e in std::fs::read_dir(root).unwrap() {
            let f = e.unwrap().path().join("profiles.toml");
            if !f.is_file() {
                continue;
            }
            let c = settings_catalog(&std::fs::read_to_string(&f).unwrap()).unwrap();
            assert_eq!(c.modes()[..2], ["retro", "normal"], "{}", f.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page's save slots and rewind put a state back with
    /// `load_state` and step on: the hashes are a straight run's. Moss Hop
    /// (templates/mosshop, our own game) on a made-up flat level.
    /// Moss Hop's model with a made-up flat level, as a bundle.
    fn mosshop_bundle() -> Vec<u8> {
        mosshop_bundle_with(|t| t)
    }

    /// The same, with the model's text changed first.
    fn mosshop_bundle_with(edit: impl Fn(String) -> String) -> Vec<u8> {
        let text = edit(include_str!("../../../templates/mosshop/model.toml").to_owned());
        let model = gp_model::Model::parse(&text).unwrap();
        // Moss Hop's nine metatiles: solid 1 to 3, 6 and 7; kind 2 the ?
        // block and 5 the coin.
        let tiles = |t: u8| {
            format!(
                "[[metatile]]\ntiles = [{t}, {t}, {t}, {t}]\nsolid = {}\nkind = {}\n",
                u8::from((1..=3).contains(&t) || t == 6 || t == 7),
                [0, 0, 0, 0, 0, 0, 2, 0, 5][usize::from(t)]
            )
        };
        let rows: Vec<String> = (0..15)
            .map(|r| {
                format!(
                    "\"{}\",",
                    [".", "M", "S"][usize::from(r >= 12) + usize::from(r >= 13)].repeat(32)
                )
            })
            .collect();
        let files = [
            ("assets.toml", include_str!("../../../assets/mosshop.toml").to_owned()),
            ("metatiles.toml", format!("schema = 1\nasset = \"metatiles\"\n{}", (0..9).map(tiles).collect::<String>())),
            ("slugs.toml", "schema = 1\nasset = \"slugs\"\n[[row]]\nstart = 64\nend = 96\n[[row]]\nstart = 160\nend = 192\n".to_owned()),
            ("level.toml", format!("schema = 1\nasset = \"level\"\nrows = [\n{}\n]\n", rows.join("\n"))),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        Bundle::new(&model, gp_interp::Lifted { files }).to_bytes()
    }

    /// High scores kept in the browser (docs/shell.md, "High scores"), on
    /// a made-up game: Moss Hop with a kept counter `best` that counts a
    /// frame in ten. A value written survives a reload of the page and a
    /// reset; a clip's replay, which starts from the state it was recorded
    /// with, and the native interpreter that scores clips ignore it; with
    /// Keep high scores off nothing is read or written; Clear high scores
    /// puts it back at its start.
    #[test]
    fn high_scores_kept_in_the_browser_outlast_a_reload_and_never_reach_a_clip() {
        use gp_present::shell::{Memory, Settings, Storage as _};
        let bundle = mosshop_bundle_with(|t| {
            t.replacen(
                "[counters.lives]",
                "[counters.best]\nkept = true\nmax = 9999\nchange = [{ every = 10 }]\n\n[counters.lives]",
                1,
            )
        });
        let best = |p: &Preview| {
            let i = p.interp.spec().counters.index_of("best").unwrap();
            p.interp.world().counters[i]
        };
        let on = Settings::default();
        assert!(on.keep_scores, "Keep high scores is on at first");
        let mut store = Memory::default();
        // The first visit: nothing kept, so the game starts at 0, and each
        // change is written.
        let mut p = Preview::load(&bundle).unwrap();
        let file = p.kept_file().unwrap();
        assert!(file.starts_with("kept/scores-") && file.ends_with(".txt"));
        let mut last = p.kept_start(on, &mut store);
        assert_eq!(last, "best = 0\n");
        // A clip's state, taken before the scores grow.
        let clip_start = p.state();
        let mut writes = 0;
        for _ in 0..100 {
            p.step(0, false).unwrap();
            writes += usize::from(p.kept_keep(on, &mut last, &mut store).unwrap());
        }
        assert_eq!(best(&p), 10);
        assert_eq!(writes, 10, "a write for each change, none between");
        assert_eq!(store.read(&file).unwrap(), b"best = 10\n");
        // A reset (the console's) leaves it as it is.
        p.step(0, true).unwrap();
        assert_eq!(best(&p), 10);
        // The page loaded again: the game starts with it, before its first
        // frame, and counts on from there.
        let mut q = Preview::load(&bundle).unwrap();
        assert_eq!(best(&q), 0);
        let mut last = q.kept_start(on, &mut store);
        assert_eq!((best(&q), q.interp.world().frame), (10, 0));
        for _ in 0..10 {
            q.step(0, false).unwrap();
            q.kept_keep(on, &mut last, &mut store).unwrap();
        }
        assert_eq!(store.read(&file).unwrap(), b"best = 11\n");
        // A clip's replay starts from the state it was recorded with: the
        // value kept never reaches it, nor the native interpreter that
        // scores clips (gp clip score).
        let mut clip = Preview::load(&bundle).unwrap();
        clip.load_state(&clip_start).unwrap();
        assert_eq!(best(&clip), 0);
        let native = Interp::from_bundle(&Bundle::from_bytes(&bundle).unwrap()).unwrap();
        let i = native.spec().counters.index_of("best").unwrap();
        assert_eq!(native.world().counters[i], 0);
        // Keep high scores off: nothing is read, and nothing is written.
        let off = Settings::parse("keep_scores = false\n");
        let mut fresh = Memory::default();
        let mut r = Preview::load(&bundle).unwrap();
        let mut last = r.kept_start(off, &mut store);
        assert_eq!(best(&r), 0, "off, the kept value isn't read");
        for _ in 0..30 {
            r.step(0, false).unwrap();
            assert!(!r.kept_keep(off, &mut last, &mut fresh).unwrap());
        }
        assert!(fresh.list("").is_empty(), "off, nothing is stored");
        // Clear high scores: back at its start.
        q.kept_clear();
        assert_eq!(best(&q), 0);
        // A model that keeps nothing has no file, and no Keep line.
        assert_eq!(Preview::load(&mosshop_bundle()).unwrap().kept_file(), None);
    }

    /// Any set of Moss Hop's switches is applied to the bundle from the
    /// text of its profiles.toml, and runs with the set's name in the hash.
    #[test]
    fn a_bundle_in_any_set_of_switches() {
        let base = mosshop_bundle();
        let text = include_str!("../../../templates/mosshop/profiles.toml");
        assert_eq!(profile_bundle(&base, text, "retro").unwrap(), base);
        let one = profile_bundle(&base, text, "slow_slugs").unwrap();
        let both = profile_bundle(&base, text, "easy_stomp+slow_slugs").unwrap();
        assert_eq!(profile_bundle(&base, text, "assist").unwrap(), both);
        let m = Bundle::from_bytes(&both).unwrap().parse_model().unwrap();
        assert_eq!(m.model.profile.as_deref(), Some("easy_stomp+slow_slugs"));
        let hash = |b: &[u8]| Preview::load(b).unwrap().hash();
        assert_ne!(hash(&base), hash(&one));
        assert_ne!(hash(&one), hash(&both));
        assert!(profile_bundle(&base, text, "fast").is_err());
    }

    /// A link's number out of its range is held to the nearest the value
    /// takes, and the held name differs from the one asked for, which is
    /// how the page knows to say so.
    #[test]
    fn a_number_out_of_range_is_held_and_named() {
        let text = include_str!("../../../templates/mosshop/profiles.toml");
        assert_eq!(profile_held(text, "lives=12").unwrap(), "lives=9");
        assert_eq!(profile_held(text, "lives=0").unwrap(), "lives=1");
        assert_eq!(profile_held(text, "lives=5").unwrap(), "lives=5");
        assert_eq!(profile_held(text, "retro").unwrap(), "retro");
    }

    /// Moss Hop's lives, a value in a range: chosen on the settings screen
    /// they are in force in the game started again, and a save made at one
    /// number is refused, in words, by a game at another.
    #[test]
    fn a_value_from_the_screen_is_in_force_and_its_saves_are_its_own() {
        use gp_present::settings::{Key, Outcome, Row};
        use gp_sim::save::{OTHER_VALUES, Record};
        let base = mosshop_bundle();
        let text = include_str!("../../../templates/mosshop/profiles.toml");
        let mut s = settings_screen(text, "retro").unwrap();
        while !matches!(s.rows()[s.cursor], Row::Value(..)) {
            s.key(Key::Down);
        }
        assert_eq!(s.text(s.rows()[s.cursor]), "Lives  < 2 >");
        for _ in 0..3 {
            s.key(Key::Right);
        }
        let Outcome::Closed {
            profile, restart, ..
        } = s.key(Key::Open)
        else {
            panic!("the screen closes");
        };
        assert_eq!((profile.as_str(), restart), ("lives=5", true));
        let play = |name: &str| {
            let b = profile_bundle(&base, text, name).unwrap();
            Preview::load(&b).unwrap()
        };
        let lives = |p: &Preview| {
            let at = p
                .interp
                .spec()
                .counters
                .iter()
                .position(|c| c.name == "lives");
            p.interp.world().counters[at.unwrap()]
        };
        let (mut five, mut two) = (play(&profile), play("retro"));
        assert_eq!((lives(&five), lives(&two)), (5, 2));
        assert_eq!(five.interp.spec().profile.as_deref(), Some("lives=5"));
        assert_ne!(five.hash(), two.hash());
        // A number past the range plays, and shows, at the range's end.
        assert_eq!(lives(&play("lives=40")), 9);
        assert_eq!(
            settings_screen(text, "lives=40").unwrap().profile(),
            "lives=9"
        );

        five.step(0x80, false).unwrap();
        let record = five.save_record("lives=5");
        for other in ["retro", "normal", "lives=6", "easy_stomp"] {
            assert_eq!(
                save_profile(&record, "mosshop", other).unwrap_err(),
                OTHER_VALUES,
                "{other}"
            );
        }
        let before = two.hash();
        assert!(two.load_record(&record).is_err());
        assert_eq!(two.hash(), before, "nothing was loaded");
        // The slot's line says so, with the number it has.
        let line = two.slot_line(1, Some(&record), None, "retro");
        assert_eq!(line.save.as_ref().unwrap().refused, Some(OTHER_VALUES));
        let s = settings_screen(text, "retro")
            .unwrap()
            .with_saves(gp_present::settings::Saves {
                lines: vec![line],
                now: None,
                rate: 60.0,
                files: false,
            });
        assert_eq!(s.text(Row::Slot(1)), "Slot 1  0:00  other values");
        assert!(
            s.detail(Row::Slot(1))
                .ends_with(&format!("{OTHER_VALUES}: it has lives 5"))
        );
        // At its own number it loads; in other switches it names its set.
        assert_eq!(save_profile(&record, "mosshop", "lives=5"), Ok(None));
        five.load_record(&record).unwrap();
        assert_eq!(
            save_profile(&record, "mosshop", "easy_stomp+lives=5"),
            Ok(Some("lives=5".into()))
        );
        let normal = Record::new("mosshop", "d", "normal", Vec::new()).to_bytes();
        assert_eq!(
            save_profile(&normal, "mosshop", "retro"),
            Ok(Some("normal".into()))
        );
    }

    #[test]
    fn a_state_taken_and_put_back_steps_on_to_the_same_hashes() {
        let bundle = mosshop_bundle();
        let input = |f: u32| 0x80 | if f % 40 < 8 { 1 } else { 0 };
        let mut p = Preview::load(&bundle).unwrap();
        let mut want = Vec::new();
        for f in 0..120 {
            p.step(input(f), false).unwrap();
            want.push(p.hash());
        }
        let mut p = Preview::load(&bundle).unwrap();
        for f in 0..60 {
            p.step(input(f), false).unwrap();
        }
        let kept = p.state();
        for _ in 0..30 {
            p.step(0x41, false).unwrap();
        }
        p.load_state(&kept).unwrap();
        assert_eq!(p.hash(), want[59]);
        for f in 60..120 {
            p.step(input(f), false).unwrap();
            assert_eq!(p.hash(), want[f as usize], "frame {}", f + 1);
        }
    }

    /// A save record loads in the build that made it onto a straight
    /// run's hashes, and a build whose model differs in one field (the
    /// jump's gravity) refuses it with the player's sentence.
    #[test]
    fn a_save_record_loads_in_its_own_build_only() {
        let bundle = mosshop_bundle();
        let input = |f: u32| 0x80 | if f % 40 < 8 { 1 } else { 0 };
        let mut p = Preview::load(&bundle).unwrap();
        let mut want = Vec::new();
        for f in 0..120 {
            p.step(input(f), false).unwrap();
            want.push(p.hash());
        }
        let mut p = Preview::load(&bundle).unwrap();
        for f in 0..60 {
            p.step(input(f), false).unwrap();
        }
        let record = p.save_record("retro");
        let r = gp_sim::save::Record::read(&record).unwrap();
        assert_eq!((r.model.as_str(), r.profile.as_str()), ("mosshop", "retro"));
        assert_eq!(r.digest, p.spec_digest());
        for _ in 0..30 {
            p.step(0x41, false).unwrap();
        }
        p.load_record(&record).unwrap();
        assert_eq!(p.hash(), want[59]);
        for f in 60..120 {
            p.step(input(f), false).unwrap();
            assert_eq!(p.hash(), want[f as usize], "frame {}", f + 1);
        }
        let changed = mosshop_bundle_with(|t| {
            let c = t.replacen("gravity = \"0.25\"", "gravity = \"0.1875\"", 1);
            assert_ne!(c, t);
            c
        });
        let mut q = Preview::load(&changed).unwrap();
        assert_ne!(q.spec_digest(), p.spec_digest());
        let before = q.hash();
        assert_eq!(
            q.load_record(&record).unwrap_err(),
            gp_sim::save::OTHER_BUILD
        );
        assert_eq!(q.hash(), before, "a refused save changes nothing");
    }

    #[test]
    fn picture_options_widen_the_window_and_leave_the_hashes() {
        let bundle = mosshop_bundle();
        let input = |f: u32| 0x82 | if f % 40 < 8 { 1 } else { 0 };
        let mut plain = Preview::load(&bundle).unwrap();
        let mut wide = Preview::load(&bundle).unwrap();
        let present = gp_present::text::write(&gp_present::Present::default());
        for p in [&mut plain, &mut wide] {
            p.load_present(&present).unwrap();
        }
        wide.set_view("wide=16:9,side=center,limit=off,dim,mute=noise+dmc")
            .unwrap();
        for f in 0..120 {
            plain.step(input(f), false).unwrap();
            wide.step(input(f), false).unwrap();
            assert_eq!(plain.hash(), wide.hash(), "frame {}", f + 1);
        }
        let w: serde_json::Value = serde_json::from_str(&wide.scene().unwrap()).unwrap();
        let n: serde_json::Value = serde_json::from_str(&plain.scene().unwrap()).unwrap();
        assert_eq!(
            (w["window"]["w"].as_u64(), n["window"]["w"].as_u64()),
            (Some(426), Some(256))
        );
        for bad in ["wide=4:3", "side=left", "mute=bell", "sharp"] {
            assert!(wide.set_view(bad).is_err(), "{bad}");
        }
    }

    /// A made-up presentation of Moss Hop: the level picture, one 16 by
    /// 16 picture every body shows, a HUD layer, and the text "12" in the
    /// HUD's background at row 2 (y 16 to 24), across the hero's x.
    fn hud_present(spec: &gp_sim::spec::Spec) -> gp_present::Present {
        use gp_present::{Field, Frame, Glyph, Hud, LevelLook, Look, Picture, Present, Source};
        let pic = |f: &str, w, h| Picture {
            file: f.into(),
            size: [w, h],
        };
        let look = Look {
            base: Frame::default(),
            ..Look::default()
        };
        Present {
            pictures: vec![
                pic("level-main.png", 512, 240),
                pic("frame-0-0.png", 16, 16),
                pic("hud-0.png", 256, 240),
                pic("glyph-0-0-31.png", 8, 8),
                pic("glyph-0-0-32.png", 8, 8),
            ],
            frames: vec![vec![1]],
            kinds: spec
                .kinds
                .iter()
                .map(|_| vec![Some(look.clone()); 8])
                .collect(),
            levels: spec
                .levels
                .iter()
                .map(|_| LevelLook {
                    picture: Some(0),
                    hud_layer: Some(2),
                    ..LevelLook::default()
                })
                .collect(),
            hud: Some(Hud {
                fields: vec![Field {
                    at: [3, 2],
                    source: Source::Text("12".into()),
                    digits: 0,
                    divide: 1,
                    pad: ' ',
                    palette: 0,
                    when: Vec::new(),
                }],
                glyphs: vec![
                    Glyph {
                        set: 0,
                        palette: 0,
                        ch: '1',
                        pic: 3,
                    },
                    Glyph {
                        set: 0,
                        palette: 0,
                        ch: '2',
                        pic: 4,
                    },
                ],
                sprites: Vec::new(),
                sets: Vec::new(),
            }),
            ..Present::default()
        }
    }

    /// A scene's start rule (`#+ scene_when`) is tested after each tick on
    /// the model's counters and says once when its edge is crossed, with
    /// no change to what the game does: the same hashes with the rules and
    /// without. Nothing fires with no rules given, on the frame after a
    /// state put back or a reset, or a second time for a `once` rule, and
    /// a module loaded afresh keeps the rules and what fired.
    #[test]
    fn a_scenes_start_rule_fires_on_its_edge_outside_the_game() {
        // A counter that goes up one every 10 frames.
        let bundle = mosshop_bundle_with(|t| {
            t.replacen(
                "[counters.lives]",
                "[counters.beat]\nmax = 9999\nchange = [{ every = 10 }]\n\n[counters.lives]",
                1,
            )
        });
        let beat = |p: &Preview| {
            let i = p.interp.spec().counters.index_of("beat").unwrap();
            p.interp.world().counters[i]
        };
        let rules = |once: &str| {
            format!(
                "gp-art 1\n#+ scene credits scenes/credits.txt\n#+ scene_when credits {once}after beat == 1 then beat == 2\n"
            )
        };
        // The frames a rule fires on over `n` ticks, and each tick's hash.
        let play = |p: &mut Preview, n: usize| -> (Vec<u64>, Vec<[u8; 32]>) {
            let (mut fired, mut hashes) = (Vec::new(), Vec::new());
            for _ in 0..n {
                p.step(0, false).unwrap();
                hashes.push(p.hash());
                if let Some(name) = p.scene_due() {
                    assert_eq!(name, "credits");
                    fired.push(p.interp.world().frame);
                }
            }
            (fired, hashes)
        };
        // No rules given (test, `run=` and control mode): nothing fires.
        let mut plain = Preview::load(&bundle).unwrap();
        let (none, plain_hashes) = play(&mut plain, 40);
        assert!(none.is_empty());
        assert_eq!(beat(&plain), 4);
        // With the rule: once, on the frame the counter goes from 1 to 2,
        // and the game is the same game.
        let mut p = Preview::load(&bundle).unwrap();
        assert_eq!(p.set_scene_rules(&rules("")).unwrap(), 1);
        let start = p.state();
        let (fired, hashes) = play(&mut p, 40);
        assert_eq!(fired.len(), 1, "{fired:?}");
        let at = fired[0];
        assert_eq!(hashes, plain_hashes);
        // The state put back to the start: the edge is crossed again and
        // fires again, since the rule isn't `once`.
        p.load_state(&start).unwrap();
        assert_eq!(play(&mut p, 40).0, [at]);
        // Put back to the frame before the edge: the frame after has no
        // frame before it, so nothing fires.
        p.load_state(&start).unwrap();
        let before = (0..)
            .find_map(|_| {
                let s = p.state();
                p.step(0, false).unwrap();
                (p.interp.world().frame == at).then_some(s)
            })
            .unwrap();
        assert_eq!(p.scene_due().as_deref(), Some("credits"));
        p.load_state(&before).unwrap();
        assert!(play(&mut p, 5).0.is_empty());
        // A reset in place of the tick that would cross the edge fires
        // nothing: the game starts over, and the frame has none before it.
        // A rule a reset alone would cross (the counter back to 0 from 1).
        let mut r = Preview::load(&bundle).unwrap();
        r.set_scene_rules(
            "gp-art 1\n#+ scene credits c.txt\n#+ scene_when credits after beat == 1 then beat == 0\n",
        )
        .unwrap();
        assert!(play(&mut r, 15).0.is_empty());
        assert_eq!(beat(&r), 1);
        r.step(0, true).unwrap();
        assert_eq!(beat(&r), 0);
        assert_eq!(r.scene_due(), None);
        // A `once` rule fires the first time and never again, through the
        // rules given again and a module loaded afresh (a restart).
        let mut q = Preview::load(&bundle).unwrap();
        q.set_scene_rules(&rules("once ")).unwrap();
        let start = q.state();
        assert_eq!(play(&mut q, 40).0, [at]);
        q.load_state(&start).unwrap();
        assert!(play(&mut q, 40).0.is_empty());
        q.set_scene_rules(&rules("once ")).unwrap();
        q.load_state(&start).unwrap();
        assert!(play(&mut q, 40).0.is_empty());
        let kept = q.take_starter();
        let mut again = Preview::load(&bundle).unwrap();
        again.keep_starter(kept);
        assert!(play(&mut again, 40).0.is_empty());
        // The rules taken away: nothing is tested.
        assert_eq!(p.set_scene_rules("").unwrap(), 0);
        p.load_state(&start).unwrap();
        assert!(play(&mut p, 40).0.is_empty());
        // Rules the reader refuses are an error, and the ones before stay.
        assert!(
            q.set_scene_rules("gp-art 1\n#+ scene_when credits beat == 2\n")
                .is_ok()
        );
        assert!(q.set_scene_rules("not rules").is_err());
    }

    /// A look's scene on the page: `load_art` lists the scenes its rules
    /// name, `add_scene` takes one's text and numbers its pictures after
    /// the look's, and `scene_frame` gives its frames, the same whatever
    /// the game has done and without changing the game's state.
    #[test]
    fn a_looks_scene_is_given_and_drawn_without_the_game() {
        let bundle = mosshop_bundle();
        let rules = "gp-art 1\nscale 2\npic frame-0-0.png art/tall.png 16 200 0 -184\n#+ scene credits scenes/credits.txt settings Credits\n#+ scene quiet scenes/quiet.txt\n";
        let mut page = Preview::load(&bundle).unwrap();
        let present = hud_present(page.interp.spec());
        page.load_present(&gp_present::text::write(&present))
            .unwrap();
        // No look: no scene to give, and no frame.
        assert!(page.add_scene("credits", "gp-scene 1\n").is_err());
        assert_eq!(page.scene_frame("credits", 0).unwrap(), None);
        let listed: serde_json::Value =
            serde_json::from_str(&page.load_art(rules).unwrap()).unwrap();
        assert_eq!(
            listed["scenes"],
            serde_json::json!([
                ["credits", "scenes/credits.txt", "Credits"],
                ["quiet", "scenes/quiet.txt", null]
            ])
        );
        assert_eq!(page.scene_frame("credits", 0).unwrap(), None);
        let scene = "gp-scene 1\nclear 9 8 7\nbefore 3\nstill 0 0 64 48 scenes/night.png\nfigure 8 8 2 frame-0-0.png:4\n";
        let files: Vec<String> =
            serde_json::from_str(&page.add_scene("credits", scene).unwrap()).unwrap();
        assert_eq!(files, ["art/tall.png", "scenes/night.png"]);
        assert!(
            page.add_scene("credits", "gp-scene 1\nwobble\n")
                .unwrap_err()
                .starts_with("scene line 2")
        );
        assert!(page.add_scene("outro", scene).is_err());
        let [_, _, w, h] = present.screen.visible();
        let first = page.scene_frame("credits", 0).unwrap().unwrap();
        let v: serde_json::Value = serde_json::from_str(&first).unwrap();
        assert_eq!(v["size"], serde_json::json!([w, h]));
        assert_eq!(v["scale"], 2);
        assert_eq!(v["clear"], serde_json::json!([9, 8, 7]));
        // The still, then the figure at twice the hero's picture's size.
        assert_eq!(
            v["draws"],
            serde_json::json!([
                [
                    ["art", 1],
                    0,
                    0,
                    64 * 16,
                    48 * 16,
                    false,
                    false,
                    255,
                    [],
                    null
                ],
                [
                    ["art", 0],
                    8 * 16,
                    (8 - 184 * 2) * 16,
                    32 * 16,
                    400 * 16,
                    false,
                    false,
                    255,
                    [],
                    null
                ]
            ])
        );
        // Over after its `before` frames, having no text.
        assert!(page.scene_frame("credits", 2).unwrap().is_some());
        assert_eq!(page.scene_frame("credits", 3).unwrap(), None);
        // The game played on changes no frame of it, and asking for one
        // changes nothing of the game.
        let before = page.hash();
        assert_eq!(page.scene_frame("credits", 0).unwrap().unwrap(), first);
        assert_eq!(page.hash(), before);
        for _ in 0..30 {
            page.step(0x80, false).unwrap();
        }
        assert_eq!(page.scene_frame("credits", 0).unwrap().unwrap(), first);
        // The rules loaded again forget it, until it is given again.
        page.load_art(rules).unwrap();
        assert_eq!(page.scene_frame("credits", 0).unwrap(), None);
        page.add_scene("credits", scene).unwrap();
        assert_eq!(page.scene_frame("credits", 0).unwrap().unwrap(), first);
        // A look that says nothing of the scale it is drawn at has no
        // `draw` in a frame, the game's or a scene's; one that asks for a
        // smaller scale than its own has it in both.
        let game: serde_json::Value = serde_json::from_str(&page.art_frame().unwrap()).unwrap();
        assert_eq!(game["scale"], 2);
        assert!(game.get("draw").is_none() && v.get("draw").is_none());
        page.load_art(&format!("{rules}#+ draw_scale 1\n")).unwrap();
        page.add_scene("credits", scene).unwrap();
        for frame in [
            page.art_frame().unwrap(),
            page.scene_frame("credits", 0).unwrap().unwrap(),
        ] {
            let v: serde_json::Value = serde_json::from_str(&frame).unwrap();
            assert_eq!((&v["scale"], &v["draw"]), (&2.into(), &1.into()), "{frame}");
        }
    }

    /// The game's regions (preview.json's `regions`, given once with
    /// `set_regions`) hold a large-art look's `#+ in` line: the hero
    /// standing at Moss Hop's start is drawn in the region's picture while
    /// its box holds the hero's feet, in its full picture when the region
    /// is elsewhere or none is given, and a look loaded after keeps them.
    #[test]
    fn the_games_regions_hold_a_looks_in_lines() {
        let bundle = mosshop_bundle();
        let rules = "gp-art 1\nscale 2\npic frame-0-0.png art/tall.png 16 200 0 -184\n#+ in start pic frame-0-0.png art/short.png 16 16 0 0\n";
        let drawn = |regions: &str, after: bool| {
            let mut page = Preview::load(&bundle).unwrap();
            let present = hud_present(page.interp.spec());
            page.load_present(&gp_present::text::write(&present))
                .unwrap();
            if after {
                page.set_regions(regions).unwrap();
            }
            let files: serde_json::Value =
                serde_json::from_str(&page.load_art(rules).unwrap()).unwrap();
            assert_eq!(
                files["files"],
                serde_json::json!(["art/tall.png", "art/short.png"])
            );
            if !after {
                page.set_regions(regions).unwrap();
            }
            for _ in 0..30 {
                page.step(0x80, false).unwrap();
            }
            let json: serde_json::Value = serde_json::from_str(&page.art_frame().unwrap()).unwrap();
            let arts: Vec<i64> = json["draws"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|d| d[0][0] == "art")
                .map(|d| d[0][1].as_i64().unwrap())
                .collect();
            arts
        };
        // Every body is drawn with frame-0-0 here: the hero and the two
        // slugs, which patrol away from the start.
        let start = r#"[["start", "level-main.png", 0, 160, 64, 32]]"#;
        assert_eq!(drawn(start, false), [1, 0, 0]);
        assert_eq!(drawn(start, true), [1, 0, 0]);
        assert_eq!(
            drawn(r#"[["start", "level-main.png", 200, 160, 64, 32]]"#, false),
            [0, 0, 0]
        );
        assert_eq!(drawn("[]", false), [0, 0, 0]);
        assert!(Preview::load(&bundle).unwrap().set_regions("{}").is_err());
    }

    /// The page's module (this crate, which gp_web.wasm is) and a native
    /// runtime that drives gp_present itself draw the same large-art frame
    /// of Moss Hop: with a made-up theme whose hero is drawn tall enough
    /// to stand across the HUD's row, the text under the hero by default,
    /// and over it with `#+ hud_over` or `#+ hud_over 2`.
    #[test]
    fn the_page_and_a_native_runtime_draw_the_same_frame_with_the_hud_over() {
        let bundle = mosshop_bundle();
        let input = |f: u32| if f % 40 < 8 { 0x81 } else { 0x80 };
        for (extra, over) in [
            ("", false),
            ("#+ hud_over\n", true),
            ("#+ hud_over 2\n", true),
        ] {
            let rules =
                format!("gp-art 1\nscale 2\npic frame-0-0.png art/tall.png 16 200 0 -184\n{extra}");
            let mut page = Preview::load(&bundle).unwrap();
            let present = hud_present(page.interp.spec());
            page.load_present(&gp_present::text::write(&present))
                .unwrap();
            page.load_art(&rules).unwrap();
            // The native side: its own interpreter, animation, view and
            // painter, from gp_present alone.
            let b = Bundle::from_bytes(&bundle).unwrap();
            let mut interp = Interp::from_bundle(&b).unwrap();
            let art = gp_present::art::Art::new(
                gp_present::art::ArtRules::read(&rules).unwrap(),
                &present,
            )
            .unwrap();
            let mut anim = gp_present::Animator::new();
            let mut viewer = gp_present::view::Viewer::default();
            let mut painter = gp_present::art::Painter::new();
            for f in 0..90 {
                page.step(input(f), false).unwrap();
                let events = interp
                    .advance(&InputFrame {
                        buttons: input(f).into(),
                        axes: Vec::new(),
                        reset: false,
                        pointer: None,
                    })
                    .unwrap();
                let (spec, world) = (interp.spec(), interp.world());
                anim.step(&present, spec, world);
                anim.fired(&present, spec, world, &events);
                let scene = anim.scene(&present, spec, world);
                viewer.step(&present, world, &scene);
                painter.step(&art, &scene);
            }
            let (spec, world) = (interp.spec(), interp.world());
            let scene = anim.scene(&present, spec, world);
            let fr = viewer.frame(&present, spec, world, &scene, gp_present::view::SUB);
            let native = painter.frame(&art, &present, &fr, present.screen.visible()[3]);
            let json: serde_json::Value = serde_json::from_str(&page.art_frame().unwrap()).unwrap();
            let draws = json["draws"].as_array().unwrap();
            assert_eq!(draws.len(), native.draws.len(), "{extra}");
            for (j, d) in draws.iter().zip(&native.draws) {
                let want = serde_json::json!([d.x, d.y, d.w, d.h, d.alpha, d.clip]);
                let got = serde_json::json!([j[1], j[2], j[3], j[4], j[7], j[9]]);
                assert_eq!(got, want, "{extra}");
            }
            // The hero's art, the text's first glyph: which is painted later.
            let at = |src: serde_json::Value| draws.iter().position(|d| d[0] == src).unwrap();
            let (hero, text) = (
                at(serde_json::json!(["art", 0])),
                at(serde_json::json!(["own", 3])),
            );
            assert_eq!(text > hero, over, "{extra}: hero at {hero}, text at {text}");
            // The hero stands across the text's row: its art spans y 16 to 24.
            let y = |v: &serde_json::Value| v.as_i64().unwrap() / gp_present::art::ART_SUB;
            let (h, t) = (&draws[hero], &draws[text]);
            assert!(
                y(&h[2]) <= y(&t[2]) && y(&h[2]) + y(&h[4]) >= y(&t[2]) + 8,
                "{h} {t}"
            );
        }
    }

    /// Moss Hop's model renamed, its slug naming a hook.
    fn hooked(name: &str, hook: &str) -> Vec<u8> {
        mosshop_bundle_with(|t| {
            let t = t
                .replace("name = \"mosshop\"", &format!("name = \"{name}\""))
                .replace(
                    "[entities.slug]\nrole = \"enemy\"",
                    &format!("[entities.slug]\next = \"{hook}\"\nrole = \"enemy\""),
                );
            assert!(t.contains(&format!("ext = \"{hook}\"")));
            t
        })
    }

    /// The preview runs the hooks `gp` registers for the model, with gp's
    /// label, and refuses a model naming a hook it has no crate for, as
    /// `gp interp run` does.
    #[test]
    fn registered_hooks_run_and_missing_ones_are_refused() {
        let p = Preview::load(&hooked("hooks_demo", "demo_turn")).unwrap();
        assert_eq!(p.hooks(), gp_exts::for_model("hooks_demo").unwrap().label);
        assert!(Preview::load(&mosshop_bundle()).unwrap().hooks().is_empty());
        let err = Preview::load(&hooked("hooks_missing", "nope"))
            .err()
            .expect("refused");
        assert!(
            err.contains("hooks_missing") && err.contains("nope"),
            "{err}"
        );
        // A hook runs: the demo turns the slug round every 30 frames, so
        // the hashes part from the model without it.
        let frames = format!("{}\n{}", gp_runtime::frames::HEADER, "00\n".repeat(40));
        let mut with = Preview::load(&hooked("hooks_demo", "demo_turn")).unwrap();
        let mut plain = Preview::load(&mosshop_bundle_with(|t| {
            t.replace("name = \"mosshop\"", "name = \"hooks_demo\"")
        }))
        .unwrap();
        assert_ne!(
            with.run_frames(&frames).unwrap(),
            plain.run_frames(&frames).unwrap()
        );
    }

    #[test]
    fn the_frames_header_is_the_generators() {
        assert_eq!(gp_runtime::frames::HEADER, gp_look::FRAMES_HEADER);
    }

    #[test]
    fn sound_plays_the_level_song_live() {
        // A made-up song: one pulse note held for 60 frames.
        let mut set = gp_sound::song::SongSet::new(gp_sound::apu::Region::Ntsc);
        set.instruments.push(gp_sound::song::Instrument {
            name: "lead".into(),
            voice: gp_sound::song::Voice::Pulse,
            role: Some("lead".into()),
            volume: vec![10],
            duty: vec![2],
            pitch: vec![],
            sample: None,
            notes: 1,
        });
        let tempo = gp_sound::song::Tempo {
            frames_per_row: 6,
            rows_per_pattern: 10,
        };
        let note = gp_sound::song::Placed {
            start: 0,
            note: gp_sound::song::Note {
                at: 0,
                len: 60,
                pitch: 69,
                fine: 0,
                instrument: 0,
                period: None,
            },
        };
        set.songs.push(gp_sound::song::Song {
            name: "tune".into(),
            kind: gp_sound::song::Kind::Music,
            origin: gp_sound::song::Origin::Edited,
            confidence: 1.0,
            driver: None,
            frames: 60,
            loop_frame: Some(0),
            tempo,
            tracks: vec![gp_sound::song::Track::from_placed(
                gp_sound::apu::Channel::Pulse1,
                &[note],
                tempo,
                60,
            )],
            request: None,
            event: None,
            level: None,
            state: None,
            captured: None,
            notes: vec![],
        });
        let cues = gp_present::sound::Cues {
            level: vec![(0, "music/tune".into())],
            ..Default::default()
        };
        let art = gp_look::sound::SoundArt {
            cues,
            files: vec![],
            sets: [("music".to_string(), set.to_text())].into(),
            ..Default::default()
        };
        let mut s = Sound::load(&gp_look::sound::web_bundle(&art)).unwrap();
        let w = gp_sim::World::default();
        let mut loud = 0;
        for _ in 0..10 {
            s.step(&w, &[], &[]);
            assert!((733..=735).contains(&s.samples.len()));
            loud += s.samples.iter().filter(|x| x.unsigned_abs() > 1000).count();
        }
        assert!(loud > 1000, "the song sounds");
    }

    /// The autosave policy after a tick: due on the tick that starts a
    /// level, and on no other. Walking right, Moss Hop's hero meets the
    /// first slug and the level starts again: frame 147 first.
    #[test]
    fn the_preview_autosaves_as_a_level_starts() {
        let mut p = Preview::load(&mosshop_bundle()).unwrap();
        let mut due = Vec::new();
        for _ in 0..600 {
            p.step_pads(0x80, false).unwrap();
            if p.autosave_due() {
                due.push(p.interp.world().frame);
            }
        }
        assert_eq!(due, [147, 295, 563]);
    }

    /// The preview passes the runtime shell standard's check: saves, loads
    /// onto the straight run's hashes, refuses another build's save, and
    /// its ring rewinds onto them too.
    #[test]
    fn the_preview_passes_the_shell_check() {
        let mut p = Preview::load(&mosshop_bundle()).unwrap();
        let mut t = ShellTarget {
            preview: &mut p,
            profile: "retro".into(),
        };
        let input = gp_present::shell::made_up_input(240);
        let mut store = gp_present::shell::Memory::default();
        let c = gp_present::shell::check(&mut t, &mut store, &input).unwrap();
        assert_eq!((c.frames, c.refused.len()), (240, 5));
        assert_eq!(c.resumed_at, c.rewound_to);
        // The Saves line reads the preview's own record: its frame, mode
        // and stamp, and another version's refused by the same sentence.
        let rec = p.save_record("retro");
        let line = p.slot_line(1, Some(&rec), Some(7), "retro");
        let s = line.save.unwrap();
        assert_eq!(
            (s.frame, s.profile.as_str(), s.saved_at, s.refused),
            (p.interp.world().frame, "retro", Some(7), None)
        );
        let mut r = gp_sim::save::Record::read(&rec).unwrap();
        r.digest = "0".repeat(64);
        let other = p.slot_line(2, Some(&r.to_bytes()), None, "retro");
        assert_eq!(other.save.unwrap().refused, Some(gp_sim::save::OTHER_BUILD));
        assert!(p.slot_line(3, None, None, "retro").save.is_none());
        // The page's ring: two frames a step, back to the newest before now.
        p.ring_reset(60.0);
        for _ in 0..10 {
            p.step_pads(0x80, false).unwrap();
            p.ring_note();
        }
        let at = p.state();
        assert!(p.ring_back().unwrap());
        assert_eq!(p.interp.world().frame, 248);
        p.ring_clear();
        assert!(!p.ring_back().unwrap());
        assert_ne!(p.state(), at);
    }
}
