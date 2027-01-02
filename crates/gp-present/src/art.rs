//! Large-art looks: a look whose pictures are drawn bigger than the game's
//! own, at the place and size of the picture each stands for, with a few
//! drawing rules (docs/formats/theme.md, "Large-art rules"). The game never sees
//! any of it: bodies keep their places and boxes, and only how each is
//! drawn changes.
//!
//! A look names its rules file with a line `art <file>` in `look.txt`. The
//! rules (`gp-art 1`, one per line, `#` starts a note) name the build's
//! pictures by file name, as `present.txt` does, levels by their level
//! picture's file name, and the look's own art files by their paths in the
//! look's folder. Sizes and places are in game pixels unless a line says
//! otherwise.
//!
//! - `scale N`: canvas pixels per game pixel, so the art keeps its detail.
//! - `#+ draw_scale N`: the scale a page draws at when none is picked, no
//!   larger than `scale` (a look at 8 that asks for 4); without it, `scale`.
//! - `limit off`: drawn without the console's sprite limit (the art isn't
//!   the console's 8-pixel sprites).
//! - `pic BUILD ART W H DX DY`: the build's picture `BUILD` is drawn as
//!   `ART`, `W` by `H`, moved by `DX`, `DY` from where the build's goes.
//! - `timed BUILD FROM TO ART W H DX DY [every=N] [after=BUILD2] [wait=N]
//!   [hide]`: while a body has shown `BUILD` for `FROM` to `TO` frames
//!   (or, with `every`, at that point of a repeat of `N` frames on the
//!   look's clock), it shows `ART` instead; with `after`, only when the
//!   picture before the last was `BUILD2`; with `wait`, only once it has
//!   shown `BUILD` that long. The first rule of a picture that holds wins.
//!   `hide`: the pose holds something, and the `held` pictures by it
//!   aren't drawn.
//! - `also BUILD ART W H DX DY [from=A] [to=B] [every=N]`: `ART` drawn
//!   with a body while it shows `BUILD`, over it, placed as a `pic` line
//!   places its art. With `from` or `to`, only while the body has shown
//!   `BUILD` for `A` up to `B` frames (from 0 and without end when one
//!   isn't given), the frames a `timed` rule counts; with `every`, at
//!   that point of a repeat of `N` frames on the look's clock, as `timed`
//!   has it. Lines of one picture with ranges that follow each other are
//!   an overlay that changes while the body's own picture stays (a glass
//!   draining in a hand). `#+ also ...` is the same rule, written so that
//!   a reader from before the ranges passes the line over.
//! - `held BUILD...`: not drawn within 48 by 38 pixels of a body in a
//!   `hide` pose (a ball in hand).
//! - `face BUILD...`: turned the way the body really moves, once it has
//!   gone `face_turn N` pixels (default 6) the new way, so the game's
//!   small back-and-forth doesn't turn it.
//! - `near ART W H DX DY`, `near_when BUILD...`, `near_other BUILD...`: a
//!   body showing a `near_when` picture shows `ART` while a body showing a
//!   `near_other` picture stands level with it, turned toward that body.
//! - `elsewhere LEVEL DX DY BUILD...`: those pictures move by `DX`, `DY`
//!   on every level but `LEVEL`.
//! - `prop LEVEL ART X Y W H`, then `prop_over BUILD...` and `prop_burst
//!   BUILD...`: on `LEVEL`, `ART` is drawn over the `prop_over` bodies
//!   where they pass behind its box; one that lands on it isn't drawn, and
//!   the `prop_burst` pictures play there, 7 frames each, growing.
//! - `drift LEVEL Y RISE EVERY`, then `drift_art ART W H` (W and H in
//!   sixteenths of a pixel) and `drift_at X PHASE` (`PHASE` in thousandths
//!   of a rise): on `LEVEL`, the arts rise `RISE` pixels from `Y` at each
//!   `X`, one rise every `EVERY` frames, fading in and out, swaying.
//!
//! Lines added since `gp-art 1` began start with `#+`, which a reader from
//! before them takes for a note: a page built before a line draws the look
//! without it rather than refusing the look. A `#+` line this reader can't
//! read is passed over the same way ([`ArtRules::skipped`]).
//!
//! - `#+ hud_over [ROW...]`: the HUD's layer and the text in its background
//!   are drawn after the bodies (after their ghosts, before the dimmed wall
//!   and the props), in those rows of 8 pixels from the screen's top, or
//!   all of them with no row named. Without it they are drawn under the
//!   bodies, as before. The HUD's sprites are drawn last either way.
//! - `#+ in REGION pic ...` and `#+ in REGION timed ...`: a `pic` or
//!   `timed` rule that holds only while the body's picture has the middle
//!   of its bottom row in the named region of the stage. In a region, its
//!   `in` rules come first (its timed ones that hold, then its picture);
//!   elsewhere the picture's other rules, as before. The regions are named
//!   in the game's kit and given with [`Art::set_regions`]; until then no
//!   `in` rule holds.
//! - `#+ on SCREEN... pic ...`, `#+ on SCREEN... timed ...` and `#+ on
//!   SCREEN... also ...`: a `pic`, `timed` or `also` rule that holds only
//!   while the level picture is one of those screens (or a board's stage
//!   of one, `SCREEN-N`). There its `on` rules come first, after any `in`
//!   rule that holds (its timed ones that hold, then its picture), and its
//!   `on` `also` pictures are drawn in place of its plain ones; on any
//!   other screen the plain rules hold, as before.
//! - `#+ with PICTURE... pic ...`, `#+ with PICTURE... timed ...` and `#+
//!   with PICTURE... also ...`: a `pic`, `timed` or `also` rule that holds
//!   only while the figure the body is part of shows one of those pictures
//!   (the body itself, or another body of the figure, [`Scene::figure`]):
//!   a part many figures share, a hand every guest draws beside his own
//!   body, drawn as one figure's picture only in that figure. Its `with`
//!   rules come first (its timed ones that hold, then its picture), then
//!   the `in`, `on` and plain ones, and its `with` `also` pictures that hold
//!   are drawn in place of its others. A figure showing none of them draws
//!   the part by its other rules, the game's own picture where it has none.
//!   A picture written `NAME*N` holds while at least N of the figure's
//!   bodies show it (a drink's bands, one sprite a band), and its sprite is
//!   a part of the figure beside it. Written `NAME*N+DX` (or `-DX`), the
//!   bodies are counted DX right of the body the rule draws on instead, of
//!   any figure.
//! - `#+ when COUNTER CMP VALUE... pic ...`, `#+ when COUNTER CMP VALUE...
//!   timed ...` and `#+ when COUNTER CMP VALUE... also ...`: a `pic`,
//!   `timed` or `also` rule that holds only on the frames every test
//!   holds (a model counter's name, one of `<` `<=` `==` `!=` `>=` `>`, a
//!   whole number, as a `#+ room_react_when` line tests them): a picture
//!   that differs by where the game is, a mask over a counter top that is
//!   wood in one bar and steel in the next. Its `when` rules come first of
//!   all, in the order of their lines: the first whose tests hold and that
//!   holds itself (a `timed` one in its frames, a `pic` always) is the
//!   body's picture; when none does, the `with`, `in`, `on` and plain
//!   rules, as before. Its `when` `also` pictures whose tests hold are
//!   drawn in place of its others. A counter the model hasn't got holds no
//!   test. The runtime answers the tests ([`Painter::frame_when`]); one
//!   that gives no counters ([`Painter::frame`]) draws as if no test held.
//! - `#+ scene NAME FILE [settings TITLE...]` and `#+ scene_when NAME
//!   [once] [after COUNTER CMP VALUE... then] COUNTER CMP VALUE...`: a
//!   scene the look adds to the game, played by the shell with the game
//!   held ([`crate::scene`]): its name (lowercase letters, digits, `-` and
//!   `_`), its file in the look's folder, the title of its row on the
//!   settings screen when it has one, and when it starts by itself. The
//!   runtime gives the file's text with [`Art::add_scene`].
//! - `#+ under ENTITY DX DY PIECE:FRAMES...`, after the `stage` line: a
//!   stage piece drawn under every body of that entity (a board's body
//!   whose picture is named `sprite-ENTITY-CODE`), whatever its pose: a
//!   shadow, a disc a character hovers on. Its middle is `DX` screen
//!   pixels right of the middle of the body's picture box and its top `DY`
//!   screen pixels below the box's bottom row (either may be negative);
//!   the piece keeps its own size (`stage_piece`'s `W H`, in stage
//!   pixels) and is not turned when the body is. Each `PIECE` in turn is
//!   held `FRAMES` game frames, over and over, by the game's own frame
//!   number as a `#+ room_react` cycle is, so a clip replays the same. It
//!   is drawn after the room and its `room_react` pieces and before the
//!   bodies ([`Art::under_draws`]). `#+ on SCREEN... under ...` holds only
//!   on those screens; a plain line holds on every screen.
//! - `#+ show_through LOWER... under UPPER...`: a board game's pictures
//!   (by their names) where the board's sprite of an `UPPER` picture,
//!   drawn over a sprite of a `LOWER` one, is see-through: there the
//!   board shows the lower sprite through the upper one (a can's top
//!   between a man's hands), so the theme draws its `LOWER` picture again
//!   over its `UPPER` one, cut to those pixels ([`ShowThrough`]).
//! - `#+ mask_sprite PICTURE...`: a board game's pictures whose sprites
//!   hide what lies under them (their mask pixels, colour 8, draw nothing
//!   and keep the sprites of earlier entries out): where the board draws
//!   one, the theme's screen is drawn again over the bodies of earlier
//!   entries, cut to those pixels, at the sprite's place in the board's
//!   order ([`ArtRules::mask_sprite`]). With `edge=art` on the line,
//!   within a game pixel of the mask's edge (either side) only the
//!   room's top piece there is drawn again, so its own clear pixels make
//!   the edge at the art's scale ([`top_piece`]). It holds on every
//!   screen, a screen drawn by place too: there the room drawn again is
//!   the screen's stage and its placed pieces (GitHub issue 306).
//! - `#+ room SCREEN...`, `#+ room_cells`, `#+ room_fill`, `#+ room_run`,
//!   `#+ room_box`, `#+ room_at`, `#+ room_react` and `#+ room_scroll`: an
//!   arcade game's screens built from the stage's pieces on the cells of the screen the player's lift gives
//!   ([`room`]). The runtime gives each screen's cells with
//!   [`Art::build_room`].
//! - `#+ sprite NAME [depth N]`, `#+ sprite_anchor`, `#+ sprite_input`,
//!   `#+ sprite_frame` and `#+ sprite_slot`: sprites that hold other
//!   sprites, their parts turned on and their frames picked by the bodies
//!   the game draws, the bodies they claim drawn by them alone
//!   ([`sprite`]).
//! - `#+ font`, `#+ font_licence` and `#+ type`: a font file of the theme's
//!   and what of the model's words is written in it ([`typeface`]).
//! - `#+ panel`, `#+ panel_on` and `#+ panel_at`: a box of any size from one
//!   small picture, its corners kept, and the words it is drawn under or the
//!   place it has with none ([`panel`]).
//!
//! - `#+ play ENTITY NAME FROM TO ART W H DX DY [over]
//!   [transform=a,b,c,d,e,f]`: a picture of a pose sequence the game's hook
//!   starts by name, for the frames FROM up to TO of it ([`plays`]).
//! - `#+ timed ...`, and `transform=a,b,c,d,e,f` on it and on `#+ also`:
//!   the `timed` rule on a line an older reader passes over, and a
//!   transform on its picture, about its foot ([`plays`]).
//! - `#+ lit WHITE HALO COVER`: how a body in a burst of light is drawn
//!   ([`lit`]; GitHub issue 447).
//! - `#+ stands TALL`: a routine's actor is drawn at its place's size
//!   ([`stands`]; GitHub issue 465).
//! - `#+ emitter NAME COUNT LIFE LIFE SPEED SPEED ANGLE ANGLE PULL FADE
//!   SEED W H color=RRGGBB|art=FILE`: the particles of a burst the game's
//!   model starts by this name ([`crate::particles::Emitter`],
//!   [`bursts`]).
//! - `#+ far_layer SCREEN NAME ART W H X Y ALONG ACROSS REPEAT STAND`: a
//!   picture that slides with the level's camera at a rate of its own,
//!   behind the level, over it or in front of the bodies ([`far`]).
//! - `#+ sky SCREEN [X Y W H]`: where a level's own picture is sky, clear
//!   for the far layers behind it ([`far`]).
//!
//! A [`Painter`] steps once after each game frame, keeping what the rules
//! need from frame to frame. [`Painter::frame`] turns a framed scene into
//! an [`ArtFrame`]: every picture to paint, in order, placed in the window.
//! Every runtime paints that list and keeps no rules of its own, so the web
//! page and the native player show the same frame. Whole numbers only.

use crate::view::Framed;
use crate::{Draw, Present, Scene};

pub mod angles;
pub mod bursts;
pub mod depth;
pub mod far;
pub mod faults;
pub mod ground;
pub mod lit;
pub mod panel;
pub mod plays;
pub mod room;
mod spans;
pub mod sprite;
pub mod stage;
pub mod stands;
pub mod typeface;
use room::RoomRules;
use stage::{Stage, StageRules, StageSrc};

/// The rules file's first line.
pub const ART_HEADER: &str = "gp-art 1";

/// What starts a line an older reader passes over as a note (`#+
/// hud_over`, `#+ in REGION pic ...`): a rule added since, which a page
/// built before it draws without.
pub const ADDED: &str = "#+";

/// Parts of a game pixel in an [`ArtDraw`]'s place and size.
pub const ART_SUB: i64 = 16;

/// An art file at a size and an offset, in game pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sized {
    pub art: String,
    pub size: [i64; 2],
    pub offset: [i64; 2],
    /// A transform about the picture's foot, the middle of its bottom edge
    /// (`transform=`; [`plays`]), its numbers as [`crate::place::IDENTITY`]
    /// has them.
    pub transform: Option<[i64; 6]>,
}

/// One picture a large-art look draws in place of one of the build's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtPic {
    /// The build's picture, by file name.
    pub build: String,
    pub art: Sized,
}

/// Another picture drawn with a body while it shows one, over it: always,
/// or while the body has shown its picture for `from` up to `to` frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Also {
    /// The build's picture, by file name.
    pub build: String,
    pub art: Sized,
    /// The first frame it is drawn on, 0 when the line gives none.
    pub from: u64,
    /// The first frame it is no longer drawn on, `u64::MAX` when the line
    /// gives none.
    pub to: u64,
    /// A repeat on the look's clock, 0 for none, as a [`Timed`] has it.
    pub every: u64,
}

