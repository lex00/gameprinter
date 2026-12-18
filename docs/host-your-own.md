# Host your own registry and page

The owner hosts two things: the registry lex00/gp-registry, a GitHub repo of static files that holds the project's published games and themes, and the public page, https://gameprinter.intentius.workers.dev, a Cloudflare worker that installs games and themes from that registry. Anyone can host a registry of their own and a page of their own.

A theme is shared from a registry of your own: the public page plays it from a link that names your registry (r=), and installs the game from its own registry as always. So a theme maker puts their theme in a registry of their own and sends a link, with no one's permission, and that registry needs no copy of any game. A page of their own is optional. A game you made, with its own pictures, needs a page whose registry holds it: one folder can hold both ("One game in one folder", below).

This page takes you from nothing to your own registry and page. The examples use a made-up GitHub account, `acme`, a registry repo `acme/harbor-registry` and a theme `acme/harbor-lights` for Donkey Kong.

## What you need

- `gp` (the [install page](../site/src/content/docs/install.md)), git, and a GitHub account. The `gh` command makes the repo for you, but the GitHub website does it too.
- Your own ROM of the game the theme is for, to make the theme and play it.
- For a page of your own: Node (for Cloudflare's wrangler) and a free Cloudflare account. No checkout and no ROM: `gp page build` starts from the page the released gp carries.

## With your agent

Over `gp mcp`, the tool `host_your_own` walks the whole road. Ask your agent to host your theme yourself. Each answer says which step is now, what each step does, the commands for it and whether it writes to the outside world. The agent runs the commands through `gp_run` and calls `host_your_own` again after each one.

The steps that write to the outside world are asked first. Making a public repo, `gp registry init`, `grant`, `publish` and `reindex` on a `git:` target (each commits and pushes), and `gp page deploy` all wait for your yes: on your page as a card with YES and NO while `gp serve` runs, else in the conversation. `gp registry host`, `gp registry check`, `gp page build` and `gp page check` run at once: they read, or write only folders on this computer.

On the command line the same road is `gp registry host`:

```sh
gp registry host ~/harbor-registry --theme acme/harbor-lights --game lex00/donkey-kong
```

It prints every step with `done`, `NOW` or `-` (not known from here), the commands, and the registry's address and the link that shares the theme once the repo is on GitHub. It writes nothing; it asks git what GitHub holds.

## 1. A repo for the registry

Make an empty public repo on GitHub and clone it:

```sh
cd ~ && gh repo create acme/harbor-registry --public --clone
```

It has to be public: a player's browser reads the files from GitHub's raw host, https://raw.githubusercontent.com/acme/harbor-registry/main, with no login.

## 2. Make it a registry

```sh
gp registry init git:$HOME/harbor-registry --name harbor-registry --namespace acme
```

This writes `registry.toml`, the namespace's file and an empty yank list, commits them and pushes. With no keys the registry is unsigned: readers check every file against its hash, and the repo's write access is what keeps others from publishing in it ([registry-backends.md](registry-backends.md#signing-is-opt-in)). Add `--no-push` to any of these commands to look at the commit before it goes up.

## 3. Your namespace

`init --namespace acme` already granted it. To grant another later:

```sh
gp registry grant git:$HOME/harbor-registry acme
```

Without the grant, a page lists a package in that namespace and then fails to install it.

## 4. Your theme

```sh
gp registry publish git:$HOME/harbor-registry ~/.gameprinter/work/themes/harbor-lights \
  --name acme/harbor-lights --version 0.1.0 --kind content \
  --title "Harbor Lights" --for lex00/donkey-kong
gp registry reindex git:$HOME/harbor-registry --keep acme/harbor-lights@0.1.0
```

Every file in the folder goes in, hidden ones too, so publish a folder that holds only the theme. `publish` adds the version; `reindex` lists it in your registry's list for the game (`by-game/lex00/donkey-kong.toml`), which is what a page reads to offer it. The game itself isn't in your registry and needn't be.

## 5. Check it from outside

```sh
gp registry check https://raw.githubusercontent.com/acme/harbor-registry/main \
  --for lex00/donkey-kong --theme acme/harbor-lights
```

This reads the registry as a player's browser does: CORS, every file by its hash, and the game's theme list as the page reads it (with no game in the registry), saying whether your theme is offered and, if not, why. GitHub's raw host caches each file for five minutes, so a version you just pushed can take that long to show.

## 6. Share the link

The public page takes a link's registry (`r=`): with your registry's raw address in the link, it offers your theme in its Theme settings, and the game still comes from the project's registry.

```
https://gameprinter.intentius.workers.dev/p?g=lex00/donkey-kong&c=acme/harbor-lights&r=https://raw.githubusercontent.com/acme/harbor-registry/main
```

`gp registry host` prints this link once the repo is on GitHub. `&rk=KEY` adds a signed registry's root key. The page says under its header that themes also come from your registry, and how its files are checked.

## 7. A page of your own (optional)

`gp page build` makes a page from the one the released gp carries: no checkout, no cargo, no ROM ([web.md](web.md#a-page-of-your-own-from-a-released-gp)).

```sh
gp page build ~/harbor-page \
  --themes https://raw.githubusercontent.com/acme/harbor-registry/main \
  --content acme/harbor-lights
gp page deploy ~/harbor-page --worker harbor-page --dry-run
gp page deploy ~/harbor-page --worker harbor-page
```

`--themes` goes in the page's `page.json` as `themes`: with no `r=` in its link the page offers that registry's themes beside its own registry's, and the line under its header says so (`--themes-root` gives a signed registry's root key line). `--content` is the theme the page opens in. Its games still come from the carried page's registry, the project's; `--source URL` names another, for someone hosting games too, and `--home URL` the list of games the header links to. The page also takes a link's `r=`, unless built with `--no-link-registry`. The build ends with the page check (`gp page check`), which says each thing it read.

Your page sends nothing to anyone by default: no analytics, no cookie. To count its visits and record how it is used (clicks and session replays) with PostHog, give your own PostHog project key when you build it: `--posthog-key phc_...` (or `GP_PAGE_POSTHOG_KEY`), and `--posthog-host` if your project isn't on `https://us.i.posthog.com`. The page's About then says so. A ROM is never sent either way ([web.md](web.md#analytics)).

### On Cloudflare

Cloudflare Workers serves the folder with the page's own headers (`_headers`), which the page needs. Log in once with `npx wrangler login`. `gp page deploy` runs the page check and then `npx wrangler@4.157.0 deploy --assets PAGE_DIR --name WORKER --compatibility-date 2026-11-01`, so the folder the build wrote is the folder that goes up. Through `gp_run` it is a publish and asks you first; `--dry-run` checks and prints the command. Your page is then at https://WORKER.SUBDOMAIN.workers.dev, your workers.dev subdomain being on the Workers page of your Cloudflare dashboard.

The owner's public page goes up another way, with the games repo's `page/release-check.sh` and `page/deploy.sh`, which upload only a page the release check passed and check it at a preview address first ([web.md](web.md#deploying-the-public-page)). That road needs both checkouts; `gp page` needs neither.

### On GitHub Pages

```sh
scripts/web/pages.sh PAGE_DIR ~/acme-page
```

This needs the gameprinter checkout (`scripts/web/pages.sh`). It writes the page into `~/acme-page/site/` and a workflow, `.github/workflows/pages.yml`, that publishes `site/` on each push to `main`. Make `~/acme-page` a repo, push it to GitHub, and set the repo's Settings, Pages, Source to "GitHub Actions". The page is then at https://acme.github.io/acme-page/. It refuses a folder no release check passed on.

GitHub Pages can't send headers of the page's choosing, and the page needs some:

| Header | What breaks on Pages |
|---|---|
| Cross-Origin-Opener-Policy and Cross-Origin-Embedder-Policy | The page isn't cross-origin isolated, so it has no SharedArrayBuffer and can't run a game's own module with its limits. Every game with hooks (Donkey Kong, Tapper) is refused with "this page wasn't served with its isolation headers, so it can't run a game module with its limits". Only a game with no hooks, which plays in the page's own interpreter (one made with `gp game new`), plays |
| Content-Security-Policy | `pages.sh` puts the policy in each HTML file as a `<meta>`, which covers everything the page loads except `frame-ancestors`: on Pages any site can frame the page |
| Cache-Control | Pages caches each file for ten minutes, so for a while after a push a visitor can get a new `page.js` beside an old file |
| `/p` | Pages doesn't read `_redirects`; `pages.sh` copies `index.html` to `p.html`, which Pages serves at `/p` |

Use Cloudflare for a page that plays Donkey Kong or Tapper.

## A game with its own pictures

The road above is written for a theme, and a game made here (a copy of a template such as Moss Hop, docs/web.md "A game with its own pictures") takes most of it as it is. Steps 1 to 5 work for a game's package as for a theme's: the repo, `init`, `grant`, `publish` and `reindex`, and `gp registry check` take any folder and kind. One thing differs: a page installs games only from its own registry (page.json's `source`), never from a second one, so the page that plays your game must have your registry as its source. `gp game share` builds and publishes the game: by itself it writes into `$GP_HOME/work/share/` a registry under the namespace `local` and a page that reads it from its own address (`.`), so the link plays where gp serve's `/share/` or `gp registry serve` puts the two folders together.

### One game in one folder

The page and its registry can go online as one folder, with no registry repo: the page reads the registry from its own address. With the examples' account and a game `my_hop`:

```sh
gp game share ~/.gameprinter/work/mcp/my_hop --namespace acme --registry ~/hop-registry
gp page build ~/hop-site --registry ~/hop-registry --game acme/my-hop
gp page deploy ~/hop-site --worker hop --dry-run
gp page deploy ~/hop-site --worker hop
```

`gp game share` makes `~/hop-registry` a registry (unsigned, `acme` granted) if it isn't one yet and publishes the game into it as `acme/my-hop` at the next version. It builds the game with the gameprinter checkout's `scripts/web/build-page.sh`, so this one step needs the checkout; `gp page` needs none. `gp page build --registry` copies that registry into `~/hop-site` beside the page, sets page.json's source to `.` and makes `acme/my-hop` the page's own game, with its title, help and About lines from its package. Its check reads the registry in the folder as a page does and fails if it doesn't list the game. `gp page deploy` uploads the one folder; https://hop.acme.workers.dev then plays the game for anyone, with nothing installed, each file checked against its hash. Each share again is a new version: build and deploy the folder again.

### Two hosts

To keep the registry in a GitHub repo instead (where other games and themes can join it), give `gp game share` the registry's raw address:

```sh
cd ~ && gh repo create acme/harbor-registry --public --clone
gp game share ~/.gameprinter/work/mcp/my_hop \
  --registry ~/harbor-registry --namespace acme \
  --source https://raw.githubusercontent.com/acme/harbor-registry/main \
  --page ~/harbor-page
git -C ~/harbor-registry add -A && git -C ~/harbor-registry commit -m "acme/my-hop" && git -C ~/harbor-registry push
gp registry check https://raw.githubusercontent.com/acme/harbor-registry/main
gp page deploy ~/harbor-page --worker harbor-page
```

`gp game share` writes the page into `~/harbor-page` with page.json's `source` set to the `--source` address, an https address, since the page's policy reads no other (`connect-src 'self' https:`); GitHub's raw host sends the CORS header the page's fetch needs. Nothing is committed, pushed or uploaded by the share. The link `https://harbor-page.acme.workers.dev/p?g=acme/my-hop` then plays the game, the page from Cloudflare and the game from your registry on GitHub. Each share again is a new version in the same registry; push it and the page offers it without being deployed again.

`crates/gp-cli/src/game_share.rs`'s test `the_road_puts_a_game_where_a_page_on_another_address_finds_it` walks the two-host road with no network, and `crates/gp-cli/src/page_cmd/tests.rs` the one-folder road: a made-up game published into a registry folder and built into one folder with a made-up page, its check reading the registry there.

## Trying the road with no real account

Each piece runs against a stand-in, so it can be tried without GitHub or Cloudflare:

| Real | Stand-in |
|---|---|
| The GitHub repo | A local bare repo as the checkout's origin, and `gp registry host --github acme/harbor-registry` for the address it stands for (crates/gp-cli/tests/host_your_own.rs walks the road this way) |
| wrangler | `GP_NPX` naming a script that prints what it is asked, for `gp page deploy` (crates/gp-cli/src/page_cmd/tests.rs); `GP_WRANGLER` for the games repo's page/deploy.sh (its page/test-deploy.sh) |
| A GitHub Pages site | The `site/` folder served by any local server with no headers |
| A registry of themes by its address | The page check's `registry-by-address` section serves a copy of the release check's registry with the game taken out on a free port of this machine and answers an https address from it, so the page's https rule and its policy are the ones a visitor gets; the game comes from the page's own registry and the theme from the second (scripts/web/public/check-page.mjs) |
