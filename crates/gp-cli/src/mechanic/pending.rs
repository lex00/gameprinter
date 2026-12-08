//! The pending page's routes (GitHub issue 240; docs/mechanic-page.md,
//! "The pending page"): what of a theme waits for the owner's verdict, as
//! `gp theme pending` lists it (crate::theme_pending), with the address of
//! each picture on the routes the pose editor already has.
//!
//! | Route (`?look=THEME`) | What |
//! |---|---|
//! | `GET api/pending` | The list: its counts and groups, newest first, each pose with its original, its waiting pictures, its approved one, its size in the game and what an approval's paste would cut; each character's approved poses |
//! | `GET api/pending/cut/CELL/SHA.png` | What the paste would cut from a candidate: the figure on grey with the pixels it clears inside the figure in yellow |
//!
//! It reads only: the run folder, the theme's source folder and the
//! candidates' pictures. What a cut counts is kept in memory by the
//! candidate and the ground, since the page asks every 3 seconds.

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::Mutex;

use gp_mcp::pose;
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use super::http::{Request, Response};
use crate::theme_pose_sheet::Cut;
use gp_evidence::Paths;

/// The grey a cut is drawn on, the sheet's.
const GREY: [u8; 4] = [40, 40, 46, 255];
/// The pixels the cut clears inside the figure.
const CLEARED: [u8; 4] = [255, 214, 0, 255];

/// What each candidate's cut counts, by its sha256 and the ground it was
/// sent on.
static CUTS: Mutex<BTreeMap<String, Cut>> = Mutex::new(BTreeMap::new());

/// A name as it goes in an address: letters, digits, `-`, `_` and `.` as
/// they are, anything else by its bytes.
fn part(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// The ground a pose is sent on, as the paste reads it.
fn sent(run: &Path, cell: &str) -> [u8; 3] {
    gp_mcp::layers::ground_of(run, cell).unwrap_or(gp_mcp::layers::GROUNDS[0].1)
}

/// What the paste would cut from a candidate, kept once counted.
fn cut_of(run: &Path, cell: &str, sha: &str) -> Option<Cut> {
    let key = format!("{sha}:{:?}", sent(run, cell));
    let mut cuts = CUTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(c) = cuts.get(&key) {
        return Some(*c);
    }
    let img = Rgba::load(&pose::picture(run, cell, sha)).ok()?;
    let c = Cut::of(run, cell, &img);
    cuts.insert(key, c);
    Some(c)
}

/// The candidate with its ground cut as an approval's paste cuts it: the
/// figure over grey, and the pixels cleared that the flood from the edges
/// can't reach through other cleared pixels, ground the figure shuts in,
/// in yellow.
pub(crate) fn cut_picture(run: &Path, cell: &str, img: &Rgba) -> Rgba {
    let g = crate::theme_fit::clear_ground(img, Some(sent(run, cell)));
    let (w, h) = (img.width, img.height);
    if (g.img.width, g.img.height) != (w, h) {
        return g.img;
    }
    let at = |x: u32, y: u32| (y * w + x) as usize;
    let cleared: Vec<bool> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| img.get(x, y)[3] >= 128 && g.img.get(x, y)[3] < 128)
        .collect();
    let mut reached = vec![false; cleared.len()];
    let mut todo = VecDeque::new();
    for y in 0..h {
        for x in 0..w {
            if (x == 0 || y == 0 || x + 1 == w || y + 1 == h) && cleared[at(x, y)] {
                reached[at(x, y)] = true;
                todo.push_back((x, y));
            }
        }
    }
    while let Some((x, y)) = todo.pop_front() {
        let near = [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ];
        for (nx, ny) in near {
            if nx < w && ny < h && cleared[at(nx, ny)] && !reached[at(nx, ny)] {
                reached[at(nx, ny)] = true;
                todo.push_back((nx, ny));
            }
        }
    }
    let mut out = Rgba::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let i = at(x, y);
            let p = g.img.get(x, y);
            let c = if cleared[i] && !reached[i] {
                CLEARED
            } else {
                let a = u32::from(p[3]);
                let mut c = GREY;
                for k in 0..3 {
                    c[k] = ((u32::from(p[k]) * a + u32::from(GREY[k]) * (255 - a)) / 255) as u8;
                }
                c
            };
            out.set(x, y, c);
        }
    }
    out
}

