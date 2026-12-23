//! The bytes that carry [`Runtime`] calls between `gp` and a game's module.
//!
//! A call is an op number and one byte string each way, so the module's
//! exports stay fixed as calls are added. Integers are little-endian,
//! strings and lists start with a u32 count.

use crate::{Entry, Event, InputFrame, LoadHow, LoadNote, Pointer, Rect, Until, Value};

/// An input frame's flags byte: the reset button (the whole byte before
/// runtime 0.5.0), and that a pointer follows the axes.
const INPUT_RESET: u8 = 1;
const INPUT_POINTER: u8 = 2;

pub const LOAD: u32 = 1;
pub const INFO: u32 = 2;
pub const FORK: u32 = 3;
pub const DROP: u32 = 4;
pub const STEP: u32 = 5;
pub const RUN_UNTIL: u32 = 6;
pub const FRAME: u32 = 7;
pub const CANONICAL_STATE: u32 = 8;
pub const STATE_HASH: u32 = 9;
pub const LOAD_STATE: u32 = 10;
pub const QUERY: u32 = 11;
pub const SAMPLE: u32 = 12;
pub const ENTITIES_AT: u32 = 13;
pub const SET: u32 = 14;
pub const EXPLAIN: u32 = 15;
pub const SET_DRAWS: u32 = 16;
pub const REPORT_DRAWS: u32 = 17;
pub const SET_APU_EVENTS: u32 = 18;
pub const SPEC_DIGEST: u32 = 19;
pub const WORLD_HASH: u32 = 20;
pub const START_READS: u32 = 21;
pub const TAKE_READS: u32 = 22;
pub const RESTORE: u32 = 23;
pub const DESCRIBE: u32 = 24;
pub const FLAT_LEVEL: u32 = 25;
/// A draws script whole: its text, base and origin, whether it is lenient
/// (a forcing script) and whether it keeps the run's draw calls.
pub const SET_DRAW_SCRIPT: u32 = 26;
/// The draw calls a script that keeps them has seen: frame and site each.
pub const DRAW_CALLS: u32 = 27;
/// Steps every body of a world but the player once, as the enemies system
/// does (gp_interp::compare::step_hooks): the world's canonical state in,
/// whether a hook drew and the stepped state out.
pub const STEP_HOOKS: u32 = 28;
/// Several paths of the session's frame read at once (`query-values` in
/// wit/game/game.wit, game-printer:game@0.2.0): the selectors in, and for
/// each its values without their paths or its error out
/// ([`Writer::value_rows`]). A module built before 0.2.0 has no such call.
pub const QUERY_VALUES: u32 = 29;
/// Makes `step` return the sound requests the hooks made as
/// `sound-request` events (`set-sound-events` in wit/game/game.wit,
/// game-printer:game@0.3.0). A module built before 0.3.0 has no such call.
pub const SET_SOUND_EVENTS: u32 = 30;

