//! The order of a frame's work, the calls it puts off and what it asks a
//! sound board for, as model text: features `frame.order` (the order the
//! `scenes` and `rules` systems take their scenes and machines in),
//! `timer.list` (lists of scenes called after a delay, counted down by the
//! `timers` system) and `sound.requests` (request bytes queued by scene
//! steps, rule actions and events, and sent to the board's latches a few a
//! frame). This module holds their types and the checks
//! [`crate::validate`] adds; docs/model.md, "Timer lists", "Sound
//! requests" and "Frame order", says what each does.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::Model;
use crate::scene::{Scene, Step, Value};

/// Feature `frame.order` (`model.frame_order`): the order in which the
/// `scenes` system steps the scenes that keep a place and the `rules`
/// system (and an event) takes the game machines. The names listed come
/// first, in the order given; the rest follow in name order. A later
/// piece of work reads what an earlier one wrote that frame, and bodies
/// made in one frame take their IDs, and so their sprite entries, in that
/// order.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FrameOrder {
    /// Scenes of the model, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<String>,
    /// Game machines (`rules`), by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
}

/// Feature `timer.list` (`timers.NAME`): a list of `entries` entries, each
/// idle or the frames left before a scene is called. A scene's `timer`
/// step or a rule's `timer:` action takes the first idle entry; the
/// `timers` system counts every busy entry down once a frame and calls
/// its scene when it reaches 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimerList {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// How many entries the list has: a call put off while every one is
    /// busy is not made.
    pub entries: u32,
    /// The rule states (`MACHINE.STATE`) in which the list counts. Empty:
    /// it counts on every frame the `timers` system runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counts_in: Vec<String>,
}

/// A scene step on a timer list (feature `timer.list`): a call of `scene`
/// put off by `delay` frames in the list's first idle entry, or with
/// `clear` every entry of the list emptied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimerStep {
    pub list: String,
    /// A scene run at once when the count ends, as a `run:` action runs
    /// it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    /// The frames before the call, a value as a step reads one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<Value>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clear: bool,
}

/// Feature `sound.requests` (`sound_requests`): what the game asks its
/// sound board for. A request is a byte, put in a queue of at most
/// `queue` bytes by a scene's `sound` step, a rule's `sound:` action or
/// an event (`on`). As each frame starts, before any system, up to one
/// byte for each of `latches` is taken from the queue's front and written
/// to those latches in order, 0 to a latch with no byte left, and the
/// `turn` byte is turned over and written after them; a frame that starts
/// with the queue empty writes nothing. The writes are the frame's sound
/// requests, which a page plays through the board's own sound program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SoundRequests {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The latches the frame's bytes go to, in the order written.
    pub latches: Vec<u8>,
    /// The latch whose bit is turned over on each frame that sends, so the
    /// board sees a new request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<Turn>,
    /// The queue's bound: a request asked while it is full is lost.
    pub queue: u32,
    /// Rule states (`MACHINE.STATE`) while which a request is dropped,
    /// unless it is one of `keep`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drop_while: Vec<String>,
    /// The requests kept while a `drop_while` state holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<Value>,
    /// The `table` slots that lift the code an `imm` value of `keep` or
    /// `on` is read from, as a scene's `code`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub code: Vec<String>,
    /// Requests asked whenever an event fires.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<SoundOn>,
}

/// The latch and bit a frame that sends turns over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    pub latch: u8,
    pub bit: u8,
    /// A counter that keeps the turn byte, so a start loads it through
    /// the state mapping. Without it the world keeps it, from 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
}

/// Requests an event asks for, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SoundOn {
    pub event: String,
    pub ask: Vec<Value>,
}

/// A scene step to the sound board (feature `sound.requests`): `ask`, a
/// request put in the queue, or `write`, a byte written straight to each
/// of `latches` this frame, past the queue (a board's start-up handshake,
/// timed by the scene's waits).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SoundStep {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub latches: Vec<u8>,
}

/// The system that counts the timer lists down, which `model.systems`
/// lists in a model with a timer list.
pub const SYSTEM: &str = "timers";

/// The rule action that puts a call off (feature `timer.list`):
/// `timer:<list>:<scene>:<delay>`, the delay a number or a counter.
pub const TIMER: &str = "timer:";

