//! The model's frame order, timer lists and sound requests (features
//! `frame.order`, `timer.list` and `sound.requests`, gp_model::work) as
//! the simulation runs them: names become indexes and every value read
//! from the ROM is read here from the lift.

use gp_model::Model;
use gp_model::work as mw;
use gp_sim::scenes::Does;
use gp_sim::spec::{Do, EventKind, Machine};
use gp_sim::work::{Amount, SoundBoard, TimerList, Work};

use super::scene::{Code, Cx, Names};

/// The rule states `MACHINE.STATE` as (machine, state) indexes.
fn states(at: &str, machines: &[Machine], names: &[String]) -> Result<Vec<(usize, usize)>, String> {
    names
        .iter()
        .map(|w| {
            let (m, s) = w
                .split_once('.')
                .ok_or(format!("{at}: `{w}` isn't MACHINE.STATE"))?;
            let mi = machines
                .iter()
                .position(|x| x.name == m)
                .ok_or(format!("{at}: no rule machine `{m}`"))?;
            let si = machines[mi]
                .states
                .iter()
                .position(|x| x.name == s)
                .ok_or(format!("{at}: `{m}` has no state `{s}`"))?;
            Ok((mi, si))
        })
        .collect()
}

/// The index of timer list `name`.
fn list(model: &Model, at: &str, name: &str) -> Result<usize, String> {
    model
        .timers
        .keys()
        .position(|k| k == name)
        .ok_or(format!("{at}: no timer list `{name}`"))
}

/// The index of a scene a timer may call: one run at once.
fn runnable(model: &Model, at: &str, name: &str) -> Result<usize, String> {
    if let Some(why) = gp_model::scene::not_runnable(model, name) {
        return Err(format!("{at}: {why}"));
    }
    Ok(model
        .scenes
        .keys()
        .position(|k| k == name)
        .expect("a scene of the model"))
}

/// The work a model adds to its spec.
pub(super) fn compile(n: &Names<'_>) -> Result<Work, String> {
    let model = n.model;
    let mut work = Work::default();
    if let Some(o) = &model.model.frame_order {
        let at = "model.frame_order";
        let mut scenes = Vec::new();
        for name in &o.scenes {
            let i = model
                .scenes
                .keys()
                .position(|k| k == name)
                .ok_or(format!("{at}.scenes: there's no scene `{name}`"))?;
            if scenes.contains(&i) {
                return Err(format!("{at}.scenes: `{name}` is listed twice"));
            }
            scenes.push(i);
        }
        scenes.extend(
            (0..model.scenes.len())
                .filter(|i| !scenes.contains(i))
                .collect::<Vec<_>>(),
        );
        work.scene_order = scenes;
        let mut rules = Vec::new();
        for name in &o.rules {
            let i = n
                .machines
                .iter()
                .position(|m| m.name == *name)
                .ok_or(format!("{at}.rules: there's no game machine `{name}`"))?;
            if rules.contains(&i) {
                return Err(format!("{at}.rules: `{name}` is listed twice"));
            }
            rules.push(i);
        }
        rules.extend(
            (0..n.machines.len())
                .filter(|i| !rules.contains(i))
                .collect::<Vec<_>>(),
        );
        work.rule_order = rules;
    }
    for (name, t) in &model.timers {
        let at = format!("timers.{name}");
        if t.entries == 0 {
            return Err(format!("{at}.entries: a timer list has at least one entry"));
        }
        work.timers.push(TimerList {
            name: name.clone(),
            entries: t.entries as usize,
            counts_in: states(&format!("{at}.counts_in"), n.machines, &t.counts_in)?,
        });
    }
    if let Some(s) = &model.sound_requests {
        let at = "sound_requests";
        let map = n.assets.map()?;
        let code = Code::read(model, n.assets, &map, at, &s.code)?;
        let cx = Cx {
            n,
            map: &map,
            code: &code,
            actors: &[],
        };
        let event = |at: &str, name: &str| {
            n.events
                .iter()
                .position(|e| e == name)
                .map(EventKind)
                .ok_or(format!("{at}: the interpreter has no event `{name}`"))
        };
        let turn = match &s.turn {
            None => None,
            Some(t) => {
                if s.latches.contains(&t.latch) {
                    return Err(format!(
                        "{at}.turn.latch: latch {} takes the requests",
                        t.latch
                    ));
                }
                let counter = t
                    .counter
                    .as_ref()
                    .map(|c| {
                        model
                            .counters
                            .keys()
                            .position(|k| k == c)
                            .ok_or(format!("{at}.turn.counter: no counter `{c}`"))
                    })
                    .transpose()?;
                Some((t.latch, t.bit, counter))
            }
        };
        work.sound = Some(SoundBoard {
            latches: s.latches.clone(),
            turn,
            queue: s.queue as usize,
            drop_while: states(&format!("{at}.drop_while"), n.machines, &s.drop_while)?,
            keep: s
                .keep
                .iter()
                .enumerate()
                .map(|(i, v)| cx.value(&format!("{at}.keep[{i}]"), v))
                .collect::<Result<_, _>>()?,
            on: s
                .on
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let oat = format!("{at}.on[{i}]");
                    Ok((
                        event(&format!("{oat}.event"), &o.event)?,
                        o.ask
                            .iter()
                            .enumerate()
                            .map(|(j, v)| cx.value(&format!("{oat}.ask[{j}]"), v))
                            .collect::<Result<Vec<_>, String>>()?,
                    ))
                })
                .collect::<Result<_, String>>()?,
        });
    }
    Ok(work)
}