/// Another picture while a body has shown one for a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timed {
    pub build: String,
    pub from: u64,
    pub to: u64,
    pub art: Sized,
    /// A repeat on the look's clock, 0 for none.
    pub every: u64,
    pub after: Option<String>,
    pub wait: u64,
    pub hide: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Near {
    pub art: Sized,
    pub when: Vec<String>,
    pub other: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elsewhere {
    pub level: String,
    pub offset: [i64; 2],
    pub builds: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prop {
    pub level: String,
    pub art: String,
    /// x, y, w, h.
    pub rect: [i64; 4],
    pub over: Vec<String>,
    pub burst: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drift {
    pub level: String,
    pub y: i64,
    pub rise: i64,
    pub every: u64,
    /// Each art and its size in sixteenths of a pixel.
    pub arts: Vec<(String, [i64; 2])>,
    /// Each place's x and phase in thousandths.
    pub at: Vec<(i64, i64)>,
}

/// A large-art look's rules, as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtRules {
    pub scale: u32,
    /// `#+ draw_scale N`: the scale a page draws the look at when no scale
    /// is picked, 1 to 16 as read ([`ArtRules::drawn_scale`] is what a
    /// page takes). None: the look's own `scale`.
    pub draw_scale: Option<u32>,
    /// Whether the console's sprite limit is drawn.
    pub limit: bool,
    pub pics: Vec<ArtPic>,
    /// `also BUILD ART W H DX DY [from=A] [to=B] [every=N]`: another
    /// picture drawn with a body while it shows BUILD, over it (a tap's
    /// lever in a pose that holds it), with a range only while the body
    /// has shown BUILD that long (a glass draining in a hand).
    pub also: Vec<Also>,
    pub timed: Vec<Timed>,
    pub held: Vec<String>,
    pub face: Vec<String>,
    pub face_turn: i64,
    pub near: Option<Near>,
    pub elsewhere: Vec<Elsewhere>,
    pub props: Vec<Prop>,
    pub drift: Option<Drift>,
    /// The stages built from pieces (`stage`), or None.
    pub stage: Option<StageRules>,
    /// `#+ hud_over [ROW...]`: the HUD's layer and the text in its
    /// background drawn after the bodies, in those rows of 8 pixels from
    /// the screen's top (all of them with none named). None, the default,
    /// draws them under the bodies.
    pub hud_over: Option<Vec<i64>>,
    /// `#+ text_center X0 X1 [Y0 Y1]`: a board game's text lines that lie
    /// within columns X0 to X1 (cells of 16 pixels), and in rows Y0 to Y1
    /// when they are given, drawn centred between the columns, their
    /// spaces at either end left out: `[X0, X1, Y0, Y1]`, rows 0 to 63
    /// when none are given.
    pub text_center: Vec<[i64; 4]>,
    /// `#+ recolor BUILD N=RRGGBB...`: a board game's picture drawn as the
    /// board draws it, each of its pixels of colour number N (1 to 15, the
    /// picture's own numbers) in the colour given instead, or drawn as
    /// nothing with `N=-` (what is under it shows): a part of a picture the
    /// theme restyles where the rest (a hand on a lever) stays the game's,
    /// pixel for pixel. `box=X0,Y0,X1,Y1` first keeps the rule to those of
    /// the picture's own pixels (0 to 31, before any mirroring).
    pub recolor: Vec<Recolor>,
    /// `#+ text_say SLOT WORDS...`: a board game's text (by its slot) drawn
    /// in the theme's letters as these words instead, in its own cells: a
    /// line the theme words its own way.
    pub text_say: Vec<(String, String)>,
    /// `#+ counter_off COUNTER [when COUNTER CMP VALUE...]`: a board game's
    /// counter (by the model's name for it) drawn by neither the theme nor
    /// the board while every test holds, always with none: a second
    /// player's score left off while no second player plays.
    pub counter_off: Vec<CounterOff>,
    /// `#+ in REGION pic ...`: a picture drawn only while the body is in a
    /// named region of the stage.
    pub region_pics: Vec<(String, ArtPic)>,
    /// `#+ in REGION timed ...`, likewise.
    pub region_timed: Vec<(String, Timed)>,
    /// `#+ on SCREEN... pic|timed|also ...`: rules that hold only on those
    /// screens.
    pub on_screen: Vec<OnScreen>,
    /// `#+ with PICTURE... pic|timed|also ...`: rules that hold only while
    /// another part of the same figure shows one of those pictures.
    pub with_figure: Vec<WithFigure>,
    /// `#+ when COUNTER CMP VALUE... pic|timed|also ...`: rules that hold
    /// only while every test of the model's counters holds.
    pub when_counters: Vec<WhenCounters>,
    /// `#+ scene NAME FILE [settings TITLE...]`: the scenes the look adds.
    pub scenes: Vec<SceneRule>,
    /// `#+ scene_when NAME ...`: when a scene starts by itself.
    pub scene_when: Vec<SceneWhen>,
    /// `#+ under ENTITY DX DY PIECE:FRAMES...`: stage pieces drawn under an
    /// entity's bodies.
    pub under: Vec<Under>,
    /// `#+ show_through LOWER... under UPPER...`: a board game's LOWER
    /// pictures drawn again over its UPPER ones where the board's UPPER
    /// sprite is see-through over the LOWER sprite.
    pub show_through: Vec<ShowThrough>,
    /// `#+ mask_sprite PICTURE...`: a board game's pictures (by name,
    /// `sprite-ENTITY-CODE` or `@BANK`) whose mask pixels hide the
    /// sprites of earlier entries: the theme's screen is drawn again over
    /// the bodies drawn before such a sprite, cut to its mask pixels, on
    /// the frames the board draws it (a door's leaf that a figure walks
    /// behind, and nothing while no sprite stands in the doorway).
    pub mask_sprite: Vec<String>,
    /// The `mask_sprite` pictures named on a line with `edge=art`: within
    /// a game pixel of the mask's edge the room's top piece is drawn
    /// again rather than the whole room, so its own clear pixels cut the
    /// figures under it at the art's scale ([`top_piece`]).
    pub mask_edge: Vec<String>,
    /// `#+ room SCREEN...` and the lines after it: screens built from the
    /// stage's pieces ([`room`]).
    pub rooms: Vec<RoomRules>,
    /// `#+ sprite NAME` and the lines that name it: sprites that hold
    /// other sprites ([`sprite`]).
    pub sprites: Vec<sprite::SpriteRule>,
    /// The `#+` lines this reader can't read, by line number, passed over
    /// as an older reader passes over every `#+` line.
    pub skipped: Vec<(usize, String)>,
    /// The rules of a theme on the new format: its view, places, pieces,
    /// per-line layers and transforms ([`depth`]; GitHub issue 297).
    pub depth: depth::DepthRules,
    /// `#+ play ENTITY NAME ...`: pictures of a sequence a hook starts.
    pub plays: Vec<plays::PlayRule>,
    /// `#+ play_as ENTITY OTHER`: an entity that takes another's `#+ play`
    /// lines ([`ArtRules::plays_of`]; GitHub issue 464).
    pub play_as: Vec<[String; 2]>,
    /// `#+ made_at PERCENT ENTITY [NAME...]`: the size those sequences'
    /// pictures are made at ([`plays`]).
    pub made_at: Vec<plays::MadeAt>,
    /// `#+ pack ENTITY NAME FILE`: a sequence's pictures in one file
    /// ([`plays`]).
    pub packs: Vec<plays::Pack>,
    /// `#+ emitter NAME ...`: what the bursts of that name look like.
    pub emitters: Vec<crate::particles::Emitter>,
    /// `#+ lit WHITE HALO COVER`: how a body in a burst of light is drawn
    /// ([`lit`]). None: [`lit::PLAIN`].
    pub lit: Option<[i64; 3]>,
    /// `#+ stands TALL`: a routine's actor is drawn at its place's size,
    /// TALL pixels of its picture that tall ([`stands`]). None: as it is.
    pub stands: Option<i64>,
    /// `#+ font` and `#+ type`: the theme's fonts ([`typeface`]).
    pub typeface: typeface::TypeRules,
    /// `#+ panel`, `#+ panel_on` and `#+ panel_at`: the theme's panels
    /// ([`panel`]).
    pub panels: panel::PanelRules,
}

impl Default for ArtRules {
    fn default() -> Self {
        ArtRules {
            scale: 1,
            draw_scale: None,
            limit: true,
            pics: Vec::new(),
            also: Vec::new(),
            timed: Vec::new(),
            held: Vec::new(),
            face: Vec::new(),
            face_turn: 6,
            near: None,
            elsewhere: Vec::new(),
            props: Vec::new(),
            drift: None,
            stage: None,
            hud_over: None,
            text_center: Vec::new(),
            recolor: Vec::new(),
            text_say: Vec::new(),
            counter_off: Vec::new(),
            region_pics: Vec::new(),
            region_timed: Vec::new(),
            on_screen: Vec::new(),
            with_figure: Vec::new(),
            when_counters: Vec::new(),
            scenes: Vec::new(),
            scene_when: Vec::new(),
            under: Vec::new(),
            show_through: Vec::new(),
            mask_sprite: Vec::new(),
            mask_edge: Vec::new(),
            rooms: Vec::new(),
            sprites: Vec::new(),
            skipped: Vec::new(),
            depth: depth::DepthRules::default(),
            plays: Vec::new(),
            play_as: Vec::new(),
            made_at: Vec::new(),
            packs: Vec::new(),
            emitters: Vec::new(),
            lit: None,
            stands: None,
            typeface: typeface::TypeRules::default(),
            panels: panel::PanelRules::default(),
        }
    }
}

/// `#+ show_through LOWER... under UPPER...`: where a board game's sprite
/// of an `upper` picture lies over a sprite of a `lower` one drawn before
/// it, and the board's upper sprite is see-through there (the original's
/// own hole, a can's top between a man's hands), the theme's picture for
/// the lower one is drawn again over the theme's upper picture, cut to
/// those pixels: what the board shows through, the theme shows too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowThrough {
    pub lower: Vec<String>,
    pub upper: Vec<String>,
}

/// `#+ with PICTURE... RULE`: a `pic`, `timed` or `also` rule that holds
/// only while the figure the body is part of ([`crate::Scene::figure`])
/// shows one of `pictures` (the body itself, or another of its bodies): a
/// part many figures share (a hand every guest draws beside his own body)
/// drawn as one figure's picture only in that figure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithFigure {
    pub pictures: Vec<String>,
    /// By picture: how many of the figure's bodies must show it when it is
    /// written `NAME*N` (a drink's bands: the board draws one sprite a band,
    /// and a picture holds while at least N of them show); 0 for a plain
    /// name, which one body showing it is enough for.
    pub counts: Vec<u32>,
    /// By picture: for one written `NAME*N+DX` (or `-DX`), the x its
    /// bodies are counted at, DX right of the body the rule draws on, turned
    /// or not, within 16 up or down, of any figure: a drink's bands stand 12
    /// right of their own drinker, and on a crowded level another guest
    /// stands nearer them (two drinkers 2 apart). The offset is the board's,
    /// not turned with the body: a guest facing left has his bands 22 left
    /// of him, not 12, so each way is a line of its own. None: the figure's
    /// bodies are counted.
    pub at: Vec<Option<i64>>,
    /// By picture: for one written `NAME*N+DX+DY` (each with its sign), the
    /// y its bodies are counted at as well, DY below the body the rule
    /// draws on, exactly, where `at` alone takes any within 16 up or down:
    /// the bands of one drink stand 2 apart, so a band tells by this which
    /// of them it is (one with a band 6 below it is not among the lowest
    /// three). None: within 16.
    pub at_y: Vec<Option<i64>>,
    /// By picture: its group. Pictures written joined by `&` (one word)
    /// are a group that holds only when every one of them does; the rule
    /// holds when any group does. A drink's bands at a guest's right hold
    /// only with his glass at his right too, so another guest facing left
    /// whose bands stand there is not him.
    pub group: Vec<u32>,
    pub rule: OnRule,
}

/// A `#+ with` rule's picture as the look holds it: its number, the count
/// of bodies that must show it (0 for a plain name, one is enough) and the
/// x they are counted at ([`WithFigure::at`]), its group
/// ([`WithFigure::group`]), and the y they are counted at
/// ([`WithFigure::at_y`]).
type Counted = (u32, u32, Option<i64>, u32, Option<i64>);

/// An `#+ on` rule as the look holds it: its level pictures, its `x=`
/// range, and the rule.
type OnHeld = (Vec<u32>, Option<[i32; 2]>, InRegion);

/// `#+ on SCREEN... RULE`: a `pic`, `timed` or `also` rule that holds only
/// while the level picture is one of `screens`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnScreen {
    pub screens: Vec<String>,
    /// `x=LO-HI` among the screens: the rule holds only while the body's
    /// left edge is at board x LO to HI (a room with the same figure at
    /// both ends, drawn facing each way). `pic` and `timed` rules only.
    pub xs: Option<[i32; 2]>,
    pub rule: OnRule,
}

/// The rule of an [`OnScreen`] line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnRule {
    Pic(ArtPic),
    Timed(Timed),
    Also(Also),
}

impl OnRule {
    /// The picture the rule draws for.
    #[must_use]
    pub fn build(&self) -> &str {
        match self {
            OnRule::Pic(p) => &p.build,
            OnRule::Also(a) => &a.build,
            OnRule::Timed(t) => &t.build,
        }
    }

    fn art(&self) -> &str {
        &self.sized().art
    }

    fn sized(&self) -> &Sized {
        match self {
            OnRule::Pic(p) => &p.art,
            OnRule::Also(a) => &a.art,
            OnRule::Timed(t) => &t.art,
        }
    }
}

/// `#+ under ENTITY DX DY PIECE:FRAMES...`: a stage piece drawn under each
/// body of an entity, chosen from its cycle by the game's frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Under {
    pub entity: String,
    /// `DX DY`, in screen pixels: from the middle of the body's picture
    /// box to the piece's middle, and from the box's bottom to its top.
    pub offset: [i64; 2],
    /// Each piece of the cycle and the game frames it holds (1 or more).
    pub cycle: Vec<(String, u64)>,
    /// The screens a `#+ on` before it names; none, every screen.
    pub screens: Vec<String>,
    /// Its line in the rules.
    pub line: usize,
}

/// Whether the picture `file` is one of the entity `entity`'s bodies: a
/// board names a body's picture `sprite-ENTITY-CODE`, the code in hex.
#[must_use]
pub fn of_entity(file: &str, entity: &str) -> bool {
    file.strip_prefix("sprite-")
        .and_then(|r| r.strip_prefix(entity))
        .and_then(|r| r.strip_prefix('-'))
        .is_some_and(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Whether the level picture `file` is the screen `screen`: that screen's
/// picture, or a board's stage of it (`SCREEN-N`, a look's own stage).
fn of_screen(file: &str, screen: &str) -> bool {
    file == screen
        || file
            .strip_prefix(screen)
            .and_then(|r| r.strip_prefix('-'))
            .is_some_and(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()))
}

/// `#+ counter_off`: a counter the board draws, left out while its tests
/// hold. Each test is a counter's name, its comparison (one of [`CMPS`])
/// and the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CounterOff {
    pub counter: String,
    pub when: Vec<Test>,
}

/// The comparisons a `counter_off` test takes, as a model's `when` has
/// them.
pub const CMPS: [&str; 6] = ["<", "<=", "==", "!=", ">=", ">"];

/// A model counter's name as a rule gives it: letters, digits and `_`.
fn counter_word(n: &str) -> bool {
    !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// One test of a model counter, as `#+ counter_off`, `#+ room_react_when`
/// and `#+ when` write it: the counter's name, its comparison (one of
/// [`CMPS`]) and the value.
pub type Test = (String, String, i64);

/// The tests `words` give, `COUNTER CMP VALUE` one after another: the one
/// reader of every line that tests the model's counters. No word, a word
/// left over, a name that is no counter's, a comparison that is not one of
/// [`CMPS`] or a value that is no whole number is refused.
pub(crate) fn tests_of(words: &[&str]) -> Result<Vec<Test>, ()> {
    if words.is_empty() || !words.len().is_multiple_of(3) {
        return Err(());
    }
    let mut out = Vec::new();
    for t in words.chunks(3) {
        let [c, cmp, v] = t else { return Err(()) };
        if !counter_word(c) || !CMPS.contains(cmp) {
            return Err(());
        }
        out.push((
            (*c).to_owned(),
            (*cmp).to_owned(),
            v.parse().map_err(|_| ())?,
        ));
    }
    Ok(out)
}

/// Whether `a CMP b` holds, `cmp` one of [`CMPS`]; any other word holds
/// for no numbers.
#[must_use]
pub fn cmp_holds(cmp: &str, a: i64, b: i64) -> bool {
    match cmp {
        "<" => a < b,
        "<=" => a <= b,
        "==" => a == b,
        "!=" => a != b,
        ">=" => a >= b,
        ">" => a > b,
        _ => false,
    }
}

/// `#+ scene NAME FILE [settings TITLE...]`: a scene the look adds
/// ([`crate::scene`]), by its name and its file in the look's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneRule {
    pub name: String,
    pub file: String,
    /// The title of its row on the settings screen, when it has one.
    pub settings: Option<String>,
    /// Its line in the rules.
    pub line: usize,
}

/// `#+ scene_when NAME [once] [after COUNTER CMP VALUE... then] COUNTER
/// CMP VALUE...`: when a scene starts by itself, an edge on the model's
/// counters ([`crate::scene::Starter`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneWhen {
    pub name: String,
    pub once: bool,
    /// The tests that held on the frame before; none, the rule's own tests
    /// did not all hold then.
    pub after: Vec<Test>,
    /// The tests that hold on the frame it fires.
    pub then: Vec<Test>,
    /// Its line in the rules.
    pub line: usize,
}

/// Answers a [`Test`] for a frame: the counter's name, the comparison and
/// the value. A counter the model hasn't got holds no test.
pub type Holds<'a> = &'a dyn Fn(&str, &str, i64) -> bool;

/// `#+ when COUNTER CMP VALUE... RULE`: a `pic`, `timed` or `also` rule
/// that holds only on the frames every test of the model's counters
/// holds: a picture that differs by the stage the game is at, where the
/// screen and the body's own picture are the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhenCounters {
    pub when: Vec<Test>,
    pub rule: OnRule,
}

pub(crate) fn inside(f: &str) -> bool {
    !f.is_empty() && !f.starts_with('/') && !f.split('/').any(|p| p == "..")
}