/// The list as the page reads it: `gp theme pending`'s JSON with each
/// picture's address and each candidate's cut.
pub(crate) fn view(run: &Path, src: Option<&Path>, game: &str, theme: &str) -> Value {
    let p = crate::theme_pending::list(run, src);
    let mut v = crate::theme_pending::to_json(&p, game, theme);
    let q = format!("?look={}", part(theme));
    let pose_url = |cell: &str, what: &str| format!("api/poses/{}/{what}{q}", part(cell));
    for g in v["groups"].as_array_mut().into_iter().flatten() {
        let context: Vec<Value> = g["approved"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|c| json!({"cell": c, "picture": pose_url(c, "thumb.png")}))
            .collect();
        g["context"] = json!(context);
        for x in g["poses"].as_array_mut().into_iter().flatten() {
            let cell = x["cell"].as_str().unwrap_or_default().to_owned();
            x["original"] = json!(pose_url(&cell, "original.png"));
            x["game_size"] = json!(pose::original_size(run, &cell).map(|[w, h]| [w / 4, h / 4]));
            if let Some(sha) = x["approved"]["sha256"].as_str().map(str::to_owned) {
                x["approved"]["picture"] = json!(pose_url(&cell, &format!("{}.png", part(&sha))));
            }
            for i in x["items"].as_array_mut().into_iter().flatten() {
                let sha = i["sha256"].as_str().unwrap_or_default().to_owned();
                i["picture"] = json!(pose_url(&cell, &format!("{}.png", part(&sha))));
                if let Some(c) = cut_of(run, &cell, &sha) {
                    let mut cut = c.json();
                    cut["large"] = json!(c.large());
                    if c.large() {
                        cut["picture"] = json!(format!(
                            "api/pending/cut/{}/{}.png{q}",
                            part(&cell),
                            part(&sha)
                        ));
                    }
                    i["cut"] = cut;
                }
            }
        }
        for x in g["elements"].as_array_mut().into_iter().flatten() {
            let id = part(x["id"].as_str().unwrap_or_default());
            if x["approved"].is_object() {
                x["approved"]["picture"] = json!(format!("api/elements/{id}/shipped.png{q}"));
            }
            for i in x["items"].as_array_mut().into_iter().flatten() {
                let sha = part(i["sha256"].as_str().unwrap_or_default());
                i["picture"] = json!(format!("api/elements/{id}/{sha}.png{q}"));
                i["built"] = json!(format!("api/elements/{id}/built/{sha}.png{q}"));
            }
        }
    }
    v
}

/// The routes on a run folder and a source folder. `rest` is the path
/// after `/api/pending`.
pub(crate) fn route_in(
    run: &Path,
    src: Option<&Path>,
    game: &str,
    theme: &str,
    rest: &str,
) -> Response {
    let parts: Vec<&str> = rest
        .trim_start_matches('/')
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    match parts[..] {
        [] => Response::json(&view(run, src, game, theme)),
        ["cut", cell, file] if file.ends_with(".png") => {
            let sha = file.trim_end_matches(".png");
            if sha.is_empty() || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Response::error(404, &format!("{cell} has no candidate {sha}"));
            }
            match Rgba::load(&pose::picture(run, cell, sha)) {
                Ok(img) => Response::bytes("image/png", cut_picture(run, cell, &img).png()),
                Err(_) => Response::error(404, &format!("{cell} has no candidate {sha}")),
            }
        }
        _ => Response::error(404, "no such pending route"),
    }
}

