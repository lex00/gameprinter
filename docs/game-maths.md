# Maths for a game's code

What a game's hook code ([modules](modules.md)) calls to slide, curve, spring and bounce a body. They are plain functions of `gp-sim`, which a hook crate depends on, so a hook imports them and `ExtCx` has none of its own. They use fixed-point numbers and tables of whole numbers, with no floating point, so the same inputs give the same frames on every machine, natively and in a game's module.

| Module | What it holds |
|---|---|
| `gp_sim::Fx` | The number: 16 bits of fraction. Adds, products, a divide, a square root |
| `gp_sim::trig` | Sine, cosine, arctangent, length |
| `gp_sim::motion` | A slide, a spring, a bounce |

They came with simulation API 1.2 (`gp_sim::SIM_API`).

## Numbers

| Call | What it gives | A worked line |
|---|---|---|
| `a.div(b)` | The quotient, rounded down as `mul` is. Dividing by 0 gives 0, as a scene's `div` does. One too large wraps | `Fx::from_int(3).div(Fx::from_int(4))` is 0.75 |
| `a.sqrt()` | The square root, rounded down. A number below 0 gives 0 | `Fx::from_int(9).sqrt()` is 3 |
| `a.mul_toward_zero(b)` | The product, rounded toward 0. Use it for a share of a speed: with `mul`, a speed to the left never shrinks to 0 | `Fx::from_int(-2).mul_toward_zero(half)` is -1 |

## Angles

An angle is an `Fx` in turns: 1 is a whole turn, 0.25 a quarter. 0 points right, and angles grow toward +y, which is down, so clockwise on the screen. A sine takes any angle, below 0 or past 1.

| Call | What it gives | A worked line |
|---|---|---|
| `sin(angle)`, `cos(angle)` | From -1 to 1, within 2/65536 of the true value at every angle an `Fx` holds | `sin(Fx(0x4000))`, a quarter turn, is 1 |
| `atan2(y, x)` | The angle toward `x`, `y`, from -0.5 to 0.5, within 2/65536 of a turn. 0, 0 gives 0 | `atan2(Fx::from_int(5), Fx::ZERO)` is 0.25: straight down |
| `length(x, y)` | How long `x`, `y` is, rounded down. One too long for an `Fx` gives the largest | `length(Fx::from_int(3), Fx::from_int(4))` is 5 |

The presentation's own sways (`isin` in gp-present) read the same sine table.

## Motion

Each works on one axis, a place and its speed in pixels a frame, and changes both. Call one once a frame. The speed changes first and the body then moves by it, as the `oscillate` component does.

| Call | What it does | A worked line |
|---|---|---|
| `slowed(speed, friction)` | The speed, `friction` nearer 0, and never past it. A friction of 0 or less changes nothing | 2 with a friction of 0.5 is 1.5 |
| `slide(&mut pos, &mut speed, friction)` | Slows the speed and moves by it | At 10 with speed 2 and friction 0.5: speed 1.5, place 11.5 |
| `spring(&mut pos, &mut speed, rest, stiffness, damping)` | The speed gains `stiffness` times the distance to `rest` and loses the share `damping` of itself; then the body moves | At 0, still, `rest` 8, `stiffness` 0.25, `damping` 0.5: speed 1, place 1 |
| `bounce(&mut pos, &mut speed, line, keep)` | On or past the line and moving into it, the speed turns round and keeps the share `keep`. A body past the line is put on it. True when it bounced. Call it after the move | At 102 with speed 4, `Line::AtMost(100)`, `keep` 0.75: speed -3, place 100 |

`Line::AtMost(v)` is a wall on the right or a floor, `Line::AtLeast(v)` a wall on the left or a ceiling. The place is the body's left or top edge, so take its size off a wall on the right or a floor.

Beside the components:

- `oscillate` pulls with the same force at any distance. `spring` pulls harder further out, and with damping it settles. For the same pull and no damping their steps are the same.
- The `bounce` component sends a body up at a set speed off a tile. `motion::bounce` keeps a share of the speed it came with, off a line you give. Neither turns a body moving away.

## A hook with them

A body that slides to a stop, curves as it goes and bounces off a wall on its right. Its numbers are the model's `ext_params`; its speed is set when it is thrown.

```rust
use gp_sim::motion::{Line, bounce, slowed};
use gp_sim::trig::{atan2, cos, length, sin};

struct Slider;

impl gp_sim::Ext for Slider {
    fn step(&self, cx: &mut gp_sim::ExtCx<'_>) {
        let (friction, curl) = (cx.param("friction"), cx.param("curl"));
        let (wall, keep) = (cx.param("wall"), cx.param("keep"));
        let me = &mut *cx.me;
        let speed = slowed(length(me.vx, me.vy), friction);
        let heading = atan2(me.vy, me.vx).add(curl);
        me.vx = speed.mul_toward_zero(cos(heading));
        me.vy = speed.mul_toward_zero(sin(heading));
        me.x = me.x.add(me.vx);
        me.y = me.y.add(me.vy);
        bounce(&mut me.x, &mut me.vx, Line::AtMost(wall), keep);
    }
}
```

## The same natively and in wasm

`a_thousand_steps_of_each_helper_give_the_recorded_values` (crates/gp-sim/src/motion.rs) runs a thousand steps of each and holds every value to a recorded hash. The same test runs in both:

```sh
cargo test -p gp-sim --lib a_thousand_steps
CARGO_TARGET_WASM32_WASIP2_RUNNER="wasmtime run" \
  cargo test -p gp-sim --lib --target wasm32-wasip2 a_thousand_steps
```