/// A region's name as an `in` line gives it: lowercase letters, digits,
/// `-` and `_`.
#[must_use]
pub fn region_name(n: &str) -> bool {
    !n.is_empty()
        && n.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

impl ArtRules {
    /// The scale a page draws the look at when no scale is picked: what
    /// `#+ draw_scale` says when that is no larger than the look's own
    /// `scale`, else the look's own.
    #[must_use]
    pub fn drawn_scale(&self) -> u32 {
        self.draw_scale
            .filter(|d| *d <= self.scale)
            .unwrap_or(self.scale)
    }

    pub fn read(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some(ART_HEADER) {
            return Err(format!("not large-art rules (no `{ART_HEADER}` line)"));
        }
        let mut r = ArtRules::default();
        for (n, line) in lines.enumerate() {
            let line = line.trim();
            // A line an older reader passes over as a note: one this reader
            // can't read is passed over too, so the look still draws.
            if let Some(rest) = line.strip_prefix(ADDED) {
                let w: Vec<&str> = rest.split_whitespace().collect();
                if r.added(&w, n + 2).is_err() {
                    r.skipped.push((n + 2, line.to_owned()));
                }
                continue;
            }
            let w: Vec<&str> = line.split_whitespace().collect();
            r.rule(&w)
                .map_err(|()| format!("art rules line {}: `{line}`", n + 2))?;
        }
        // A theme on the new format draws depth by place, and its
        // `#+ room_front` boxes hold only on a screen `#+ view_cuts` names
        // (GitHub issues 297 and 305). A mask is the board's own: it holds
        // on every screen, a screen drawn by place too (GitHub issue 306).
        Ok(r)
    }

    /// A `#+` line's words: `hud_over [ROW...]`, `in REGION` and a `pic`
    /// or `timed` line, or a room's line; `line` is its number.
    fn added(&mut self, w: &[&str], line: usize) -> Result<(), ()> {
        if RoomRules::line(&mut self.rooms, self.stage.as_ref(), w, line)?
            || sprite::line(&mut self.sprites, w, line)?
            || self.depth.line(w)?
            || self.typeface.line(w)?
            || self.panels.line(w)?
        {
            return Ok(());
        }
        match w {
            ["draw_scale", n] => {
                self.draw_scale = Some(n.parse().ok().filter(|n| (1..=16).contains(n)).ok_or(())?);
            }
            ["hud_over"] => self.hud_over = Some(Vec::new()),
            ["hud_over", rows @ ..] => {
                let mut v = Vec::new();
                for x in rows {
                    v.push(
                        x.parse::<i64>()
                            .ok()
                            .filter(|r| (0..64).contains(r))
                            .ok_or(())?,
                    );
                }
                match &mut self.hud_over {
                    Some(all) if all.is_empty() => {}
                    Some(had) => had.extend(v),
                    None => self.hud_over = Some(v),
                }
                if let Some(rows) = &mut self.hud_over {
                    rows.sort_unstable();
                    rows.dedup();
                }
            }
            ["text_center", x0, x1, rows @ ..] if rows.is_empty() || rows.len() == 2 => {
                let n = |s: &str| s.parse::<i64>().map_err(|_| ());
                let (a, b) = (n(x0)?, n(x1)?);
                let (c, d) = match rows {
                    [y0, y1] => (n(y0)?, n(y1)?),
                    _ => (0, 63),
                };
                if !(0..64).contains(&a)
                    || !(a..64).contains(&b)
                    || !(0..64).contains(&c)
                    || !(c..64).contains(&d)
                {
                    return Err(());
                }
                self.text_center.push([a, b, c, d]);
            }
            ["recolor", build, rest @ ..] if !rest.is_empty() => {
                let (area, pairs) = match rest {
                    [b, more @ ..] if b.starts_with("box=") => {
                        let v: Vec<u8> = b[4..]
                            .split(',')
                            .map(|n| n.parse::<u8>().map_err(|_| ()))
                            .collect::<Result<_, _>>()?;
                        let [x0, y0, x1, y1] = v[..] else {
                            return Err(());
                        };
                        if x0 > x1 || y0 > y1 || x1 > 31 || y1 > 31 || more.is_empty() {
                            return Err(());
                        }
                        (Some([x0, y0, x1, y1]), more)
                    }
                    _ => (None, rest),
                };
                let mut m = Vec::new();
                for p in pairs {
                    let (n, c) = p.split_once('=').ok_or(())?;
                    let n: u8 = n.parse().map_err(|_| ())?;
                    if !(1..=15).contains(&n) {
                        return Err(());
                    }
                    if c == "-" {
                        m.push((n, None));
                        continue;
                    }
                    let c = c.trim_start_matches('#');
                    if c.len() != 6 {
                        return Err(());
                    }
                    let v = u32::from_str_radix(c, 16).map_err(|_| ())?;
                    m.push((n, Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])));
                }
                self.recolor.push(Recolor {
                    build: (*build).to_owned(),
                    area,
                    colors: m,
                });
            }
            ["text_say", slot, words @ ..] if !words.is_empty() => {
                self.text_say.push(((*slot).to_owned(), words.join(" ")));
            }
            ["counter_off", counter, rest @ ..] if counter_word(counter) => {
                let when = match rest {
                    [] => Vec::new(),
                    ["when", t @ ..] => tests_of(t)?,
                    _ => return Err(()),
                };
                self.counter_off.push(CounterOff {
                    counter: (*counter).to_owned(),
                    when,
                });
            }
            ["in", region, rest @ ..] if region_name(region) => {
                let mut one = ArtRules::default();
                match rest.first() {
                    Some(&"pic") => {
                        one.rule(rest)?;
                        let p = one.pics.pop().ok_or(())?;
                        self.region_pics.push(((*region).to_owned(), p));
                    }
                    Some(&"timed") => {
                        one.rule(rest)?;
                        let t = one.timed.pop().ok_or(())?;
                        self.region_timed.push(((*region).to_owned(), t));
                    }
                    _ => return Err(()),
                }
            }
            ["under", ..] => {
                let u = self.under_line(&[], w, line)?;
                self.under.push(u);
            }
            ["show_through", rest @ ..] => {
                let k = rest.iter().position(|x| *x == "under").ok_or(())?;
                let (lower, upper) = (&rest[..k], &rest[k + 1..]);
                if lower.is_empty() || upper.is_empty() {
                    return Err(());
                }
                self.show_through.push(ShowThrough {
                    lower: names(lower),
                    upper: names(upper),
                });
            }
            ["mask_sprite", rest @ ..] => {
                let named: Vec<&str> = rest.iter().copied().filter(|n| *n != "edge=art").collect();
                let edge = named.len() < rest.len();
                if named.is_empty() || rest.len() - named.len() > 1 {
                    return Err(());
                }
                let rest = named;
                if edge {
                    self.mask_edge.extend(names(&rest));
                }
                self.mask_sprite.extend(names(&rest));
            }
            // The plain rule, on a line a reader from before its ranges
            // passes over where it would refuse the whole file.
            ["also", ..] => {
                let mut one = ArtRules::default();
                one.rule(w)?;
                self.also.push(one.also.pop().ok_or(())?);
            }
            // Likewise: with a `transform`, or without.
            ["timed", ..] => {
                let mut one = ArtRules::default();
                one.rule(w)?;
                self.timed.push(one.timed.pop().ok_or(())?);
            }
            ["play", rest @ ..] => self.play_line(rest)?,
            ["play_as", rest @ ..] => self.play_as_line(rest)?,
            ["made_at", rest @ ..] => self.made_at_line(rest)?,
            ["pack", rest @ ..] => self.pack_line(rest)?,
            ["emitter", rest @ ..] => self.emitter_line(rest)?,
            ["lit", rest @ ..] => self.lit_line(rest)?,
            ["stands", rest @ ..] => self.stands_line(rest)?,
            ["on", rest @ ..] => {
                let k = rest
                    .iter()
                    .position(|x| matches!(*x, "pic" | "timed" | "also" | "under"))
                    .filter(|k| *k > 0)
                    .ok_or(())?;
                let (screens, rule) = rest.split_at(k);
                let mut xs = None;
                let screens: Vec<&str> = screens
                    .iter()
                    .copied()
                    .filter(|t| {
                        let Some(r) = t.strip_prefix("x=") else {
                            return true;
                        };
                        xs = r.split_once('-').and_then(|(a, b)| {
                            Some([a.parse::<i32>().ok()?, b.parse::<i32>().ok()?])
                        });
                        if xs.is_none() {
                            xs = Some([1, 0]);
                        }
                        false
                    })
                    .collect();
                if xs.is_some_and(|[a, b]| a > b) || screens.is_empty() {
                    return Err(());
                }
                let screens = &screens[..];
                if rule[0] == "under" {
                    if xs.is_some() {
                        return Err(());
                    }
                    let u = self.under_line(screens, rule, line)?;
                    self.under.push(u);
                    return Ok(());
                }
                let line = rule;
                let mut one = ArtRules::default();
                one.rule(line)?;
                let rule = match line[0] {
                    "pic" => OnRule::Pic(one.pics.pop().ok_or(())?),
                    "timed" => OnRule::Timed(one.timed.pop().ok_or(())?),
                    _ if xs.is_some() => return Err(()),
                    _ => OnRule::Also(one.also.pop().ok_or(())?),
                };
                self.on_screen.push(OnScreen {
                    screens: names(screens),
                    xs,
                    rule,
                });
            }
            ["scene", name, file, rest @ ..] => {
                let settings = match rest {
                    [] => None,
                    ["settings", title @ ..] if !title.is_empty() => Some(title.join(" ")),
                    _ => return Err(()),
                };
                if !region_name(name)
                    || !inside(file)
                    || self.scenes.iter().any(|x| x.name == *name)
                {
                    return Err(());
                }
                self.scenes.push(SceneRule {
                    name: (*name).to_owned(),
                    file: (*file).to_owned(),
                    settings,
                    line,
                });
            }
            ["scene_when", name, rest @ ..] => {
                // After its scene's own line, so a rule never names a
                // scene the look hasn't got.
                if !self.scenes.iter().any(|x| x.name == *name) {
                    return Err(());
                }
                let (once, rest) = match rest {
                    ["once", more @ ..] => (true, more),
                    all => (false, all),
                };
                let (after, then) = match rest {
                    ["after", more @ ..] => {
                        let k = more.iter().position(|x| *x == "then").ok_or(())?;
                        (tests_of(&more[..k])?, &more[k + 1..])
                    }
                    all => (Vec::new(), all),
                };
                self.scene_when.push(SceneWhen {
                    name: (*name).to_owned(),
                    once,
                    after,
                    then: tests_of(then)?,
                    line,
                });
            }
            ["when", rest @ ..] => {
                // The rule starts at the first of its words after whole
                // tests, so a counter named `pic` is still a counter.
                let k = (3..rest.len())
                    .step_by(3)
                    .find(|k| matches!(rest[*k], "pic" | "timed" | "also"))
                    .ok_or(())?;
                let (tests, line) = rest.split_at(k);
                let when = tests_of(tests)?;
                let mut one = ArtRules::default();
                one.rule(line)?;
                let rule = match line[0] {
                    "pic" => OnRule::Pic(one.pics.pop().ok_or(())?),
                    "timed" => OnRule::Timed(one.timed.pop().ok_or(())?),
                    _ => OnRule::Also(one.also.pop().ok_or(())?),
                };
                self.when_counters.push(WhenCounters { when, rule });
            }
            ["with", rest @ ..] => {
                let k = rest
                    .iter()
                    .position(|x| matches!(*x, "pic" | "timed" | "also"))
                    .filter(|k| *k > 0)
                    .ok_or(())?;
                let (pictures, line) = rest.split_at(k);
                let mut one = ArtRules::default();
                one.rule(line)?;
                let rule = match line[0] {
                    "pic" => OnRule::Pic(one.pics.pop().ok_or(())?),
                    "timed" => OnRule::Timed(one.timed.pop().ok_or(())?),
                    _ => OnRule::Also(one.also.pop().ok_or(())?),
                };
                let mut counts = Vec::new();
                let mut at = Vec::new();
                let mut at_y = Vec::new();
                let mut group = Vec::new();
                let mut plain = Vec::new();
                for (g, p) in pictures
                    .iter()
                    .enumerate()
                    .flat_map(|(g, w)| w.split('&').map(move |p| (g as u32, p)))
                {
                    if p.is_empty() {
                        return Err(());
                    }
                    group.push(g);
                    match p.rsplit_once('*') {
                        Some((name, n)) => {
                            // `N`, `N+DX` or `N+DX+DY`, each offset signed.
                            let (n, dx, dy) = match n.find(['+', '-']) {
                                Some(k) => {
                                    let off = &n[k..];
                                    let int = |w: &str| w.parse::<i64>().map_err(|_| ());
                                    match off[1..].find(['+', '-']) {
                                        Some(j) => (
                                            &n[..k],
                                            Some(int(&off[..=j])?),
                                            Some(int(&off[j + 1..])?),
                                        ),
                                        None => (&n[..k], Some(int(off)?), None),
                                    }
                                }
                                None => (n, None, None),
                            };
                            let n: u32 = n.parse().map_err(|_| ())?;
                            if n == 0 || name.is_empty() {
                                return Err(());
                            }
                            plain.push(name);
                            counts.push(n);
                            at.push(dx);
                            at_y.push(dy);
                        }
                        None => {
                            plain.push(p);
                            counts.push(0);
                            at.push(None);
                            at_y.push(None);
                        }
                    }
                }
                self.with_figure.push(WithFigure {
                    pictures: names(&plain),
                    counts,
                    at,
                    at_y,
                    group,
                    rule,
                });
            }
            _ => return Err(()),
        }
        Ok(())
    }

    /// An `under ENTITY DX DY PIECE:FRAMES...` line's words, on `screens`
    /// (none, every screen), at line `line`. It needs the stage, whose
    /// pieces and scale it draws with.
    fn under_line(&self, screens: &[&str], w: &[&str], line: usize) -> Result<Under, ()> {
        let ["under", entity, dx, dy, steps @ ..] = w else {
            return Err(());
        };
        let word = |n: &str| {
            !n.is_empty()
                && n.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        };
        if self.stage.is_none() || !word(entity) {
            return Err(());
        }
        Ok(Under {
            entity: (*entity).to_owned(),
            offset: [dx.parse().map_err(|_| ())?, dy.parse().map_err(|_| ())?],
            cycle: room::cycle_steps(steps)?,
            screens: names(screens),
            line,
        })
    }

    /// One line's words, read into the rules.
    fn rule(&mut self, w: &[&str]) -> Result<(), ()> {
        let r = self;
        let int = |s: &str| s.parse::<i64>().map_err(|_| ());
        let count = |s: &str| s.parse::<u64>().map_err(|_| ());
        let art = |a: &str, w: &str, h: &str, dx: &str, dy: &str| -> Result<Sized, ()> {
            let size = [int(w)?, int(h)?];
            if size[0] <= 0 || size[1] <= 0 || !inside(a) {
                return Err(());
            }
            Ok(Sized {
                art: a.to_owned(),
                size,
                offset: [int(dx)?, int(dy)?],
                transform: None,
            })
        };
        match w {
            [] => {}
            [c, ..] if c.starts_with('#') => {}
            ["scale", s] => {
                r.scale = s.parse().ok().filter(|s| (1..=16).contains(s)).ok_or(())?;
            }
            ["limit", "on"] => r.limit = true,
            ["limit", "off"] => r.limit = false,
            ["pic", b, a, ww, h, dx, dy] => r.pics.push(ArtPic {
                build: (*b).to_owned(),
                art: art(a, ww, h, dx, dy)?,
            }),
            ["also", b, a, ww, h, dx, dy, rest @ ..] => {
                let mut o = Also {
                    build: (*b).to_owned(),
                    art: art(a, ww, h, dx, dy)?,
                    from: 0,
                    to: u64::MAX,
                    every: 0,
                };
                for x in rest {
                    match x.split_once('=') {
                        Some(("from", v)) => o.from = count(v)?,
                        Some(("to", v)) => o.to = count(v)?,
                        Some(("every", v)) => o.every = count(v)?,
                        Some(("transform", v)) => o.art.transform = Some(plays::six(v)?),
                        _ => return Err(()),
                    }
                }
                r.also.push(o);
            }
            ["timed", b, from, to, a, ww, h, dx, dy, rest @ ..] => {
                let mut t = Timed {
                    build: (*b).to_owned(),
                    from: count(from)?,
                    to: count(to)?,
                    art: art(a, ww, h, dx, dy)?,
                    every: 0,
                    after: None,
                    wait: 0,
                    hide: false,
                };
                for x in rest {
                    match x.split_once('=') {
                        Some(("every", v)) => t.every = count(v)?,
                        Some(("after", v)) => t.after = Some(v.to_owned()),
                        Some(("wait", v)) => t.wait = count(v)?,
                        Some(("transform", v)) => t.art.transform = Some(plays::six(v)?),
                        None if *x == "hide" => t.hide = true,
                        _ => return Err(()),
                    }
                }
                r.timed.push(t);
            }
            ["held", b @ ..] => r.held.extend(names(b)),
            ["face", b @ ..] => r.face.extend(names(b)),
            ["face_turn", v] => r.face_turn = int(v)?.max(1),
            ["near", a, ww, h, dx, dy] => {
                r.near = Some(Near {
                    art: art(a, ww, h, dx, dy)?,
                    when: Vec::new(),
                    other: Vec::new(),
                });
            }
            ["near_when", b @ ..] => r.near.as_mut().ok_or(())?.when.extend(names(b)),
            ["near_other", b @ ..] => r.near.as_mut().ok_or(())?.other.extend(names(b)),
            ["elsewhere", level, dx, dy, b @ ..] => r.elsewhere.push(Elsewhere {
                level: (*level).to_owned(),
                offset: [int(dx)?, int(dy)?],
                builds: names(b),
            }),
            ["prop", level, a, x, y, ww, h] => {
                if !inside(a) {
                    return Err(());
                }
                r.props.push(Prop {
                    level: (*level).to_owned(),
                    art: (*a).to_owned(),
                    rect: [int(x)?, int(y)?, int(ww)?, int(h)?],
                    over: Vec::new(),
                    burst: Vec::new(),
                });
            }
            ["prop_over", b @ ..] => r.props.last_mut().ok_or(())?.over.extend(names(b)),
            ["prop_burst", b @ ..] => r.props.last_mut().ok_or(())?.burst.extend(names(b)),
            ["drift", level, y, rise, every] => {
                r.drift = Some(Drift {
                    level: (*level).to_owned(),
                    y: int(y)?,
                    rise: int(rise)?,
                    every: count(every)?.max(1),
                    arts: Vec::new(),
                    at: Vec::new(),
                });
            }
            ["drift_art", a, ww, h] => {
                if !inside(a) {
                    return Err(());
                }
                r.drift
                    .as_mut()
                    .ok_or(())?
                    .arts
                    .push(((*a).to_owned(), [int(ww)?, int(h)?]));
            }
            ["drift_at", x, phase] => r.drift.as_mut().ok_or(())?.at.push((int(x)?, int(phase)?)),
            w => {
                if !StageRules::line(&mut r.stage, w)? {
                    return Err(());
                }
            }
        }
        Ok(())
    }

    /// The regions the `in` lines name, each once, in the order given.
    #[must_use]
    pub fn regions(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        let names = self.region_pics.iter().map(|(r, _)| r.as_str());
        for r in names.chain(self.region_timed.iter().map(|(r, _)| r.as_str())) {
            if !out.contains(&r) {
                out.push(r);
            }
        }
        out
    }

    /// Every name of a game's picture or level the rules give, each once,
    /// in the order the rules give them: what [`Art::new`] looks up in the
    /// build's pictures.
    #[must_use]
    pub fn game_names(&self) -> Vec<&str> {
        let mut named: Vec<&str> = Vec::new();
        named.extend(self.pics.iter().map(|p| p.build.as_str()));
        named.extend(self.region_pics.iter().map(|(_, p)| p.build.as_str()));
        for t in self
            .timed
            .iter()
            .chain(self.region_timed.iter().map(|(_, t)| t))
        {
            named.push(&t.build);
            if let Some(a) = &t.after {
                named.push(a);
            }
        }
        named.extend(self.held.iter().map(String::as_str));
        named.extend(self.face.iter().map(String::as_str));
        if let Some(n) = &self.near {
            named.extend(n.when.iter().map(String::as_str));
            named.extend(n.other.iter().map(String::as_str));
        }
        for e in &self.elsewhere {
            named.push(&e.level);
            named.extend(e.builds.iter().map(String::as_str));
        }
        for p in &self.props {
            named.push(&p.level);
            named.extend(p.over.iter().map(String::as_str));
            named.extend(p.burst.iter().map(String::as_str));
        }
        if let Some(d) = &self.drift {
            named.push(&d.level);
        }
        if let Some(st) = &self.stage {
            named.extend(st.levels.iter().map(|l| l.level.as_str()));
        }
        for r in &self.rooms {
            named.extend(r.screens.iter().map(String::as_str));
        }
        for o in &self.on_screen {
            named.push(o.rule.build());
            if let OnRule::Timed(Timed { after: Some(a), .. }) = &o.rule {
                named.push(a);
            }
            named.extend(o.screens.iter().map(String::as_str));
        }
        for o in &self.with_figure {
            named.push(o.rule.build());
            if let OnRule::Timed(Timed { after: Some(a), .. }) = &o.rule {
                named.push(a);
            }
            named.extend(o.pictures.iter().map(String::as_str));
        }
        for o in &self.when_counters {
            named.push(o.rule.build());
            if let OnRule::Timed(Timed { after: Some(a), .. }) = &o.rule {
                named.push(a);
            }
        }
        for u in &self.under {
            named.extend(u.screens.iter().map(String::as_str));
        }
        for s in &self.show_through {
            named.extend(s.lower.iter().chain(&s.upper).map(String::as_str));
        }
        named.extend(self.mask_sprite.iter().map(String::as_str));
        named.extend(self.depth.far.iter().filter_map(|r| r.screen.as_deref()));
        named.extend(self.depth.skies.iter().filter_map(|r| r.screen.as_deref()));
        // The screen a piece, a plane or a line layer is on (GitHub issue
        // 412): on one the game hasn't got, it is never drawn.
        named.extend(self.depth.pieces.iter().filter_map(|r| r.screen.as_deref()));
        named.extend(self.depth.planes.iter().filter_map(|r| r.screen.as_deref()));
        named.extend(self.depth.layers.iter().filter_map(|r| r.screen.as_deref()));
        for s in &self.sprites {
            named.extend(s.builds());
        }
        let mut seen = std::collections::BTreeSet::new();
        named.retain(|n| seen.insert(*n));
        named
    }

    /// The names the rules give that a build whose pictures are `pictures`
    /// hasn't got: [`Art::new`] passes over each rule naming one, and the
    /// look is drawn without it.
    #[must_use]
    pub fn passed_over<'a>(&'a self, pictures: &[&str]) -> Vec<&'a str> {
        self.game_names()
            .into_iter()
            .filter(|n| !pictures.contains(n))
            .collect()
    }

    /// The art files, each once, in the order [`Src::Art`] numbers them.
    #[must_use]
    pub fn files(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        // Looked up by a set: a look of 24,000 sequence pictures spent two
        // seconds of a page's load finding each among those before it
        // (GitHub issue 448).
        let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        let mut add = |f: &str| {
            if seen.insert(f.to_owned()) {
                out.push(f.to_owned());
            }
        };
        self.pics.iter().for_each(|p| add(&p.art.art));
        self.timed.iter().for_each(|t| add(&t.art.art));
        if let Some(n) = &self.near {
            add(&n.art.art);
        }
        self.props.iter().for_each(|p| add(&p.art));
        if let Some(d) = &self.drift {
            d.arts.iter().for_each(|(a, _)| add(a));
        }
        if let Some(st) = &self.stage {
            st.pieces.iter().for_each(|(_, a, _)| add(a));
        }
        // Last, so a look without them numbers its files as before.
        self.region_pics.iter().for_each(|(_, p)| add(&p.art.art));
        self.region_timed.iter().for_each(|(_, t)| add(&t.art.art));
        // An `also` picture is loaded too: without it in the list, its
        // number fell to the first file's, and that picture was drawn.
        self.also.iter().for_each(|a| add(&a.art.art));
        self.on_screen.iter().for_each(|o| add(o.rule.art()));
        self.with_figure.iter().for_each(|o| add(o.rule.art()));
        // Last again, so a look without `#+ when` lines numbers its files
        // as it did.
        self.when_counters.iter().for_each(|o| add(o.rule.art()));
        // Last again, so a look without sprites numbers its files as it
        // did.
        for s in &self.sprites {
            s.frames
                .iter()
                .chain(&s.lefts)
                .for_each(|(_, a)| add(&a.art));
        }
        // Last again, so a look from before the new format numbers its
        // files as it did.
        self.depth.files().for_each(&mut add);
        // Last again: the pictures of the sequences a hook starts.
        self.plays.iter().for_each(|r| add(&r.art.art));
        // Last again: the emitters' pictures.
        self.emitter_files().for_each(&mut add);
        // Last again: the panels' pictures.
        self.panels.files().for_each(&mut add);
        out
    }

    /// Each box a rule draws a picture in with no transform of the rule's,
    /// the file and the box's size in game pixels, each pair once: such a
    /// draw is smoothed by the page and sampled at the nearest pixel by the
    /// tools, so its picture is made at the box times [`ArtRules::scale`]
    /// (GitHub issue 404). A draw with a transform, a layer, a plane and a
    /// panel are smoothed alike by both and are not here, nor a stage's
    /// piece, a drifting picture and a particle, which have no one size.
    #[must_use]
    pub fn boxes(&self) -> Vec<(String, [i64; 2])> {
        let turned = |build: &str| self.depth.transforms.iter().any(|(b, _)| b == build);
        // A rule's picture by the game's picture it is drawn for ("" where
        // it is drawn for none).
        let mut rules: Vec<(&str, &Sized)> = Vec::new();
        rules.extend(self.pics.iter().map(|p| (p.build.as_str(), &p.art)));
        rules.extend(self.timed.iter().map(|t| (t.build.as_str(), &t.art)));
        rules.extend(self.also.iter().map(|a| (a.build.as_str(), &a.art)));
        rules.extend(self.near.iter().map(|n| ("", &n.art)));
        rules.extend(
            self.region_pics
                .iter()
                .map(|(_, p)| (p.build.as_str(), &p.art)),
        );
        rules.extend(
            self.region_timed
                .iter()
                .map(|(_, t)| (t.build.as_str(), &t.art)),
        );
        let on = self.on_screen.iter().map(|o| &o.rule);
        let on = on.chain(self.with_figure.iter().map(|o| &o.rule));
        let on = on.chain(self.when_counters.iter().map(|o| &o.rule));
        rules.extend(on.map(|r| (r.build(), r.sized())));
        for s in &self.sprites {
            rules.extend(s.frames.iter().chain(&s.lefts).map(|(_, a)| ("", a)));
        }
        rules.extend(self.plays.iter().map(|r| ("", &r.art)));
        let rules = rules
            .into_iter()
            .filter(|(b, s)| s.transform.is_none() && !turned(b))
            .map(|(_, s)| (s.art.clone(), s.size));
        let props = self
            .props
            .iter()
            .map(|p| (p.art.clone(), [p.rect[2], p.rect[3]]));
        let pieces = self.depth.pieces.iter();
        let pieces = pieces
            .filter(|p| p.transform.is_none() && !p.turned)
            .map(|p| (p.art.clone(), p.size));
        let far = self.depth.far.iter().filter(|f| f.turn.is_none());
        let pieces = pieces.chain(far.map(|f| (f.art.clone(), f.size)));
        let mut out: Vec<(String, [i64; 2])> = Vec::new();
        for b in rules.chain(props).chain(pieces) {
            if !out.contains(&b) {
                out.push(b);
            }
        }
        out
    }

    /// The counters the `#+ when` lines test, each once, in the order
    /// given: a name the model hasn't got holds no test, so its line never
    /// draws.
    #[must_use]
    pub fn when_names(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for (c, _, _) in self.when_counters.iter().flat_map(|o| &o.when) {
            if !out.contains(&c.as_str()) {
                out.push(c);
            }
        }
        out
    }
}

