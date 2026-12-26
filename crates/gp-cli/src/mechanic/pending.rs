//! The pending page's routes (GitHub issue 240; docs/mechanic-page.md,
//! "The pending page"): what of a theme waits for the owner's verdict, as
//! `gp theme pending` lists it (crate::theme_pending), with the address of
//! each picture on the routes the pose editor already has.
//!
//! | Route (`?look=THEME`) | What |
//! |---|---|
//! | `GET api/pending` | The list: its counts and groups, newest first, each pose with its original, its waiting pictures, its approved one, its size in the game and what an approval's paste would cut; each character's approved poses |
//! | `GET api/pending/cut/CELL/SHA.png` | What the paste would cut from a candidate: the figure on grey with the pixels it clears inside the figure in yellow |
//! | `GET api/pending/refit/SHA.png` | A refit round's picture, old or new, as the run keeps it |
//! | `POST api/pending/refit` | `{"id", "kind": "approved" or "sent_back", "words"}`: the owner's verdict on a refit round (crate::theme_pending::refits); an approval writes its new pictures into the theme, refused with nothing written when the theme's picture changed since |
//! | `GET api/pending/clip/CELL/SHA` and under it | A clip's candidate as the page plays it: its pictures and their times (super::pending_clip) |
//! | `GET api/pending/fit/CELL/K.png` | The K-th picture the theme's fit made from CELL's picked candidate (a candidate's `fit`) |
//! | `POST api/pending/sent-back` | `{"cell" or "element", "sha256s", "words"}`: the owner sends the pictures back with their words, a line in `RUN/verdicts.jsonl` (crate::theme_verdicts); no call is made |
//! | `POST api/pending/keep-approved` | `{"cell" or "element", "sha256s", "seen_approved", "words"}`: KEEP APPROVED, the owner keeps what is approved and turns down the rounds made since that the page showed: a `[[turned_down]]` table in the record (the home's pose record and the source's copy with the same approval; an element's record in the games checkout) and a `kept_approved` line in `RUN/verdicts.jsonl`. It approves nothing and changes no picture. Refused, with nothing written, when the approved picture is not the one the page showed or a picture shown no longer waits |
//!
//! The GETs read only: the run folder, the theme's source folder and the
//! candidates' pictures. What a cut counts is kept in memory by the
//! candidate and the ground, since the page asks every 3 seconds. The
//! page's APPROVE posts to the approve route the pose editor posts to
//! (`api/poses/CELL/approve`) with `"by": "page"`, which keeps the verdict
//! there; an element's, on a candidate its record's steps built, posts to
//! the elements panel's own (`api/elements/ID/approve`, each element's
//! `approve`) the same way. The page has no SEND BACK (the owner's 2026-12-08 word: one
//! control is enough); the route takes one all the same, for a page or a
//! tool that sends it: the pose workspace's SEND BACK sends the candidate
//! it shows with the words in its box (GitHub issue 276). KEEP APPROVED, on a pose or an element approved
//! with rounds made since that nobody judged, posts to
//! `api/pending/keep-approved`.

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

/// The address of a pose's `what` on the pose routes; `q` is the page's
/// `?look=THEME`.
pub(super) fn pose_address(cell: &str, what: &str, q: &str) -> String {
    format!("api/poses/{}/{what}{q}", part(cell))
}