/// The rule action that empties a timer list: `timer-clear:<list>`.
pub const TIMER_CLEAR: &str = "timer-clear:";

/// The rule action that asks the sound board for a request (feature
/// `sound.requests`): `sound:<n>` a number, `sound:<counter>` a counter's
/// value, or `sound:<counter>:<n>` a counter's value plus a number.
pub const SOUND: &str = "sound:";

/// A number as an action writes it: decimal, or hex after `0x`.
#[must_use]
pub fn number(s: &str) -> Option<i64> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => i64::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

/// A `timer:` action's list, scene and delay.
#[must_use]
pub fn timer_action(a: &str) -> Option<(&str, &str, &str)> {
    let mut parts = a.strip_prefix(TIMER)?.splitn(3, ':');
    let (l, s, d) = (parts.next()?, parts.next()?, parts.next()?);
    (!l.is_empty() && !s.is_empty() && !d.is_empty()).then_some((l, s, d))
}

/// A `sound:` action's number or counter, and the number added to a
/// counter.
#[must_use]
pub fn sound_action(a: &str) -> Option<(&str, Option<i64>)> {
    let rest = a.strip_prefix(SOUND)?;
    match rest.split_once(':') {
        None => (!rest.is_empty()).then_some((rest, None)),
        Some((c, n)) => Some((c, Some(number(n)?))),
    }
}

/// Whether the rule state `MACHINE.STATE` is one of the model's.
fn is_state(model: &Model, w: &str) -> bool {
    w.split_once('.').is_some_and(|(m, st)| {
        model
            .rules
            .get(m)
            .is_some_and(|mm| mm.states.contains_key(st))
    })
}

/// A scene with no actors, steps or state, for checking a value read
/// outside a scene.
fn bare() -> Scene {
    Scene {
        description: None,
        routine: "$0".into(),
        while_state: None,
        while_counters: Vec::new(),
        enter: Vec::new(),
        then: None,
        code: Vec::new(),
        actors: BTreeMap::new(),
        steps: Vec::new(),
    }
}

/// The problems of the model's frame order, timer lists and sound
/// requests, `events` the events a model may name.
pub fn check(model: &Model, events: &BTreeSet<&str>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut add = |at: String, m: String| out.push((at, m));
    if let Some(o) = &model.model.frame_order {
        let mut seen = BTreeSet::new();
        for n in &o.scenes {
            match model.scenes.get(n) {
                None => add(
                    "model.frame_order.scenes".into(),
                    format!("there's no scene `{n}`"),
                ),
                Some(s) if s.callable() => add(
                    "model.frame_order.scenes".into(),
                    format!(
                        "`{n}` is callable: it runs where it is called, so it has no place in the frame's order"
                    ),
                ),
                Some(_) => {}
            }
            if !seen.insert(n) {
                add(
                    "model.frame_order.scenes".into(),
                    format!("`{n}` is listed twice"),
                );
            }
        }
        let mut seen = BTreeSet::new();
        for n in &o.rules {
            if !model.rules.contains_key(n) {
                add(
                    "model.frame_order.rules".into(),
                    format!("there's no game machine `{n}` in `rules`"),
                );
            }
            if !seen.insert(n) {
                add(
                    "model.frame_order.rules".into(),
                    format!("`{n}` is listed twice"),
                );
            }
        }
    }
    for (name, t) in &model.timers {
        let at = format!("timers.{name}");
        if !crate::path::is_name(name) {
            add(
                at.clone(),
                format!("`{name}` can't be a name in a model path"),
            );
        }
        if t.entries == 0 {
            add(
                format!("{at}.entries"),
                "a timer list has at least one entry".into(),
            );
        }
        for w in &t.counts_in {
            if !is_state(model, w) {
                add(
                    format!("{at}.counts_in"),
                    format!("`{w}` isn't a rule state (MACHINE.STATE of model.rules)"),
                );
            }
        }
    }
    if let Some(s) = &model.sound_requests {
        let at = "sound_requests";
        if s.latches.is_empty() {
            add(
                format!("{at}.latches"),
                "a frame sends to at least one latch".into(),
            );
        }
        let mut seen = BTreeSet::new();
        for l in &s.latches {
            if !seen.insert(l) {
                add(
                    format!("{at}.latches"),
                    format!("latch {l} is listed twice"),
                );
            }
        }
        if let Some(t) = &s.turn {
            if s.latches.contains(&t.latch) {
                add(
                    format!("{at}.turn.latch"),
                    format!(
                        "latch {} takes the requests: the turn bit has a latch of its own",
                        t.latch
                    ),
                );
            }
            if t.bit == 0 {
                add(format!("{at}.turn.bit"), "the turn bit is not 0".into());
            }
            if let Some(c) = &t.counter
                && !model.counters.contains_key(c)
            {
                add(format!("{at}.turn.counter"), format!("no counter `{c}`"));
            }
        }
        if s.queue == 0 {
            add(
                format!("{at}.queue"),
                "the queue holds at least one request".into(),
            );
        }
        for w in &s.drop_while {
            if !is_state(model, w) {
                add(
                    format!("{at}.drop_while"),
                    format!("`{w}` isn't a rule state (MACHINE.STATE of model.rules)"),
                );
            }
        }
        if !s.keep.is_empty() && s.drop_while.is_empty() {
            add(
                format!("{at}.keep"),
                "`keep` lists the requests a `drop_while` state keeps: give `drop_while`".into(),
            );
        }
        for c in &s.code {
            if !model.assets.contains_key(c) {
                add(format!("{at}.code"), format!("no asset slot `{c}`"));
            }
        }
        let bare = bare();
        for (i, v) in s.keep.iter().enumerate() {
            crate::scene::check_value(model, &bare, v, &format!("{at}.keep[{i}]"), &mut add);
        }
        for (i, on) in s.on.iter().enumerate() {
            let oat = format!("{at}.on[{i}]");
            if !events.contains(on.event.as_str()) {
                add(
                    format!("{oat}.event"),
                    format!(
                        "`{}` isn't an event of the core, a counter, a declared extension or the model",
                        on.event
                    ),
                );
            }
            if on.ask.is_empty() {
                add(
                    format!("{oat}.ask"),
                    "an event asks for at least one request".into(),
                );
            }
            for (j, v) in on.ask.iter().enumerate() {
                crate::scene::check_value(model, &bare, v, &format!("{oat}.ask[{j}]"), &mut add);
            }
        }
    }
    out
}