/// One `#+ recolor` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recolor {
    pub build: String,
    /// `[x0, y0, x1, y1]` of the picture's own pixels, the bounds kept.
    pub area: Option<[u8; 4]>,
    pub colors: Vec<(u8, Option<[u8; 3]>)>,
}

/// An art file by its [`Art::files`] number, its size and its offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Placed {
    file: u32,
    size: [i64; 2],
    offset: [i64; 2],
    transform: Option<[i64; 6]>,
}

/// An `also` picture and the frames of its body's picture it is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AlsoAt {
    art: Placed,
    from: u64,
    to: u64,
    every: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TimedAt {
    from: u64,
    to: u64,
    every: u64,
    after: Option<u32>,
    wait: u64,
    hide: bool,
    art: Placed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PropAt {
    level: Option<u32>,
    file: u32,
    rect: [i64; 4],
    over: Vec<bool>,
    burst: Vec<u32>,
}

/// A region of a stage a `#+ in` line names: its level, by the level
/// picture's file name, and its box in the level's pixels. The game's kit
/// names it; the runtime gets it with [`Art::set_regions`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub name: String,
    pub level: String,
    /// x, y, w, h.
    pub rect: [i64; 4],
}

/// A region's level picture and box, once the kit's regions are given.
type RegionAt = Option<(Option<u32>, [i64; 4])>;

/// A band of the HUD's rows, its top and bottom in screen pixels.
type Band = (i64, i64);

/// A rule that holds only in a region, by its number in [`Art::regions`].
#[derive(Debug, Clone, PartialEq, Eq)]
enum InRegion {
    Pic(Placed),
    Timed(TimedAt),
}

/// A look's rules resolved against a presentation: pictures and levels by
/// the presentation's numbers, art by [`Art::files`] numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Art {
    pub rules: ArtRules,
    /// The art files, numbered as [`Src::Art`] names them.
    pub files: Vec<String>,
    /// The new format's rules, resolved ([`depth::Depth`]).
    depth: depth::Depth,
    pics: Vec<Option<Placed>>,
    timed: Vec<Vec<TimedAt>>,
    held: Vec<bool>,
    /// By the build's picture: the `also` pictures drawn with it.
    also: Vec<Vec<AlsoAt>>,
    face: Vec<bool>,
    near: Option<(Placed, Vec<bool>, Vec<bool>)>,
    elsewhere: Vec<(Option<u32>, [i64; 2], Vec<bool>)>,
    props: Vec<PropAt>,
    drift: Option<DriftAt>,
    /// By the build's picture: the stage built over that level picture
    /// ([`Art::build_stage`]), its pieces as [`Art::files`] numbers.
    stages: Vec<Option<Stage>>,
    /// By the build's picture: the room's `#+ room_react` pieces
    /// ([`room::Room::live`]), their pieces as [`Art::files`] numbers.
    live: Vec<Vec<room::Live>>,
    /// By the build's picture: the room's draws that are drawn frame by
    /// frame ([`room::Room::moving`], a `#+ room_scroll` piece's and those
    /// over it), their pieces as [`Art::files`] numbers.
    moving: Vec<Vec<room::Moving>>,
    /// The seed a room's piece alternatives (`#+ room_box picture a|b`)
    /// are picked by ([`room::pick`]); the page gives a new one each time
    /// it loads a theme, so each is as likely.
    pub room_seed: u64,
    /// The romset the player's lift is of (its `source.toml`), which a
    /// room's `sets=` must name for the room to be built
    /// ([`room::RoomRules::holds_set`]). None: a lift that doesn't say.
    pub room_set: Option<String>,
    /// By the build's picture: a changed cell drawn as the backdrop.
    holes: Vec<bool>,
    /// By the build's picture: a level's HUD layer.
    hud_layers: Vec<bool>,
    /// By the build's picture: its size in pixels.
    sizes: Vec<[i64; 2]>,
    /// By the build's picture: its `#+ in` rules, each with its region's
    /// number, in the order given.
    in_region: Vec<Vec<(usize, InRegion)>>,
    /// The regions the rules name, by number: each one's level and box
    /// once [`Art::set_regions`] gives it, else None (its rules never
    /// hold).
    regions: Vec<(String, RegionAt)>,
    /// By the build's picture: its `#+ on` `pic` and `timed` rules, each
    /// with the level pictures (the screens and their stages) it holds on,
    /// in the order given.
    on_screen: Vec<Vec<OnHeld>>,
    /// By the build's picture: its `#+ on` `also` pictures, likewise.
    on_also: Vec<Vec<(Vec<u32>, AlsoAt)>>,
    /// By the build's picture: its `#+ with` `pic` and `timed` rules, each
    /// with the pictures (by number) one of which its figure must show, in
    /// the order given.
    with_figure: Vec<Vec<(Vec<Counted>, InRegion)>>,
    /// By the build's picture: its `#+ with` `also` pictures, likewise.
    with_also: Vec<Vec<(Vec<Counted>, AlsoAt)>>,
    /// By the build's picture: its `#+ when` `pic` and `timed` rules, each
    /// with its tests of the model's counters, in the order given.
    when_rules: Vec<Vec<(Vec<Test>, InRegion)>>,
    /// By the build's picture: its `#+ when` `also` pictures, likewise.
    when_also: Vec<Vec<(Vec<Test>, AlsoAt)>>,
    /// The scenes a runtime gave the text of ([`Art::add_scene`]), by name.
    scenes: Vec<(String, crate::scene::Playing)>,
    /// The `#+ under` rules, in the order given.
    under: Vec<UnderAt>,
    /// The sprites (`#+ sprite`), resolved.
    sprites: sprite::SpritesAt,
    /// The `#+ play` lines, in the order given.
    plays: Vec<plays::PlayAt>,
    /// By the presentation's effects: the emitter of the burst it starts,
    /// by its number in the rules, and what each particle is drawn as.
    emitters: Vec<Option<(usize, Src)>>,
    /// The panels' pictures, by their `#+ panel` lines.
    panel_files: Vec<u32>,
    /// The fonts a runtime gave ([`Art::set_font`]), by their `#+ font`
    /// lines.
    fonts: Vec<Option<crate::font::Font>>,
    /// The canvas pixels to a game pixel the painter draws at, 1 to 16,
    /// when it isn't the look's own `scale` (a page drawing a look
    /// smaller): letters are made for it, so they are still put down one
    /// pixel to one.
    pub canvas: Option<u32>,
}

/// A `#+ under` rule resolved: the build's pictures that are its entity's
/// bodies, the level pictures it holds on (None, all), its offset in
/// screen pixels, its cycle, and each step's piece as an [`Art::files`]
/// number with its size in stage pixels (None for a piece the stage has no
/// `stage_piece` for), at the stage's scale.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UnderAt {
    bodies: Vec<bool>,
    on: Option<Vec<u32>>,
    offset: [i64; 2],
    cycle: Vec<(String, u64)>,
    pieces: Vec<Option<(u32, [i64; 2])>>,
    scale: i64,
}

/// The drift's level and each art's number and size.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DriftAt {
    level: Option<u32>,
    arts: Vec<(u32, [i64; 2])>,
}

