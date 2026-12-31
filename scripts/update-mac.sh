#!/bin/bash
# Updates the Mac app from the source it was built from.
#
#   check   REPO CACHE              what is new
#   build   REPO CACHE              merge, test and build it, without touching the installed app
#   install REPO CACHE APP PID      swap the built app in and reopen it
#
# The merge happens in a temporary worktree, so a clash or a failed test leaves
# the source and the installed app as they were.

main() {
  command=$1 repo=$2 cache=$3
  # Apps opened from Finder get a short PATH.
  PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin"
  # Prefer nvm's Node: a Homebrew one can be left broken by an upgrade.
  node=$(ls -d "$HOME"/.nvm/versions/node/*/bin 2>/dev/null | sort -V | tail -1)
  [ -z "$node" ] || PATH="$node:$PATH"
  export PATH GIT_TERMINAL_PROMPT=0
  mkdir -p "$cache"

  case $command in
    check) check ;;
    build) build ;;
    install) install_app "$4" "$5" ;;
  esac
}

fail() {
  echo "FAILED $*"
  exit 1
}

version_of() {
  git -C "$repo" show "$1:Cargo.toml" | awk -F'"' '/^version/ { print $2; exit }'
}

# Releases of the terminal app, and the main branch of the desktop app this
# one is based on, kept in the `gui` remote.
fetch() {
  gui=gui
  git -C "$repo" remote get-url gui >/dev/null 2>&1 || gui=origin
  tag=$(git -C "$repo" ls-remote --tags --refs upstream 'v*' | awk -F/ '{ print $3 }' \
    | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -V | tail -1)
  [ -n "$tag" ] || fail "Could not reach GitHub."
  git -C "$repo" fetch -q --no-tags upstream "+refs/tags/$tag:refs/updater/tui" || fail "Could not download the new release."
  git -C "$repo" fetch -q --no-tags "$gui" "+HEAD:refs/updater/app" || fail "Could not download the desktop app's changes."
}

is_new() {
  ! git -C "$repo" merge-base --is-ancestor "$1" HEAD
}

check() {
  fetch
  echo "VERSION $(version_of HEAD)"
  if is_new refs/updater/tui; then
    echo "NEWVERSION $(version_of refs/updater/tui)"
    git -C "$repo" log --no-merges --format='CHANGE %s' HEAD..refs/updater/tui | grep -vE '^CHANGE (chore|docs|test|ci)' | head -12
  fi
  if is_new refs/updater/app; then
    git -C "$repo" log --no-merges --format='CHANGE Desktop app: %s' HEAD..refs/updater/app | head -8
  fi
}

remove_worktree() {
  # Building can touch lock files; the temporary copy has nothing worth keeping.
  git -C "$cache/src" checkout -q -- . 2>/dev/null
  git -C "$repo" worktree remove "$cache/src" 2>/dev/null \
    || echo "The temporary copy was left at $cache/src"
}

step() {
  echo "STEP $*"
}

build() {
  [ -z "$(git -C "$repo" status --porcelain --untracked-files=no)" ] \
    || fail "The source folder has changes that are not saved. Commit them first."
  step "Downloading"
  fetch
  is_new refs/updater/tui || is_new refs/updater/app || fail "There is nothing new to install."

  if [ -e "$cache/src" ]; then
    git -C "$repo" worktree remove "$cache/src" || fail "An earlier temporary copy is in the way: $cache/src"
  fi
  git -C "$repo" worktree prune
  git -C "$repo" worktree add -q --detach "$cache/src" HEAD || fail "Could not prepare a temporary copy."
  trap remove_worktree EXIT

  step "Combining the new code with your changes"
  for ref in refs/updater/tui refs/updater/app; do
    git -C "$cache/src" merge-base --is-ancestor "$ref" HEAD && continue
    git -C "$cache/src" merge -q --no-ff --no-commit "$ref" >/dev/null 2>&1
    # The README and the contributor pages are this app's own.
    git -C "$cache/src" checkout -q HEAD -- README.md CONTRIBUTING.md \
      .github/ISSUE_TEMPLATE .github/pull_request_template.md
    # Automatic dependency updates stay switched off.
    git -C "$cache/src" rm -qf --ignore-unmatch .github/dependabot.yml >/dev/null
    clashes=$(git -C "$cache/src" diff --name-only --diff-filter=U | tr '\n' ' ')
    if [ -n "$clashes" ]; then
      git -C "$cache/src" merge --abort
      fail "The new code clashes with this app's changes, so nothing was changed. It needs merging by hand: $clashes"
    fi
    git -C "$cache/src" commit -q --no-edit || fail "Could not combine the new code."
  done

  # Reusing the build folder saves compiling every dependency again.
  export CARGO_TARGET_DIR="${MOVIEBOX_TARGET_DIR:-$repo/target}"
  step "Building the app (a few minutes)"
  cd "$cache/src/app" || fail "The app folder is missing."
  npm ci --no-audit --no-fund || fail "Could not install the interface's packages."
  MOVIEBOX_SOURCE_DIR="$repo" npm run tauri build -- --bundles app || fail "The new version did not build."
  step "Testing"
  cd "$cache/src" && cargo test --workspace || fail "The new version did not pass its tests."

  built=$(git -C "$cache/src" rev-parse HEAD)
  git -C "$repo" merge -q --ff-only "$built" || fail "The source changed while building. Try again."
  rm -rf "$cache/staged"
  mkdir -p "$cache/staged"
  ditto "$CARGO_TARGET_DIR/release/bundle/macos/AniStream.app" "$cache/staged/AniStream.app" \
    || fail "Could not keep the built app."
  step "Ready"
}

install_app() {
  app=$1 pid=$2
  new="$cache/staged/AniStream.app"
  [ -d "$new" ] || fail "There is no built update."
  case $app in *.app) ;; *) fail "This is not an installed app." ;; esac
  kill "$pid"
  for _ in $(seq 50); do
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.2
  done
  rm -rf "$cache/previous.app"
  mv "$app" "$cache/previous.app" || fail "Could not replace the app."
  if ditto "$new" "$app"; then
    rm -rf "$cache/staged"
  else
    rm -rf "$app"
    mv "$cache/previous.app" "$app"
  fi
  "${MOVIEBOX_OPEN:-open}" "$app"
}

# Parsed in full before running, since an update may rewrite this file.
main "$@"
exit