/// A scene step's `timer` or `sound` as the player runs it; `None` for a
/// step of another kind.
pub(super) fn step(
    cx: &Cx<'_>,
    at: &str,
    st: &gp_model::scene::Step,
) -> Result<Option<Does>, String> {
    let model = cx.n.model;
    if let Some(t) = &st.timer {
        let tat = format!("{at}.timer");
        let l = list(model, &format!("{tat}.list"), &t.list)?;
        return Ok(Some(match (&t.scene, &t.delay, t.clear) {
            (None, None, true) => Does::TimerClear(l),
            (Some(sc), Some(d), false) => Does::Timer(
                l,
                runnable(model, &format!("{tat}.scene"), sc)?,
                cx.value(&format!("{tat}.delay"), d)?,
            ),
            _ => {
                return Err(format!(
                    "{tat}: a timer step has `scene` and `delay`, or `clear` alone"
                ));
            }
        }));
    }
    if let Some(s) = &st.sound {
        let sat = format!("{at}.sound");
        if model.sound_requests.is_none() {
            return Err(format!(
                "{sat}: a sound step needs the model's `sound_requests`"
            ));
        }
        return Ok(Some(match (&s.ask, &s.write) {
            (Some(v), None) if s.latches.is_empty() => {
                Does::Ask(cx.value(&format!("{sat}.ask"), v)?)
            }
            (None, Some(v)) if !s.latches.is_empty() => {
                Does::Write(cx.value(&format!("{sat}.write"), v)?, s.latches.clone())
            }
            _ => {
                return Err(format!(
                    "{sat}: a sound step has `ask`, or `write` with `latches`"
                ));
            }
        }));
    }
    Ok(None)
}

