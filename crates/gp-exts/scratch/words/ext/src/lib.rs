//! Words' own code: the scratch game gp's tests hold words on the picture
//! to (GitHub issue 335). `words_note` moves its body across the stage,
//! judges its lane's button as the body passes a mark (each crossing is the
//! next of four lanes: the `lanes-4` device, issue 456), counts the score, and puts
//! the words of a hit where it was: it moves the body `shout` there and
//! writes in its words the points and which line of the model's
//! `present.text` shows. What the words look like is the theme's.

use gp_sim::{Ext, ExtCx, Exts, Fx};

struct Note;

/// The four lanes' actions, left to right.
const LANES: [&str; 4] = ["one", "two", "three", "four"];

impl Ext for Note {
    fn step(&self, cx: &mut ExtCx<'_>) {
        let (speed, right, mark) = (cx.param("speed"), cx.param("right"), cx.param("mark"));
        let (perfect, good) = (cx.param("perfect"), cx.param("good"));
        let stays = cx.param("stays").floor();
        let shout = cx.kind("shout");
        let shout = shout.and_then(|k| cx.world.of_kind(k).next().map(|(i, b)| (i, *b)));
        let Some((id, mut shout)) = shout else {
            return;
        };
        // The shout's third word counts its frames down.
        if shout.ext[2] > 0 {
            shout.ext[2] -= 1;
            shout.y = shout.y.sub(Fx::from_raw(Fx::from_int(1).raw() / 4));
            if shout.ext[2] == 0 {
                shout.ext = [0; 4];
            }
        }
        let me = &*cx.me;
        let (mut x, mut hit) = (me.x.sub(speed), me.ext[0]);
        let off = x.sub(mark).max(mark.sub(x));
        // The note's second word is its lane, the next one each crossing.
        let lane = me.ext[1].rem_euclid(4);
        let button = LANES[usize::try_from(lane).unwrap_or(0)];
        // One press for each crossing: its first word says it was judged.
        if hit == 0 && cx.pressed(button) && off <= good {
            let best = off <= perfect;
            let points = if best { 300 } else { 100 };
            hit = 1;
            shout.x = x;
            shout.y = me.y.sub(Fx::from_int(8));
            shout.ext = [points, if best { 2 } else { 1 }, stays, 0];
            let score = cx.counter("score").unwrap_or(0);
            cx.set_counter("score", score + points);
            let combo = cx.counter("combo").unwrap_or(0);
            cx.set_counter("combo", combo + 1);
        }
        if x < Fx::from_int(0) {
            if hit == 0 {
                cx.set_counter("combo", 0);
            }
            (x, hit) = (right, 0);
            cx.me.ext[1] = (lane + 1) % 4;
        }
        cx.me.x = x;
        cx.me.ext[0] = hit;
        cx.set_body(id, shout);
    }
}

/// Every hook, by the name the model's `ext` gives it.
pub fn exts() -> Exts {
    let mut out = Exts::new();
    out.insert("words_note".into(), Box::new(Note) as Box<dyn Ext>);
    out
}