/// The addresses under a clip candidate's own (super::pending_clip): the
/// take's with "", a picture's or a video's with `/FILE`.
pub(super) fn address<'a>(cell: &str, sha: &str, q: &'a str) -> impl Fn(&str) -> String + 'a {
    let at = format!("api/pending/clip/{}/{}", part(cell), part(sha));
    move |more| format!("{at}{more}{q}")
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
    let own = crate::theme_fit::own_colours(run, cell);
    let g = crate::theme_fit::clear_ground(img, Some(sent(run, cell)), &own);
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
pub(crate) fn view(
    run: &Path,
    src: Option<&Path>,
    art: Option<&Path>,
    game: &str,
    theme: &str,
) -> Value {
    let mut p = crate::theme_pending::list(run, src);
    crate::theme_pending::with_rounds(&mut p);
    if let Some(art) = art {
        crate::theme_pending::with_fits(&mut p, art);
    }
    let mut v = crate::theme_pending::to_json(&p, game, theme);
    let q = format!("?look={}", part(theme));
    let pose_url = |cell: &str, what: &str| pose_address(cell, what, &q);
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
            x["approve"] = json!(pose_url(&cell, "approve"));
            x["game_size"] = json!(pose::original_size(run, &cell).map(|[w, h]| [w / 4, h / 4]));
            // A pose's clip (gp theme pose clip): its picture moves, and
            // each take plays from its own pictures (super::pending_clip).
            let clip = cell.starts_with("clip-");
            if clip {
                x["clip"] = json!(true);
            }
            // The pose in the other colour banks, as the game draws each
            // now (GitHub issue 247).
            let banks = x.get_mut("banks").and_then(Value::as_array_mut);
            for b in banks.into_iter().flatten() {
                let c = b["cell"].as_str().unwrap_or_default().to_owned();
                b["picture"] = json!(pose_url(&c, "thumb.png"));
            }
            // The theme's pictures fitted from a candidate, each by its
            // place in the cell's fit (GitHub issue 247).
            let fit_urls = |x: &mut Value| {
                let fit = x.get_mut("fit").and_then(Value::as_array_mut);
                for (k, f) in fit.into_iter().flatten().enumerate() {
                    f["picture"] = json!(format!("api/pending/fit/{}/{k}.png{q}", part(&cell)));
                }
            };
            if let Some(sha) = x["approved"]["sha256"].as_str().map(str::to_owned) {
                x["approved"]["picture"] = json!(pose_url(&cell, &format!("{}.png", part(&sha))));
                if clip {
                    x["approved"]["clip"] = json!(address(&cell, &sha, &q)(""));
                }
                fit_urls(&mut x["approved"]);
            }
            // Its rounds side by side: shown for a pose with more than one.
            match x.get_mut("rounds").and_then(Value::as_array_mut) {
                Some(rounds) if rounds.len() > 1 => {
                    for r in rounds {
                        let sha = part(r["sha256"].as_str().unwrap_or_default());
                        r["picture"] = json!(pose_url(&cell, &format!("{sha}.png")));
                    }
                }
                _ => {
                    x.as_object_mut().map(|o| o.remove("rounds"));
                }
            }
            for i in x["items"].as_array_mut().into_iter().flatten() {
                fit_urls(i);
                let sha = i["sha256"].as_str().unwrap_or_default().to_owned();
                i["picture"] = json!(pose_url(&cell, &format!("{}.png", part(&sha))));
                if clip {
                    i["clip"] = json!(address(&cell, &sha, &q)(""));
                }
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
            // The elements panel's own approve route: one way to approve.
            x["approve"] = json!(format!("api/elements/{id}/approve{q}"));
            if x["approved"].is_object() {
                x["approved"]["picture"] = json!(format!("api/elements/{id}/shipped.png{q}"));
            }
            for i in x["items"].as_array_mut().into_iter().flatten() {
                let sha = part(i["sha256"].as_str().unwrap_or_default());
                i["picture"] = json!(format!("api/elements/{id}/{sha}.png{q}"));
                i["built"] = json!(format!("api/elements/{id}/built/{sha}.png{q}"));
            }
        }
        // A refit round's pictures, old and new, as the run keeps them.
        let rounds = g.get_mut("refits").and_then(Value::as_array_mut);
        for r in rounds.into_iter().flatten() {
            r["verdict"] = json!(format!("api/pending/refit{q}"));
            for c in r["files"].as_array_mut().into_iter().flatten() {
                for (k, to) in [("old", "old_picture"), ("new", "new_picture")] {
                    let sha = part(c[k].as_str().unwrap_or_default());
                    c[to] = json!(format!("api/pending/refit/{sha}.png{q}"));
                }
            }
        }
        // The judged strip: each picture's address, on the route of its
        // kind.
        for j in g["judged"].as_array_mut().into_iter().flatten() {
            let of = j["of"].as_str().unwrap_or_default().to_owned();
            let sha = part(j["sha256"].as_str().unwrap_or_default());
            j["picture"] = json!(if j["what"] == "refit" {
                format!("api/pending/refit/{sha}.png{q}")
            } else if j["what"] == "element" {
                format!("api/elements/{}/{sha}.png{q}", part(&of))
            } else {
                pose_url(&of, &format!("{sha}.png"))
            });
        }
    }
    v["sent_back_route"] = json!(format!("api/pending/sent-back{q}"));
    v["keep_approved_route"] = json!(format!("api/pending/keep-approved{q}"));
    v
}