/// The problems of a scene step's `timer` or `sound`.
pub(crate) fn check_step(
    model: &Model,
    s: &Scene,
    step: &Step,
    at: &str,
    add: &mut impl FnMut(String, String),
) {
    if let Some(t) = &step.timer {
        let tat = format!("{at}.timer");
        if !model.timers.contains_key(&t.list) {
            add(format!("{tat}.list"), format!("no timer list `{}`", t.list));
        }
        match (&t.scene, &t.delay, t.clear) {
            (None, None, true) => {}
            (Some(n), Some(d), false) => {
                if let Some(why) = crate::scene::not_runnable(model, n) {
                    add(format!("{tat}.scene"), why);
                }
                crate::scene::check_value(model, s, d, &format!("{tat}.delay"), add);
            }
            _ => add(
                tat,
                "a timer step has `scene` and `delay`, or `clear` alone".into(),
            ),
        }
    }
    if let Some(snd) = &step.sound {
        let sat = format!("{at}.sound");
        if model.sound_requests.is_none() {
            add(
                sat.clone(),
                "a sound step needs the model's `sound_requests`".into(),
            );
        }
        match (&snd.ask, &snd.write) {
            (Some(v), None) => {
                if !snd.latches.is_empty() {
                    add(
                        format!("{sat}.latches"),
                        "an `ask` goes through the queue: `latches` belong to a `write`".into(),
                    );
                }
                crate::scene::check_value(model, s, v, &format!("{sat}.ask"), add);
            }
            (None, Some(v)) => {
                if snd.latches.is_empty() {
                    add(
                        format!("{sat}.latches"),
                        "a `write` names the latches it writes".into(),
                    );
                }
                crate::scene::check_value(model, s, v, &format!("{sat}.write"), add);
            }
            _ => add(sat, "a sound step has `ask` or `write`, one of them".into()),
        }
    }
}

/// The values a scene step's `timer` or `sound` reads.
pub(crate) fn step_values(step: &Step) -> impl Iterator<Item = &Value> {
    let t = step.timer.as_ref().and_then(|t| t.delay.as_ref());
    let s = step
        .sound
        .as_ref()
        .and_then(|s| s.ask.as_ref().or(s.write.as_ref()));
    t.into_iter().chain(s)
}