/// `GET api/pending?look=THEME` and the cut's picture, on the home's run
/// folder of the theme and its source folder in the games checkout.
pub(crate) fn route(paths: &Paths, game: &str, req: &Request) -> Response {
    let Some(theme) = req.param("look").filter(|t| !t.is_empty()) else {
        return Response::error(400, "say which theme's pending pictures (?look=THEME)");
    };
    if !super::name_ok(theme) || !super::name_ok(game) {
        return Response::error(400, "that is no theme's name");
    }
    if !matches!(req.method.as_str(), "GET" | "HEAD") {
        return Response::error(404, "no such pending route");
    }
    let run = pose::run_dir(&paths.home, game, theme);
    let src = crate::theme_pose::src_of(game, theme, None);
    route_in(
        &run,
        src.as_deref(),
        game,
        theme,
        &req.path["/api/pending".len()..],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(run: &Path, src: &Path, rest: &str) -> (u16, Vec<u8>) {
        let r = route_in(run, Some(src), "agame", "alook", rest);
        (r.status, r.body)
    }

    /// The route gives the list `gp theme pending` gives, with each
    /// picture's address on the pose and element routes, each candidate's
    /// cut, the game size and each character's approved poses; the cut's
    /// picture marks the ground a figure shuts in.
    #[test]
    fn the_route_gives_the_list_with_its_pictures() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = crate::theme_pending::tests::made_up(d.path());
        let (st, body) = get(&run, &src, "");
        assert_eq!(st, 200);
        let v: Value = serde_json::from_slice(&body).unwrap();
        let want = crate::theme_pending::to_json(
            &crate::theme_pending::list(&run, Some(&src)),
            "agame",
            "alook",
        );
        assert_eq!(v["counts"], want["counts"]);
        assert_eq!(v["groups"].as_array().unwrap().len(), 3);
        let guest = &v["groups"][2];
        assert_eq!(guest["name"], "guest");
        assert_eq!(
            guest["context"],
            json!([
                {"cell": "Y02", "picture": "api/poses/Y02/thumb.png?look=alook"},
                {"cell": "Y03", "picture": "api/poses/Y03/thumb.png?look=alook"},
            ])
        );
        let y01 = &guest["poses"][0];
        assert_eq!(y01["original"], "api/poses/Y01/original.png?look=alook");
        let sha = y01["items"][1]["sha256"].as_str().unwrap();
        assert_eq!(
            y01["items"][1]["picture"],
            format!("api/poses/Y01/{sha}.png?look=alook")
        );
        // A flat square is all ground to the paste: nothing is left, and
        // nothing is cut inside a figure.
        assert_eq!(y01["items"][1]["cut"]["figure"], 0);
        assert_eq!(y01["items"][1]["cut"]["pockets"], 0);
        assert_eq!(y01["items"][1]["cut"]["large"], false);
        assert!(y01["items"][1]["cut"].get("picture").is_none());
        let y02 = &guest["poses"][1];
        let picked = y02["approved"]["sha256"].as_str().unwrap();
        assert_eq!(
            y02["approved"]["picture"],
            format!("api/poses/Y02/{picked}.png?look=alook")
        );
        let keg = &v["groups"][0]["elements"][0];
        assert_eq!(
            keg["approved"]["picture"],
            "api/elements/keg/shipped.png?look=alook"
        );
        let two = "2".repeat(64);
        assert_eq!(
            keg["items"][0]["picture"],
            format!("api/elements/keg/{two}.png?look=alook")
        );
        assert_eq!(
            keg["items"][0]["built"],
            format!("api/elements/keg/built/{two}.png?look=alook")
        );

        // A figure with a pocket of the ground in it: the paste clears the
        // pocket, and the cut's picture has it in yellow and the ground
        // round the figure grey.
        let f = d.path().join("pocket.png");
        let mut img = Rgba::new(64, 64);
        img.pixels.fill([249, 47, 239, 255]);
        for y in 8..56 {
            for x in 8..56 {
                let inside = (16..32).contains(&x) && (16..32).contains(&y);
                img.set(
                    x,
                    y,
                    if inside {
                        [247, 66, 208, 255]
                    } else {
                        [40, 30, 90, 255]
                    },
                );
            }
        }
        std::fs::write(&f, img.png()).unwrap();
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: "Draw him.",
            refs: vec!["orig".into()],
        };
        let sha = pose::add_candidate(&run, "Y01", &f, &made).unwrap().sha256;
        let (_, body) = get(&run, &src, "");
        let v: Value = serde_json::from_slice(&body).unwrap();
        let guest = v["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["name"] == "guest")
            .unwrap();
        let cut = &guest["poses"][0]["items"][2]["cut"];
        assert_eq!(cut["pockets"], 256);
        assert_eq!(cut["large"], true);
        let url = format!("api/pending/cut/Y01/{sha}.png?look=alook");
        assert_eq!(cut["picture"], url);
        let (st, png) = get(&run, &src, &format!("/cut/Y01/{sha}.png"));
        assert_eq!(st, 200);
        let pic = Rgba::from_png(&png).unwrap();
        assert_eq!(pic.get(20, 20), CLEARED);
        assert_eq!(pic.get(2, 2), GREY);
        assert_eq!(pic.get(10, 10), [40, 30, 90, 255]);
        assert_eq!(get(&run, &src, "/cut/Y01/nothex.png").0, 404);
        assert_eq!(
            get(&run, &src, &format!("/cut/Y01/{}.png", "f".repeat(64))).0,
            404
        );
        assert_eq!(get(&run, &src, "/other").0, 404);
    }

    /// The route wants a theme by a name a folder may have.
    #[test]
    fn the_route_wants_a_theme() {
        let d = tempfile::tempdir().unwrap();
        let paths = Paths {
            store: d.path().join("store"),
            roms: d.path().join("roms"),
            home: d.path().to_owned(),
        };
        let req = |q: &[(&str, &str)]| Request {
            method: "GET".into(),
            path: "/api/pending".into(),
            query: q
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            ..Request::default()
        };
        assert_eq!(route(&paths, "agame", &req(&[])).status, 400);
        assert_eq!(
            route(&paths, "agame", &req(&[("look", "../x")])).status,
            400
        );
        let r = route(&paths, "agame", &req(&[("look", "alook")]));
        assert_eq!(r.status, 200);
        let v: Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(v["groups"], json!([]));
    }
}