#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn bool(&mut self, v: bool) {
        self.u8(u8::from(v));
    }
    pub fn u32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.0.extend(v.to_le_bytes());
    }
    pub fn i64(&mut self, v: i64) {
        self.0.extend(v.to_le_bytes());
    }
    pub fn count(&mut self, n: usize) {
        self.u32(u32::try_from(n).expect("a list under 4G"));
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.count(b.len());
        self.0.extend(b);
    }
    pub fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }
    pub fn strs(&mut self, list: &[String]) {
        self.count(list.len());
        for s in list {
            self.str(s);
        }
    }
    pub fn opt_u64(&mut self, v: Option<u64>) {
        self.bool(v.is_some());
        if let Some(x) = v {
            self.u64(x);
        }
    }
    pub fn value(&mut self, v: &Value) {
        match v {
            Value::Int(x) => {
                self.u8(0);
                self.i64(*x);
            }
            Value::Fixed(x) => {
                self.u8(1);
                self.i64(*x);
            }
            Value::Flag(x) => {
                self.u8(2);
                self.bool(*x);
            }
            Value::Text(x) => {
                self.u8(3);
                self.str(x);
            }
            Value::Entity(x) => {
                self.u8(4);
                self.u64(*x);
            }
            Value::Vec2(x, y) => {
                self.u8(5);
                self.i64(*x);
                self.i64(*y);
            }
        }
    }
    /// Each selector's answer to a `QUERY_VALUES`: 0 and its values, or 1
    /// and its error.
    pub fn value_rows(&mut self, rows: &[Result<Vec<Value>, String>]) {
        self.count(rows.len());
        for row in rows {
            match row {
                Ok(values) => {
                    self.u8(0);
                    self.count(values.len());
                    for v in values {
                        self.value(v);
                    }
                }
                Err(e) => {
                    self.u8(1);
                    self.str(e);
                }
            }
        }
    }
    pub fn entry(&mut self, e: &Entry) {
        self.str(&e.path);
        self.value(&e.value);
    }
    pub fn entries(&mut self, list: &[Entry]) {
        self.count(list.len());
        for e in list {
            self.entry(e);
        }
    }
    pub fn event(&mut self, e: &Event) {
        self.u64(e.frame);
        self.str(&e.kind);
        self.opt_u64(e.entity);
        self.entries(&e.data);
    }
    pub fn events(&mut self, list: &[Event]) {
        self.count(list.len());
        for e in list {
            self.event(e);
        }
    }
    pub fn input(&mut self, i: &InputFrame) {
        self.u32(i.buttons);
        let pointer = if i.pointer.is_some() {
            INPUT_POINTER
        } else {
            0
        };
        self.0.push((u8::from(i.reset) * INPUT_RESET) | pointer);
        self.count(i.axes.len());
        for a in &i.axes {
            self.0.extend(a.to_le_bytes());
        }
        if let Some(p) = i.pointer {
            self.u32(p.x as u32);
            self.u32(p.y as u32);
            self.bool(p.down);
        }
    }
    pub fn inputs(&mut self, list: &[InputFrame]) {
        self.count(list.len());
        for i in list {
            self.input(i);
        }
    }
    pub fn rect(&mut self, r: Rect) {
        self.i64(r.x);
        self.i64(r.y);
        self.u64(r.w);
        self.u64(r.h);
    }
    pub fn until(&mut self, u: &Until) {
        self.bool(u.met);
        self.events(&u.events);
    }
    pub fn notes(&mut self, list: &[LoadNote]) {
        self.count(list.len());
        for n in list {
            self.str(&n.path);
            self.u8(match n.how {
                LoadHow::Loaded => 0,
                LoadHow::Approximated => 1,
                LoadHow::Missing => 2,
            });
            self.str(&n.why);
        }
    }
}

pub struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