/// Why a rule action of these features is wrong, `Some(None)` when it is
/// one of them and right, and `None` when it is none of them.
#[must_use]
pub fn action_problem(model: &Model, a: &str) -> Option<Option<String>> {
    if let Some(l) = a.strip_prefix(TIMER_CLEAR) {
        return Some((!model.timers.contains_key(l)).then(|| format!("no timer list `{l}`")));
    }
    if a.starts_with(TIMER) {
        let Some((l, s, d)) = timer_action(a) else {
            return Some(Some("isn't `timer:<list>:<scene>:<delay>`".into()));
        };
        if !model.timers.contains_key(l) {
            return Some(Some(format!("no timer list `{l}`")));
        }
        if let Some(why) = crate::scene::not_runnable(model, s) {
            return Some(Some(why));
        }
        if number(d).is_none() && !model.counters.contains_key(d) {
            return Some(Some(format!(
                "the delay `{d}` is neither a number nor a counter"
            )));
        }
        return Some(None);
    }
    if a.starts_with(SOUND) {
        if model.sound_requests.is_none() {
            return Some(Some(
                "a sound request needs the model's `sound_requests`".into(),
            ));
        }
        let Some((v, plus)) = sound_action(a) else {
            return Some(Some(
                "isn't `sound:<n>`, `sound:<counter>` or `sound:<counter>:<n>`".into(),
            ));
        };
        let counter = model.counters.contains_key(v);
        if plus.is_some() && !counter {
            return Some(Some(format!("no counter named `{v}`")));
        }
        if !counter && number(v).is_none() {
            return Some(Some(format!("`{v}` is neither a number nor a counter")));
        }
        return Some(None);
    }
    None
}

#[cfg(test)]
mod tests {
    use crate::Model;

    /// The small model with a callable scene `wave` and the parts given.
    fn with(model: &str, more: &str) -> Model {
        let small = crate::tests::SMALL
            .replace("systems = [", &format!("{model}systems = ["))
            .replace("\"camera\"]", "\"camera\", \"scenes\", \"timers\"]");
        let text = format!(
            "{small}\n[scenes.wave]\nroutine = \"$C400\"\n\n[[scenes.wave.steps]]\npc = \"$C400\"\nset = {{ counter = \"deaths\", add = {{ value = 1 }} }}\n{more}"
        );
        Model::parse(&text).unwrap()
    }

    fn problems(m: &Model) -> Vec<(String, String)> {
        crate::validate::validate(m)
            .into_iter()
            .filter(|p| !p.message.contains("evidence"))
            .map(|p| (p.path, p.message))
            .collect()
    }

    const LIST: &str = "[timers.waves]\nentries = 4\ncounts_in = [\"game.playing\"]\n";