/// A rule action of these features as the simulation takes it; `None`
/// for an action of another kind.
pub(super) fn action(
    model: &Model,
    at: &str,
    a: &str,
    counter_of: &dyn Fn(&str, &str) -> Result<usize, String>,
) -> Option<Result<Do, String>> {
    let amount = |v: &str, plus: i64| -> Result<Amount, String> {
        match mw::number(v) {
            Some(n) if plus == 0 => Ok(Amount::Number(n)),
            _ => Ok(Amount::Counter(counter_of(at, v)?, plus)),
        }
    };
    if let Some(l) = a.strip_prefix(mw::TIMER_CLEAR) {
        return Some(list(model, at, l).map(Do::TimerClear));
    }
    if a.starts_with(mw::TIMER) {
        return Some((|| {
            let (l, s, d) = mw::timer_action(a)
                .ok_or(format!("{at}: `{a}` isn't `timer:<list>:<scene>:<delay>`"))?;
            Ok(Do::Timer(
                list(model, at, l)?,
                runnable(model, at, s)?,
                amount(d, 0)?,
            ))
        })());
    }
    if a.starts_with(mw::SOUND) {
        return Some((|| {
            if model.sound_requests.is_none() {
                return Err(format!(
                    "{at}: `{a}`: a sound request needs the model's `sound_requests`"
                ));
            }
            let (v, plus) = mw::sound_action(a).ok_or(format!(
                "{at}: `{a}` isn't `sound:<n>`, `sound:<counter>` or `sound:<counter>:<n>`"
            ))?;
            Ok(Do::Sound(match plus {
                None => amount(v, 0)?,
                Some(p) => Amount::Counter(counter_of(at, v)?, p),
            }))
        })());
    }
    None
}

#[cfg(test)]
mod tests {
    use gp_sim::{Exts, Spec, World, step};

    use super::super::scene::tests::{MODEL, lifted};

    const SYSTEMS: &str = "systems = [\"rules\", \"entity_states\", \"counters\", \"spawn\", \"platformer.player\", \"platformer.enemies\", \"platformer.contact\", \"scenes\", \"exits\", \"camera\"]";

    /// The made-up game of the scene tests with `systems` in place of its
    /// order, `events` its own events and `rest` its rules, counters,
    /// scenes and the rest; checked as `gp model check` checks it.
    fn made(systems: &str, events: &str, rest: &str) -> Spec {
        let i = MODEL.find("[rules.game]").unwrap();
        let head = MODEL[..i]
            .replace(SYSTEMS, &format!("systems = [{systems}]"))
            .replace("events = [\"demo.over\"]", &format!("events = [{events}]"));
        let m = gp_model::Model::parse(&format!(
            "{head}\n[[levels.one.spawn]]\nentity = \"cat\"\nx = 16\ny = 16\n\n{rest}"
        ))
        .unwrap();
        let bad: Vec<String> = gp_model::validate::validate(&m)
            .into_iter()
            .filter(|p| !p.message.contains("evidence"))
            .map(|p| format!("{}: {}", p.path, p.message))
            .collect();
        assert!(bad.is_empty(), "{bad:?}");
        crate::compile::compile(&m, &lifted()).unwrap()
    }

    fn counter(spec: &Spec, w: &World, name: &str) -> i64 {
        w.counters[spec.counters.iter().position(|c| c.name == name).unwrap()]
    }

    fn scene(spec: &Spec, name: &str) -> u32 {
        spec.scenes.iter().position(|s| s.name == name).unwrap() as u32
    }

    /// The frame each counter named first reads 1, over `frames` frames.
    fn first_set(spec: &Spec, w: &mut World, names: &[&str], frames: u64) -> Vec<Option<u64>> {
        let mut seen = vec![None; names.len()];
        for _ in 0..frames {
            step(spec, w, 0);
            for (k, n) in names.iter().enumerate() {
                if seen[k].is_none() && counter(spec, w, n) == 1 {
                    seen[k] = Some(w.frame);
                }
            }
        }
        seen
    }

    const WAVE_SYSTEMS: &str = "\"rules\", \"timers\", \"entity_states\", \"counters\", \"spawn\", \"platformer.player\", \"platformer.enemies\", \"platformer.contact\", \"scenes\", \"exits\", \"camera\"";