impl Art {
    /// Resolves `rules` against `p`'s pictures. A rule naming a picture the
    /// build hasn't got is left out (one dump of a game can lack a glyph
    /// another has); a look with none of the build's pictures is refused,
    /// as one made for another game.
    pub fn new(rules: ArtRules, p: &Present) -> Result<Self, String> {
        let files = rules.files();
        let n = p.pictures.len();
        // A picture this build hasn't got (a glyph one dump of the game
        // lacks) has no rule here: the look is drawn without it.
        let pic = |name: &str| -> Option<u32> {
            p.pictures
                .iter()
                .position(|x| x.file == name)
                .map(|i| i as u32)
        };
        let numbers = files.iter().enumerate();
        let numbered: std::collections::BTreeMap<&str, u32> =
            numbers.map(|(i, f)| (f.as_str(), i as u32)).collect();
        let file = |name: &str| numbered.get(name).copied().unwrap_or(0);
        let placed = |s: &Sized| Placed {
            file: file(&s.art),
            size: s.size,
            offset: s.offset,
            transform: s.transform,
        };
        let set = |list: &[String]| -> Result<Vec<bool>, String> {
            let mut v = vec![false; n];
            for i in list.iter().filter_map(|b| pic(b)) {
                v[i as usize] = true;
            }
            Ok(v)
        };
        // A level not in this build (another game's) matches none.
        let level = |name: &str| pic(name);
        let mut pics = vec![None; n];
        for r in &rules.pics {
            if let Some(i) = pic(&r.build) {
                pics[i as usize] = Some(placed(&r.art));
            }
        }
        if !rules.pics.is_empty() && pics.iter().all(Option::is_none) {
            return Err("the build has none of the pictures the look draws".into());
        }
        let mut timed = vec![Vec::new(); n];
        for t in &rules.timed {
            let Some(i) = pic(&t.build) else { continue };
            // After a picture the build hasn't got: never.
            let after = t.after.as_ref().map(|a| pic(a).unwrap_or(u32::MAX));
            timed[i as usize].push(TimedAt {
                from: t.from,
                to: t.to,
                every: t.every,
                after,
                wait: t.wait,
                hide: t.hide,
                art: placed(&t.art),
            });
        }
        let near = match &rules.near {
            Some(x) => Some((placed(&x.art), set(&x.when)?, set(&x.other)?)),
            None => None,
        };
        let mut elsewhere = Vec::new();
        for e in &rules.elsewhere {
            elsewhere.push((level(&e.level), e.offset, set(&e.builds)?));
        }
        let mut props = Vec::new();
        for pr in &rules.props {
            props.push(PropAt {
                level: level(&pr.level),
                file: file(&pr.art),
                rect: pr.rect,
                over: set(&pr.over)?,
                burst: pr.burst.iter().filter_map(|b| pic(b)).collect(),
            });
        }
        let drift = rules.drift.as_ref().map(|d| DriftAt {
            level: level(&d.level),
            arts: d.arts.iter().map(|(a, s)| (file(a), *s)).collect(),
        });
        let regions: Vec<(String, RegionAt)> = rules
            .regions()
            .into_iter()
            .map(|r| (r.to_owned(), None))
            .collect();
        let region = |r: &str| regions.iter().position(|x| x.0 == r).unwrap_or(0);
        let mut in_region = vec![Vec::new(); n];
        for (r, t) in &rules.region_timed {
            let Some(i) = pic(&t.build) else { continue };
            let after = t.after.as_ref().map(|a| pic(a).unwrap_or(u32::MAX));
            in_region[i as usize].push((
                region(r),
                InRegion::Timed(TimedAt {
                    from: t.from,
                    to: t.to,
                    every: t.every,
                    after,
                    wait: t.wait,
                    hide: t.hide,
                    art: placed(&t.art),
                }),
            ));
        }
        for (r, a) in &rules.region_pics {
            if let Some(i) = pic(&a.build) {
                in_region[i as usize].push((region(r), InRegion::Pic(placed(&a.art))));
            }
        }
        let also_at = |a: &Also| AlsoAt {
            art: placed(&a.art),
            from: a.from,
            to: a.to,
            every: a.every,
        };
        let mut also = vec![Vec::new(); n];
        for a in &rules.also {
            if let Some(i) = pic(&a.build) {
                also[i as usize].push(also_at(a));
            }
        }
        // The screens' pictures and the board's stages of them; a screen
        // the build hasn't got matches none.
        let screens_of = |screens: &[String]| -> Vec<u32> {
            p.pictures
                .iter()
                .enumerate()
                .filter(|(_, x)| screens.iter().any(|s| of_screen(&x.file, s)))
                .map(|(k, _)| k as u32)
                .collect()
        };
        let mut under = Vec::new();
        for r in &rules.under {
            let Some(st) = &rules.stage else { continue };
            under.push(UnderAt {
                bodies: p
                    .pictures
                    .iter()
                    .map(|x| of_entity(&x.file, &r.entity))
                    .collect(),
                on: (!r.screens.is_empty()).then(|| screens_of(&r.screens)),
                offset: r.offset,
                cycle: r.cycle.clone(),
                pieces: r
                    .cycle
                    .iter()
                    .map(|(name, _)| {
                        let piece = st.pieces.iter().find(|x| x.0 == *name)?;
                        Some((file(&piece.1), piece.2))
                    })
                    .collect(),
                scale: st.scale.max(1),
            });
        }
        // An `#+ on` or `#+ with` rule's `pic` or `timed` rule resolved.
        let held = |rule: &OnRule| match rule {
            OnRule::Pic(a) => Some(InRegion::Pic(placed(&a.art))),
            OnRule::Also(_) => None,
            OnRule::Timed(t) => Some(InRegion::Timed(TimedAt {
                from: t.from,
                to: t.to,
                every: t.every,
                after: t.after.as_ref().map(|a| pic(a).unwrap_or(u32::MAX)),
                wait: t.wait,
                hide: t.hide,
                art: placed(&t.art),
            })),
        };
        let mut on_screen = vec![Vec::new(); n];
        let mut on_also = vec![Vec::new(); n];
        for o in &rules.on_screen {
            let Some(i) = pic(o.rule.build()) else {
                continue;
            };
            let on = screens_of(&o.screens);
            match (&o.rule, held(&o.rule)) {
                (OnRule::Also(a), _) => on_also[i as usize].push((on, also_at(a))),
                (_, Some(r)) => on_screen[i as usize].push((on, o.xs, r)),
                (_, None) => {}
            }
        }
        // A `#+ with` rule's pictures the build hasn't got match no body;
        // one with none of them never holds.
        let mut with_figure = vec![Vec::new(); n];
        let mut with_also = vec![Vec::new(); n];
        for o in &rules.with_figure {
            let Some(i) = pic(o.rule.build()) else {
                continue;
            };
            let with: Vec<Counted> = o
                .pictures
                .iter()
                .zip(&o.counts)
                .zip(&o.at)
                .zip(&o.group)
                .zip(&o.at_y)
                // One the build hasn't got shows on no body (u32::MAX): it
                // never holds, and its group with it.
                .map(|((((b, n), at), g), y)| (pic(b).unwrap_or(u32::MAX), *n, *at, *g, *y))
                .collect();
            match (&o.rule, held(&o.rule)) {
                (OnRule::Also(a), _) => with_also[i as usize].push((with, also_at(a))),
                (_, Some(r)) => with_figure[i as usize].push((with, r)),
                (_, None) => {}
            }
        }
        let mut when_rules = vec![Vec::new(); n];
        let mut when_also = vec![Vec::new(); n];
        for o in &rules.when_counters {
            let Some(i) = pic(o.rule.build()) else {
                continue;
            };
            match (&o.rule, held(&o.rule)) {
                (OnRule::Also(a), _) => when_also[i as usize].push((o.when.clone(), also_at(a))),
                (_, Some(r)) => when_rules[i as usize].push((o.when.clone(), r)),
                (_, None) => {}
            }
        }
        let mut hud_layers = vec![false; n];
        for l in p.levels.iter().filter_map(|l| l.hud_layer) {
            if let Some(v) = hud_layers.get_mut(l as usize) {
                *v = true;
            }
        }
        let sizes = p
            .pictures
            .iter()
            .map(|x| [i64::from(x.size[0]), i64::from(x.size[1])])
            .collect();
        let holes = p
            .pictures
            .iter()
            .map(|x| {
                rules
                    .stage
                    .as_ref()
                    .and_then(|st| st.holes.as_ref())
                    .is_some_and(|h| x.file.ends_with(h.as_str()))
            })
            .collect();
        let sprites = sprite::SpritesAt::new(&rules.sprites, p, &file);
        let depth = depth::Depth::new(&rules.depth, p, &pic, &file);
        let plays = plays::resolve(&rules, p, &placed);
        let emitters = bursts::resolve(&rules, p, &file);
        let panel_files = rules.panels.files().map(&file).collect();
        Ok(Art {
            sprites,
            room_seed: 0,
            room_set: None,
            stages: vec![None; n],
            live: vec![Vec::new(); n],
            moving: vec![Vec::new(); n],
            holes,
            held: set(&rules.held)?,
            also,
            face: set(&rules.face)?,
            files,
            pics,
            timed,
            near,
            elsewhere,
            props,
            drift,
            hud_layers,
            sizes,
            in_region,
            regions,
            on_screen,
            on_also,
            with_figure,
            with_also,
            when_rules,
            when_also,
            scenes: Vec::new(),
            under,
            depth,
            plays,
            emitters,
            panel_files,
            fonts: Vec::new(),
            canvas: None,
            rules,
        })
    }

    /// Takes the text of the scene the rules name `name` (`#+ scene`), read
    /// from its file by the runtime, and keeps it for [`Art::scene_frame`].
    /// The pictures its layers name are numbered after the look's own in
    /// [`Art::files`], so a look with no scene numbers its files as before;
    /// a figure's picture and a letter are the art of that game picture's
    /// plain `pic` line, the last one of its name, as a frame draws it.
    pub fn add_scene(&mut self, name: &str, text: &str) -> Result<(), String> {
        if !self.rules.scenes.iter().any(|x| x.name == name) {
            return Err(format!("the look names no scene `{name}`"));
        }
        let scene = crate::scene::Scene::read(text)?;
        for (f, _) in scene.files() {
            if !self.files.iter().any(|x| x == f) {
                self.files.push(f.to_owned());
            }
        }
        let files = &self.files;
        let file = |f: &str| files.iter().position(|x| x == f).map(|i| i as u32);
        let rules = &self.rules;
        let pic = |b: &str| {
            let a = &rules.pics.iter().rev().find(|p| p.build == b)?.art;
            Some(crate::scene::Art {
                file: file(&a.art)?,
                size: a.size,
                offset: a.offset,
            })
        };
        let playing = scene.playing(&file, &pic);
        self.scenes.retain(|(n, _)| n != name);
        self.scenes.push((name.to_owned(), playing));
        Ok(())
    }

    /// The scene `name` as a runtime gave it, if it did.
    #[must_use]
    pub fn scene(&self, name: &str) -> Option<&crate::scene::Playing> {
        self.scenes.iter().find(|(n, _)| n == name).map(|(_, s)| s)
    }

    /// Frame `frame` of scene `name` on a screen `size` game pixels, drawn
    /// at the look's scale: what a runtime paints in place of the game's
    /// frame while the scene plays. None for a scene it wasn't given, and
    /// once the scene is over ([`crate::scene::Playing::length`]).
    #[must_use]
    pub fn scene_frame(&self, name: &str, frame: u64, size: [u32; 2]) -> Option<ArtFrame> {
        let s = self.scene(name)?;
        let px = [i64::from(size[0]), i64::from(size[1])];
        if s.ended(frame, px) {
            return None;
        }
        Some(ArtFrame {
            size,
            scale: self.rules.scale,
            draw: self.rules.drawn_scale(),
            clear: s.clear,
            draws: s.draws(frame, px),
            backdrop: None,
        })
    }

    /// The `#+ under` pieces as game frame `frame` shows them: for each
    /// rule that holds on level picture `level`, in the order of the
    /// lines, one draw for each of `bodies` (a scene's, in window pixels
    /// from `origin`) that is its entity's, the piece its cycle has on
    /// that frame. The piece's middle is the rule's `DX` from the middle
    /// of the body's picture box, its top the rule's `DY` below the box's
    /// bottom row, and it is never turned. To paint over the room and its
    /// `#+ room_react` pieces and under the bodies.
    #[must_use]
    pub fn under_draws(
        &self,
        bodies: &[Option<Draw>],
        level: Option<u32>,
        frame: u64,
        origin: [i64; 2],
    ) -> Vec<ArtDraw> {
        let u = ART_SUB;
        let mut out = Vec::new();
        for r in &self.under {
            if let Some(on) = &r.on
                && !level.is_some_and(|l| on.contains(&l))
            {
                continue;
            }
            let step = room::cycle_at(&r.cycle, frame);
            let Some((file, [w, h])) = r.pieces.get(step).copied().flatten() else {
                continue;
            };
            let (w, h) = (w * u / r.scale, h * u / r.scale);
            for d in bodies.iter().flatten() {
                if !Art::is(&r.bodies, d.pic) {
                    continue;
                }
                let [pw, ph] = self
                    .sizes
                    .get(d.pic as usize)
                    .copied()
                    .unwrap_or([BODY, BODY]);
                out.push(ArtDraw::new(
                    Src::Art(file),
                    (origin[0] + d.x + r.offset[0]) * u + pw * u / 2 - w / 2,
                    (origin[1] + d.y + ph + r.offset[1]) * u,
                    w,
                    h,
                ));
            }
        }
        out
    }

    /// The `also` pictures of build picture `pic` on level `level`: its
    /// `#+ when` ones whose tests hold (`holds`) when any do, else its
    /// `#+ with` ones whose figure shows one of their pictures (`shows`)
    /// when any does, else its `#+ on` ones for that screen when it has
    /// any, else its plain ones, whatever frames each is drawn on.
    fn also_on(
        &self,
        pic: u32,
        level: Option<u32>,
        shows: &dyn Fn(&[Counted]) -> bool,
        holds: Holds,
    ) -> Vec<AlsoAt> {
        let when: Vec<AlsoAt> = self
            .when_also
            .get(pic as usize)
            .into_iter()
            .flatten()
            .filter(|(tests, _)| tests.iter().all(|(c, cmp, v)| holds(c, cmp, *v)))
            .map(|(_, a)| *a)
            .collect();
        if !when.is_empty() {
            return when;
        }
        let with: Vec<AlsoAt> = self
            .with_also
            .get(pic as usize)
            .into_iter()
            .flatten()
            .filter(|(with, _)| shows(with))
            .map(|(_, a)| *a)
            .collect();
        if !with.is_empty() {
            return with;
        }
        let on: Vec<AlsoAt> = self
            .on_also
            .get(pic as usize)
            .into_iter()
            .flatten()
            .filter(|(at, _)| level.is_some_and(|l| at.contains(&l)))
            .map(|(_, a)| *a)
            .collect();
        if !on.is_empty() {
            return on;
        }
        self.also.get(pic as usize).cloned().unwrap_or_default()
    }

    /// Gives the regions the game's kit names: a `#+ in` line whose region
    /// isn't among them never holds, so the body shows its other pictures.
    pub fn set_regions(&mut self, p: &Present, regions: &[Region]) {
        for (name, at) in &mut self.regions {
            *at = regions.iter().find(|r| r.name == *name).map(|r| {
                let level = p
                    .pictures
                    .iter()
                    .position(|x| x.file == r.level)
                    .map(|i| i as u32);
                (level, r.rect)
            });
        }
    }

    /// Whether body `d` is in region `k` on level `level`: the middle of
    /// its picture's bottom row inside the region's box.
    fn in_region(&self, k: usize, d: &Draw, level: Option<u32>) -> bool {
        let Some((Some(l), [x, y, w, h])) = self.regions.get(k).and_then(|r| r.1) else {
            return false;
        };
        let [pw, ph] = self.sizes.get(d.pic as usize).copied().unwrap_or([16, 16]);
        let (cx, by) = (d.x + pw / 2, d.y + ph - 1);
        level == Some(l) && cx >= x && cx < x + w && by >= y && by < y + h
    }

    fn is(v: &[bool], pic: u32) -> bool {
        v.get(pic as usize).copied().unwrap_or(false)
    }

    /// Whether the figure body `i` of scene `s` is part of shows one of
    /// the pictures `pics` this frame: on that body or on another of the
    /// figure's ([`Scene::figure`]), on at least as many of its bodies as
    /// the picture's count (`NAME*N`; one for a plain name).
    fn figure_shows(s: &Scene, i: usize, pics: &[Counted]) -> bool {
        let f = s.figure_of(i);
        let me = s.bodies.get(i).copied().flatten();
        let holds = |&(p, n, at, _, at_y): &Counted| {
            let on = s
                .bodies
                .iter()
                .enumerate()
                .filter(|(j, b)| {
                    let Some(d) = b else { return false };
                    if d.pic != p {
                        return false;
                    }
                    match (at, me) {
                        (Some(dx), Some(m)) => {
                            d.x == m.x + dx
                                && match at_y {
                                    Some(dy) => d.y == m.y + dy,
                                    None => (d.y - m.y).abs() <= 16,
                                }
                        }
                        (Some(_), None) => false,
                        (None, _) => *j == i || s.figure_of(*j) == f,
                    }
                })
                .count();
            on >= n.max(1) as usize
        };
        // A group holds when each of its pictures does; the rule, when any
        // group does. A picture the build hasn't got was left out, so a
        // group missing one of its own is short and never holds.
        let mut groups: Vec<u32> = pics.iter().map(|c| c.3).collect();
        groups.dedup();
        groups
            .into_iter()
            .any(|g| pics.iter().filter(|c| c.3 == g).all(holds))
    }

    /// The build's level pictures the look builds a stage over, by number:
    /// a runtime gives [`Art::build_stage`] each one's pixels.
    #[must_use]
    pub fn stage_levels(&self, p: &Present) -> Vec<u32> {
        let Some(st) = &self.rules.stage else {
            return Vec::new();
        };
        st.levels
            .iter()
            .filter_map(|l| {
                p.pictures
                    .iter()
                    .position(|x| x.file == l.level)
                    .map(|i| i as u32)
            })
            .collect()
    }

    /// Builds the stage over the level picture `pic` from its pixels
    /// (`w` by `h`, RGBA row by row), and keeps it for the frames.
    pub fn build_stage(
        &mut self,
        p: &Present,
        pic: u32,
        w: usize,
        h: usize,
        px: &[[u8; 4]],
    ) -> Result<&Stage, String> {
        let st = self
            .rules
            .stage
            .as_ref()
            .ok_or("the look builds no stages")?;
        let file = &p.pictures.get(pic as usize).ok_or("no such picture")?.file;
        let l = st
            .levels
            .iter()
            .find(|l| l.level == *file)
            .ok_or_else(|| format!("the look builds no stage over `{file}`"))?;
        if px.len() != w * h {
            return Err(format!("{} pixels for a {w} by {h} picture", px.len()));
        }
        let mut built = stage::build(st, l, w, h, px);
        for d in &mut built.draws {
            if let StageSrc::Piece(i) = d.src {
                let art = &st.pieces[i as usize].1;
                d.src =
                    StageSrc::Piece(self.files.iter().position(|f| f == art).unwrap_or(0) as u32);
            }
        }
        self.stages[pic as usize] = Some(built);
        Ok(self.stages[pic as usize].as_ref().expect("just built"))
    }

