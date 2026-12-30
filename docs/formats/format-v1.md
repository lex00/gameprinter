# Format v1: actors in the game's terms

Format v1 is how a theme says what it draws without naming anything of the board's (GitHub issue 296; decided on issue 278). An actor says which body of the game it is, where that body is on a lane, and which picture it shows in each pose. A view turns a place on a lane into a place on the screen. A game's data layer, one file beside its model, says which of the board's pictures each pose is.

So a theme's actors stay the same when the board changes. They also stay the same when the view changes, which is what lets a game be drawn from another angle later.

The code is in `crates/gp-theme-records/src`: `place.rs`, `data.rs`, `line_layer.rs`, and the version 2 fields of `actor.rs` and `room.rs`.

## The records

| Record | File | What it holds |
|---|---|---|
| `gp-actor 2` | `THEME-src/actors/NAME.toml` | The body it is, its place and its poses ([actor.md](actor.md)) |
| `gp-room 2` | `THEME-src/rooms/NAME.toml` | Its pieces, each with a place ([room.md](room.md)) |
| `gp-view 1` to `gp-view 4` | `THEME-src/views/NAME.toml` | How a place becomes a place on the screen. A flat view is version 1; one that places what it draws is version 2, one whose camera moves and turns is version 3, and one whose lanes come out from a centre is version 4 |
| `gp-line-layer 1` | `THEME-src/line-layers/NAME.toml` | A picture drawn line by line; version 2 is a plane a camera sees, version 3 one that turns |
| `gp-data 1`, `gp-data 2` | `GAME/data/SET.toml` | The board's pictures of each pose of each body, for one set of the game's ROMs. Version 2 also says places |

## A place

A place is a lane, a distance along it and a height over it. An actor's `[place]` says where each number comes from: a whole number, or the name of a field of its body in the game's model.

```toml
[place]
lane = 0
distance = "x"
height = "y"
```

A lane may also come from a counter of the model: `lane = { counter = "bar" }`. The lane is the view's lane whose number the counter holds. A counter gives a lane only, but on a place with an `across` ([a camera](#a-camera-that-moves-and-turns)). A field other than `x` and `y` reads that field of the body (`lane = "row"`). Both are GitHub issue 305.

The body's screen place stays its own, as the game gives it, so a clip still checks it. Only a view that places what it draws (below) draws the body elsewhere.

### A place said once

GitHub issue 310. The data layer may say the place of every body of a kind, and no actor need repeat it. An actor's own `[place]` is used for its pictures all the same.

```toml
format = "gp-data 2"
set = "main"

[[body]]
name = "runner"

[body.place]
distance = "x"
height = "climb"

[body.place.lane]
band = "y"
start = 40
step = 48
lanes = [0, 1, 2]
```

`band` gives a lane from the band a coordinate falls in: the first band starts at `start`, each is `step` wide, and `lanes` gives each band's lane in order. Outside the bands the body has no place. The numbers are the board's, so only the data layer says a band.

`drawn_over = true` on a body says it has no place on purpose. `[[lane]]` tables, written as a flat view's, say where the game itself puts the top left of a body's picture for a place. Both are read by `gp theme view check` alone.

## A view

A view has a kind. A `flat` view sorts what is drawn and moves nothing: each lane is a line on the screen. The other kinds also place what is drawn.

```toml
format = "gp-view 1"
name = "flat"
kind = "flat"

[[lane]]
lane = 0
origin = [0, 0]
along = [1, 0]
up = [0, 1]
```

A place is at `origin + distance * along + height * up`, in game pixels. `up` is one pixel up when left out. `nearer = "less"` says the smaller distance is in front; left out, the larger one is. The lanes are listed back to front. On Moss Hop this view gives each body's place of today on every frame (`reach::tests::the_flat_view_gives_moss_hop_s_screen_places_frame_for_frame`).

### A view that places what it draws

GitHub issue 310. The other kinds are one more record here and no change to an actor. On a screen drawn by place:

- A body with a place is moved so that its foot stands on the view's point for its place. The foot is the middle of the bottom of the game's own picture. Every draw of the body moves with it: its `also` pictures, its sprite's parts, its `under` cycle. A pose's own offset (`at`) stays.
- Another sprite of a body takes the body's place. A figure's part with no place of its own takes the figure's.
- A piece on a lane has its `at` from the view's point for its `lane` and `distance`, so `at = [-8, -48]` stands a piece 16 wide and 48 high on its foot. A piece with no lane is at its place on the screen, behind everything.
- The board's own screen, a `pic` line's picture of it too (`gp theme look check` warns of one), the level's changed cells, its `stand` pieces, tints, masks and fading ghosts are laid out for the board, and are not drawn. A piece laid by cells is a problem the build names.
- A body with no place is drawn after, where the game has it. So is one whose lane the view has not got.
- A screen of a version 1 room (`#+ view_cuts`) is drawn as it was.

An oblique view's points are the room's, so they scroll with it, and so are a radial view's. A camera's are the window's.

### An oblique view

Parallel lanes from a fixed angle.

```toml
format = "gp-view 2"
name = "tilt"
kind = "oblique"
origin = [20, 200]
along = [768, 0]
across = [512, -20480]
up = [0, -1024]
nearer = "board"
lanes = [2, 1, 0]
```

`origin` is where distance 0 and height 0 of the front lane is, in game pixels. `along` is one step of distance, `across` one lane deeper and `up` one step of height, each in 1024ths of a game pixel. `up` left out is one pixel up. `lanes` are the lanes' numbers, back to front. The point is

`origin + (deep * across + distance * along + height * up) / 1024`

where `deep` is how many lanes behind the front one the lane is. It is rounded to the nearest whole game pixel, a half up, so a picture is moved and never drawn between pixels. The sums are whole numbers in both painters.

Lanes come first in the painted order, then the distance. `nearer = "less"` puts the smaller distance in front, and `nearer = "board"` keeps the order the game paints its bodies in within a lane.

