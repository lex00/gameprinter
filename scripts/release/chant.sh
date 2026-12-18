#!/usr/bin/env bash
# The chant that releases gp (chant.config.ts): the justfile's release
# recipes and the release build jobs run it. .github/workflows/release.yml
# runs the chant that rendered it, so after changing this pin run
# `just release-workflow` to render it again with the same one.
#
# `release cut --yes` and `release publish` publish, so they are the
# person's. Nothing refuses them in an agent's shell
# (scripts/release/person-only.sh always passes); the rule is the agent's.
# The rest (stamp, workflow, cut --dry-run) run for anyone.
if [ "${1-}" = release ]; then
  case "${2-}" in
    publish) bash "$(dirname "$0")/person-only.sh" "chant release publish" || exit 1 ;;
    cut)
      for a in "$@"; do
        if [ "$a" = --yes ] || [ "$a" = -y ]; then
          bash "$(dirname "$0")/person-only.sh" "chant release cut --yes" || exit 1
          break
        fi
      done
      ;;
  esac
fi
exec npx --yes @intentius/chant@0.124.110 "$@"