type R<T> = Result<T, String>;

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Self { b, at: 0 }
    }
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.b.len());
        let end = end.ok_or("a runtime call's bytes ended early")?;
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    pub fn u8(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn bool(&mut self) -> R<bool> {
        Ok(self.u8()? != 0)
    }
    pub fn u32(&mut self) -> R<u32> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }
    pub fn u64(&mut self) -> R<u64> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }
    pub fn i64(&mut self) -> R<i64> {
        Ok(i64::from_le_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }
    pub fn count(&mut self) -> R<usize> {
        Ok(self.u32()? as usize)
    }
    pub fn bytes(&mut self) -> R<&'a [u8]> {
        let n = self.count()?;
        self.take(n)
    }
    pub fn str(&mut self) -> R<String> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|e| e.to_string())
    }
    pub fn strs(&mut self) -> R<Vec<String>> {
        (0..self.count()?).map(|_| self.str()).collect()
    }
    pub fn opt_u64(&mut self) -> R<Option<u64>> {
        Ok(if self.bool()? {
            Some(self.u64()?)
        } else {
            None
        })
    }
    pub fn value(&mut self) -> R<Value> {
        Ok(match self.u8()? {
            0 => Value::Int(self.i64()?),
            1 => Value::Fixed(self.i64()?),
            2 => Value::Flag(self.bool()?),
            3 => Value::Text(self.str()?),
            4 => Value::Entity(self.u64()?),
            5 => Value::Vec2(self.i64()?, self.i64()?),
            k => return Err(format!("a value of kind {k}")),
        })
    }
    pub fn value_rows(&mut self) -> R<Vec<Result<Vec<Value>, String>>> {
        (0..self.count()?)
            .map(|_| {
                Ok(match self.u8()? {
                    0 => Ok((0..self.count()?)
                        .map(|_| self.value())
                        .collect::<R<Vec<Value>>>()?),
                    1 => Err(self.str()?),
                    k => return Err(format!("a query-values row of kind {k}")),
                })
            })
            .collect()
    }
    pub fn entry(&mut self) -> R<Entry> {
        Ok(Entry {
            path: self.str()?,
            value: self.value()?,
        })
    }
    pub fn entries(&mut self) -> R<Vec<Entry>> {
        (0..self.count()?).map(|_| self.entry()).collect()
    }
    pub fn event(&mut self) -> R<Event> {
        Ok(Event {
            frame: self.u64()?,
            kind: self.str()?,
            entity: self.opt_u64()?,
            data: self.entries()?,
        })
    }
    pub fn events(&mut self) -> R<Vec<Event>> {
        (0..self.count()?).map(|_| self.event()).collect()
    }
    pub fn input(&mut self) -> R<InputFrame> {
        let buttons = self.u32()?;
        let flags = self.u8()?;
        if flags & !(INPUT_RESET | INPUT_POINTER) != 0 {
            return Err(format!("an input frame with flags {flags}"));
        }
        let n = self.count()?;
        let axes = self
            .take(n * 2)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c))
            .collect();
        let pointer = if flags & INPUT_POINTER != 0 {
            Some(Pointer {
                x: self.u32()? as i32,
                y: self.u32()? as i32,
                down: self.bool()?,
            })
        } else {
            None
        };
        Ok(InputFrame {
            buttons,
            axes,
            reset: flags & INPUT_RESET != 0,
            pointer,
        })
    }
    pub fn inputs(&mut self) -> R<Vec<InputFrame>> {
        (0..self.count()?).map(|_| self.input()).collect()
    }
    pub fn rect(&mut self) -> R<Rect> {
        Ok(Rect {
            x: self.i64()?,
            y: self.i64()?,
            w: self.u64()?,
            h: self.u64()?,
        })
    }
    pub fn until(&mut self) -> R<Until> {
        Ok(Until {
            met: self.bool()?,
            events: self.events()?,
        })
    }
    pub fn notes(&mut self) -> R<Vec<LoadNote>> {
        (0..self.count()?)
            .map(|_| {
                Ok(LoadNote {
                    path: self.str()?,
                    how: match self.u8()? {
                        0 => LoadHow::Loaded,
                        1 => LoadHow::Approximated,
                        2 => LoadHow::Missing,
                        k => return Err(format!("a load note of kind {k}")),
                    },
                    why: self.str()?,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back() {
        let event = Event {
            frame: 9,
            kind: "k".into(),
            entity: Some(3),
            data: vec![
                Entry {
                    path: "a".into(),
                    value: Value::Fixed(-5),
                },
                Entry {
                    path: "b".into(),
                    value: Value::Vec2(1, -2),
                },
                Entry {
                    path: "c".into(),
                    value: Value::Text("t".into()),
                },
                Entry {
                    path: "d".into(),
                    value: Value::Flag(true),
                },
                Entry {
                    path: "e".into(),
                    value: Value::Entity(7),
                },
                Entry {
                    path: "f".into(),
                    value: Value::Int(i64::MIN),
                },
            ],
        };
        let input = InputFrame {
            buttons: 0x0281,
            axes: vec![-1, 2],
            reset: true,
            pointer: Some(Pointer {
                x: -3,
                y: 70_000,
                down: true,
            }),
        };
        let note = LoadNote {
            path: "p".into(),
            how: LoadHow::Approximated,
            why: "w".into(),
        };
        let mut w = Writer::default();
        w.events(std::slice::from_ref(&event));
        w.inputs(std::slice::from_ref(&input));
        w.notes(std::slice::from_ref(&note));
        w.until(&Until {
            met: true,
            events: vec![],
        });
        let rows = vec![
            Ok(vec![Value::Fixed(-5), Value::Text("t".into())]),
            Err("e".into()),
            Ok(vec![]),
        ];
        w.value_rows(&rows);
        let mut r = Reader::new(&w.0);
        assert_eq!(r.events().unwrap(), vec![event]);
        assert_eq!(r.inputs().unwrap(), vec![input]);
        assert_eq!(r.notes().unwrap(), vec![note]);
        assert!(r.until().unwrap().met);
        assert_eq!(r.value_rows().unwrap(), rows);
    }

    /// A frame of buttons is written as before the pointer, so a module
    /// built from an older kit reads it, and its frames read here.
    #[test]
    fn a_frame_of_buttons_keeps_its_bytes() {
        let mut w = Writer::default();
        w.input(&InputFrame {
            buttons: 0x81,
            reset: true,
            ..InputFrame::default()
        });
        assert_eq!(w.0, [0x81, 0, 0, 0, 1, 0, 0, 0, 0]);
    }

    #[test]
    fn a_short_call_is_an_error() {
        let mut w = Writer::default();
        w.str("hello");
        assert!(Reader::new(&w.0[..3]).str().is_err());
    }
}