`gp_present::place::Placing::back` turns a point of the screen and a height back into a place: the nearest lane, and the distance along it. A mouse or a finger in a game that reads one goes that way ([controls](../controls.md#the-pointer)), under a camera too.

### A perspective view

GitHub issue 311. A camera that does not move looks along the lanes, level with the ground. Everything meets at the vanishing point.

```toml
format = "gp-view 2"
name = "hall"
kind = "perspective"
vanish = [128, 80]
focal = 200
height = 60
eye = -100
nearer = "less"

[[track]]
lane = 0
across = -80

[[track]]
lane = 1
across = 40
```

`vanish` is the vanishing point, in game pixels of the window. `focal` is how far off a thing is drawn at its own size. `height` is how high the camera is over the ground, `eye` where it is along the lanes (left out, 0), and each `[[track]]` a lane and how far across it is from the camera. `centre` (left out, 0; GitHub issue 440) is the number across that is straight ahead of the camera, for a place that says its own across (`across:x`, as [a camera's](#a-camera-that-moves-and-turns) may): a body there stands under the vanishing point and one at a larger number to its right, so a stage the game lays out in its own pixels is drawn the same way round with its middle in the middle. A lane's track is from the camera whatever `centre` is. All are in steps of the places' own numbers. `nearer = "less"` puts the camera at the small end, looking toward the larger distances. Left out, it looks the other way.

The sums are whole numbers in both painters. `round` is to the nearest, a half up. Points are in sixteenths of a game pixel and scales in 1024ths:

```
z     = distance - eye                      (nearer = "less"; else eye - distance)
scale = round(1024 * focal / z)
x     = 16 * vanish.x + round(16 * across * focal / z)
y     = 16 * vanish.y + round(16 * (camera height - height) * focal / z)
```

A body's foot stands on that point, and each of its draws is scaled about it, over a transform of its own. So is a piece on a lane, about its place. A body with `z` of 0 or under is behind the camera and is not drawn, nor is anything drawn with it. So is one nearer than a 64th of `focal`, which is at the glass.

The farthest is painted first, whatever its lane. Of two at one distance, the one whose foot is lower on the screen is in front. Then a piece and an actor fall as they do on any lane.

`Placing::back` gives the place under a point of the window: the row gives the distance, for the height asked, and the column the nearest lane. A point at or over the horizon has none. Far off, one row is many steps deep: the distance is right to about `z * z / (32 * focal * camera height)` steps.

The ground's shadow and a cut-away are not in it.

### A camera that moves and turns

GitHub issue 326. A camera with a place over the ground, a height and three turns, each read from the game on every frame. The ground, a ceiling or a sky of clouds, the things on them and a band at the horizon all go through the one record, so they stay together.

```toml
format = "gp-view 3"
name = "flight"
kind = "camera"
vanish = [128, 96]
focal = 160

[camera]
across = "x"
along = "y"
height = { counter = "high" }
heading = { counter = "heading" }
pitch = { counter = "nose" }
roll = { counter = "lean" }
circle = 65536
```

`vanish` is the point of the window straight ahead of the camera, and `focal` how far off a thing is drawn at its own size. The six numbers of `[camera]` are each a whole number, a counter of the model, or the name of a field, read of the first body on the stage that has it. One left out, or one the frame can't read, is 0.

| Field | What it says |
|---|---|
| `across`, `along` | Where it is over the ground, in the places' own steps |
| `height` | How high it is over the ground |
| `heading` | Which way it looks: 0 toward the larger distances, and it grows to the right |
| `pitch` | How far up it looks; under 0 is down |
| `roll` | How far it leans to its right, so that what it sees turns to the left |
| `circle` | How much of the last three is a whole turn: 360, left out |

A place in its world is `across`, `distance` and `height`. An actor's `[place]` says `across` where another view's has a `lane` (GitHub issue 351), and takes one of the two:

```toml
[place]
across = "x"
distance = "y"
height = 0
faces = { by = "way", circle = 360 }
```

On such a place a counter may be any of the three, and is its own number. A perspective view reads an `across` too. A flat, an oblique or a radial one has no such place, and the build says so. `[[track]]` still names lanes, for a room's pieces.

The point is worked out in whole numbers with the core's sines (`gp_present::place::camera`, `gp_sim::trig`). A thing is scaled about its foot by how far ahead of the camera it is, leans as the picture does, and is painted farthest first. One behind the camera, or nearer than a 64th of `focal`, is not drawn, nor is anything drawn with it. Against floating-point sums the point was at most 0.05 of a game pixel off, over 4,773 places.

A plane ([below](#a-plane)) under this view takes its lines from it, and no `turn`. Its horizon is the camera's: it rises and sinks with the pitch, and tilts with the roll. One rule serves a floor and a ceiling. A far layer with a `turn` ([theme-build.md](theme-build.md)) slides along the horizon and leans with it.

Numbers of the model are whole, so a camera moves in whole steps. Near the ground one step is some pixels: let a game that flies slowly or low make its world's steps small.

### A radial view

GitHub issue 342. Lanes that come out from one centre, each at an angle of its own, as counters round a station.

```toml
format = "gp-view 4"
name = "station"
kind = "radial"
origin = [128, 120]
start = 12
along = [1024, 1024]

[[ray]]
lane = 0
angle = 0

[[ray]]
lane = 1
angle = 60
```

| Field | What it says |
|---|---|
| `origin` | The centre, in game pixels of the room |
| `start` | How many steps out from the centre distance 0 is. Left out, 0 |
| `along` | One step out, in 1024ths of a game pixel: on a lane that runs across the window, and on one that runs down it. Left out, a pixel each. A smaller second number is a ground seen from the side |
| `up` | One step of height, likewise. Left out, one pixel up |
| `circle` | How much of an angle is a whole turn. Left out, 360 |
| `[[ray]]` | A lane and its `angle`: 0 runs straight down the window, 90 to the right, 180 up, 270 to the left |

The point is

`origin + ((start + distance) * [along[0] * sin(angle), along[1] * cos(angle)] + height * up) / 1024`

worked out in whole numbers with the core's sines (`gp_present::place::Radial`) and rounded to the nearest whole game pixel, so an upright picture is never drawn between pixels. A lane runs at any angle.

A body's draw on a lane is one of two, as the theme says:

- **Upright, with a picture for the lane.** `[[pose.angle]]` ([below](#a-picture-for-each-side)) with a picture for each lane's angle.
- **Turned with the lane.** `turned = true` in its `[place]`. It is drawn for a lane that runs straight down the window, its foot the outer end, and is turned about its foot by the lane's angle. With an `along` whose numbers differ the turn is the angle the lane has on the screen. A piece takes `turned = true` too, and turns about its place.

**What is in front.** The one whose foot is lower on the screen, whatever its lane and the order of the lanes. The foot is the ground's row under a thing, so a jump does not change it. At one row a piece and an actor fall as on any lane.

A long piece stands on many rows at once: a counter along a lane, or a rail from one lane to the next. A body can be behind one end of it and in front of the other. Such a piece says the line it stands on:

```toml
[[piece]]
name = "rail"
art = "art/rail.png"
size = [78, 54]
at = [-1, -53]
lane = 0
distance = 76
base = [[1, 53], [77, 9]]
tall = 8
```

`base` is the line's two ends in game pixels from the piece's own top left, before any turn, and `tall` how high the piece is over it (left out, 0: it lies flat). The piece is cut where the line crosses the row of a thing it overlaps, and each part sorted by its own rows. A line that runs more across the window is cut by columns, one that runs more down it by rows, `tall` higher. A part is the same draw with a clip at whole game pixels, so each pixel is painted once. A piece with no `base` stands on its place's row alone. A `base` is one straight line: give a piece that bends, or a wide one that slants, as two.

A press works under this view ([controls](../controls.md#the-pointer)): `Placing::back` gives the nearest lane and the distance along it, and a spot on a turned body is turned back about its foot. Where two lanes are more than half a turn apart the ground between them is open, and each goes as far into it as on its other side.

The bent layout of a room is art: the view bends no picture, and shades nothing.

`crates/gp-exts/scratch/station` has six walkers on six rows of its board, and two looks that lay them out as six lanes at 60 degrees. `crates/gp-web/tests/radial.rs` works out what each piece's pixel stands on from the solids the look stands for, in floating point, and holds the paint order to it at every pixel a walker and a piece share, on all 600 frames, natively and through the page's module:

| Look | Measured | |
|---|---|---|
| Upright | Pixels a walker is over a piece at | 148,852 |
| | Pixels one is under a piece at | 40,503 |
| | Pixels within a row and a half of the foot's own, not held | 14,872 |
| | Pixels in the wrong order | 0 |
| | A foot off its lane's line, at most | 0.50 pixels |
| Turned | A foot, or a bar's near end, off its place, at most | 0.52 pixels |

`scripts/web/station.sh` makes the game's page: in Chrome Headless Shell 156.0.8078.4 on a Mac, at scale 4, it held 60 frames a second over the baseline in both looks, and a frame took 0.9 ms on average and 1.1 at most, with the canvas made to finish.

### A picture for each side

A body the camera goes round, or one on a lane of a radial view, is seen from each side. `[[pose.angle]]` gives a pose a picture for each of a few angles, and the nearest to the angle it is seen from takes the place of the pose's `art`:

```toml
[[pose]]
name = "stand"
art = "art/front.png"
size = [24, 48]

[[pose.angle]]
degrees = 90
art = "art/side.png"
size = [24, 48]

[[pose.angle]]
degrees = 270
art = "art/side.png"
size = [24, 48]
flip = true
```

`degrees` is how far round the body the camera is: 0 its front, 90 its right side, 180 its back. `at` is as a pose's, and `flip` draws the picture mirrored. The place's `faces` is which way the body faces, as a heading: a number, a field or a counter, with its `circle`. Left out, it faces 0. The angle is the view's to say (`gp_present::place::Placing::seen_from`): a perspective view and a camera say one, and a radial view says the lane's angle less `faces`: a body that faces out shows its front on the lane that runs down the window, its right side on the one to the right and its back on the one that goes up. A picture of a pose sequence is not changed by it.

`crates/gp-exts/scratch/glide` is a camera that flies a recorded path over a ground with three posts standing on it. `crates/gp-web/tests/camera.rs` measures each post's foot against the spot of the ground it stands on, on all 600 frames, natively and through the page's module. It keeps the feet in `scripts/web/page/feet.json`, with 496 more all over the window from seven cameras, and each painter is held to a game pixel on them, by the pixel it paints under the foot (`crates/gp-look/tests/ground.rs`, `scripts/web/page/ground.test.mjs`):

| The foot and its spot, 845 feet seen | Most | Mean |
|---|---|---|
| Between the lines' middles | 0.15 pixels | 0.05 |
| By the line's own numbers | 0.15 | 0.05 |
| Painted by the tools, scale 1 | 0.80 | 0.39 |
| Painted by the tools, scale 4 | 0.39 | 0.14 |
| Painted by the page, scale 1 | 0.88 | 0.40 |
| Painted by the page, scale 4 | 0.34 | 0.13 |

At scale 1 it is how far the foot is from the middle of its pixel. A camera's line says how far off the horizon is, and a painter whose pixels are smaller than a game pixel has the plane's own steps on each row of them (GitHub issue 362). With one step down for the whole line a foot was up to 2.9 pixels off at scale 4 over the flight, and up to 16 toward the window's sides at the horizon. `scripts/web/glide.sh` makes the game's page: in Chrome Headless Shell 156.0.8078.4 on a Mac, at scale 4, it held 60 frames a second over the path, and a frame took 7.1 ms on average and 9.3 at most, with the canvas made to finish. That was before the rows of a line had steps of their own, which add 0.7 to 0.8 ms to painting a screen of ground at scale 4.

### Checking a view

`gp theme view check THEME --game GAME` plays the game's recorded runs (its clips in `inputs/` and its baselines in `baselines/`) and names, by run and frames:

| Rule | What is wrong |
|---|---|
| `no_place` | A body drawn on a screen drawn by place has no place it can read, and is not `drawn_over` |
| `no_lane` | A body's lane is none of the view's |
| `board_point` | The data layer's own lanes put a body's place somewhere else than the game does |
| `out_of_window` | The game's picture is inside the window and the view's draw is not |
| `part` | A draw of a body did not move with it |
| `order` | Two bodies of one lane overlap on the board, and the view paints them the other way round. Not checked of a perspective or a radial view, where the nearer is in front |

It exits 1 when there is one, or when no frame was drawn by place. `--run NAME` plays one run.

## Depth

No depth is typed on a version 2 actor. Things are drawn back to front by their places (`place::order`):

1. A piece with no lane is behind everything.
2. Lanes are drawn in the view's order.
3. On one lane, the nearer distance is in front.
4. At one place, a piece is behind an actor unless it says `over_actors = true`.
5. Two actors at one place keep the order of their records.

A camera sorts by how far off a thing is instead of 2 and 3, and a radial view by the row its foot is on.

So one piece can hide an actor before it and stand behind an actor past it.

## A transform: turn, scale or flip a sprite

A transform turns (rotates), scales, flips or shears a sprite: the draw of any pose or room's piece. `gp theme build` writes it into art.txt and both painters, the page's and the tools', draw it. It is fixed for the pose; nothing yet makes one for each frame from where a thing is.

A pose and a piece may carry `transform = [a, b, c, d, e, f]`, a 2x3 matrix about the middle of the draw's box. The first four numbers are in 1024ths and the last two in sixteenths of a game pixel. Left out, it is the identity, `[1024, 0, 0, 1024, 0, 0]`, and a record with none reads as it did.

A sprite scaled about its foot must not leave the ground. Both painters turn about the box's middle and nothing else, so a pivot is one rule: `gp_present::place::about(t, arm)` gives the transform about the middle that does what `t` does about another point. `arm` is that point from the middle, in sixteenths of a game pixel; a foot is `[0, h / 2]`. The point stays to within half a sixteenth. GitHub issue 321.

## The two painters

GitHub issue 321. The page's painter is the browser's canvas, which smooths a turned or scaled picture and its edges. The tools' painter (`gp_look::paint`) samples such a draw the same way: the four nearest pixels, weighed by their opacity and by how near they are, and at the edge of the box, turned or upright, a pixel it covers in part takes that part. The two are the same to a tolerance:

**On a draw with a transform, no pixel's red, green or blue is more than 16 of 255 apart, and the pixels painted are no more than 2 apart on average.**

Those are the defaults. A game says its own in its contract, `[painters]` in `fidelity.toml` with `most` and `mean` ([the contract](contract.md#the-painters)).

A canvas has one of two rules for how near a pixel is. One painted by the graphics card, as an installed Chrome's is, weighs as near as it can. One painted by the processor, as the headless shell's is, weighs in sixteenths of a pixel, rounded down, at the smoothing quality a canvas starts with (`imageSmoothingQuality` "low"). The two rules are further apart than the tolerance. On the measured sprite turned 15 degrees at scale 1 the two canvases were 19 of 255 apart on a pixel and 3.75 on average. The canvas pixel at (16, 12) there shows the picture's point (2.678, 1.661), 0.178 and 0.161 of the way from one pixel's middle to the next: over white the graphics card's canvas had it 181, 180, 188, and the processor's, with 0.125 each way, 200, 199, 205. So no one rule of the tools' was within 16 at most and 2 on average of both. Until GitHub issue 360 the tools had the processor's rule, and installed Chrome was up to 35 apart on a pixel and 2.96 on average. Then they weighed three eighths of the way from that rule to the other, which had that pixel 194, 193, 200: the shell was within the tolerance and installed Chrome was not, 13 apart there, 18 at most and 2.73 on average (GitHub issue 407).

The page now asks for the quality "medium" wherever it smooths a picture (`exact` in art-depth.js). There the processor's canvas weighs as near as it can too, and the tools weigh so (`gp_look::paint`, `between_pixels`). At that quality the processor's canvas shows a smaller copy of its own making once a picture is drawn under about 0.71 of its size (its two scales multiplied under a half), which the graphics card's does not. So both painters halve a picture drawn small first, each way by itself, until a canvas pixel goes over 1.4 of its pixels at most, as they do a ground ("A plane", `halved`): a sprite, a per-line layer's line and a panel's part. What is still under a half when its two scales are multiplied, as a picture one pixel long that can't be halved is, stays at "low" on the page; no case the checks keep has one. The page's 512th of a pixel over and its lean of an upright box, both there for the sixteenths, are gone.

On a canvas painted by the graphics card the quality costs no time. On one painted by the processor it costs 2 to 2.5 ns for each pixel smoothed. Measured on 2026-12-26 at scale 4, a frame of 60 sprites of 24 by 48 game pixels, each 96 by 192 canvas pixels, the canvas made to finish once after 100 frames:

| 60 sprites | Shell 145: before | Shell 145: after | Chrome 159: before | Chrome 159: after |
|---|---|---|---|---|
| leaning by a sixth of a degree | 5.2 ms | 7.4 ms | 2.9 ms | 2.9 ms |
| leaning, at three fifths of their size | 2.8 ms | 3.7 ms | 2.8 ms | 3.0 ms |
| turned 15 degrees | 7.7 ms | 10.2 ms | 2.8 ms | 3.1 ms |
| scaled 1.3 times, not turned | 6.7 ms | 9.7 ms | 0.9 ms | 0.8 ms |
| scaled to three fifths, not turned | 2.2 ms | 3.0 ms | 0.9 ms | 0.9 ms |

That is 37 µs more for a leaning sprite at its size on the processor's canvas, 41 for a turned one and 51 for one scaled up. A turned ground over 768 by 480 canvas pixels took the shell 1.5 ms before and 2.6 after, and a floor's lines 0.8 and 1.8. Installed Chrome took 0.9 ms for the ground and 0.2 for the floor, before and after.

The two kinds of canvas also differ at a box's edge, so the page leaves no edge of a scaled or turned picture to the canvas. A pixel at an edge takes the part of it the box covers, counted across the box and down it by themselves, each from the pixel's middle: all of it half a pixel inside the edge and none half a pixel outside (`Turned::back` in the tools). The page paints an upright box's partly covered rows, columns and corners alone at their cover (`paintUpright`, GitHub issue 402). A turned one it paints on a sheet with the picture's edge held past the box, fades each edge over that one pixel with a gradient, which a canvas works out at each pixel's middle, and lays the sheet pixel for pixel (`paintTurned`, GitHub issue 405). A quarter turn that leaves the box on whole pixels is drawn as it was.

Until then a turned box's edge was the canvas's own. The processor's canvas counts a pixel's cover on four lines across it, so an edge that lies nearly level, as every sprite's top and bottom do under a camera that leans a little, had quarters of a pixel there, up to an eighth of one from the tools' (0.124 measured, 32 of 255 where white is over black); an edge that stands nearly upright was within a 32nd. The graphics card's canvas has the area, which at a corner, and along an edge turned further, is not the tools' count either: up to 61 of 255 on a white box's corner pixel. It showed by what was behind: a sprite 3.3 times its size, leaning by a sixth of a degree, was 10 of 255 apart on grey, 6 on black, 26 on a bright sky and 29 on white, and the measured sprite turned 45 degrees 14 on grey and 21 on white. Now a white box over black, scaled from a 50th to 3.3 times and turned from a sixth of a degree to 45, is within 2 of 255 of the tools' count on every pixel, on both kinds of canvas.

The sheet costs the page time on a turned picture and on no other. In the shell at scale 4, before GitHub issue 407, a frame of 60 sprites of 24 by 48 game pixels under a camera that leans took 3.2 ms before and 4.3 after, at three fifths of their size 1.3 and 2.3, and turned 15 degrees 3.3 and 8.2. 60 scaled and not turned took 1.9 before and after.

Measured on 2026-12-24 on a Mac in Chrome Headless Shell 156.0.8078.4 and in installed Chrome 159.0.8154.113 ("Chrome" in the table). The art is a made-up sprite in a box of 16 by 16 game pixels on a flat ground: a disc with a dark edge, four flat colours and a quarter of single-pixel checks. At scale 1 its picture is 16 by 16, at scale 6 it is 96 by 96. A pixel counts when either painter paints it. It differs by the largest of its red, green and blue. "Before" is the tools' painter taking the nearest pixel, as it did until GitHub issue 321, against the shell on 2026-12-22.

| Scale | Transform | Pixels | Before: differ | Before: most | Before: mean | Shell: differ | Shell: most | Shell: mean | Chrome: differ | Chrome: most | Chrome: mean |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | scale 1/4 | 16 | 13 | 151 | 58.6 | 4 | 1 | 0.25 | 4 | 1 | 0.25 |
| 1 | scale 1/2 | 60 | 45 | 173 | 51.4 | 0 | 0 | 0.00 | 0 | 0 | 0.00 |
| 1 | scale 3/4 | 132 | 96 | 158 | 31.6 | 35 | 1 | 0.27 | 7 | 1 | 0.05 |
| 1 | scale 3/2 | 504 | 337 | 173 | 32.1 | 66 | 1 | 0.13 | 7 | 1 | 0.01 |
| 1 | turn 15 | 236 | 171 | 132 | 30.9 | 56 | 1 | 0.24 | 39 | 1 | 0.17 |
| 1 | turn 45 | 248 | 192 | 108 | 27.1 | 91 | 1 | 0.37 | 77 | 1 | 0.31 |
| 1 | turn 90 | 208 | 0 | 0 | 0 | 0 | 0 | 0.00 | 0 | 0 | 0.00 |
| 1 | scale 1054/1024, 6/16 up | 258 |  |  |  | 39 | 1 | 0.15 | 11 | 1 | 0.04 |
| 1 | scale 1064/1024, 8/16 up | 258 |  |  |  | 43 | 1 | 0.17 | 11 | 1 | 0.04 |
| 1 | a camera's frame | 582 |  |  |  | 70 | 1 | 0.12 | 30 | 1 | 0.05 |
| 1 | a radial view's cut pieces | 351 |  |  |  | 40 | 1 | 0.11 | 24 | 1 | 0.07 |
| 6 | scale 1/4 | 484 | 153 | 151 | 26.0 | 24 | 1 | 0.05 | 24 | 1 | 0.05 |
| 6 | scale 1/2 | 1852 | 490 | 173 | 21.3 | 0 | 0 | 0.00 | 0 | 0 | 0.00 |
| 6 | scale 3/4 | 4176 | 1173 | 151 | 17.1 | 71 | 1 | 0.02 | 25 | 1 | 0.01 |
| 6 | scale 3/2 | 16648 | 4876 | 173 | 16.2 | 717 | 1 | 0.04 | 29 | 1 | 0.00 |
| 6 | turn 15 | 7437 | 2122 | 173 | 15.6 | 671 | 1 | 0.09 | 366 | 1 | 0.05 |
| 6 | turn 45 | 7416 | 2163 | 144 | 15.6 | 700 | 1 | 0.09 | 374 | 1 | 0.05 |
| 6 | turn 90 | 7242 | 0 | 0 | 0 | 0 | 0 | 0.00 | 0 | 0 | 0.00 |
| 6 | scale 1054/1024, 6/16 up | 7896 |  |  |  | 550 | 1 | 0.07 | 271 | 1 | 0.03 |
| 6 | scale 1064/1024, 8/16 up | 7970 |  |  |  | 474 | 1 | 0.06 | 219 | 1 | 0.03 |
| 6 | a camera's frame | 17563 |  |  |  | 995 | 1 | 0.06 | 406 | 1 | 0.02 |
| 6 | a radial view's cut pieces | 11693 |  |  |  | 214 | 1 | 0.02 | 147 | 1 | 0.01 |

The four scales are about the box's foot, as the checks keep them. The two rows after the turns are a sprite a little larger and moved, its foot between two pixels (GitHub issue 402). The camera's frame is six bodies on two lanes of a perspective view, at scales from about 1/5 to 4 and standing between pixels. The radial view's pieces are two that stand on a line, one of them turned by 70 degrees, each painted in its clipped parts (GitHub issue 342).

The "Shell" and "Chrome" columns were measured again on 2026-12-26, in the same two browsers, by `scripts/web/page/painters.test.mjs` with `GP_SHOW=1` (GitHub issue 407). The three turns and the radial view's pieces are over white and the other rows over grey: the sprite's dark edge shows a turned box's edge most on white (GitHub issue 405). "Pixels" is the shell's count. The "Before" columns are as they were, over grey, the scales about the box's middle, and a picture drawn small not yet halved.

A letter of a theme's font ([theme](theme.md#fonts), GitHub issue 335) is one picture both painters put down one pixel to one, at a whole canvas pixel, so none is sampled: `scripts/web/page/letters.test.mjs` holds the page to the tools' painter on three lines of words, two of them placed by a camera at two sizes, at scales 1 and 3. A pixel a letter covers whole is the same in both. One it covers in part is at most 1 of 255 apart, since the canvas keeps a colour multiplied by its alpha in 8 bits.

A box of a colour, as a particle is ([theme](theme.md#bursts), GitHub issue 337), covers whole canvas pixels in both, one each way at least. `scripts/web/page/particles.test.mjs` holds the page to the tools' painter on the four `particles` styles and on a burst near and far off under a camera, at scales 1 and 3: the same pixels are covered, and one covered in part or by several is at most 1 of 255 apart.

A panel's part ([theme](theme.md#panels), GitHub issue 339) is on whole canvas pixels in both and smoothed as above. A part drawn larger than it is in the picture is taken from the middle of its edge pixels, since the browser smooths in what lies beside the part it is given: so a stretched edge has nothing of the corner in it. `scripts/web/page/panels.test.mjs` holds the page to the tools' painter on one picture at three sizes on a repeated panel near and far off under a camera, and on one of each with no words, at three scales each and the last at four. At the scale the picture is made for, a pixel is at most 1 of 255 apart and a corner is the picture's own pixels. At the others it is held to the tolerance of a draw with a transform: measured on 2026-12-26, at most 1, and 0.26 on average, in the shell and in installed Chrome (15 and 1.0 until GitHub issue 407). A part drawn smaller than it is in the picture is a part of a smaller copy, as a sprite's is ("The two painters"). A page that draws a theme smaller than its own scale makes the whole picture smaller first, as it does all art, and the tools' painter doesn't.

A room built from pieces draws a piece lighter or darker by its `shade`, in thousandths. Each colour of the piece's picture is multiplied by it, rounded down and 255 at most, in both painters, before the piece is laid. The page does it on the pixels and not with the canvas's `filter`, which Safari leaves off (GitHub issue 346). `scripts/web/page/stages.test.mjs` holds the page to the tools' painter on one piece in nine shades, with `filter` taken out of the browser: a solid pixel is the same, and one clear in part is at most 2 of 255 apart.

Two other ways were measured and not taken:

- The page with smoothing off, against the old nearest pixel. At scale 6 the four scales differed on 56, 130, 508 and 1762 pixels by up to 230: the two break a tie between two pixels different ways. With the tie broken as the canvas breaks it, the scales are equal and the turns differ on 55 and 62 pixels by up to 190. It would make the page's art jagged for the sake of the tools.
- One Rust painter for both, as wasm in the page. The trial module was 28 KB (12 KB compressed), so its size is no bar. A frame of a room and 60 turned sprites took it 15.3 ms at scale 4 and 34.6 ms at scale 6, where the canvas took 1.9 and 3.7 ms. A frame at 60 a second has 16.7 ms.

`crates/gp-look/tests/painters.rs` writes and holds the tools' pictures of the 22 cases (`scripts/web/page/painters.json`), each over the ground it names, and `scripts/web/page/painters.test.mjs` paints them on a real browser's canvas and holds them to the tolerance. `GP_CHROME` names another browser for the page's tests: run them so with an installed Chrome after a change of either painter, since the shell alone has only one of the two kinds of canvas.

A draw with no transform, or the identity, is painted as it always was in both. There the tools take the nearest pixel and the page smooths, so their pixels are not held to each other.

### A game's own theme

The checks above paint pictures made up here, since the tools repo reads no game's files. `gp theme look painters THEME --game GAME` holds the two painters to each other on a game's own large-art theme (GitHub issue 397; `crates/gp-theme-cli/src/theme_look/painters.rs`). It plays the game's own baselines, each from its level (or 300 frames with nothing held when it has none), and takes `--frames` of each, 6 evenly spread by default (`--at` names them). A frame is worked out once and its draws are handed to `gp_look::paint` and to the page's `art-depth.js` in Chrome Headless Shell.

| Measured | Held |
|---|---|
| Each of the theme's pictures that is scaled, turned or drawn by lines, and each drawn with no transform that is made at its box times the scale, painted alone | To the game's `[painters]` ([contract](contract.md#the-painters)); one over it is named with its frame, its box and how far apart it is, and the command exits 1 |
| The whole frame | To the same two numbers (GitHub issue 405); one over them is named with how far apart it is, and the command exits 1. A frame with a picture of the theme's drawn with no transform at another size than its own is said as `not held` |
| In a frame over the contract's numbers, every other draw | No: said as `apart, not held`. One of the theme's drawn with no transform at another size than its own is said to be so: the page smooths it and the tools take the nearest pixel, and `gp theme build --check` is what fails on it ([theme-build.md](theme-build.md), GitHub issue 404) |

A picture alone is painted on a grey ground (90 of 255) and a frame has it over whatever is behind, so a frame shows what the grey does not: a dark edge over a bright sky. A picture alone is still held, since its average is over its own pixels and a frame's is over the whole window. Until GitHub issue 405 a frame was only said, for the two painters had a turned box's edge an eighth of a pixel's cover apart ("The two painters"): a made-up theme's post, 3.3 times its size under a camera that leans, was 10 apart alone and its frame over the sky 22. With the edge the same in both, that theme's frames are 3, 4 and 3 apart at most (13, 15 and 22 before) and 0.84 to 0.87 on average. A theme whose pictures are all at their size and the look's own pixels has frames 11 apart at most and 0.13 on average, before and after.

A theme that asks to be drawn under its own scale (`#+ draw_scale`) has the page make its pictures smaller first, which the tools' painter doesn't, so there only its planes and its layers drawn by lines are held; `--scale` with the theme's own scale holds the rest. An arcade game drawn by its board's art is refused. The command writes nothing. A game's own checks run it, and so does gp serve's runner after a landing that changed a theme ([landing](../landing.md#the-themes-a-landing-changed)).

## What a pose says besides its picture

GitHub issue 305. A pose says more than one picture. Each entry builds one line of art.txt for each of the board's pictures the pose is.

| Field | What it says | Line it builds |
|---|---|---|
| `[[pose.timed]]` | A picture for a while after another pose starts: `after = { body, pose }`, `from`, `to`, `every`, `wait`, `hide` | `timed ...` |
| `[[pose.also]]` | A picture drawn over the pose. It names no sprite of the board | `also ...` |
| `[[pose.with]]` | Another picture while other bodies show a pose | `#+ with ...` |
| `[[pose.when]]` | Another picture while a counter test holds | `#+ when ...` |
| `[[pose.recolor]]` | Pens cleared or recoloured | `#+ recolor ...` |
| `on`, `mask`, `mask_edge` | The rooms it is on; whether it masks (GitHub issue 306) | `#+ on ... pic ...`, `#+ mask_sprite ...` |
| `picture`, `fit`, `placed`, `check` | Where its picture came from | made-from.txt and frame-checks.txt lines |
| `[[pose.kept]]`, `[[pose.not_placed]]`, `[[pose.placed_with]]` | The fit's facts in its own words (GitHub issue 307) | `kept ...`, `not placed ...`, `placed ... with ...` |
| `picture_note`, `fit_note`, a check's `note` | Words above its made-from and frame-check lines (GitHub issue 307) | `# ` lines |
| `note` | Words for the reader | `# ` lines above its lines |

A `with` names each other body's pose, with a count and an offset. `shows` is a list of alternatives, and each alternative is a list of poses that must all show. A pose the board draws as two pictures gives one word for each.

```toml
[[pose.with]]
shows = [[{ body = "server", pose = "reach", count = 1, dx = 0 }]]
draw = { art = "art/blank.png", size = [32, 32] }
```

builds `#+ with arm-03*1+0 pic tap-09 art/blank.png 32 32 0 0`. To draw nothing, draw a blank picture.

```toml
[[pose.when]]
test = [{ counter = "stage", cmp = "==", value = 2 }]
draw = { art = "art/tap-night.png", size = [32, 32] }

[[pose.recolor]]
box = [2, 0, 31, 31]
clear = [9, 12]
pen = [{ pen = 3, colour = "#ff8000" }]
```

build `#+ when stage == 2 pic tap-09 art/tap-night.png 32 32 0 0` and `#+ recolor tap-09 box=2,0,31,31 9=- 12=- 3=#ff8000`.

The facts of a pose's picture are on the pose. `picture` names the picture record. A picture made from a sheet's cell writes `cell SHEET ID NAMES`. A picture placed whole writes `placed NAMES`. `fit = "model"` writes `fit model NAMES`. `placed = true` says a picture placed by hand with no record. `check = { sha256, says }` writes the pose's frame check, and its `picture` names the cell when that is another pose's. So the look check holds as before.

## The fit's facts in its own words

GitHub issue 307. A fit writes three facts no other field says. Each is an entry of the pose that shows the picture. Each builds one line for each of the board's pictures the pose is. Each takes a `note`.

```toml
[[pose.kept]]
why = "A01's; A02 shares it"

[[pose.not_placed]]
why = "not the arm's figure"

[[pose.placed_with]]
with = [{ body = "server", pose = "reach" }, { pose = "pour" }]
```

On a pose that is the board's `mug-11`, these build `kept mug-11 (A01's; A02 shares it)`, `not placed mug-11 (not the arm's figure)` and `placed mug-11 with arm-03 arm-06`. `why` is the words in the brackets, on one line. `with` names each other pose by its body and pose, as a `with` names it. With no `with`, the line is `placed mug-11 with`. The build writes these lines after the actor's other made-from facts.

A note above a made-from or frame-check fact is on the record too. `picture_note` is written above the pose's `cell` or `placed` line, and `fit_note` above its `fit` line. A check's `note` is written above its frame-check lines.

```toml
picture_note = "Drawn from the counter's own picture."

[pose.check]
sha256 = "..."
says = "ok"
note = "What the fit's checks saw."
```

The build writes the same facts as the lines it came from. A line may be joined with another or split. The facts in it stay the same. Each note is above a line that holds the fact it was above.

## A pose on some rooms, a cycle under a body, a mask

GitHub issue 306. Three lines of an actor's blocks have fields now.

A pose limited to some rooms says `on`. `rooms` names rooms. Each is the screens the data layer lists for it, or a screen of its own name when the layer has no such room. `x` limits it to columns of the screen.

```toml
[[pose]]
name = "band-left"
art = "art/band-left.png"
size = [32, 32]
on = { rooms = ["hall", "yard"], x = [0, 127] }
```

builds `#+ on hall yard x=0-127 pic band-07 art/band-left.png 32 32 0 0`.

A cycle drawn under a body on some rooms is an `[[under]]` entry of its actor. Its body in the data layer names the board's entity it is (`entity`). `at` is the offset from the body. Each frame names a picture of the stage and holds for some game frames. With no `rooms`, it is on every screen.

```toml
[[under]]
rooms = ["yard"]
at = [0, 26]
frame = [{ name = "dust-a", hold = 4 }, { name = "dust-b", hold = 4 }]
```

builds `#+ on yard under hero 0 26 dust-a:4 dust-b:4`. The line needs the `stage` line, so the build writes it after every entry's lines and names a problem when art.txt has no `stage` line.

A pose that masks says `mask = true`, and `mask_edge = "art"` for the edge at the art's scale. The actor's `mask_note` goes above its mask lines.

```toml
mask_note = "The door hides who stands behind it."

[[pose]]
name = "door"
art = "art/door.png"
size = [32, 32]
mask = true
mask_edge = "art"
```

builds `#+ mask_sprite door-74 edge=art` after the actor's pose lines. The pictures of poses with no `mask_edge` go on a first line, and those with `edge=art` on a second.

A mask holds on every screen, a screen drawn by place too. There the room drawn again over the bodies before the mask is the screen's stage and its placed pieces. A theme with no view paints as before.

A `#+ with` offset of `-0` keeps its sign. `shows` says `minus_zero = ["dx"]` for it, and the build writes `arm-03*1-0` again.

## What a room says besides its pieces

GitHub issue 306. A piece's `picture` is its made-from fact, as a pose's is. A pose's record writes `cell SHEET ID PIECES`, and an element's `placed PIECES`, each piece once. A room that says `placed = true` writes `placed SCREEN...` for each listing of the room in the data layer, each screen once.

A listing of the room in the data layer may name more of the board's pictures the room places whole, which are not on its `#+ room` line: `placed_screens` (GitHub issue 307). A `placed` room writes each once on its `placed` fact after the listing's screens.

```toml
[[room]]
name = "title"
screen = "screen-title"
placed_screens = ["screen-title-1", "screen-title-2"]
```

builds `placed screen-title screen-title-1 screen-title-2`.

A room's note and each piece's note are written above the lines they build. For pieces laid by cells, the room's note is above its first `#+ room` block, and a piece's note above its lines in the first block that lays it.

The room `stage` says its `stage` line in a field. The stage is a room, and its scale is the scale of the stage pixels its pieces use. So the line is on its record, and the plan's `room stage` entry keeps its place.

```toml
format = "gp-room 2"
name = "stage"
stage = { scale = 8, backdrop = [[40, 30, 60], [20, 16, 30]] }

[[stage_piece]]
name = "brick"
art = "stage/brick.png"
size = [64, 64]
```

builds `stage 8 40 30 60 20 16 30` and `stage_piece brick stage/brick.png 64 64`.

The room `text` says its lines in parts. Each `room text` entry of the build plan places the next part. A line of a part is one of these:

| Fields | Line it builds |
|---|---|
| `letter`, `art`, `size`, `at` | `pic letter-A ART W H DX DY` |
| `counter`, `digit`, `art`, `size`, `at` | `pic counter-score-0 ART W H DX DY` |
| `counter`, `art`, `size`, `at`, no `digit` | `pic counter-lives ART W H DX DY`: the counter's tile that is no digit (GitHub issue 307) |
| `center = [X0, X1, Y0, Y1]` | `#+ text_center X0 X1 Y0 Y1` |
| `say`, `words` | `#+ text_say SLOT WORDS` |
| `off`, `when` | `#+ counter_off COUNTER [when TEST]` |

A letter, digit or counter's tile with `placed = true` is in its part's `placed NAMES` made-from line.

```toml
[[part]]
[[part.text]]
letter = "A"
art = "text/a.png"
size = [8, 8]
placed = true
```

## Notes

Every record takes a `note`: an actor, a pose and each entry of one, a room, a piece, a view and a per-line layer. It is written as `# ` lines above what the record builds. A line of the note that is blank, or starts with `#`, is written as it is.

## A per-line layer

A per-line layer is one picture drawn line by line: each screen line takes its own row of the picture, at its own scale and shift. A floor in perspective is one.

```toml
format = "gp-line-layer 1"
name = "floor"
art = "pieces/floor.png"
lane = 0

[[key]]
row = 120
src = 0
scale = 256

[[key]]
row = 200
src = 1024
scale = 1024
```

`row` is the screen line, `src` the picture's row in sixteenths of a pixel, `scale` the width of a picture pixel in 1024ths of a game pixel, and `shift` the picture's middle from the screen's in sixteenths of a game pixel. The lines between two keys take their numbers in proportion. It stands on a lane like a piece. `room` names the room it is in, and the layer, or its plane, is drawn on every screen the data layer gives that room (GitHub issue 380); left out, it is in every room.

### A plane

GitHub issue 329. A layer with a `[plane]` in place of its keys is a level plane covered with the picture. The perspective view, or the camera, makes its lines each frame, from the horizon to the window's edge.

```toml
format = "gp-line-layer 2"
name = "floor"
art = "pieces/floor.png"

[plane]
size = [512, 256]
height = 0
along = 64
across = 128
```

`height` is over the ground, as a body's is, and left out it is the ground. Under the camera's height the plane is a floor, over it a ceiling. A camera moved up or down moves the plane's lines and the feet on it together. `along` is how many steps of distance the picture's height covers, and `across` how many steps across its width covers. It repeats past that, both ways, from edge to edge of the window.

The picture lies on the ground as a map does, seen from the camera (GitHub issue 358). Its bottom row is at distance 0 and its top row at the far end of `along`, for a ceiling too. Its middle column is at 0 across, with its left side to the left. One drawn the other way up has its near end at the horizon, where it shows as specks.

`size` is the picture's own, 4096 a side at most; `gp theme build` refuses one that is not the file's.

Each line is the plane at the middle of its row, so a foot on the plane is within half a game pixel of the line of its distance. A row holds one line for each time the picture is across it. Where that would be more than 64 times, near the horizon, the picture is drawn twice as wide until it is not. Copies overlap by up to a pixel of the picture and a sixteenth of a game pixel, so a see-through picture can show its seams.

A plane is behind every lane and takes no `lane`, `distance` or keys. Planes are painted over the room's pieces that have no lane, and under the layers with keys. The build refuses a plane under a view with no camera, or at a perspective view's own height.

The two painters give a layer's line, with keys or a plane's, the same rows and place and smooth it alike (GitHub issue 347): across, and down from the top edge of the picture's row to its bottom one, so at a large-art scale it goes over into the rows beside it. The ends of a line, and of each copy of a plane's picture, are on whole canvas pixels, so nothing behind shows between two copies. They are held to the tolerance of "The two painters", and measured below ("a floor", "a layer with keys"). Until then the tools took the nearest pixel, up to 165 of 255 apart from the page and 19 on average.

### A plane that turns

GitHub issue 341. A plane with a `[plane.turn]` is seen as if the camera had turned to the right on the spot. The ground then runs along any slant of the picture and not along its rows.

```toml
format = "gp-line-layer 3"
name = "ground"
art = "pieces/ground.png"

[plane]
size = [1024, 1024]
along = 512
across = 512

[plane.turn]
by = "x"
circle = 400
```

`by` is a whole number, or the name of a field, read of the first body on the stage that has it. A plane whose field no body has is not turned. `circle` is how much of it is a whole turn: 360 for degrees. Only the plane turns: the view still puts every body where it did, so a body that must stay on its spot of a turned ground needs [a camera that turns](#a-camera-that-moves-and-turns). Under one the build refuses this `turn`: the camera turns the plane itself. `scripts/web/aim.sh` builds a scratch theme, `spin`, whose ground turns as the ball is rolled.

A line of it is a point of the picture and two steps, `gp_present::place::Slant`: `[row, x, y, dx, dy, ex, ey, off]`, in 65536ths of a picture's pixel. `x, y` is what the left end of the row's middle shows, `dx, dy` the step for a game pixel to the right, and `ex, ey` the step for one down inside the row, which a large-art scale draws. A step across along the picture's row, with a scale and a shift, is a keyed layer's line (`gp_present::place::level`). `Perspective::turned` makes a plane's lines in whole numbers, and any other lines of this form are drawn too: a horizon that tilts is lines whose steps differ. `off` is how many rows the line's middle is under the horizon, in 65536ths: `t` rows down from the middle the step across is `s = off / (off + t)` times `dx, dy`, and the left end is `t s` times `ex, ey` on, the step down at the left end. With an `off` of 0, as a keyed layer's line in this form has, the steps are the same all through the line.

The picture repeats both ways without end, with no seam. At a large-art scale each of a line's rows of pixels has the plane's own steps, so what runs away from the camera has no stairs one game pixel high (GitHub issue 365): the lines are the ones [a camera](#a-camera-that-moves-and-turns) that stands there has.

Near the horizon a pixel goes over many of the picture's, and the four nearest alone flicker as the camera moves. There both painters sample a smaller copy of the picture (GitHub issue 360). For each of the canvas's rows, and for the picture's two ways by themselves, the picture is halved until a canvas pixel goes over 1.4 of its pixels at most (1.5 until GitHub issue 407; "The two painters" says why). A copy's pixel is the average of what it stands on, in whole numbers, so both painters have the same copies (`halved` in each). So fine detail far off goes over into its average colour. On a picture of single random pixels under a camera that moves, the six rows under the horizon changed by 70 of 255 a frame at a scale of 1 and now change by less than 1. A copy is made the first time it is seen: in installed Chrome on a Mac the first ones took about 70 ms in all for a picture 1024 a side and about half a second for one 4096 a side, once, as the ground is first drawn. A plane with no `turn`, under a view whose camera does not move, has no copies.

The tools sample the four nearest pixels, wrapped round. The page fills each row with the picture, or its copy, as a repeated pattern under that row's matrix. The two are the same to the tolerance of "The two painters", which `scripts/web/page/ground.test.mjs` holds on the tools' pictures that `crates/gp-look/tests/ground.rs` keeps. Measured as there on 2026-12-26 (GitHub issue 407), on a made-up picture of 40 by 24 pixels:

| Case | Scale | Pixels | Shell: differ | Shell: most | Shell: mean | Chrome: differ | Chrome: most | Chrome: mean |
|---|---|---|---|---|---|---|---|---|
| turn 0 | 1 | 1440 | 165 | 6 | 0.21 | 47 | 1 | 0.03 |
| turn 30 | 1 | 1440 | 122 | 1 | 0.08 | 71 | 1 | 0.05 |
| turn 30 | 3 | 12960 | 1016 | 1 | 0.08 | 482 | 1 | 0.04 |
| turn 90 | 1 | 1440 | 107 | 1 | 0.07 | 65 | 1 | 0.05 |
| turn 215 | 1 | 1440 | 118 | 1 | 0.08 | 61 | 1 | 0.04 |
| tilted | 1 | 1440 | 102 | 1 | 0.07 | 40 | 1 | 0.03 |
| tilted | 3 | 12960 | 941 | 1 | 0.07 | 362 | 1 | 0.03 |
| see-through, half as strong | 1 | 1440 | 109 | 1 | 0.08 | 66 | 1 | 0.05 |
| see-through, half as strong | 3 | 12960 | 848 | 1 | 0.07 | 473 | 1 | 0.04 |
| a keyed layer's lines in this form | 1 | 1440 | 74 | 1 | 0.05 | 48 | 1 | 0.03 |
| a keyed layer's lines in this form | 3 | 12960 | 654 | 1 | 0.05 | 450 | 1 | 0.03 |
| leaning 17 | 1 | 1708 | 205 | 2 | 0.12 | 197 | 1 | 0.12 |
| leaning 17 | 3 | 15250 | 1359 | 2 | 0.09 | 1282 | 1 | 0.08 |
| leaning -35 | 1 | 1746 | 206 | 1 | 0.12 | 178 | 1 | 0.10 |
| leaning down | 1 | 1920 | 99 | 1 | 0.05 | 70 | 1 | 0.04 |
| leaning see-through | 1 | 1707 | 1399 | 2 | 0.82 | 392 | 1 | 0.23 |
| leaning see-through | 3 | 15250 | 13390 | 2 | 0.88 | 2549 | 1 | 0.17 |
| a floor | 1 | 1440 | 38 | 1 | 0.03 | 27 | 1 | 0.02 |
| a floor | 3 | 12960 | 463 | 1 | 0.04 | 227 | 1 | 0.02 |
| a layer with keys | 1 | 1428 | 68 | 1 | 0.05 | 19 | 1 | 0.01 |
| a layer with keys | 3 | 12846 | 694 | 1 | 0.05 | 348 | 1 | 0.03 |
| a see-through floor | 1 | 1440 | 26 | 1 | 0.02 | 12 | 1 | 0.01 |
| a see-through floor | 3 | 12960 | 243 | 1 | 0.02 | 96 | 1 | 0.01 |

A plane seen by a camera that leans is painted level on a sheet of its own, as large as the window turned back, and the sheet is then turned as one picture, in both painters. A line turned by itself would have its own edges smoothed, each painter its own way.
A whole screen of 240 turned lines, a 1024 by 1024 picture, the ground turning on every frame. The page's time is a whole frame of the scratch game, its step and its paint, with the canvas made to finish by reading a pixel back; the game held 60 frames a second at each scale. The tools' is `cargo test --release -p gp-look --lib -- --ignored --nocapture --test-threads=1 frame_time`, beside the same screen of level lines, measured again on 2026-12-24.

| Scale | Canvas | The page | The tools | The tools, level lines |
|---|---|---|---|---|
| 1 | 256 by 240 | 1.0 ms | 0.4 ms | 0.3 ms |
| 4 | 1024 by 960 | 3.2 ms | 6.1 ms | 4.8 ms |
| 6 | 1536 by 1440 | 6.1 ms | 13.5 ms | 10.7 ms |

A ground is one picture, up to 4096 a side. The games repo's limit of 1 MiB a file does not bind it: a theme's `.png` is in Git LFS, and what is committed is a pointer of about 130 bytes. A page's file may be 25 MiB at most, and the person who plays downloads it. Pictures side by side are not one ground: a plane has one picture, and repeats it.

## The data layer

`GAME/data/SET.toml` is the one place a port's theme work names the board. A theme never reads it by itself: the theme's build plan names the set (`data = "SET"` in `[build]` of `theme.toml`), and `gp theme build` makes art.txt's `pic` lines from the actors' poses and the set's pictures. The plan's entry `poses ACTOR` places an actor's lines; with no entry they come last. The theme's own lines (art.txt's head, `limit`, the scenes, the made-from head) are records in `[build]` too, placed by the entries `head`, `limit` and `scenes` ([theme-build.md](theme-build.md), "The theme's own records").

```toml
format = "gp-data 1"
set = "mosshop"

[[body]]
name = "player"

[[body.pose]]
name = "stand"
builds = ["frame-1-0.png"]

[[room]]
name = "start"
screen = "level-main.png"
```

A room's `screen` is the name of one of the game's pictures: `level-NAME.png` for a game made here, the board's slot for a port. A piece, a plane or a line layer on a screen the game has no picture of is never drawn, and `gp theme look check` names the screen (GitHub issue 412).

The same actors build on another set with no change to their records (`crates/gp-cli/tests/format_v1_mosshop.rs`). Moss Hop's own data layer is `templates/mosshop/data/mosshop.toml`.

### A pose named by its picture in the model

GitHub issue 390. A game made here has no names of its own for its pictures: gp numbers them `frame-N` by the model, the bodies in order, each one's states and their clips in order, a picture drawn twice counted once. The names are `frame-N-S.png`, `S` the palette set of the level's sprites. A body or a state with no sprite is counted too: it is drawn as a plain box, `frame-N.png`, and two boxes of one size and role are one picture (GitHub issue 358). So a script that counts the pictures counts it. A clip or a state added to the model moves every number after it. So a pose may say which picture of its body's entity it is, in place of the number:

```toml
[[body.pose]]
name = "tall"
of = "state.full.clip0.0"
```

`of` is the picture's name as the kit and the sprite tools give it: `base` and `clipC.F` for an entity with no machine, `state.NAME` and `state.NAME.clipC.F` for one with a machine (clip `C` of the state's sprite, frame `F`). The entity is the body's `entity`, else its name. `gp theme build` builds the game and fills in the pictures each time it reads the layer, so no number is kept. A pose that gives both `of` and `builds` is refused when they part, with both; one that names a picture its entity hasn't got is told which it has.

`gp theme data GAME` writes the layer (`crates/gp-theme-cli/src/theme_data.rs`). For a game with none it makes one, a body an entity and a pose a picture. For a game with one it turns each pose's `builds` into the `of` that names those pictures and leaves every other line and comment; a pose whose pictures are no one picture of its entity keeps its numbers and is listed. Without `--write` it says what it would do. A port's layer names the board's own pictures, which don't move, and has no need of it.

On 2026-12-24 a game's layer had two poses of one body the wrong way round after a clip was added ahead of them. The model check, the game's baselines, `gp theme actor check` and `gp theme build --check` all passed, and the owner found it by playing.

A body may also hold the board's names a version 1 actor held: `sprites`, `shares`, and for each of the actor's figures (`[[body.figure]]`, by the figure's name) its `anchors` and the sprites each input looks for (`[[body.figure.input]]` with `build` or `builds`). `gp theme build` gives a version 2 actor its body's names back before it makes the actor's lines, so they are the lines it made at version 1.

## Moving a theme

`gp theme migrate GAME THEME --data SET` moves what is structured to format v1. Without `--write` it lists and writes nothing.

- Pictures and recipes: each pose's and element's record is the one picture record (the command's first step, as before).
- Verdicts: the stores from before the verdict type go to `THEME-src/verdicts.jsonl` (`gp theme verdict migrate`).
- Actors: each version 1 actor becomes a version 2 actor. Its body is its own name. The board's names it held go to that body in `GAME/data/SET.toml`. Its identity, pictures, depth, figures, frames and slots stay on it.
- An actor's blocks: each line of its `[[art]]`, `[[made_from]]` and `[[frame_checks]]` blocks the records can say becomes a pose or an entry of one (GitHub issue 305). A `pic` line is a pose, named by its picture's file. `timed`, `also`, `#+ with`, `#+ when` and `#+ recolor` lines go on the pose of the same picture. A `cell`, `fit` or `placed` line goes on the poses it names, and a frame check on its pose. A `kept`, `not placed` or `placed ... with` line goes on the pose of its picture (GitHub issue 307). Notes go with the line after them, in every block. Migrate builds the moved actor again. It keeps an art line only where it builds the same line. It keeps a made-from line where the build makes the same facts, a frame check where it makes the same check, and a note where the build writes it again.
- An actor's own lines (GitHub issue 306): an `#+ on SCREEN... [x=A-B] pic` line is a pose with `on`, its rooms the screens as read. A `#+ mask_sprite` line goes on the poses of its pictures. An `#+ under` line, or an `#+ on ... under` line, is an `[[under]]` entry, and the body takes its entity. A `-0` offset keeps its sign.
- Not moved: a line no record says. Each is listed by record, block and line, with why. An actor's `mask_sprite` or `under` line a pose's line follows is not moved, nor a second `mask_sprite` line, nor an `on` line whose screen the data layer lists as a room with other screens. A room's blocks are listed with their line count, and its record is left as it is.
- The build plan: `[build]` names the data layer (`data = "SET"`). Each actor's first `actor NAME` entry becomes `poses NAME`, and later entries of it are dropped. An actor with no pose and no note loses its entries. Each change is listed.

With `--write` a moved actor's file no longer has its blocks. They stay in git's history only. Then `gp theme build --check` passes, or names what is left. The test is `crates/gp-cli/tests/format_v1_migrate_mosshop.rs`: a made-up version 1 theme on Moss Hop moves, builds the same art.txt and passes the look check with no hand edit.

## What an older gp does

A gp from before format v1 reads `gp-actor 1` and `gp-room 1` only. It refuses a version 2 actor or room by name ("a version this gp does not read ... a newer gp wrote it") and never reads it as something else. It does not know the kinds `gp-view`, `gp-line-layer` and `gp-data`, and reads none of their files. It refuses a `theme.toml` whose `[build]` has `data`, since it knows no such field.

This gp reads both versions. A version 1 record stays version 1 when it is written again, until it holds a version 2 field.

## How it is drawn

`gp theme build` writes the records into art.txt as lines both painters read: the page's and the tools'. The build plan names the view (`view = "NAME"` in `[build]`, the file `views/NAME.toml`). A theme with pieces or per-line layers and no view is refused.

| Line | Says |
|---|---|
| `#+ view flat` | The theme is drawn by place |
| `#+ view oblique OX OY AX AY CX CY UX UY more\|less\|board LANE...` | An oblique view: the origin, the steps along, across and up, which end is nearer, and the lanes back to front |
| `#+ view perspective VX VY FOCAL HEIGHT EYE more\|less [CENTRE]` | A camera: the vanishing point, how far off a thing has its own size, how high and where it is, which end is nearer, and the number across that is straight ahead for a place that says its own (`across:`; left out, 0; a gp from before it passes over a line that has it) |
| `#+ view camera VX VY FOCAL CIRCLE ACROSS ALONG HEIGHT HEADING PITCH ROLL` | A camera that moves and turns: the point straight ahead, how far off a thing has its own size, how much is a whole turn, and where it is and how it is turned. Each of the last six is a number, `counter:NAME` or `field:NAME` |
| `#+ track LANE ACROSS` | A lane of either camera's |
| `#+ view radial OX OY START AX AY UX UY CIRCLE` | Lanes round a centre: the centre, how far out distance 0 is, a step out across the window and down it, a step up, and how much is a whole turn |
| `#+ ray LANE ANGLE` | A lane of a radial view |
| `#+ turned PICTURE...` | The bodies showing these pictures are turned with their lane, under a radial view |
| `#+ drawn_over PICTURE...` | Bodies with no place on purpose, for the check |
| `#+ board_lane N OX OY AX AY UX UY` | The game's own lane N, for the check |
| `#+ lane N OX OY AX AY UX UY more\|less` | Lane N: its origin on the screen, a step along it, a step up, and which end is nearer |
| `#+ place PICTURE LANE DISTANCE HEIGHT` | Where the body showing this picture of the game's is. Each is a number, `x` or `y` (the body's own place) or `field:NAME`. A lane may be `counter:NAME`, or `band:FROM:START:STEP:LANE,LANE...` with `x`, `y` or `field:NAME` as FROM. In place of a lane, `across:` with one of these is how far across a camera's world it is, and then each of the three may be `counter:NAME`, that counter's own number |
| `#+ faces PICTURE FROM CIRCLE` | Which way the body showing this picture faces: a number, `x`, `y`, `field:NAME` or `counter:NAME`, and how much of it is a whole turn |
| `#+ angle PICTURE DEGREES ART W H DX DY [flip]` | Its picture from `DEGREES` round it, drawn when it is the nearest |
| `#+ piece SCREEN NAME ART W H X Y LANE DISTANCE over\|under [a b c d e f] [sets=A,B]` | A room's piece on each screen the data layer gives its room. Lane `-` is behind every lane. With `sets=`, on those ROM sets only |
| `#+ piece_turned SCREEN NAME` | The piece is turned with its lane, under a radial view |
| `#+ piece_base SCREEN NAME X1 Y1 X2 Y2 TALL` | The line the piece stands on, from its own top left, and how tall it is over it, under a radial view |
| `#+ view_cuts SCREEN...` | The screens of version 1 rooms: they keep their cut rules and are not drawn by place |
| `#+ room_place CLASS LANE DISTANCE over\|under [unplaced]` | In a `#+ room` block: the class's cells stand at a place. The room is drawn again over them in depth order (GitHub issue 307) |
| `#+ plane SCREEN NAME ART W H HEIGHT ALONG ACROSS [turn FROM CIRCLE]` | A plane the camera sees, on one screen of its room: its picture and that picture's size, how high it is, and how many steps the picture covers along and across. With `turn`, how far it is turned: a number or `field:NAME`, and how much of it is a whole turn |
| `#+ line_layer SCREEN NAME ART LANE DISTANCE` | A per-line layer; screen `-` is every screen |
| `#+ line_key NAME ROW SRC SCALE SHIFT` | One key of the last `line_layer` of that name above it: a layer of a room with several screens has its line and its keys for each |
| `#+ far_layer SCREEN NAME ART W H X Y ALONG ACROSS REPEAT STAND [turn HEADING PITCH]` | A picture that slides with the level's camera at a rate of its own ([theme.md](theme.md#far-layers)). Its record is `[[build.far_layer]]`; with a `lane` it is sorted on that lane as a per-line layer is, and with none it needs no view |
| `#+ sky SCREEN [X Y W H]` | Where the game's own picture of a level is sky, clear for the far layers behind it ([theme.md](theme.md#far-layers)) |
| `#+ transform PICTURE a b c d e f` | The transform of the pose showing this picture |

A place reads the body's `x`, `y` or another field, and a lane may read a counter, as each number of a place with an `across` may. A field or counter the frame can't read leaves the body drawn in its turn.

Depth. The frame holds the placed bodies, the pieces and the layers in paint order, farthest first. An actor is on its side of each piece by their places, whichever the game lists first. A body with no place is drawn after, as before. Cells of a room that stand at a place (`#+ room_place`) are sorted with them: each is the room drawn again, cut to the cells. One that says `unplaced` has the bodies with no place drawn just before it, so it hides them too.

The cut rules. A theme with a view draws no `#+ room_front`. Depth is by place alone. A screen `#+ view_cuts` names is the exception: it keeps its cut rules and is drawn as a theme with no view (GitHub issue 305). A `mask_sprite` holds on every screen, a screen drawn by place too (GitHub issue 306).

A screen of pieces. On a screen a placed piece names, the board's screen is not drawn under the pieces.

A piece laid by cells makes today's `#+ room` lines, so it is drawn as those lines always were ([room.md](room.md), "Laid by cells"). With a lane it makes a `#+ room_place` line too, and its cells stand at its place.

## A piece laid by cells with a place

GitHub issue 307. A piece laid by cells is drawn with the room, behind every lane. With a `lane` its cells also stand at a place: `lane`, `distance` and `over_actors`, as a placed piece takes them. The room is drawn again over its cells in depth order with the bodies that have a place. So a wall laid by cells is drawn over a body behind it. A body in front of it is drawn over the wall. What is drawn again is the room on those cells: the piece's own picture and every piece laid there.

A piece laid by cells with a lane and no `art` lays nothing. It stands its cells at its place, and needs no picture. Its class may be any cells, a box of them too.

`over_unplaced = true` puts the bodies with no place behind it. They are drawn just before it. Left out, they are drawn after every placed thing.

A version 1 `#+ room_front C0 R0 C1 R1` box draws the room again over every body in its cells. To say it in a version 2 room:

1. In the data layer, give the room a class of the box's cells: `cols = ["C0-C1"]` and `rows = ["R0-R1"]`. A room with several boxes may have one class for all of them.
2. In the room, add a piece laid over that class with no `art`. Put it on the view's front lane (the last one it lists) at a distance nearer than any body takes. Give it `over_actors = true`.
3. Add `over_unplaced = true` when a body with no place may stand in the box. Every body drawn from the board's own picture has no place.

```toml
[[piece]]
name = "door-post"
cells = "door-post"
lane = 3
distance = 9999
over_actors = true
over_unplaced = true
```

builds `#+ room_place door-post 3 9999 over unplaced` in the room's block. On a lane whose nearer end is `less`, a nearer distance is a smaller number. The room is then drawn again over the box after every body, and the picture is the box's. The test is `board::tests::a_front_box_said_as_cells_at_a_place_paints_the_same`: a box and the same box said as cells at a place give the same draws on the tools' painter, one body with a place and one with none. A body's fading ghost is drawn before such a piece, so it is hidden too.

On a screen not drawn by place, a `#+ room_place` line draws nothing. A theme with no view, and a room with no such piece, paint as before.

A transform. A draw with one is turned about the middle of its box, and the two painters agree on it to the tolerance under "The two painters". With the identity, or none, a draw is painted by the same steps as before, so its pixels are the same.

A per-line layer. "The same" in the two painters means this: each line draws the same row of the picture over the same rows and columns of the screen, to within one image pixel at either end, and its pixels are the same to the tolerance under "The two painters", as a turned plane's are ("A plane").

An older gp passes over each of these lines and draws the theme's `pic` lines in the game's order.
