#!/usr/bin/env bash
set -euo pipefail

action=${1:-}
if [[ "$action" != install && "$action" != uninstall && "$action" != status ]]; then
  echo 'Usage: manage.sh install|uninstall|status' >&2
  exit 2
fi

root=$(git rev-parse --show-toplevel)
cd "$root"
configured=$(git config --get core.hooksPath || true)
source_dir="$root/.github/hooks"

if [[ "$action" == status ]]; then
  if [[ -n "$configured" ]]; then
    echo "Git hooks path: $configured (core.hooksPath)"
    if [[ "$configured" == /* ]]; then
      hooks_dir="$configured"
    else
      hooks_dir="$root/$configured"
    fi
  else
    hooks_dir=$(git rev-parse --git-path hooks)
    echo "Git hooks path: $hooks_dir"
  fi

  connected=0
  for name in pre-commit commit-msg pre-push; do
    dest="$hooks_dir/$name"
    if [[ -e "$dest" && "$dest" -ef "$source_dir/$name" && -x "$dest" ]]; then
      echo "$name: connected"
      connected=$((connected + 1))
    elif [[ -e "$dest" && "$dest" -ef "$source_dir/$name" ]]; then
      echo "$name: not connected (not executable)"
    elif [[ -e "$dest" || -L "$dest" ]]; then
      echo "$name: not connected (another hook is present)"
    else
      echo "$name: not connected (missing)"
    fi
  done
  echo "Repository hooks connected: $connected/3"
  exit 0
fi

if [[ -n "$configured" ]]; then
  echo "core.hooksPath is set to '$configured'; manage hooks there manually" >&2
  exit 1
fi

hooks_dir=$(git rev-parse --git-path hooks)
mkdir -p "$hooks_dir"
hooks_dir=$(cd "$hooks_dir" && pwd -P)

for name in pre-commit commit-msg pre-push; do
  dest="$hooks_dir/$name"
  source="$source_dir/$name"
  if [[ -e "$dest" || -L "$dest" ]]; then
    if [[ ! -L "$dest" || "$(readlink "$dest")" != "$source" ]]; then
      echo "Refusing to replace unmanaged hook: $dest" >&2
      exit 1
    fi
  fi
done

for name in pre-commit commit-msg pre-push; do
  dest="$hooks_dir/$name"
  if [[ "$action" == install ]]; then
    if [[ ! -L "$dest" ]]; then
      ln -s "$source_dir/$name" "$dest"
      echo "Installed $name"
    fi
  elif [[ -L "$dest" ]]; then
    unlink "$dest"
    echo "Removed $name"
  fi
done