/// `POST api/pending/sent-back`: the owner's send-back of the pictures
/// named, with their words.
fn sent_back(run: &Path, src: Option<&Path>, body: &[u8]) -> Response {
    let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let shas: Vec<String> = b["sha256s"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect();
    match crate::theme_verdicts::send_back(
        run,
        src,
        b["cell"].as_str().filter(|c| !c.is_empty()),
        b["element"].as_str().filter(|e| !e.is_empty()),
        &shas,
        b["words"].as_str().unwrap_or_default(),
        "page",
    ) {
        Ok(v) => Response::json(&json!({"verdict": v})),
        Err(e) => Response::error(409, &e),
    }
}

/// `POST api/pending/keep-approved`: KEEP APPROVED on a pose or an
/// element approved with rounds made since.
fn keep_approved(run: &Path, src: Option<&Path>, body: &[u8]) -> Response {
    let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let shas: Vec<String> = b["sha256s"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect();
    let id = b["cell"]
        .as_str()
        .filter(|c| !c.is_empty())
        .or_else(|| b["element"].as_str().filter(|e| !e.is_empty()));
    let Some(id) = id else {
        return Response::error(400, "KEEP APPROVED names a pose (cell) or an element");
    };
    match crate::theme_verdicts::keep_from_page(
        run,
        src,
        id,
        &shas,
        b["seen_approved"].as_str(),
        b["words"].as_str().unwrap_or_default(),
    ) {
        Ok((v, wrote)) => Response::json(&json!({"verdict": v, "wrote": wrote})),
        Err(e) => Response::error(409, &e),
    }
}

/// `POST api/pending/refit`: the owner's verdict on a refit round,
/// `{"id", "kind": "approved" or "sent_back", "words"}`; an approval
/// writes its new pictures into the theme (crate::theme_pending::refits).
fn refit(run: &Path, body: &[u8]) -> Response {
    let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let (Some(id), Some(kind)) = (b["id"].as_str(), b["kind"].as_str()) else {
        return Response::error(
            400,
            "a verdict on a refit names it and says it: {\"id\", \"kind\"}",
        );
    };
    // A press on the page is the page's, whatever the body says: a verdict
    // given in chat is `gp theme pending say`'s.
    match crate::theme_pending::refits::verdict(
        run,
        id,
        kind,
        b["words"].as_str().unwrap_or_default(),
        "page",
    ) {
        Ok(v) => Response::json(&json!({"verdict": v})),
        Err(e) => Response::error(409, &e),
    }
}

/// The routes on a run folder and a source folder. `rest` is the path
/// after `/api/pending`.
pub(crate) fn route_in(
    run: &Path,
    src: Option<&Path>,
    art: Option<&Path>,
    game: &str,
    theme: &str,
    req: &Request,
) -> Response {
    let rest = req.path.get("/api/pending".len()..).unwrap_or_default();
    let parts: Vec<&str> = rest
        .trim_start_matches('/')
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    if req.method == "POST" {
        return match parts[..] {
            ["sent-back"] => sent_back(run, src, &req.body),
            ["keep-approved"] => keep_approved(run, src, &req.body),
            ["refit"] => refit(run, &req.body),
            _ => Response::error(404, "no such pending route"),
        };
    }
    if !matches!(req.method.as_str(), "GET" | "HEAD") {
        return Response::error(404, "no such pending route");
    }
    match parts[..] {
        [] => Response::json(&view(run, src, art, game, theme)),
        ["fit", cell, file] if file.ends_with(".png") => {
            let fitted = art.and_then(|a| {
                let k: usize = file.trim_end_matches(".png").parse().ok()?;
                let f = crate::theme_pending::fits_in(a)
                    .remove(cell)?
                    .into_iter()
                    .nth(k)?;
                std::fs::read(a.join(&f.file)).ok()
            });
            match fitted {
                Some(b) => Response::bytes("image/png", b),
                None => Response::error(404, &format!("{cell} has no fitted picture {file}")),
            }
        }
        ["refit", file] if file.ends_with(".png") => {
            let sha = file.trim_end_matches(".png");
            if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Response::error(404, &format!("no refit picture {sha}"));
            }
            match std::fs::read(crate::theme_pending::refits::picture(run, sha)) {
                Ok(b) => Response::bytes("image/png", b),
                Err(_) => Response::error(404, &format!("no refit picture {sha}")),
            }
        }
        ["clip", ref rest @ ..] => {
            // The theme's folder, beside its source's.
            let dir = src
                .and_then(Path::parent)
                .map(|d| crate::theme_pose_editor::art_dir(&d.join(theme)));
            let q = format!("?look={}", part(theme));
            super::pending_clip::route(run, dir.as_deref(), rest, &q)
        }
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
    let run = pose::run_dir(&paths.home, game, theme);
    let src = crate::theme_pose::src_of(game, theme, None);
    // The theme's folder an approval fits into, whose fits the page shows.
    // (crate::theme_pose_editor::approve_target's, read as the pose routes
    // read it.)
    let art = super::live::own_themes(paths, game)
        .into_iter()
        .find(|(id, _)| id == theme)
        .and_then(|(_, d)| d.parent().map(crate::theme_pose_editor::art_dir));
    route_in(&run, src.as_deref(), art.as_deref(), game, theme, req)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(run: &Path, src: &Path, rest: &str) -> (u16, Vec<u8>) {
        let req = Request {
            method: "GET".into(),
            path: format!("/api/pending{rest}"),
            ..Request::default()
        };
        let r = route_in(run, Some(src), None, "agame", "alook", &req);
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

    /// GitHub issue 379: a clip's candidate gives the page its pictures
    /// and the game frames each is shown for, read from its film; the
    /// pictures are the theme's own, with the ground cut, while they are
    /// that film's; and what its recipe keeps is beside them.
    #[test]
    fn a_clip_candidate_gives_its_pictures_and_their_times() {
        let d = tempfile::tempdir().unwrap();
        let run = pose::run_dir(d.path(), "agame", "alook");
        let src = d.path().join("themes/alook-src");
        let art = d.path().join("themes/alook/art/clips/wave");
        std::fs::create_dir_all(&art).unwrap();
        // Two pictures, each a figure on a cut ground, for 5 and 7 frames.
        let mut film = Vec::new();
        let mut enc = png::Encoder::new(&mut film, 4, 4);
        enc.set_color(png::ColorType::Rgb);
        enc.set_animated(2, 0).unwrap();
        let mut wr = enc.write_header().unwrap();
        for (k, frames) in [(1u8, 5), (2, 7)] {
            let mut img = Rgba::new(4, 4);
            img.set(1, 1, [k * 40, 90, 20, 255]);
            std::fs::write(art.join(format!("{k:02}.png")), img.png()).unwrap();
            wr.set_frame_delay(frames, 60).unwrap();
            let rgb: Vec<u8> = img
                .pixels
                .iter()
                .flat_map(|p| {
                    if p[3] == 0 {
                        [255, 0, 255]
                    } else {
                        [p[0], p[1], p[2]]
                    }
                })
                .collect();
            wr.write_image_data(&rgb).unwrap();
        }
        wr.finish().unwrap();
        let file = d.path().join("film.png");
        std::fs::write(&file, &film).unwrap();
        let made = pose::Made {
            model: "a-model",
            credits: 50,
            outline: None,
            prompt: "",
            refs: Vec::new(),
        };
        let settings = [("move", "a-step"), ("seconds", "5")]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .into();
        let sent = pose::Sent {
            settings,
            task: "t1".to_owned(),
            ..pose::Sent::default()
        };
        crate::theme_pending::tests::record(&run, "clip-wave", "guest", None);
        let sha = pose::add_candidate_sent(&run, "clip-wave", &file, &made, Some(&sent))
            .unwrap()
            .sha256;
        let at = format!("/clip/clip-wave/{sha}");
        let (st, body) = get(&run, &src, &at);
        assert_eq!(st, 200, "{}", String::from_utf8_lossy(&body));
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["clear"], true);
        assert_eq!(
            v["pictures"],
            json!([
                {"picture": format!("api/pending{at}/0.png?look=alook"), "frames": 5},
                {"picture": format!("api/pending{at}/1.png?look=alook"), "frames": 7},
            ])
        );
        assert_eq!(
            v["recipe"],
            json!({"move": "a-step", "seconds": "5", "model": "a-model", "credits": 50, "dollars": "$0.50"})
        );
        assert_eq!(v["videos"], json!([]));
        let (st, body) = get(&run, &src, &format!("{at}/1.png"));
        assert_eq!(st, 200);
        assert_eq!(body, std::fs::read(art.join("02.png")).unwrap());
        // The list names the take's address on its candidate.
        let (_, body) = get(&run, &src, "");
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            v["groups"][0]["poses"][0]["items"][0]["clip"],
            format!("api/pending{at}?look=alook")
        );
    }

    /// A candidate the theme holds a fit of carries each fitted picture
    /// with its faults and its address, which serves the theme's file;
    /// with no theme folder, or a place past the fit, there is none
    /// (GitHub issue 247).
    #[test]
    fn a_fitted_candidate_has_its_pictures_on_the_route() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = crate::theme_pending::tests::made_up(d.path());
        let art = d.path().join("theme");
        std::fs::create_dir_all(art.join("sprites")).unwrap();
        std::fs::write(art.join("sprites/guest-a.png"), b"fitted").unwrap();
        std::fs::write(
            art.join("art.txt"),
            "pic sprite-guest-a@2 sprites/guest-a.png\n",
        )
        .unwrap();
        std::fs::write(
            art.join(crate::theme_frame_checks::CHECKS_FILE),
            format!(
                "gp-frame-checks 1\nsprite-guest-a@2 Y02 {} rim: a light rim at 1,1-2,2\n",
                gp_theme_records::verdict::sha256_hex(b"fitted")
            ),
        )
        .unwrap();
        let ask = |art: Option<&Path>, rest: &str| {
            let req = Request {
                method: "GET".into(),
                path: format!("/api/pending{rest}"),
                ..Request::default()
            };
            route_in(&run, Some(&src), art, "agame", "alook", &req)
        };
        let v: Value = serde_json::from_slice(&ask(Some(&art), "").body).unwrap();
        let guest = v["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["name"] == "guest")
            .unwrap();
        let fit = &guest["poses"][1]["approved"]["fit"][0];
        assert_eq!(fit["faults"], json!(["rim: a light rim at 1,1-2,2"]));
        assert_eq!(fit["picture"], "api/pending/fit/Y02/0.png?look=alook");
        assert!(guest["poses"][0]["items"][0].get("fit").is_none());
        let r = ask(Some(&art), "/fit/Y02/0.png");
        assert_eq!((r.status, r.body.as_slice()), (200, b"fitted".as_slice()));
        assert_eq!(ask(Some(&art), "/fit/Y02/1.png").status, 404);
        assert_eq!(ask(Some(&art), "/fit/Y01/0.png").status, 404);
        assert_eq!(ask(None, "/fit/Y02/0.png").status, 404);
        let v: Value = serde_json::from_slice(&ask(None, "").body).unwrap();
        let guest = v["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["name"] == "guest")
            .unwrap();
        assert!(guest["poses"][1]["approved"].get("fit").is_none());
    }

    /// A refit round of an approved pose waits on the list as a round, old
    /// beside new, with both pictures on the route; APPROVE writes the new
    /// picture into the theme and puts it in the judged strip; a send-back
    /// needs words (GitHub issues 247 and 253).
    #[test]
    fn a_refit_round_is_shown_and_judged_on_the_route() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = crate::theme_pending::tests::made_up(d.path());
        let art = d.path().join("theme");
        std::fs::create_dir_all(art.join("sprites")).unwrap();
        let png = |c: u8| {
            let mut img = Rgba::new(4, 4);
            img.pixels.fill([c, 1, 1, 255]);
            img.png()
        };
        std::fs::write(art.join("sprites/guest-a.png"), png(1)).unwrap();
        let new = d.path().join("new.png");
        std::fs::write(&new, png(2)).unwrap();
        let r = crate::theme_pending::refits::put(
            &run,
            &art,
            "Y03",
            &[("sprites/guest-a.png".into(), new)],
            "the half cut again",
        )
        .unwrap();
        let call = |method: &str, rest: &str, body: Value| {
            let req = Request {
                method: method.into(),
                path: format!("/api/pending{rest}"),
                body: serde_json::to_vec(&body).unwrap(),
                ..Request::default()
            };
            route_in(&run, Some(&src), Some(&art), "agame", "alook", &req)
        };
        let v: Value = serde_json::from_slice(&call("GET", "", Value::Null).body).unwrap();
        assert_eq!(v["counts"]["refits"], 1);
        let guest = v["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["name"] == "guest")
            .unwrap();
        let round = &guest["refits"][0];
        assert_eq!(round["label"], "Y03 REFIT 1");
        assert_eq!(round["words"], "the half cut again");
        assert_eq!(round["verdict"], "api/pending/refit?look=alook");
        let c = &round["files"][0];
        let (old, newsha) = (c["old"].as_str().unwrap(), c["new"].as_str().unwrap());
        assert_eq!(
            c["old_picture"],
            format!("api/pending/refit/{old}.png?look=alook")
        );
        assert_eq!(
            c["new_picture"],
            format!("api/pending/refit/{newsha}.png?look=alook")
        );
        let got = call("GET", &format!("/refit/{newsha}.png"), Value::Null);
        assert_eq!((got.status, got.body), (200, png(2)));
        assert_eq!(call("GET", "/refit/nothex.png", Value::Null).status, 404);

        let id = r.line.id.clone();
        assert_eq!(
            call("POST", "/refit", json!({"id": id, "kind": "sent_back"})).status,
            409
        );
        assert_eq!(
            call("POST", "/refit", json!({"kind": "approved"})).status,
            400
        );
        // A press on the page is recorded as the page's, whatever `by`
        // the body sends.
        let ok = call(
            "POST",
            "/refit",
            json!({"id": id, "kind": "approved", "by": "chat"}),
        );
        assert_eq!(ok.status, 200);
        let v: Value = serde_json::from_slice(&ok.body).unwrap();
        assert_eq!(v["verdict"]["by"], "page", "{v}");
        let line = std::fs::read_to_string(crate::theme_pending::refits::path(&run)).unwrap();
        let last: Value = serde_json::from_str(line.lines().last().unwrap()).unwrap();
        assert_eq!(last["by"], "page", "{last}");
        assert_eq!(
            std::fs::read(art.join("sprites/guest-a.png")).unwrap(),
            png(2)
        );
        let v: Value = serde_json::from_slice(&call("GET", "", Value::Null).body).unwrap();
        let guest = v["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["name"] == "guest")
            .unwrap();
        assert!(guest.get("refits").is_none());
        let j = guest["judged"]
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["what"] == "refit")
            .unwrap();
        assert_eq!(j["label"], "Y03 REFIT 1");
        assert_eq!(
            j["picture"],
            format!("api/pending/refit/{newsha}.png?look=alook")
        );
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

    /// KEEP APPROVED's route: it names a pose or an element; a press whose
    /// approved picture moved on is refused with nothing written; a good
    /// one writes the record and its line, and the list then has the
    /// element in its judged strip and not waiting.
    #[test]
    fn keep_approved_turns_down_what_the_page_showed() {
        let d = tempfile::tempdir().unwrap();
        let (run, src) = crate::theme_pending::tests::made_up(d.path());
        let post = |body: Value| {
            let req = Request {
                method: "POST".into(),
                path: "/api/pending/keep-approved".into(),
                body: serde_json::to_vec(&body).unwrap(),
                ..Request::default()
            };
            let r = route_in(&run, Some(&src), None, "agame", "alook", &req);
            (
                r.status,
                serde_json::from_slice::<Value>(&r.body).unwrap_or(Value::Null),
            )
        };
        let (_, body) = get(&run, &src, "");
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            v["keep_approved_route"],
            "api/pending/keep-approved?look=alook"
        );
        let two = "2".repeat(64);
        assert_eq!(post(json!({"sha256s": [two]})).0, 400);
        let (st, v) = post(
            json!({"element": "keg", "sha256s": [two], "seen_approved": "b".repeat(64), "by": "page"}),
        );
        assert_eq!(st, 409, "{v}");
        assert!(crate::theme_verdicts::read(&run).is_empty());
        let (st, v) = post(
            json!({"element": "keg", "sha256s": [two], "seen_approved": "a".repeat(64), "by": "page"}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["verdict"]["kind"], "kept_approved");
        assert_eq!(v["verdict"]["by"], "page");
        assert_eq!(v["wrote"].as_array().unwrap().len(), 1);
        let (_, body) = get(&run, &src, "");
        let v: Value = serde_json::from_slice(&body).unwrap();
        let els = v["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["kind"] == "elements")
            .unwrap();
        assert!(
            els["elements"]
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e["id"] != "keg")
        );
        assert_eq!(els["judged"][0]["kept"], true);
        assert_eq!(
            els["judged"][0]["picture"],
            format!("api/elements/keg/{}.png?look=alook", "a".repeat(64))
        );
        // Pressed again from a page drawn before: nothing waits.
        assert_eq!(
            post(json!({"element": "keg", "sha256s": [two], "seen_approved": "a".repeat(64)})).0,
            409
        );
    }
}