    /// Whether the cut rule `#+ room_front` holds on the screen `level`:
    /// the theme has no view, or `#+ view_cuts` names the screen (GitHub
    /// issue 305). A `#+ mask_sprite` holds on every screen (GitHub issue
    /// 306).
    #[must_use]
    pub fn cut_rules_on(&self, level: Option<u32>) -> bool {
        !self.depth.by_place(level)
    }

    /// The look with no view: each screen drawn as the board lays it out.
    /// What the view's check compares a placed frame with
    /// ([`faults::Check`]).
    #[must_use]
    pub fn without_view(&self) -> Art {
        let mut a = self.clone();
        a.rules.depth.drop_view();
        a.depth.drop_view();
        a
    }

    /// Whether the screen `level` is drawn by a view that places what it
    /// draws ([`depth::Depth::places`]).
    #[must_use]
    pub fn places(&self, level: Option<u32>) -> bool {
        self.depth.places(level)
    }

    /// The art files of the pieces placed on the screen `level` by place
    /// (`#+ piece`), in the order of their lines: what a mask draws again
    /// on a screen of pieces (GitHub issue 306). Empty for a screen not
    /// drawn by place.
    #[must_use]
    pub fn piece_files(&self, level: Option<u32>) -> Vec<u32> {
        self.depth.piece_files(level)
    }

    /// The screens the look builds rooms of (`#+ room`), by picture
    /// number, each with its room's number in [`ArtRules::rooms`]: a
    /// runtime gives [`Art::build_room`] each one's cells. A screen two
    /// rooms name is the first's whose `sets=` holds [`Art::room_set`]; a
    /// screen none holds for keeps its own picture.
    #[must_use]
    pub fn room_screens(&self, p: &Present) -> Vec<(u32, usize)> {
        if self.rules.stage.is_none() {
            return Vec::new();
        }
        let set = self.room_set.as_deref();
        let mut out: Vec<(u32, usize)> = Vec::new();
        for (k, r) in self.rules.rooms.iter().enumerate() {
            if !r.holds_set(set) {
                continue;
            }
            for s in &r.screens {
                if let Some(i) = p.pictures.iter().position(|x| x.file == *s)
                    && !out.iter().any(|(pic, _)| *pic == i as u32)
                {
                    out.push((i as u32, k));
                }
            }
        }
        out
    }

    /// Builds the room over screen picture `pic` from its cells (the
    /// player's lift's) and keeps it for the frames, drawn as the stage
    /// over that picture. Gives the cells each of the room's rules found,
    /// by its place in [`room::RoomRules::places`].
    pub fn build_room(
        &mut self,
        p: &Present,
        pic: u32,
        cells: &room::Cells,
    ) -> Result<Vec<usize>, String> {
        let st = self
            .rules
            .stage
            .as_ref()
            .ok_or("the look builds no rooms (no `stage` line)")?;
        let k = self
            .room_screens(p)
            .into_iter()
            .find(|(x, _)| *x == pic)
            .map(|(_, k)| k)
            .ok_or("the look builds no room over that picture")?;
        if cells.cells.len() != cells.cols * cells.rows {
            return Err(format!(
                "{} cells for a screen of {} by {}",
                cells.cells.len(),
                cells.cols,
                cells.rows
            ));
        }
        let mut built = room::build_seeded(st, &self.rules.rooms[k], cells, self.room_seed);
        let live_draws = built
            .live
            .iter_mut()
            .flat_map(|l| l.draws.iter_mut().flatten());
        let moving_draws = built.moving.iter_mut().map(|m| &mut m.draw);
        for d in built
            .stage
            .draws
            .iter_mut()
            .chain(live_draws)
            .chain(moving_draws)
        {
            if let StageSrc::Piece(i) = d.src {
                let art = &st.pieces[i as usize].1;
                d.src =
                    StageSrc::Piece(self.files.iter().position(|f| f == art).unwrap_or(0) as u32);
            }
        }
        self.stages[pic as usize] = Some(built.stage);
        self.live[pic as usize] = built.live;
        self.moving[pic as usize] = built.moving;
        Ok(built.cells)
    }

    /// The draws of the room over screen picture `pic` that its stage
    /// leaves out, as game frame `frame` shows them: the `#+ room_scroll`
    /// pieces where the frame has slid them, and the draws of later lines
    /// that lie over them, in the order of their lines. Each is in the
    /// window, the screen's top left at `[ox, oy]` (window pixels), to
    /// paint over the room and under the bodies; `within` (a box as an
    /// [`ArtDraw`]'s clip, a `#+ room_front` box) cuts them to it and
    /// leaves out those outside it.
    #[must_use]
    pub fn moving_draws(
        &self,
        pic: u32,
        frame: u64,
        origin: [i64; 2],
        within: Option<[i64; 4]>,
    ) -> Vec<ArtDraw> {
        let (Some(moving), Some(st)) = (self.moving.get(pic as usize), self.stage(pic)) else {
            return Vec::new();
        };
        let (u, s) = (ART_SUB, st.scale.max(1));
        let (ox, oy) = (origin[0] * u, origin[1] * u);
        let mut out = Vec::new();
        for d in moving.iter().flat_map(|m| m.draws(frame)) {
            let StageSrc::Piece(file) = d.src else {
                continue;
            };
            let clip = d.clip.map(|c| {
                [
                    ox + c[0] * u / s,
                    oy + c[1] * u / s,
                    c[2] * u / s,
                    c[3] * u / s,
                ]
            });
            let Some(clip) = cut_within(clip, within) else {
                continue;
            };
            let mut a = ArtDraw::new(
                Src::Art(file),
                ox + d.x * u / s,
                oy + d.y * u / s,
                d.w * u / s,
                d.h * u / s,
            );
            a.flip_x = d.flip_x;
            a.clip = clip;
            out.push(a);
        }
        out
    }

    /// The `#+ room_react` pieces of the room over screen picture `pic` as
    /// shown on game frame `frame` (and where a `#+ room_react_drift` has
    /// moved them by then), `holds` answering each `when` test
    /// (a counter's name, its comparison and the value): each one's draw
    /// in the window, its top left at the screen's `[ox, oy]` (window
    /// pixels), to paint over the room and under the bodies; `within` (a
    /// `#+ room_front` box, as an [`ArtDraw`]'s clip) cuts them to it and
    /// leaves out those outside it, to paint again over the bodies there.
    pub fn live_draws(
        &self,
        pic: u32,
        frame: u64,
        origin: [i64; 2],
        within: Option<[i64; 4]>,
        holds: impl Fn(&str, &str, i64) -> bool,
    ) -> Vec<ArtDraw> {
        let (Some(live), Some(st)) = (self.live.get(pic as usize), self.stage(pic)) else {
            return Vec::new();
        };
        let (u, s) = (ART_SUB, st.scale.max(1));
        live.iter()
            .filter_map(|l| l.draw(frame, &holds))
            .filter_map(|d| {
                let StageSrc::Piece(file) = d.src else {
                    return None;
                };
                let mut a = ArtDraw::new(
                    Src::Art(file),
                    origin[0] * u + d.x * u / s,
                    origin[1] * u + d.y * u / s,
                    d.w * u / s,
                    d.h * u / s,
                );
                a.flip_x = d.flip_x;
                // A drifting piece is cut to its screen.
                let clip = d.clip.map(|[x, y, w, h]| {
                    [
                        origin[0] * u + x * u / s,
                        origin[1] * u + y * u / s,
                        w * u / s,
                        h * u / s,
                    ]
                });
                // Where there is no clip, the piece's own box is what
                // `within` cuts.
                let own = [a.x, a.y, a.w, a.h];
                a.clip = if within.is_some() {
                    cut_within(Some(clip.unwrap_or(own)), within)?
                } else {
                    clip
                };
                Some(a)
            })
            .collect()
    }

    /// `#+ mask_sprite ... edge=art`: the room over screen picture `pic`'s
    /// top piece over box `within` (window pixels, as an [`ArtDraw`]'s
    /// clip), its top left at the screen's `origin` (game pixels), cut to
    /// the box: [`top_piece`].
    #[must_use]
    pub fn top_piece_draws(
        &self,
        pic: u32,
        origin: [i64; 2],
        within: [i64; 4],
    ) -> Option<Vec<ArtDraw>> {
        top_piece(self.stage(pic)?, origin, within)
    }

    /// The stage built over level picture `pic`, if any.
    #[must_use]
    pub fn stage(&self, pic: u32) -> Option<&Stage> {
        self.stages.get(pic as usize).and_then(Option::as_ref)
    }

    /// Whether the theme draws build picture `pic` with art of its own (a
    /// `pic` or `timed` line), not leaving it the build's own.
    #[must_use]
    pub fn draws(&self, pic: u32) -> bool {
        let i = pic as usize;
        self.pics.get(i).is_some_and(Option::is_some)
            || self.timed.get(i).is_some_and(|t| !t.is_empty())
    }
}

/// The draws of stage `st`'s top piece over box `within` (window pixels,
/// as an [`ArtDraw`]'s clip), the stage's top left at `origin` (game
/// pixels): the piece of the last of the stage's draws that paints in the
/// box, and each draw of that piece that paints there, cut to the box. A
/// piece clear outside its shape (a bar's end laid over the finished
/// room) so draws its edge in the box at the art's scale, where the whole
/// room drawn again would cut in steps of a game pixel. `None` where the
/// last draw in the box is no whole piece (the backdrop, a part of a
/// piece or a shaded one): the box then takes the whole room. No draw in
/// the box: no draws.
#[must_use]
pub fn top_piece(st: &Stage, origin: [i64; 2], within: [i64; 4]) -> Option<Vec<ArtDraw>> {
    let (u, s) = (ART_SUB, st.scale.max(1));
    let (ox, oy) = (origin[0] * u, origin[1] * u);
    let place = |d: &stage::StageDraw| {
        let own = [ox + d.x * u / s, oy + d.y * u / s, d.w * u / s, d.h * u / s];
        let clip = d.clip.map_or(own, |c| {
            [
                ox + c[0] * u / s,
                oy + c[1] * u / s,
                c[2] * u / s,
                c[3] * u / s,
            ]
        });
        // Where it paints: its place, cut to its clip, cut to the box.
        let painted = cut_within(Some(clip), Some(own)).flatten()?;
        cut_within(Some(painted), Some(within))
            .flatten()
            .map(|c| (own, c))
    };
    let Some(top) = st.draws.iter().rev().find(|d| place(d).is_some()) else {
        return Some(Vec::new());
    };
    let StageSrc::Piece(p) = top.src else {
        return None;
    };
    let whole = |d: &stage::StageDraw| d.part == [0, 1000] && d.shade == 1000;
    if !whole(top) {
        return None;
    }
    let out = st
        .draws
        .iter()
        .filter(|d| d.src == StageSrc::Piece(p) && whole(d))
        .filter_map(|d| {
            let ([x, y, w, h], clip) = place(d)?;
            let mut a = ArtDraw::new(Src::Art(p), x, y, w, h);
            a.flip_x = d.flip_x;
            a.clip = Some(clip);
            a.of = Of::Level;
            Some(a)
        })
        .collect();
    Some(out)
}

/// A draw's clip cut to box `within` (both in window pixels, as an
/// [`ArtDraw`]'s clip): no box, the clip as it is; a draw with no clip
/// takes the box; `None` where nothing of the clip is in the box.
fn cut_within(clip: Option<[i64; 4]>, within: Option<[i64; 4]>) -> Option<Option<[i64; 4]>> {
    let Some(b) = within else {
        return Some(clip);
    };
    let c = clip.unwrap_or(b);
    let (x0, y0) = (c[0].max(b[0]), c[1].max(b[1]));
    let (x1, y1) = (
        (c[0] + c[2]).min(b[0] + b[2]),
        (c[1] + c[3]).min(b[1] + b[3]),
    );
    (x0 < x1 && y0 < y1).then_some(Some([x0, y0, x1 - x0, y1 - y0]))
}

/// Where a draw's picture comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Src {
    /// The build's picture (or the look's, under the same name), by the
    /// presentation's number.
    Own(u32),
    /// The look's art file, by [`Art::files`] number.
    Art(u32),
    /// The build's picture as a mask, filled with a color.
    Tint(u32, [u8; 3]),
    /// A box filled with a color (the dimmed wall).
    Fill([u8; 3]),
    /// The stage built over a level picture (by its number), painted once
    /// from [`Stage`]'s draws.
    Stage(u32),
    /// The stage's backdrop over the box ([`ArtFrame::backdrop`]).
    Backdrop,
    /// A letter of one of the look's fonts ([`Art::font`]) in a color, at a
    /// size in quarters of a canvas pixel. Its picture is
    /// [`crate::font::Font::letter`]'s, and the draw's box is as large and
    /// on whole canvas pixels: each side, in canvas pixels and rounded
    /// down, is where the picture goes, one pixel to one.
    Letter {
        font: u32,
        ch: char,
        size: u32,
        color: [u8; 3],
    },
    /// A part of the look's art file `art` over the draw's box, a panel's
    /// ([`panel`]): `part` is its `[x, y, w, h]` and `whole` the picture's
    /// size, in [`panel::PART`] parts of a game pixel. The box is on whole
    /// canvas pixels, each side rounded down as a letter's is, and nothing
    /// of the picture past the part is mixed into it.
    Part {
        art: u32,
        part: [i64; 4],
        whole: [i64; 2],
    },
}

/// One picture painted. Place and size are in [`ART_SUB`] parts of a game
/// pixel from the window's top left; the canvas has [`ArtRules::scale`]
/// pixels to each game pixel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtDraw {
    pub src: Src,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub flip_x: bool,
    pub flip_y: bool,
    /// 0 to 255.
    pub alpha: u8,
    /// Parts not painted (the console's sprite limit), `[x, y, w, h]` in
    /// game pixels from the picture's top left, before any flip.
    pub cut: Vec<[i64; 4]>,
    /// Painted only inside this box, `[x, y, w, h]` like the place.
    pub clip: Option<[i64; 4]>,
    /// A 2x3 matrix about the middle of the draw's box
    /// ([`crate::place::IDENTITY`] says its units). None: the identity,
    /// and the draw is painted as it always was.
    pub transform: Option<[i64; 6]>,
    /// How far toward white the picture is drawn, 0 (as it is) to 255
    /// (all white, its own shape): a body in a burst of light ([`lit`]).
    pub white: u8,
    /// A per-line layer's lines, each `[row, src, scale, shift]`
    /// ([`crate::place::lines`]; the row in game pixels from the window's
    /// top): the picture is drawn line by line, not into the box. Empty
    /// for every other draw.
    pub lines: Vec<[i64; 4]>,
    /// The lines of a layer that is turned ([`crate::place::Slant`]; GitHub
    /// issue 341), each painted across the draw's box, the picture repeated
    /// both ways. Empty for every other draw.
    pub slants: Vec<crate::place::Slant>,
    /// What of the scene the draw stands for: a runtime that draws the
    /// game's own pictures itself (the board's, gp_look::board) leaves out
    /// those the look draws as art, or not at all.
    pub of: Of,
    /// The body this is a draw of: its own picture, or one drawn with it
    /// (an `also` picture, a sprite's part, another body's picture its
    /// sprite took). A view that places moves them together (GitHub issue
    /// 310).
    pub by: Option<usize>,
}

/// What of the scene an [`ArtDraw`] stands for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Of {
    /// Anything else: a tint, the HUD, a prop, the drift, the wall.
    #[default]
    Other,
    /// The level's picture, or the stage built over it.
    Level,
    /// The body of that number in the scene, as it shows this frame.
    Body(usize),
    /// The changed cell of that number in the scene's `cells`.
    Cell(usize),
}

impl ArtDraw {
    pub(crate) fn new(src: Src, x: i64, y: i64, w: i64, h: i64) -> Self {
        ArtDraw {
            src,
            x,
            y,
            w,
            h,
            flip_x: false,
            flip_y: false,
            alpha: 255,
            cut: Vec::new(),
            clip: None,
            transform: None,
            white: 0,
            lines: Vec::new(),
            slants: Vec::new(),
            of: Of::Other,
            by: None,
        }
    }

    /// The box it covers, its transform done and no clip, `[x0, y0, x1, y1]`
    /// in sixteenths.
    pub(crate) fn bounds(&self) -> [i64; 4] {
        use crate::place::{ONE, round};
        let [x0, y0, x1, y1] = [self.x, self.y, self.x + self.w, self.y + self.h];
        let Some([a, b, c, e, tx, ty]) = self.transform else {
            return [x0, y0, x1, y1];
        };
        let mut out = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
        for (sx, sy) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
            let (px, py) = (sx * self.w, sy * self.h);
            let x = round((x0 + x1) * ONE + a * px + c * py, 2 * ONE) + tx;
            let y = round((y0 + y1) * ONE + b * px + e * py, 2 * ONE) + ty;
            out = [out[0].min(x), out[1].min(y), out[2].max(x), out[3].max(y)];
        }
        out
    }

    /// What a frame's JSON adds to a draw after its clip: nothing for a
    /// draw with no transform and no lines, so a look from before them
    /// has the frame it had; else `,TRANSFORM,LINES`, the transform's six
    /// numbers or null, and the lines as rows of four; and `,SLANTS`, rows
    /// of eight, for a turned layer.
    #[must_use]
    pub fn more_json(&self) -> String {
        if self.transform.is_none() && self.lines.is_empty() && self.slants.is_empty() {
            return String::new();
        }
        let ints = |v: &[i64]| {
            let s: Vec<String> = v.iter().map(i64::to_string).collect();
            format!("[{}]", s.join(","))
        };
        let lines: Vec<String> = self.lines.iter().map(|l| ints(l)).collect();
        let slants: Vec<String> = self.slants.iter().map(|l| ints(l)).collect();
        format!(
            ",{},[{}]{}",
            self.transform
                .map_or_else(|| "null".to_owned(), |t| ints(&t)),
            lines.join(","),
            if slants.is_empty() {
                String::new()
            } else {
                format!(",[{}]", slants.join(","))
            }
        )
    }
}