    #[test]
    fn timer_lists_and_their_steps_and_actions_check() {
        let good = with(
            "",
            &format!(
                "{LIST}\n[scenes.boss]\nroutine = \"$C500\"\nwhile = \"game.playing\"\n\n[scenes.boss.actors.hero]\nentity = \"hero\"\n\n[[scenes.boss.steps]]\npc = \"$C500\"\ntimer = {{ list = \"waves\", scene = \"wave\", delay = {{ value = 40 }} }}\n\n[[scenes.boss.steps]]\npc = \"$C504\"\ntimer = {{ list = \"waves\", clear = true }}\n"
            ),
        );
        assert_eq!(problems(&good), Vec::new());
        let again = Model::parse(&good.to_toml()).unwrap();
        assert_eq!(again, good);
        assert!(good.features_used().contains("timer.list"));
        for (more, at, why) in [
            (
                "[timers.waves]\nentries = 0\ncounts_in = [\"game.nowhere\"]\n",
                "timers.waves.entries",
                "at least one entry",
            ),
            (
                "[timers.waves]\nentries = 2\ncounts_in = [\"game.nowhere\"]\n",
                "timers.waves.counts_in",
                "isn't a rule state",
            ),
            (
                &format!(
                    "{LIST}\n[scenes.boss]\nroutine = \"$C500\"\nwhile = \"game.playing\"\n\n[scenes.boss.actors.hero]\nentity = \"hero\"\n\n[[scenes.boss.steps]]\npc = \"$C500\"\ntimer = {{ list = \"ghosts\", scene = \"boss\", delay = {{ value = 4 }} }}\n"
                ),
                "scenes.boss.steps[0].timer.list",
                "no timer list `ghosts`",
            ),
            (
                &format!(
                    "{LIST}\n[scenes.boss]\nroutine = \"$C500\"\nwhile = \"game.playing\"\n\n[scenes.boss.actors.hero]\nentity = \"hero\"\n\n[[scenes.boss.steps]]\npc = \"$C500\"\ntimer = {{ list = \"waves\", scene = \"boss\", delay = {{ value = 4 }} }}\n"
                ),
                "scenes.boss.steps[0].timer.scene",
                "plays in a rule state",
            ),
            (
                &format!(
                    "{LIST}\n[scenes.boss]\nroutine = \"$C500\"\nwhile = \"game.playing\"\n\n[scenes.boss.actors.hero]\nentity = \"hero\"\n\n[[scenes.boss.steps]]\npc = \"$C500\"\ntimer = {{ list = \"waves\", scene = \"wave\", clear = true }}\n"
                ),
                "scenes.boss.steps[0].timer",
                "`scene` and `delay`, or `clear` alone",
            ),
        ] {
            let got = problems(&with("", more));
            assert!(
                got.iter().any(|(a, w)| a == at && w.contains(why)),
                "{more}: {got:?}"
            );
        }
        // Actions.
        let act = |a: &str| {
            let m = with("", LIST);
            super::action_problem(&m, a)
        };
        assert_eq!(act("timer:waves:wave:40"), Some(None));
        assert_eq!(act("timer:waves:wave:deaths"), Some(None));
        assert_eq!(act("timer-clear:waves"), Some(None));
        assert_eq!(act("set:deaths:1"), None);
        assert!(
            act("timer-clear:ghosts")
                .unwrap()
                .unwrap()
                .contains("no timer list")
        );
        assert!(
            act("timer:waves:wave")
                .unwrap()
                .unwrap()
                .contains("timer:<list>")
        );
        assert!(
            act("timer:waves:wave:soon")
                .unwrap()
                .unwrap()
                .contains("neither a number")
        );
        assert!(
            act("timer:waves:nothing:4")
                .unwrap()
                .unwrap()
                .contains("no scene")
        );
        // Through validation, by the transition's path.
        let m = with(
            "",
            &format!(
                "{LIST}\n[[rules.game.states.playing.transition]]\nafter = 5\nto = \"playing\"\ndo = [\"timer:waves:wave:lots\"]\n"
            ),
        );
        assert!(
            problems(&m)
                .iter()
                .any(|(_, w)| w.contains("`timer:waves:wave:lots`: the delay")),
            "{:?}",
            problems(&m)
        );
        // A model with timers lists the `timers` system.
        let text = with("", LIST).to_toml().replace(", \"timers\"]", "]");
        let m = Model::parse(&text).unwrap();
        assert!(
            problems(&m)
                .iter()
                .any(|(a, w)| a == "model.systems" && w.contains("`timers`")),
            "{:?}",
            problems(&m)
        );
    }

    const BOARD: &str = "[sound_requests]\nlatches = [1, 2, 3]\nturn = { latch = 0, bit = 128 }\nqueue = 8\ndrop_while = [\"game.playing\"]\nkeep = [{ value = 2 }]\n\n[[sound_requests.on]]\nevent = \"player.died\"\nask = [{ value = 9 }, { counter = \"deaths\", plus = [{ value = 1 }] }]\n";

