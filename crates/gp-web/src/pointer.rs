//! A place on the picture turned into a place in the game's own units
//! (docs/controls.md, "The pointer"; GitHub issue 330). It is worked out
//! once, on the frame the pointer is read for, in whole numbers, and the
//! game's place is what the frame holds and a recording keeps: a run
//! played back turns no picture round.

use gp_sim::input::Plane;

/// Parts of the picture's width and height a place on it is given in
/// (`gp_controls::analog::PLACE_ONE`).
pub const PLACE_ONE: u32 = 1 << 24;

/// What the picture shows, as the inverse of its view needs it. A view
/// that places what it draws (GitHub issues 310 and 311) has the place of
/// the level found first ([`spot_in`], `gp_present::art::ground`), and
/// [`placed`] gives it in the pointer's plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// The game's own screen: the picture's top left corner in the
    /// screen's pixels, and its size.
    Screen { at: [i64; 2], size: [u32; 2] },
    /// A flat view: the part of the level the picture shows, in the
    /// level's pixels.
    Flat { at: [i64; 2], size: [u32; 2] },
}

/// The game's place under a spot of the picture, `spot` in
/// [`PLACE_ONE`]ths of its width and height: the one function a pointer
/// goes through.
#[must_use]
pub fn place(seen: &Seen, spot: [u32; 2]) -> [i32; 2] {
    match seen {
        Seen::Screen { at, size } | Seen::Flat { at, size } => [0, 1].map(|k| {
            let n = u64::from(spot[k].min(PLACE_ONE - 1)) * u64::from(size[k]);
            let v = at[k].saturating_add((n / u64::from(PLACE_ONE)) as i64);
            v.clamp(i32::MIN.into(), i32::MAX.into()) as i32
        }),
    }
}

/// A spot in sixteenths of a game pixel from the window's top left, as a
/// view that places what it draws is asked for it.
#[must_use]
pub fn spot_in(size: [u32; 2], spot: [u32; 2]) -> [i64; 2] {
    [0, 1].map(|k| {
        let n = u64::from(spot[k].min(PLACE_ONE - 1)) * u64::from(size[k]) * 16;
        (n / u64::from(PLACE_ONE)) as i64
    })
}

/// The game's place for a pixel of the level a view found under the spot:
/// itself, or where the game's screen has it.
#[must_use]
pub fn placed(plane: Plane, w: &gp_present::view::Window, at: [i64; 2]) -> [i32; 2] {
    let from = match plane {
        Plane::Level => [0, 0],
        Plane::Screen => w.hud,
    };
    [0, 1].map(|k| {
        at[k]
            .saturating_sub(from[k])
            .clamp(i32::MIN.into(), i32::MAX.into()) as i32
    })
}

/// What a frame's window shows, for a pointer measured in `plane`.
#[must_use]
pub fn seen(plane: Plane, w: &gp_present::view::Window) -> Seen {
    let size = [w.w, w.h];
    match plane {
        Plane::Level => Seen::Flat {
            at: [w.x, w.y],
            size,
        },
        // The window's corner on the game's screen: left of it in a wide
        // picture.
        Plane::Screen => Seen::Screen {
            at: [w.x - w.hud[0], w.y - w.hud[1]],
            size,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_present::view::Window;

    #[test]
    fn a_spot_is_the_pixel_of_the_level_or_the_screen_under_it() {
        // A picture 256 by 224 of a level scrolled 100 across, its top
        // eight rows cut off.
        let w = Window {
            x: 100,
            y: 8,
            w: 256,
            h: 224,
            hud: [100, 0],
            ..Window::default()
        };
        let level = seen(Plane::Level, &w);
        let screen = seen(Plane::Screen, &w);
        let half = PLACE_ONE / 2;
        assert_eq!(place(&level, [0, 0]), [100, 8]);
        assert_eq!(place(&level, [half, half]), [228, 120]);
        assert_eq!(place(&level, [half - 1, half]), [227, 120]);
        assert_eq!(place(&level, [PLACE_ONE, u32::MAX]), [355, 231]);
        assert_eq!(place(&screen, [half, half]), [128, 120]);
        // What a view finds is a pixel of the level, and on the screen the
        // same pixel as the flat view has it.
        assert_eq!(placed(Plane::Level, &w, [228, 120]), [228, 120]);
        assert_eq!(placed(Plane::Screen, &w, [228, 120]), [128, 120]);
        assert_eq!(spot_in([256, 224], [half, PLACE_ONE]), [2048, 224 * 16 - 1]);
    }
}
