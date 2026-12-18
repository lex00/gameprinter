---
title: Host your game or theme
description: Put your theme, or a game you made, online on your own free Cloudflare account, and share the link.
prompt: |
  Read this page. Then help me share my theme from a registry of my own, step by step, with the host_your_own tool over gp mcp. Ask me before each step that writes to GitHub or Cloudflare. If I want a page of my own too, build it with gp page build and upload it with gp page deploy; the first time, run `npx wrangler login` and let me approve it in my browser.
---

A theme is shared from a registry of your own: the public page plays it from a link that names your registry (r=), and installs the game from its own registry as always. Your registry holds only your theme, and nothing of the project's costs you anything. A page of your own is optional, and a game you made can go online in one folder with its page.

## Tell your agent

The easy way is to ask your AI agent. Copy the prompt from the box at the top of this page, or say: "Help me host my theme with host_your_own." Over `gp mcp` the agent has a tool for this road, `host_your_own`. It tells the agent which step you're on and what comes next. The agent asks you before each step that writes to GitHub or Cloudflare.

## What you need

- `gp` ([Install gp](../install/)), git, and a GitHub account.
- Your own ROM of the game, to make and play your theme.
- For a page of your own: a free Cloudflare account (sign up at cloudflare.com; no card is needed) and Node, for Cloudflare's command-line tool. No checkout and no ROM.

## 1. Your registry

Your theme lives in a registry of your own, which is just a public GitHub repo. The examples use a made-up account, `acme`. Its repo is `acme/harbor-registry` and its theme `acme/harbor-lights`, for Donkey Kong.

```sh
cd ~ && gh repo create acme/harbor-registry --public --clone
gp registry init git:$HOME/harbor-registry --name harbor-registry --namespace acme
gp registry publish git:$HOME/harbor-registry path/to/harbor-lights \
  --name acme/harbor-lights --version 0.1.0 --kind content \
  --title "Harbor Lights" --for lex00/donkey-kong
gp registry reindex git:$HOME/harbor-registry --keep acme/harbor-lights@0.1.0
gp registry check https://raw.githubusercontent.com/acme/harbor-registry/main \
  --for lex00/donkey-kong --theme acme/harbor-lights
```

Each of the first four commits to your repo and pushes. The last one reads your registry the way a page will. `gp registry host ~/harbor-registry --theme acme/harbor-lights --game lex00/donkey-kong` shows which steps you've done, and the link.

## 2. Share the link

The link names your registry with `r=`:

```
https://gameprinter.intentius.workers.dev/p?g=lex00/donkey-kong&c=acme/harbor-lights&r=https://raw.githubusercontent.com/acme/harbor-registry/main
```

Anyone who opens it plays the game in your theme. The line under the page's header says themes also come from your registry. GitHub can take five minutes to show a file you just pushed.

## 3. A page of your own (if you want one)

One command builds your page from the page your gp carries, with your registry as its second registry of themes:

```sh
gp page build ~/harbor-page \
  --themes https://raw.githubusercontent.com/acme/harbor-registry/main \
  --content acme/harbor-lights
```

It ends with the page's check, which says each thing it read. Cloudflare's command-line tool, wrangler, uploads it. There's nothing to install, since `npx` fetches the pinned version. It only ever touches your own Cloudflare account. Log in once, then upload:

```sh
npx wrangler login
gp page deploy ~/harbor-page --worker harbor-page --dry-run
gp page deploy ~/harbor-page --worker harbor-page
```

`--worker` is your page's name. Your page's address is `https://WORKER.SUBDOMAIN.workers.dev`, the subdomain being your account's, shown under Workers on Cloudflare. `--dry-run` checks the folder and shows the command without uploading. A link to share looks like `https://harbor-page.acme.workers.dev/p?g=lex00/donkey-kong&c=acme/harbor-lights`.

Your page sends nothing to anyone by default: no analytics and no cookie. To count its visits and see how it is used (clicks and session replays) with PostHog, add your own PostHog project key to the build: `--posthog-key phc_...`. Add `--posthog-host` too if your PostHog project isn't on `https://us.i.posthog.com`. The page's About box then tells visitors. A ROM is never sent either way.

GitHub Pages can't host the page: it can't send the headers a game's own code needs, so Donkey Kong won't play there. Use Cloudflare.

## Only one game?

A game you made, with its own pictures, goes online in one folder: its page and a registry beside it, with no registry repo.

```sh
gp game share path/to/my_hop --namespace acme --registry ~/hop-registry
gp page build ~/hop-site --registry ~/hop-registry --game acme/my-hop
gp page deploy ~/hop-site --worker hop
```

`gp game share` publishes your game into the registry folder (for now it needs a checkout of gameprinter, which builds the game). `gp page build --registry` puts that registry beside the page and makes your game the page's own, and `gp page deploy` uploads the one folder. Its address then plays your game.

The repo's [docs/host-your-own.md](https://github.com/lex00/gameprinter/blob/main/docs/host-your-own.md) has the details.