/// A frame of a large-art look: the window's size in game pixels and the
/// clear color, then every picture in the order painted, the last on top.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArtFrame {
    pub size: [u32; 2],
    pub scale: u32,
    /// The scale a page draws at when none is picked
    /// ([`ArtRules::drawn_scale`]): `scale`, or the smaller one the look
    /// asks for. 0 from a frame made by hand: `scale`.
    pub draw: u32,
    pub clear: [u8; 3],
    pub draws: Vec<ArtDraw>,
    /// The stage's backdrop: its two colors, from the top of the level to
    /// its bottom (y in sixteenths, like the draws).
    pub backdrop: Option<([u8; 3], [u8; 3], i64, i64)>,
}

impl ArtFrame {
    /// The frame's `draw` as its JSON says it: `,"draw":N` when the look
    /// asks to be drawn at a smaller scale than its own, else nothing, so
    /// a look that says nothing has the frame it had.
    #[must_use]
    pub fn draw_json(&self) -> String {
        if self.draw >= 1 && self.draw < self.scale {
            format!(",\"draw\":{}", self.draw)
        } else {
            String::new()
        }
    }
}

/// What a body showed: its build picture and since when, and the pictures
/// before.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Age {
    pic: Option<u32>,
    since: u64,
    /// The last pictures before `pic`, the latest last, up to three.
    before: Vec<Option<u32>>,
}

/// Which way a `face` body looks and where it last turned.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Facing {
    seen: bool,
    at: [i64; 2],
    right: bool,
    anchor: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Burst {
    prop: usize,
    x: i64,
    y: i64,
    start: u64,
}

/// What a large-art look keeps from frame to frame: a clock, each body's
/// picture age and facing, and the props' bursts. Presentation only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Painter {
    clock: u64,
    ages: Vec<Age>,
    facing: Vec<Facing>,
    /// By prop, by body: on it last frame.
    on_prop: Vec<Vec<bool>>,
    bursts: Vec<Burst>,
    /// Where the bodies stand and the events' bursts started, in the terms
    /// of the look's view.
    stood: bursts::Stood,
}

/// Bodies' boxes for the props and the near rule: the build's 16 by 16.
const BODY: i64 = 16;

impl Painter {
    #[must_use]
    pub fn new() -> Self {
        Painter::default()
    }

    /// Follows the bodies the next game frame dropped as it started (core
    /// `level.drop_removed`, [`crate::Animator::dropped`]), before its
    /// [`Painter::step`]: each body's picture age, facing and place on the
    /// props keep to it.
    pub fn drop_bodies(&mut self, gone: &[usize]) {
        gp_sim::systems::drop_at(&mut self.ages, gone);
        gp_sim::systems::drop_at(&mut self.facing, gone);
        for on in &mut self.on_prop {
            gp_sim::systems::drop_at(on, gone);
        }
        self.stood.drop_bodies(gone);
    }

    /// Steps after a game frame, with that frame's scene.
    pub fn step(&mut self, art: &Art, s: &Scene) {
        let s = &*art.rested(s);
        self.clock += 1;
        let now = self.clock;
        let n = s.bodies.len();
        self.ages.resize(n, Age::default());
        self.facing.resize(n, Facing::default());
        for (i, b) in s.bodies.iter().enumerate() {
            let a = &mut self.ages[i];
            let pic = b.map(|d| d.pic);
            if b.is_some() && a.pic != pic {
                a.before.push(a.pic);
                if a.before.len() > 3 {
                    a.before.remove(0);
                }
                a.pic = pic;
                a.since = now;
            }
            if let Some(d) = b
                && Art::is(&art.face, d.pic)
            {
                let f = &mut self.facing[i];
                turn(f, [d.x, d.y], art.rules.face_turn);
            }
        }
        // The props: a body that comes onto one bursts there.
        self.on_prop.resize(art.props.len(), Vec::new());
        for (k, pr) in art.props.iter().enumerate() {
            let on = &mut self.on_prop[k];
            on.resize(n, false);
            for (i, b) in s.bodies.iter().enumerate() {
                let hit = s.level.is_some()
                    && s.level == pr.level
                    && b.is_some_and(|d| Art::is(&pr.over, d.pic) && on_prop(pr, &d));
                if hit && !on[i] {
                    let d = b.expect("hit has a body");
                    self.bursts.push(Burst {
                        prop: k,
                        x: d.x + BODY / 2,
                        y: pr.rect[1] + 2,
                        start: now,
                    });
                }
                on[i] = hit;
            }
        }
        self.bursts.retain(|b| {
            let len = art.props[b.prop].burst.len() as u64;
            (now - b.start) / 7 < len
        });
    }

    /// The frames body `i` has shown build picture `pic`, 0 on the frame
    /// it first shows it: what a `timed` rule and an `also` picture's
    /// range both count.
    fn age(&self, i: usize, pic: u32) -> u64 {
        let a = self.ages.get(i).filter(|a| a.pic == Some(pic));
        a.map_or(0, |a| self.clock - a.since)
    }

    /// The picture body `i` of scene `s` shows this frame, `d`: the first
    /// of its `#+ when` rules whose tests of the model's counters all hold
    /// (`counters` answers each) and that holds itself (a timed one that
    /// holds now, or a picture); else, while its
    /// figure shows one of a `#+ with` rule's pictures, the first such rule
    /// that holds; else in a
    /// region, the first of its `#+ in` rules there that holds; else on its
    /// screen, its `#+ on` rules likewise; else a timed one, or its own.
    fn shown(
        &self,
        art: &Art,
        s: &Scene,
        i: usize,
        d: &Draw,
        counters: Holds,
    ) -> (Option<Placed>, bool) {
        let (pic, level) = (d.pic, s.level);
        let base = art.pics.get(pic as usize).copied().flatten();
        let timed = art.timed.get(pic as usize).filter(|r| !r.is_empty());
        let here = art.in_region.get(pic as usize).filter(|r| !r.is_empty());
        let on = art.on_screen.get(pic as usize).filter(|r| !r.is_empty());
        let with = art.with_figure.get(pic as usize).filter(|r| !r.is_empty());
        let when = art.when_rules.get(pic as usize).filter(|r| !r.is_empty());
        if timed.is_none() && here.is_none() && on.is_none() && with.is_none() && when.is_none() {
            return (base, false);
        }
        let a = self.ages.get(i).filter(|a| a.pic == Some(pic));
        let age = self.age(i, pic);
        let before = a.and_then(|a| a.before.iter().rev().nth(1).copied().flatten());
        let holds = |r: &TimedAt| {
            if (r.wait > 0 && age < r.wait) || (r.after.is_some() && r.after != before) {
                return false;
            }
            let g = if r.every > 0 {
                self.clock % r.every
            } else {
                age
            };
            g >= r.from && g < r.to
        };
        for (tests, rule) in when.into_iter().flatten() {
            if !tests.iter().all(|(c, cmp, v)| counters(c, cmp, *v)) {
                continue;
            }
            match rule {
                InRegion::Timed(r) if holds(r) => return (Some(r.art), r.hide),
                InRegion::Pic(a) => return (Some(*a), false),
                InRegion::Timed(_) => {}
            }
        }
        for (pics, rule) in with.into_iter().flatten() {
            if !Art::figure_shows(s, i, pics) {
                continue;
            }
            match rule {
                InRegion::Timed(r) if holds(r) => return (Some(r.art), r.hide),
                InRegion::Pic(a) => return (Some(*a), false),
                InRegion::Timed(_) => {}
            }
        }
        for (k, rule) in here.into_iter().flatten() {
            if !art.in_region(*k, d, level) {
                continue;
            }
            match rule {
                InRegion::Timed(r) if holds(r) => return (Some(r.art), r.hide),
                InRegion::Pic(a) => return (Some(*a), false),
                InRegion::Timed(_) => {}
            }
        }
        for (at, xs, rule) in on.into_iter().flatten() {
            if !level.is_some_and(|l| at.contains(&l)) {
                continue;
            }
            if xs.is_some_and(|[a, b]| !(i64::from(a)..=i64::from(b)).contains(&d.x)) {
                continue;
            }
            match rule {
                InRegion::Timed(r) if holds(r) => return (Some(r.art), r.hide),
                InRegion::Pic(a) => return (Some(*a), false),
                InRegion::Timed(_) => {}
            }
        }
        for r in timed.into_iter().flatten() {
            if holds(r) {
                return (Some(r.art), r.hide);
            }
        }
        (base, false)
    }

    /// The frame `f` (the window `height` tall) drawn in the look: the
    /// order the page paints a scene in (behind-the-level bodies, the level
    /// and the drift over it, its tints, changed cells, the HUD's
    /// background, the bodies, those in front, fading ghosts, the dimmed
    /// wall, the props and their bursts, the HUD's sprites).
    ///
    /// No `#+ when` rule holds: [`Painter::frame_when`] is the same frame
    /// with the model's counters to test them on.
    #[must_use]
    pub fn frame(&self, art: &Art, p: &Present, f: &Framed, height: u32) -> ArtFrame {
        self.frame_when(art, p, f, height, &|_, _, _| false)
    }

    /// [`Painter::frame`] with the model's counters: `counters` answers
    /// each test of a `#+ when` rule (a counter's name, its comparison and
    /// the value; [`cmp_holds`] compares), so a body's picture is the rule's
    /// on the frames its tests hold.
    #[must_use]
    pub fn frame_when(
        &self,
        art: &Art,
        p: &Present,
        f: &Framed,
        height: u32,
        counters: Holds,
    ) -> ArtFrame {
        self.frame_by(art, p, f, height, counters, &|_, _| None)
    }