    /// A stage start puts waves 1 to 3 off by 40, 90 and 150 frames and a
    /// fourth by 500 in a 4-entry list; after 20 frames of play the game
    /// pauses for 10 (`paused`), then plays on; 25 frames on it puts a
    /// fifth off by 7. `counts_in` are the states the list counts in;
    /// `more` the held state's actions.
    fn waves(counts_in: &str, held: &str) -> Spec {
        let waves: String = (1..=5)
            .map(|k| {
                format!(
                    "[scenes.wave{k}]\nroutine = \"$C500\"\n\n[[scenes.wave{k}.steps]]\npc = \"$C500\"\nset = {{ counter = \"w{k}\", from = {{ value = 1 }} }}\n\n"
                )
            })
            .collect();
        let counters: String = (1..=5).map(|k| format!("[counters.w{k}]\n")).collect();
        made(
            WAVE_SYSTEMS,
            "",
            &format!(
                "{counters}
[timers.waves]
entries = 4
counts_in = [{counts_in}]

[rules.game]
initial = \"start\"

[[rules.game.states.start.transition]]
after = 1
to = \"play\"
do = [\"timer:waves:wave1:40\", \"timer:waves:wave2:90\", \"timer:waves:wave3:150\", \"timer:waves:wave4:500\"]

[[rules.game.states.play.transition]]
after = 20
to = \"paused\"

[[rules.game.states.paused.transition]]
after = 10
to = \"held\"
do = [\"timer:waves:wave5:1\"]

[[rules.game.states.held.transition]]
after = 25
to = \"late\"
do = [{held}]

[rules.game.states.late]

{waves}"
            ),
        )
    }

    #[test]
    fn a_timer_list_calls_each_scene_when_its_count_ends() {
        let all = "\"game.play\", \"game.paused\", \"game.held\", \"game.late\"";
        let names = ["w1", "w2", "w3", "w4", "w5"];
        // Counting through the pause: each wave on its own delay from the
        // stage start's frame, the first frame.
        let spec = waves(all, "\"timer:waves:wave5:7\"");
        let mut w = World::power_on(&spec);
        let seen = first_set(&spec, &mut w, &names, 200);
        assert_eq!(seen[..3], [Some(40), Some(90), Some(150)]);
        // The pause state holds the list: 10 frames later each.
        let held = "\"game.play\", \"game.held\", \"game.late\"";
        let spec = waves(held, "\"timer:waves:wave5:7\"");
        let mut w = World::power_on(&spec);
        let mut seen = first_set(&spec, &mut w, &names, 56);
        // The list was full when the pause ended (frame 31), so that
        // wave 5 was never put off; on frame 56 the fifth takes the
        // entry wave 1 left on frame 50, and the fourth keeps its own.
        assert_eq!(seen, [Some(50), None, None, None, None]);
        let e = &w.work.timers[0];
        assert_eq!(e[0], [6, scene(&spec, "wave5") + 1]);
        assert_eq!(e[3][1], scene(&spec, "wave4") + 1);
        let more = first_set(&spec, &mut w, &names, 144);
        for (s, m) in seen.iter_mut().zip(more) {
            *s = s.or(m);
        }
        assert_eq!(seen, [Some(50), Some(100), Some(160), None, Some(62)]);
        // Emptied: nothing more is called.
        let spec = waves(held, "\"timer-clear:waves\"");
        let mut w = World::power_on(&spec);
        let seen = first_set(&spec, &mut w, &names, 200);
        assert_eq!(seen, [Some(50), None, None, None, None]);
        assert!(w.work.timers[0].iter().all(|e| *e == [0, 0]));
        // A state that keeps the canonical state round trip.
        assert_eq!(World::from_canonical(&spec, &w.canonical()).unwrap(), w);
    }

    #[test]
    fn a_timer_list_misused_is_refused() {
        let i = MODEL.find("[rules.game]").unwrap();
        let head = MODEL[..i].replace("\"scenes\", ", "");
        let parse = |rest: &str| {
            gp_model::Model::parse(&format!(
                "{head}\n[timers.waves]\nentries = 2\n\n[rules.game]\ninitial = \"play\"\n\n[rules.game.states.play]\n{rest}"
            ))
            .unwrap()
        };
        // Its system unlisted.
        let e = crate::compile::compile(&parse(""), &lifted()).unwrap_err();
        assert!(e.contains("`timers` is missing"), "{e}");
        // A list that isn't there, from a rule.
        let m = parse(
            "\n[[rules.game.states.play.transition]]\nafter = 1\nto = \"play\"\ndo = [\"timer-clear:ghosts\"]\n",
        );
        let text = m
            .to_toml()
            .replace("\"camera\"]", "\"camera\", \"timers\"]");
        let m = gp_model::Model::parse(&text).unwrap();
        let e = crate::compile::compile(&m, &lifted()).unwrap_err();
        assert!(e.contains("no timer list `ghosts`"), "{e}");
    }

    const BOARD_SYSTEMS: &str = "\"scenes\", \"rules\", \"entity_states\", \"counters\", \"spawn\", \"platformer.player\", \"platformer.enemies\", \"platformer.contact\", \"exits\", \"camera\"";

    #[test]
    fn sound_requests_reach_the_latches_the_frame_after() {
        let spec = made(
            BOARD_SYSTEMS,
            "\"coin.in\"",
            r#"[counters.c]

[sound_requests]
latches = [1, 2, 3]
turn = { latch = 0, bit = 128 }
queue = 8
drop_while = ["game.menu2"]
keep = [{ value = 2 }]

[[sound_requests.on]]
event = "coin.in"
ask = [{ value = 9 }]

[rules.game]
initial = "play"

[[rules.game.states.play.transition]]
after = 4
to = "menu"
do = ["sound:0x05", "sound:6"]

[[rules.game.states.menu.transition]]
after = 2
to = "menu2"
do = ["sound:7", "sound:2"]

[[rules.game.states.menu2.transition]]
after = 1
to = "menu3"
do = ["emit:coin.in"]

[rules.game.states.menu3]

[scenes.jingle]
routine = "$C600"
while_counters = [{ counter = "c", equals = { value = 0 } }]

[[scenes.jingle.steps]]
pc = "$C600"
wait = { frames = { value = 2 } }

[[scenes.jingle.steps]]
pc = "$C604"
sound = { write = { value = 0xA5 }, latches = [3, 2, 1, 0] }

[[scenes.jingle.steps]]
pc = "$C608"
sound = { ask = { value = 0x21 } }

[[scenes.jingle.steps]]
pc = "$C60C"
wait = { frames = { value = 1000 } }
"#,
        );
        let mut w = World::power_on(&spec);
        let mut got = Vec::new();
        for _ in 0..9 {
            step(&spec, &mut w, 0);
            got.push(gp_sim::ext::hook_sound_requests(&spec, &w, &Exts::new()));
        }
        let a5 = vec![(3, 0xA5), (2, 0xA5), (1, 0xA5), (0, 0xA5)];
        // The scene's wait ends on the third frame, so its steps run on
        // the fourth, the rule's transition's frame.
        assert_eq!(
            got,
            vec![
                vec![],
                vec![],
                vec![],
                // The scene's straight write, on its own frame.
                a5,
                // The step's 0x21, then the rule's 0x05 and 0x06, with the
                // turn bit.
                vec![(1, 0x21), (2, 0x05), (3, 0x06), (0, 0x80)],
                // None the frame after that.
                vec![],
                // In menu2 0x07 was dropped and 0x02 kept.
                vec![(1, 0x02), (2, 0), (3, 0), (0, 0)],
                // The event's 9.
                vec![(1, 0x09), (2, 0), (3, 0), (0, 0x80)],
                vec![],
            ]
        );
        assert_eq!(World::from_canonical(&spec, &w.canonical()).unwrap(), w);
    }

    #[test]
    fn sound_requests_misused_are_refused() {
        let i = MODEL.find("[rules.game]").unwrap();
        let m = gp_model::Model::parse(&format!(
            "{}\n[rules.game]\ninitial = \"play\"\n\n[[rules.game.states.play.transition]]\nafter = 1\nto = \"play\"\ndo = [\"sound:5\"]\n",
            MODEL[..i].replace("\"scenes\", ", "")
        ))
        .unwrap();
        let e = crate::compile::compile(&m, &lifted()).unwrap_err();
        assert!(e.contains("needs the model's `sound_requests`"), "{e}");
    }

    /// Scenes `a` and `b` on counters: on the fourth frame `a` sets `door`
    /// and makes a pigeon; `b` makes a cat and sets `k` on the frame its
    /// wait sees `door` open. `order` is the model's `frame_order`.
    fn doors(order: &str) -> Spec {
        let systems = "\"rules\", \"entity_states\", \"counters\", \"spawn\", \"platformer.player\", \"platformer.enemies\", \"platformer.contact\", \"scenes\", \"exits\", \"camera\"";
        let mut spec = made(
            // The order goes in the header after the systems; the `#` keeps
            // the list's closing bracket out.
            &format!("{systems}]\n{order}#"),
            "",
            r#"[counters.c]
[counters.door]
[counters.k]

[rules.game]
initial = "play"

[rules.game.states.play]

[scenes.a]
routine = "$C700"
while_counters = [{ counter = "c", equals = { value = 0 } }]

[scenes.a.actors.bird]
entity = "pigeon"
lazy = true

[[scenes.a.steps]]
pc = "$C700"
wait = { frames = { value = 2 } }

[[scenes.a.steps]]
pc = "$C704"
set = { counter = "door", from = { value = 1 } }

[[scenes.a.steps]]
pc = "$C708"
make = "bird"

[[scenes.a.steps]]
pc = "$C70C"
wait = { frames = { value = 1000 } }

[scenes.b]
routine = "$C800"
while_counters = [{ counter = "c", equals = { value = 0 } }]

[scenes.b.actors.walker]
entity = "cat"
lazy = true

[[scenes.b.steps]]
pc = "$C800"
wait = { frames = { value = 2 } }

[[scenes.b.steps]]
pc = "$C804"
make = "walker"

[[scenes.b.steps]]
pc = "$C808"
wait = { until = { counter = "door", equals = { value = 1 } }, same_frame = true }

[[scenes.b.steps]]
pc = "$C80C"
set = { counter = "k", from = { value = 1 } }

[[scenes.b.steps]]
pc = "$C810"
wait = { frames = { value = 1000 } }
"#,
        );
        // Each scene actor's kind (after the model's two entities') draws
        // one extra sprite from a pool of two blocks of sprite entries, 10
        // and 12.
        let extra = gp_sim::board::Extra {
            picture: gp_sim::board::Source::Const(1),
            flags: None,
            offset: [
                gp_sim::board::Offset::Fixed(0),
                gp_sim::board::Offset::Fixed(0),
            ],
            when: gp_sim::board::Cond::default(),
            hidden_states: Vec::new(),
            y: None,
            offset_facing_left: None,
            nudge: Vec::new(),
            repeat: None,
            anchor: None,
            pool: Some(0),
        };
        spec.board.pools = vec![gp_sim::board::Pool {
            first: 10,
            size: 2,
            blocks: 2,
        }];
        spec.board.kinds = vec![gp_sim::board::KindBoard::default(); spec.kinds.len()];
        for k in spec.board.kinds.iter_mut().skip(2) {
            k.extras = vec![extra.clone()];
        }
        spec
    }

    #[test]
    fn the_frame_order_says_which_scene_reads_the_others_write() {
        let mut out = Vec::new();
        for order in ["", "frame_order = { scenes = [\"b\", \"a\"] }\n"] {
            let spec = doors(order);
            let mut w = World::power_on(&spec);
            let opened = first_set(&spec, &mut w, &["k"], 6)[0];
            // The sprite entries of the bodies the scenes made, in body
            // order: their IDs.
            let entries: Vec<String> = (0..w.bodies.len())
                .filter_map(|i| {
                    let name = &spec.kinds[w.bodies[i].kind].name;
                    spec.board
                        .block_of(&w, i, 0)
                        .map(|e| format!("{i} {name} {e}"))
                })
                .collect();
            out.push((opened, entries));
        }
        // A before B (name order): B opens on the frame A sets `door`, and
        // A's pigeon takes the first ID and entries. B before A: it opens
        // on the next, and B's cat is made first.
        assert_eq!(
            out,
            vec![
                (
                    Some(4),
                    vec!["1 pigeon 10".to_owned(), "2 cat 12".to_owned()]
                ),
                (
                    Some(5),
                    vec!["1 cat 10".to_owned(), "2 pigeon 12".to_owned()]
                ),
            ]
        );
    }
}

/// Feature `load.scenes`: a state mapping's `[[load]]` scenes, run once a
/// start's state is loaded.
#[cfg(test)]
mod load_tests {
    use gp_runtime::Runtime;
    use gp_sim::{Spec, World};

    use super::super::scene::tests::{MODEL, lifted};

    /// The made-up game with a counter `pour` and a callable scene
    /// `pour_layers` that makes one layer (a pigeon) for each pour, each
    /// at 16 times its number across, through the callable `layer`.
    fn pouring() -> (gp_model::Model, Spec) {
        let i = MODEL.find("[rules.game]").unwrap();
        let text = format!(
            r#"{}
[[levels.one.spawn]]
entity = "cat"
x = 16
y = 16

[counters.pour]
[counters.i]

[rules.game]
initial = "play"

[rules.game.states.play]

[scenes.pour_layers]
routine = "$C900"

[[scenes.pour_layers.steps]]
pc = "$C900"
set = {{ counter = "i", from = {{ value = 0 }} }}

[[scenes.pour_layers.steps]]
pc = "$C904"
label = "top"
goto = {{ to = "done", when = {{ counter = "i", at_least = {{ counter = "pour" }} }} }}

[[scenes.pour_layers.steps]]
pc = "$C908"
set = {{ counter = "i", add = {{ value = 1 }} }}

[[scenes.pour_layers.steps]]
pc = "$C90C"
call = {{ scene = "layer" }}

[[scenes.pour_layers.steps]]
pc = "$C910"
goto = {{ to = "top" }}

[[scenes.pour_layers.steps]]
pc = "$C914"
label = "done"
set = {{ counter = "i", from = {{ value = 0 }} }}

[scenes.layer]
routine = "$CA00"

[scenes.layer.actors.piece]
entity = "pigeon"
bind = {{ where = {{ field = "word0", equals = {{ counter = "i" }} }}, make = true }}

[[scenes.layer.steps]]
pc = "$CA00"
set = {{ actor = "piece", field = "x", from = {{ counter = "i", times = {{ value = 16 }} }} }}

[[scenes.layer.steps]]
pc = "$CA04"
set = {{ actor = "piece", field = "y", from = {{ value = 50 }} }}

[scenes.idle]
routine = "$CB00"
while = "game.play"

[scenes.idle.actors.piece]
entity = "pigeon"
bind = {{}}

[[scenes.idle.steps]]
pc = "$CB00"
wait = {{ frames = {{ value = 5 }} }}
"#,
            &MODEL[..i]
        );
        let m = gp_model::Model::parse(&text).unwrap();
        let bad: Vec<String> = gp_model::validate::validate(&m)
            .into_iter()
            .filter(|p| !p.message.contains("evidence"))
            .map(|p| format!("{}: {}", p.path, p.message))
            .collect();
        assert!(bad.is_empty(), "{bad:?}");
        let spec = crate::compile::compile(&m, &lifted()).unwrap();
        (m, spec)
    }

    fn mapping(load: &str) -> crate::mapping::Mapping {
        crate::mapping::Mapping::parse(&format!(
            "schema = 1\nmodel = \"rooftop\"\nsource = \"rooftop\"\nalign = \"polled\"\n\n[[field]]\npath = \"counters.pour\"\nram = [0x40]\n{load}"
        ))
        .unwrap()
    }

    /// The live pigeons' number and place, in body order.
    fn layers(spec: &Spec, w: &World) -> Vec<(i64, i64, i64)> {
        w.bodies
            .iter()
            .filter(|b| b.alive && !b.waiting && spec.kinds[b.kind].name == "pigeon")
            .map(|b| (b.ext[0], b.x.floor(), b.y.floor()))
            .collect()
    }

    #[test]
    fn a_start_runs_the_mappings_load_scenes_before_its_first_frame() {
        let (m, spec) = pouring();
        let mut ram = vec![0u8; 0x800];
        ram[0x40] = 2;
        let original = crate::tests::Scripted {
            ram,
            frame: 0,
            defeated_from: None,
        };
        let base = World::power_on(&spec);
        // Without `[[load]]` the start has the pour and no layer.
        let t = crate::translate::from_original(&original, &spec, &base, &mapping("")).unwrap();
        assert_eq!(layers(&spec, &t.world), []);
        let with = mapping("\n[[load]]\nscene = \"pour_layers\"\n");
        let t = crate::translate::from_original(&original, &spec, &base, &with).unwrap();
        assert_eq!(layers(&spec, &t.world), [(1, 16, 50), (2, 32, 50)]);
        assert!(
            t.notes
                .iter()
                .any(|n| n.path == "scenes.pour_layers" && n.why.contains("[[load]]")),
            "{:?}",
            t.notes
        );
        // The loaded state is the first frame's: a runtime that loads it
        // draws both layers before any step.
        let mut rt = crate::Interp::load(&m, &lifted()).unwrap();
        rt.load_state(&t.state()).unwrap();
        assert_eq!(layers(rt.spec(), rt.world()), [(1, 16, 50), (2, 32, 50)]);
        assert_eq!(rt.world().frame, t.world.frame);
        // A resync runs them too.
        let t = crate::translate::for_resync(&original, &spec, &base, &with).unwrap();
        assert_eq!(layers(&spec, &t.world).len(), 2);
    }

    #[test]
    fn a_load_scene_misused_is_refused() {
        let (_, spec) = pouring();
        let original = crate::tests::Scripted {
            ram: vec![0u8; 0x800],
            frame: 0,
            defeated_from: None,
        };
        let base = World::power_on(&spec);
        for (load, why) in [
            ("scene = \"ghost\"", "no scene `ghost`"),
            ("scene = \"idle\"", "plays in a rule state"),
        ] {
            let e = crate::translate::from_original(
                &original,
                &spec,
                &base,
                &mapping(&format!("\n[[load]]\n{load}\n")),
            )
            .unwrap_err();
            assert!(e.contains(why), "{load}: {e}");
        }
        let e = crate::mapping::Mapping::parse(
            "schema = 1\nmodel = \"rooftop\"\nsource = \"rooftop\"\nalign = \"polled\"\n\n[[field]]\npath = \"counters.pour\"\nram = [0x40]\n\n[[load]]\nscene = \"\"\n",
        )
        .unwrap_err();
        assert!(e.contains("load[0]: name the `scene`"), "{e}");
        // A mapping that lists the feature is read; one that uses it
        // without listing it is refused by name.
        let listed = "schema = 1\nfeatures = [\"load.scenes\"]\nmodel = \"rooftop\"\nsource = \"rooftop\"\nalign = \"polled\"\n\n[[field]]\npath = \"counters.pour\"\nram = [0x40]\n\n[[load]]\nscene = \"pour_layers\"\n";
        crate::mapping::Mapping::parse(listed).unwrap();
        let e = crate::mapping::Mapping::parse(&listed.replace("\"load.scenes\"", "\"ticks\""))
            .unwrap_err();
        assert!(e.contains("load.scenes"), "{e}");
    }
}