    #[test]
    fn sound_requests_and_their_steps_and_actions_check() {
        let good = with(
            "",
            &format!(
                "{LIST}{BOARD}\n[scenes.boot]\nroutine = \"$C600\"\n\n[[scenes.boot.steps]]\npc = \"$C600\"\nsound = {{ ask = {{ value = 33 }} }}\n\n[[scenes.boot.steps]]\npc = \"$C604\"\nsound = {{ write = {{ value = 165 }}, latches = [3, 2, 1, 0] }}\n\n[[rules.game.states.playing.transition]]\nafter = 5\nto = \"playing\"\ndo = [\"sound:0x05\", \"sound:deaths\", \"sound:deaths:16\"]\n"
            ),
        );
        assert_eq!(problems(&good), Vec::new());
        assert_eq!(Model::parse(&good.to_toml()).unwrap(), good);
        assert!(good.features_used().contains("sound.requests"));
        for (more, at, why) in [
            (
                "[sound_requests]\nlatches = [1, 1]\nturn = { latch = 1, bit = 0 }\nqueue = 0\n",
                "sound_requests.latches",
                "listed twice",
            ),
            (
                "[sound_requests]\nlatches = [1, 1]\nturn = { latch = 1, bit = 0 }\nqueue = 0\n",
                "sound_requests.turn.latch",
                "has a latch of its own",
            ),
            (
                "[sound_requests]\nlatches = [1]\nqueue = 0\n",
                "sound_requests.queue",
                "at least one",
            ),
            (
                "[sound_requests]\nlatches = [1]\nqueue = 4\nkeep = [{ value = 2 }]\n",
                "sound_requests.keep",
                "give `drop_while`",
            ),
            (
                "[sound_requests]\nlatches = [1]\nqueue = 4\n\n[[sound_requests.on]]\nevent = \"coin.nowhere\"\nask = [{ actor = \"hero\", field = \"x\" }]\n",
                "sound_requests.on[0].event",
                "isn't an event",
            ),
            (
                "[sound_requests]\nlatches = [1]\nqueue = 4\n\n[[sound_requests.on]]\nevent = \"coin.nowhere\"\nask = [{ actor = \"hero\", field = \"x\" }]\n",
                "sound_requests.on[0].ask[0].actor",
                "no actor `hero`",
            ),
            (
                "\n[scenes.boot]\nroutine = \"$C600\"\n\n[[scenes.boot.steps]]\npc = \"$C600\"\nsound = { ask = { value = 33 } }\n",
                "scenes.boot.steps[0].sound",
                "needs the model's `sound_requests`",
            ),
            (
                &format!(
                    "{BOARD}\n[scenes.boot]\nroutine = \"$C600\"\n\n[[scenes.boot.steps]]\npc = \"$C600\"\nsound = {{ write = {{ value = 1 }} }}\n"
                ),
                "scenes.boot.steps[0].sound.latches",
                "names the latches",
            ),
        ] {
            let got = problems(&with("", more));
            assert!(
                got.iter().any(|(a, w)| a == at && w.contains(why)),
                "{more}: {got:?}"
            );
        }
        let act = |a: &str, more: &str| super::action_problem(&with("", more), a);
        assert_eq!(act("sound:7", BOARD), Some(None));
        assert!(
            act("sound:7", "")
                .unwrap()
                .unwrap()
                .contains("needs the model's")
        );
        assert!(
            act("sound:loud", BOARD)
                .unwrap()
                .unwrap()
                .contains("neither")
        );
        assert!(
            act("sound:loud:3", BOARD)
                .unwrap()
                .unwrap()
                .contains("no counter")
        );
        assert!(
            act("sound:deaths:x", BOARD)
                .unwrap()
                .unwrap()
                .contains("isn't `sound:")
        );
    }

    #[test]
    fn a_frame_order_names_scenes_and_machines_once() {
        let good = with(
            "frame_order = { scenes = [\"boss\"], rules = [\"game\"] }\n",
            &format!(
                "{LIST}\n[scenes.boss]\nroutine = \"$C500\"\nwhile = \"game.playing\"\n\n[scenes.boss.actors.hero]\nentity = \"hero\"\n\n[[scenes.boss.steps]]\npc = \"$C500\"\nwait = {{ frames = {{ value = 4 }} }}\n"
            ),
        );
        assert_eq!(problems(&good), Vec::new());
        assert_eq!(Model::parse(&good.to_toml()).unwrap(), good);
        assert!(good.features_used().contains("frame.order"));
        let bad = with(
            "frame_order = { scenes = [\"wave\", \"ghost\", \"ghost\"], rules = [\"flow\"] }\n",
            LIST,
        );
        let got = problems(&bad);
        for why in [
            "`wave` is callable",
            "there's no scene `ghost`",
            "`ghost` is listed twice",
            "no game machine `flow`",
        ] {
            assert!(got.iter().any(|(_, w)| w.contains(why)), "{why}: {got:?}");
        }
    }
}