    /// [`Painter::frame_when`] with the bodies' fields too: `fields` gives
    /// a field of a body by its number in the scene, for a place that
    /// reads one (`#+ place BUILD field:NAME ...`; GitHub issue 305).
    #[must_use]
    pub fn frame_by(
        &self,
        art: &Art,
        p: &Present,
        f: &Framed,
        height: u32,
        counters: Holds,
        fields: depth::Fields,
    ) -> ArtFrame {
        let s: &Scene = &art.rested(&f.scene);
        let win = f.window;
        let (ox, oy) = (-win.x, -win.y);
        let (hx, hy) = (win.hud[0] - win.x, win.hud[1] - win.y);
        let u = ART_SUB;
        let mut out = ArtFrame {
            size: [win.w, height],
            scale: art.rules.scale,
            draw: art.rules.drawn_scale(),
            clear: s.clear,
            draws: Vec::new(),
            backdrop: None,
        };
        let out_size = out.size;
        let stage = s.level.and_then(|l| art.stage(l));
        if let Some(st) = stage {
            out.backdrop = Some((
                st.backdrop[0],
                st.backdrop[1],
                oy * u,
                (oy + st.size[1]) * u,
            ));
        }
        let own = |pic: u32| {
            p.pictures
                .get(pic as usize)
                .map_or([0, 0], |x| [i64::from(x.size[0]), i64::from(x.size[1])])
        };
        // A picture at a place in window pixels: its art, else the build's.
        let placed = |src: Option<Placed>, pic: u32, x: i64, y: i64| match src {
            Some(a) => ArtDraw::new(
                Src::Art(a.file),
                (x + a.offset[0]) * u,
                (y + a.offset[1]) * u,
                a.size[0] * u,
                a.size[1] * u,
            ),
            None => {
                let [w, h] = own(pic);
                ArtDraw::new(Src::Own(pic), x * u, y * u, w * u, h * u)
            }
        };
        let plain = |out: &mut ArtFrame, d: &Draw, x: i64, y: i64, alpha: u8| {
            let mut a = placed(art.pics.get(d.pic as usize).copied().flatten(), d.pic, x, y);
            a.flip_x = d.flip_x;
            a.flip_y = d.flip_y;
            a.alpha = alpha;
            out.draws.push(a);
        };
        // A body in a pose that holds something, and where.
        let mut hold = None;
        for (i, b) in s.bodies.iter().enumerate() {
            if let Some(d) = b
                && self.shown(art, s, i, d, counters).1
            {
                hold = Some([d.x, d.y]);
            }
        }
        // The sprites this frame (`#+ sprite`): the bodies they anchor, with
        // their inputs' values, and the bodies they claim, which nothing
        // draws but the sprite.
        let live = art.sprites.live(s, counters);
        let sprites = &art.rules.sprites;
        // The look's view as it is this frame, and the bodies' pictures by
        // the angle it sees them at (GitHub issue 326).
        let view = art.rules.depth.now(s.bodies.len(), counters, fields);
        let by_angle = art.depth.by_angle(
            &art.rules.depth,
            view.as_deref(),
            &depth::Seen {
                scene: s,
                size: &own,
                room: [ox, oy],
                counters,
                fields,
                clock: self.clock,
            },
        );
        let on_a_prop = |i: usize| {
            self.on_prop
                .iter()
                .any(|v| v.get(i).copied().unwrap_or(false))
        };
        let body = |out: &mut ArtFrame, i: usize| {
            let Some(Some(d)) = s.bodies.get(i) else {
                return;
            };
            if on_a_prop(i) || live.claimed.get(i).copied().unwrap_or(false) {
                return;
            }
            if let Some([hx0, hy0]) = hold
                && Art::is(&art.held, d.pic)
                && d.x >= hx0
                && d.x < hx0 + 48
                && d.y >= hy0 - 4
                && d.y < hy0 + 34
            {
                return;
            }
            let (mut src, _) = self.shown(art, s, i, d, counters);
            let mut flip_x = d.flip_x;
            if let Some((n, when, other)) = &art.near
                && Art::is(when, d.pic)
            {
                let h = s.bodies.iter().flatten().find(|o| Art::is(other, o.pic));
                if let Some(h) = h
                    && (h.y + BODY - (d.y + 32)).abs() <= 6
                {
                    src = Some(*n);
                    flip_x = h.x + 8 < d.x + 24;
                }
            }
            if Art::is(&art.face, d.pic)
                && let Some(fc) = self.facing.get(i).filter(|f| f.seen)
            {
                flip_x = fc.right;
            }
            if let Some((a, flip)) = by_angle.get(i).copied().flatten() {
                (src, flip_x) = (Some(a), flip_x != flip);
            }
            // The look's own pictures of a sequence the body plays.
            let (own_way, over) = art.played(s, i);
            src = own_way.or(src);
            let mut a = placed(src, d.pic, d.x + ox, d.y + oy);
            for (level, off, builds) in &art.elsewhere {
                if s.level != *level && Art::is(builds, d.pic) {
                    a.x = (d.x + ox + off[0]) * u;
                    a.y = (d.y + oy + off[1]) * u;
                }
            }
            a.flip_x = flip_x;
            a.transform = src.and_then(|x| x.turned(flip_x));
            a.flip_y = d.flip_y;
            a.alpha = f.alpha.get(i).copied().unwrap_or(255);
            if a.src == Src::Own(d.pic) {
                a.cut = s.cut.get(i).cloned().unwrap_or_default();
            }
            a.of = Of::Body(i);
            let (ax, ay, alpha) = (d.x + ox, d.y + oy, a.alpha);
            // A sprite anchored on the body: its `under` slots before the
            // body's own picture, its other slots after its `also` ones,
            // each turned with the body about the body's own picture.
            let anchored = live.at.get(i).and_then(Option::as_ref);
            let found = live.found.get(i).map_or(&[][..], Vec::as_slice);
            // A part's own frames run on the look's clock (`frame every`)
            // or the anchor's age (`frame age`).
            let time = sprite::Time {
                clock: self.clock,
                age: self.age(i, d.pic),
            };
            let parts = |under: bool| {
                anchored.map_or_else(Vec::new, |(k, values)| {
                    art.sprites
                        .parts(sprites, *k, values, found, time, under, flip_x)
                })
            };
            let bw = own(d.pic)[0];
            // A part drawn as a body its sprite found (`frame board`):
            // where the board draws that body, turned as it is, by its
            // frame's picture or the theme's own for that body.
            let part = |out: &mut ArtFrame, part: &sprite::Part| {
                if let Some(e) = sprite::part_draw(part, d, ax, ay, bw, flip_x) {
                    out.draws.push(ArtDraw { alpha, ..e });
                    return;
                }
                let (_, p, _, Some(j)) = *part else {
                    return;
                };
                let Some(Some(dj)) = s.bodies.get(j) else {
                    return;
                };
                let src = p.or_else(|| self.shown(art, s, j, dj, counters).0);
                let mut e = placed(src, dj.pic, dj.x + ox, dj.y + oy);
                e.flip_x = dj.flip_x;
                e.flip_y = dj.flip_y;
                e.alpha = f.alpha.get(j).copied().unwrap_or(255);
                e.of = Of::Body(j);
                out.draws.push(e);
            };
            for p in &parts(true) {
                part(out, p);
            }
            out.draws.push(a);
            let age = self.age(i, d.pic);
            let shows = |pics: &[Counted]| Art::figure_shows(s, i, pics);
            for r in &art.also_on(d.pic, s.level, &shows, counters) {
                // Its frames, counted as a `timed` rule counts its own.
                let g = if r.every > 0 {
                    self.clock % r.every
                } else {
                    age
                };
                if g < r.from || g >= r.to {
                    continue;
                }
                let p = &r.art;
                let mut e = placed(Some(*p), d.pic, ax, ay);
                // Turned with the body about the body's own picture: a
                // thing drawn at its right hand is at its left when the
                // board mirrors it.
                if flip_x {
                    let bw = own(d.pic)[0];
                    e.x = (ax + bw - p.offset[0] - p.size[0]) * u;
                }
                e.flip_x = flip_x;
                e.transform = p.turned(flip_x);
                e.flip_y = d.flip_y;
                e.alpha = alpha;
                out.draws.push(e);
            }
            for r in &over {
                let mut e = plays::over(r, ax, ay, own(d.pic)[0], flip_x);
                e.flip_y = d.flip_y;
                e.alpha = alpha;
                out.draws.push(e);
            }
            for p in &parts(false) {
                part(out, p);
            }
        };
        // A sprite's depth (`#+ sprite NAME depth N`) orders its body among
        // the others of its group, before the board's order.
        let order = if sprites.is_empty() {
            s.paint_order()
        } else {
            s.paint_order_by(&|i| sprite::SpritesAt::depth(sprites, &live, i))
        };
        let at = |v: &[bool], i: usize| v.get(i).copied().unwrap_or(false);
        // A body's draws, each marked as its own.
        let body = |out: &mut ArtFrame, i: usize| {
            let from = out.draws.len();
            body(out, i);
            for d in &mut out.draws[from..] {
                d.by = Some(i);
            }
        };
        let placed_by_view = art.depth.places(s.level);
        // The far layers with no lane (GitHub issue 338), in their turn.
        let far = |stand: far::Stand| -> Vec<ArtDraw> {
            art.depth
                .far(
                    &art.rules.depth,
                    view.as_deref(),
                    s.level,
                    far::Window {
                        room: [ox, oy],
                        size: out_size,
                        clock: self.clock,
                    },
                    |x| x == stand,
                )
                .into_iter()
                .flat_map(|(_, d)| d)
                .collect()
        };
        let behind = far(far::Stand::Behind);
        out.draws.extend(behind.iter().cloned());
        for &i in &order {
            if at(&s.behind, i) {
                body(&mut out, i);
            }
        }
        if let Some(l) = s.level {
            // A stage built from pieces, else the look's picture for it (a
            // whole screen: the title), else the build's own.
            let d = match (stage, art.pics.get(l as usize).copied().flatten()) {
                // A view that places what it draws draws none of the
                // board's layout.
                _ if placed_by_view => None,
                (Some(_), _) => {
                    let [w, h] = own(l);
                    Some(ArtDraw::new(Src::Stage(l), ox * u, oy * u, w * u, h * u))
                }
                // A screen of pieces: nothing of the board's under them.
                (None, None) if art.depth.replaces(Some(l)) => None,
                (None, a) => Some(placed(a, l, ox, oy)),
            };
            if let Some(d) = d {
                out.draws.push(ArtDraw { of: Of::Level, ..d });
            }
        }
        self.drift(art, s, ox, oy, &mut out);
        for &(m, c) in s.tints.iter().filter(|_| !placed_by_view) {
            let [w, h] = own(m);
            out.draws
                .push(ArtDraw::new(Src::Tint(m, c), ox * u, oy * u, w * u, h * u));
        }
        let laid = |_: &_| s.words || !placed_by_view;
        for (k, d) in s.cells.iter().enumerate().filter(laid) {
            // A taken rivet: the backdrop, wider beside a ladder.
            if let Some(st) = stage.filter(|_| Art::is(&art.holes, d.pic)) {
                let (x, y) = (d.x, d.y);
                let near = st
                    .ladders
                    .iter()
                    .any(|&[a, b, c, e]| x + 8 > a && x < b && y + 8 > c - 8 && y < e + 8);
                let m = if near { 3 } else { 0 };
                out.draws.push(ArtDraw::new(
                    Src::Backdrop,
                    (x - m + ox) * u,
                    (y + oy) * u,
                    (8 + 2 * m) * u,
                    8 * u,
                ));
                continue;
            }
            let mut d = *d;
            // With a far layer behind the level, the cell stands on it, and
            // an emptied one of the build's shows it.
            if !behind.is_empty()
                && stage.is_none()
                && let Some(clear) = p.still_cell(d.pic)
            {
                let [w, h] = own(d.pic);
                let cell = [(d.x + ox) * u, (d.y + oy) * u, w * u, h * u];
                out.draws.extend(far::under_cell(&behind, s.clear, cell));
                if !matches!(art.pics.get(d.pic as usize), Some(Some(_))) {
                    d.pic = clear;
                }
            }
            plain(&mut out, &d, d.x + ox, d.y + oy, 255);
            out.draws.last_mut().expect("just drawn").of = Of::Cell(k);
        }
        out.draws.extend(far(far::Stand::Over));
        let hud_bg = s.hud.len() - s.hud_sprites.min(s.hud.len());
        // A field written in a font of the look's isn't drawn as the HUD's.
        let lettered = art.lettered(p, s);
        let seen = depth::Seen {
            scene: s,
            size: &own,
            room: [ox, oy],
            counters,
            fields,
            clock: self.clock,
        };
        // The HUD's layer and background text: under the bodies, or (`#+
        // hud_over`) after them, whole or in rows. A layer and its tints
        // are cut into bands of rows by clips; text goes by its row.
        let (top, rest) = hud_bands(art.rules.hud_over.as_deref());
        let on_top = |d: &Draw| match art.rules.hud_over.as_deref() {
            None => false,
            Some([]) => true,
            Some(rows) => rows.contains(&d.y.div_euclid(8)),
        };
        let band = |(y0, y1): (i64, i64)| {
            (y0 > -FAR || y1 < FAR).then(|| [-FAR * u, (hy + y0) * u, 2 * FAR * u, (y1 - y0) * u])
        };
        let hud_bg_part = |out: &mut ArtFrame, over: bool| {
            let bands = if over { &top } else { &rest };
            for (j, d) in s.hud[..hud_bg].iter().enumerate() {
                if Art::is(&art.hud_layers, d.pic) {
                    for &b in bands {
                        plain(out, d, d.x + hx, d.y + hy, 255);
                        out.draws.last_mut().expect("just drawn").clip = band(b);
                    }
                } else if on_top(d) == over && !lettered[j] {
                    plain(out, d, d.x + hx, d.y + hy, 255);
                }
                if j == 0 {
                    for &(m, c) in &s.hud_tints {
                        let [w, h] = own(m);
                        for &b in bands {
                            let mut t = ArtDraw::new(Src::Tint(m, c), hx * u, hy * u, w * u, h * u);
                            t.clip = band(b);
                            out.draws.push(t);
                        }
                    }
                }
            }
        };
        // The HUD's sprites, last. With no layer or background text, the
        // tints follow the first, as they always have.
        let hud = |out: &mut ArtFrame, from: usize, to: usize| {
            for (j, d) in s.hud[from..to].iter().enumerate() {
                if !lettered[from + j] {
                    plain(out, d, d.x + hx, d.y + hy, 255);
                }
                if from + j == 0 {
                    for &(m, c) in &s.hud_tints {
                        let [w, h] = own(m);
                        out.draws
                            .push(ArtDraw::new(Src::Tint(m, c), hx * u, hy * u, w * u, h * u));
                    }
                }
            }
        };
        hud_bg_part(&mut out, false);
        // Where the bodies over the level start: a theme on the new
        // format sorts them from here with its pieces, by place.
        let mark = out.draws.len();
        for &i in &order {
            if !at(&s.behind, i) && !at(&s.front, i) {
                body(&mut out, i);
            }
        }
        for &i in &order {
            if !at(&s.behind, i) && at(&s.front, i) {
                body(&mut out, i);
            }
        }
        // The room's cells that stand at a place (`#+ room_place`; GitHub
        // issue 307), on a screen drawn by place. Where one hides the
        // bodies with no place, their fading ghosts are drawn with them.
        let stands = match (s.level, stage) {
            (Some(l), Some(st)) if !st.stands.is_empty() => Some(depth::Stands {
                level: l,
                size: own(l),
                stands: &st.stands,
            }),
            _ => None,
        };
        let ghosts_first = art.depth.by_place(s.level)
            && stands
                .as_ref()
                .is_some_and(|x| x.stands.iter().any(|t| t.unplaced));
        if ghosts_first {
            for (d, a) in &f.ghosts {
                plain(&mut out, d, d.x + ox, d.y + oy, *a);
            }
        }
        // The bursts of particles over the bodies: by the place of the
        // body that started each, where the look is drawn by place.
        let thrown = self.thrown(art, s, [ox, oy], &mut out);
        art.depth.apply(
            &art.rules.depth,
            &seen,
            mark,
            art.room_set.as_deref(),
            stands,
            thrown,
            &mut out,
        );
        // A ghost is a body gone, so a view that places has no place for it.
        if !ghosts_first && !placed_by_view {
            for (d, a) in &f.ghosts {
                plain(&mut out, d, d.x + ox, d.y + oy, *a);
            }
        }
        // A room's `#+ room_front` boxes: the room again over the bodies,
        // cut to each box.
        if let (Some(l), Some(st), false) = (s.level, stage, art.depth.by_place(s.level)) {
            let [lw, lh] = own(l);
            for &[x, y, w, h] in &st.front {
                let mut d = ArtDraw::new(Src::Stage(l), ox * u, oy * u, lw * u, lh * u);
                d.clip = Some([(ox + x) * u, (oy + y) * u, w * u, h * u]);
                out.draws.push(d);
            }
        }
        out.draws.extend(far(far::Stand::Front));
        art.write(p, f, &seen, false, &mut out);
        art.panels_at([hx, hy], counters, &mut out);
        hud_bg_part(&mut out, true);
        if win.wall > 0 {
            let mut d = ArtDraw::new(
                Src::Fill([0, 0, 0]),
                0,
                0,
                win.wall * u,
                i64::from(height) * u,
            );
            d.alpha = 115;
            out.draws.push(d);
        }
        self.props(art, s, ox, oy, &mut out);
        hud(&mut out, hud_bg, s.hud.len());
        art.write(p, f, &seen, true, &mut out);
        // A routine's actors at their places' sizes.
        if let Some(tall) = art.rules.stands {
            stands::size(&mut out, fields, tall);
        }
        // A burst of light on the bodies that are lit.
        lit::light(&mut out, fields, art.rules.lit.unwrap_or(lit::PLAIN));
        out
    }

    /// By body: where the view of the look puts it in the frame `f`
    /// ([`depth::Depth::puts`]), read as [`Painter::frame_by`] reads it.
    #[must_use]
    pub fn puts(
        &self,
        art: &Art,
        p: &Present,
        f: &Framed,
        counters: Holds,
        fields: depth::Fields,
    ) -> Vec<Option<depth::Put>> {
        let size = |pic: u32| {
            p.pictures
                .get(pic as usize)
                .map_or([0, 0], |x| [i64::from(x.size[0]), i64::from(x.size[1])])
        };
        art.depth.puts(
            &art.rules.depth,
            &depth::Seen {
                scene: &art.rested(&f.scene),
                size: &size,
                room: [-f.window.x, -f.window.y],
                counters,
                fields,
                clock: self.clock,
            },
        )
    }

    /// The `#+ under` pieces of game frame `frame` ([`Art::under_draws`])
    /// put into the draws of a frame a view placed: each moved as its body
    /// is, just before the body's first draw. A body the frame does not
    /// draw has none.
    #[allow(clippy::too_many_arguments)]
    pub fn under_placed(
        &self,
        art: &Art,
        p: &Present,
        f: &Framed,
        frame: u64,
        counters: Holds,
        fields: depth::Fields,
        draws: &mut Vec<ArtDraw>,
    ) {
        if art.under.is_empty() {
            return;
        }
        let room = [-f.window.x, -f.window.y];
        let s = art.rested(&f.scene);
        let puts = self.puts(art, p, f, counters, fields);
        for (i, b) in s.bodies.iter().enumerate() {
            let mut own = art.under_draws(&[*b], s.level, frame, room);
            let Some(at) = draws.iter().position(|d| d.by == Some(i)) else {
                continue;
            };
            for d in &mut own {
                d.by = Some(i);
                if let Some(put) = puts.get(i).copied().flatten() {
                    put.carry(d);
                }
            }
            draws.splice(at..at, own);
        }
    }

    fn drift(&self, art: &Art, s: &Scene, ox: i64, oy: i64, out: &mut ArtFrame) {
        let (Some(d), Some(DriftAt { level, arts })) = (&art.rules.drift, &art.drift) else {
            return;
        };
        if s.level.is_none() || s.level != *level || arts.is_empty() {
            return;
        }
        let now = self.clock as i64;
        let every = d.every as i64;
        for (i, &(x, phase)) in d.at.iter().enumerate() {
            // Thousandths of the way up.
            let p = (now * 1000 / every + phase).rem_euclid(1000);
            // Faded in and out: sin(pi p), at most 0.9.
            let alpha = (230 * isin(p) / 1000) as u8;
            let (file, [w, h]) = arts[i % arts.len()];
            // A sway of 1.3 pixels, about every 90 frames.
            let sway = 21 * isin(((now + i as i64 * 29) % 90) * 2000 / 90) / 1000;
            let mut a = ArtDraw::new(
                Src::Art(file),
                (x + ox) * ART_SUB + sway - w / 2,
                (d.y + oy) * ART_SUB - p * d.rise * ART_SUB / 1000 - h,
                w,
                h,
            );
            a.alpha = alpha;
            out.draws.push(a);
        }
    }

    fn props(&self, art: &Art, s: &Scene, ox: i64, oy: i64, out: &mut ArtFrame) {
        let u = ART_SUB;
        for b in &self.bursts {
            let pr = &art.props[b.prop];
            let idx = ((self.clock - b.start) / 7) as usize;
            let Some(&pic) = pr.burst.get(idx) else {
                continue;
            };
            let size = (26 + idx as i64 * 4) * u;
            let src = art
                .pics
                .get(pic as usize)
                .copied()
                .flatten()
                .map_or(Src::Own(pic), |a| Src::Art(a.file));
            out.draws.push(ArtDraw::new(
                src,
                (b.x + ox) * u - size / 2,
                (b.y + oy - 2) * u - size / 2,
                size,
                size,
            ));
        }
        for pr in &art.props {
            if s.level.is_none() || s.level != pr.level {
                continue;
            }
            let [px, py, pw, ph] = pr.rect;
            for d in s.bodies.iter().flatten() {
                if !Art::is(&pr.over, d.pic) || d.x + BODY < px || d.x > px + pw || d.y + BODY < py
                {
                    continue;
                }
                let mut a = ArtDraw::new(
                    Src::Art(pr.file),
                    (px + ox) * u,
                    (py + oy) * u,
                    pw * u,
                    ph * u,
                );
                a.clip = Some([(d.x + ox) * u, (d.y + oy) * u, BODY * u, BODY * u]);
                out.draws.push(a);
            }
        }
    }
}

/// Far past any screen, in pixels: a band of the HUD open at an end.
const FAR: i64 = 4096;

/// The bands of the HUD's rows (top and bottom, in screen pixels) drawn
/// over the bodies, and those drawn under them, for `hud_over`'s rows.
fn hud_bands(over: Option<&[i64]>) -> (Vec<Band>, Vec<Band>) {
    let whole = vec![(-FAR, FAR)];
    let rows = match over {
        None => return (Vec::new(), whole),
        Some([]) => return (whole, Vec::new()),
        Some(rows) => rows,
    };
    let mut top: Vec<Band> = Vec::new();
    for &r in rows {
        match top.last_mut() {
            Some(b) if b.1 == r * 8 => b.1 = r * 8 + 8,
            _ => top.push((r * 8, r * 8 + 8)),
        }
    }
    let mut rest = Vec::new();
    let mut from = -FAR;
    for &(y0, y1) in &top {
        if y0 > from {
            rest.push((from, y0));
        }
        from = y1;
    }
    rest.push((from, FAR));
    (top, rest)
}

/// Whether a body stands on a prop: its feet in the box's top, its middle
/// across it.
fn on_prop(pr: &PropAt, d: &Draw) -> bool {
    let [px, py, pw, _] = pr.rect;
    let cx = d.x + BODY / 2;
    d.y + BODY >= py + 4 && cx >= px && cx <= px + pw
}

/// A `face` body's turn: it looks the way it last went `turn` pixels, and
/// a jump (a new place far off) starts it over looking left.
fn turn(f: &mut Facing, at: [i64; 2], turn: i64) {
    let [x, y] = at;
    if !f.seen || (x - f.at[0]).abs() > 12 || (y - f.at[1]).abs() > 12 {
        f.right = false;
        f.anchor = x;
    }
    let dir = if f.right { 1 } else { -1 };
    if (x - f.anchor) * dir > 0 {
        f.anchor = x;
    } else if (x - f.anchor).abs() >= turn {
        f.right = !f.right;
        f.anchor = x;
    }
    f.seen = true;
    f.at = at;
}

/// sin(pi t / 1000) in thousandths, for t in thousandths of a half turn
/// (whole numbers, so every runtime sways the same): the core's sine
/// ([`gp_sim::trig::sin`]) at every 64th of a turn, in thousandths, and a
/// straight line between, which looks' drawn places and strengths were made
/// with.
fn isin(t: i64) -> i64 {
    let t = t.rem_euclid(2000);
    let (t, sign) = if t >= 1000 { (t - 1000, -1) } else { (t, 1) };
    // Up to the quarter, then back down.
    let q = if t > 500 { 1000 - t } else { t };
    let (k, r) = (q * 32 / 1000, q * 32 % 1000);
    let at = |k: i64| {
        let angle = gp_sim::Fx(k << (gp_sim::fx::FRAC_BITS - 6));
        (gp_sim::trig::sin(angle).raw() * 1000 + 0x8000) >> gp_sim::fx::FRAC_BITS
    };
    sign * (at(k) + (at(k + 1) - at(k)) * r / 1000)
}

#[cfg(test)]
mod tests;
