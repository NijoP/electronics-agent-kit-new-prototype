#!/bin/sh
# EAK release installer for Linux and macOS (POSIX sh). Installs the prebuilt `eak` CLI (+ `eak-mcp`) and
# the desktop app from a GitHub release, after checking every file against the release's SHA256SUMS.
#
#   curl -fsSL https://raw.githubusercontent.com/NijoP/electronics-agent-kit-new-prototype/main/scripts/install.sh | sh
#   curl -fsSL .../scripts/install.sh | sh -s -- update
#
# Usage: install.sh [COMMAND] [OPTIONS]
#   install    install the latest release, or the one named by --version (default command)
#   update     move an existing install to the latest release (or --version); keeps the old one for rollback
#   rollback   switch back to the version that was active before the last install/update
#   uninstall  remove what this installer installed (never your projects or settings)
#   status     print the installed version, the rollback version and where things are
# Options:
#   --version TAG  use this release tag (e.g. v0.2.0-rc.1) instead of the latest
#   --cli-only     install only the eak CLI and eak-mcp, not the desktop app
#   --force        reinstall even if TAG is active; replace an ~/.local/bin/eak this installer did not create
# Environment: EAK_VERSION (= --version), EAK_CLI_ONLY=1, EAK_UNINSTALL=1 (= uninstall), EAK_REPO=owner/name,
#   EAK_HOME (default ~/.local/share/eak-release), EAK_BIN_DIR (default ~/.local/bin),
#   GITHUB_TOKEN or GH_TOKEN (optional, lifts the GitHub API rate limit),
#   EAK_ASSET_DIR=<dir> (use release files from this directory instead of downloading; used by CI).
# Never runs sudo, never launches the app, never touches your projects or settings.
set -eu

die() {
  printf '\neak-install: ERROR: %s\n' "$1" >&2
  shift
  for l in "$@"; do printf '    %s\n' "$l" >&2; done
  exit 1
}
say() { printf '%s\n' "$*"; }
usage() {
  if [ -f "$0" ]; then sed -n '2,22p' "$0" | sed 's/^# \{0,1\}//'
  else say "Usage: install.sh [install|update|rollback|uninstall|status] [--version TAG] [--cli-only] [--force] (docs/INSTALL.md)"; fi
}

REPO="${EAK_REPO:-NijoP/electronics-agent-kit-new-prototype}"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
ROOT="${EAK_HOME:-$DATA/eak-release}"
BIN_DIR="${EAK_BIN_DIR:-$HOME/.local/bin}"
RAW="https://raw.githubusercontent.com/$REPO/main/scripts/install.sh"
CMD=install
VERSION="${EAK_VERSION:-}"
CLI_ONLY="${EAK_CLI_ONLY:-0}"
FORCE=0
[ "${EAK_UNINSTALL:-0}" != 1 ] || CMD=uninstall

while [ $# -gt 0 ]; do
  case "$1" in
    install|update|rollback|uninstall|status) CMD="$1" ;;
    --uninstall) CMD=uninstall ;;
    --version) [ $# -ge 2 ] || die "--version needs a release tag, e.g. --version v0.2.0-rc.1"; VERSION="$2"; shift ;;
    --version=*) VERSION="${1#*=}" ;;
    --cli-only) CLI_ONLY=1 ;;
    --force) FORCE=1 ;;
    --no-launch) ;; # accepted for older callers: this installer never launches the app
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument '$1'" "Run with --help to see the commands and options." ;;
  esac
  shift
done
case "$REPO" in */*) ;; *) die "EAK_REPO must look like owner/name, got '$REPO'" ;; esac
case "$VERSION" in [0-9]*) VERSION="v$VERSION" ;; esac
case "$VERSION" in *[!A-Za-z0-9._-]*) die "invalid release tag '$VERSION'" ;; esac

# ------------------------------------------------------------------ platform
case "$(uname -s)" in
  Linux) OS=linux ;;
  Darwin) OS=macos ;;
  *) die "unsupported OS '$(uname -s)'" "On Windows use scripts/install.ps1 (see docs/INSTALL.md)." ;;
esac
case "$(uname -m)" in
  x86_64|amd64) ARCH=x86_64 ;;
  aarch64|arm64) ARCH=aarch64 ;;
  *) die "unsupported CPU architecture '$(uname -m)'" "Releases exist for Linux x86_64 and macOS x86_64/arm64." ;;
esac
if [ "$OS" = macos ] && [ "$ARCH" = x86_64 ] && [ "$(sysctl -in sysctl.proc_translated 2>/dev/null || echo 0)" = 1 ]; then
  ARCH=aarch64 # running under Rosetta: use the native Apple Silicon build
fi
[ "$OS-$ARCH" != linux-aarch64 ] || die "no Linux arm64 release exists yet" "Only linux-x86_64 is published; build from source instead (docs/INSTALL.md)."
CLI_ASSET="eak-cli-$OS-$ARCH.tar.gz"
if [ "$OS" = linux ]; then DESK_ASSET="eak-linux-$ARCH.AppImage"; else DESK_ASSET="eak-macos-$ARCH.dmg"; fi
if [ "$OS" = linux ]; then SRC_INFO="$DATA/eak/source-install.info"; else SRC_INFO="$HOME/Library/Application Support/EAK-installer/source-install.info"; fi
MARK='# eak-release-install'

# ------------------------------------------------------------------ installed state
link_tag() { t="$(readlink "$ROOT/$1" 2>/dev/null || true)"; if [ -n "$t" ] && [ -d "$ROOT/$t" ]; then basename "$t"; fi; }
has_desktop() { [ -d "$ROOT/versions/$1/app" ] || [ -d "$ROOT/versions/$1/EAK.app" ]; }
mac_app_dir() { cat "$ROOT/app-location" 2>/dev/null || true; }
ours_bin() { # $1: a path in BIN_DIR; true when this installer created it
  case "$(readlink "$1" 2>/dev/null || true)" in "$ROOT"/*) return 0 ;; esac
  [ -f "$1" ] && grep -q "^$MARK" "$1" 2>/dev/null
}
is_eak_bundle() { grep -q 'dev.eak.desktop' "$1/Contents/Info.plist" 2>/dev/null; }

if [ "$CMD" = status ]; then
  CUR="$(link_tag current)"
  if [ -z "$CUR" ]; then say "installed: none"; else
    say "installed: $CUR"
    say "previous: $(link_tag previous)"
    if has_desktop "$CUR"; then say "components: cli desktop"; else say "components: cli"; fi
    say "cli: $BIN_DIR/eak $BIN_DIR/eak-mcp"
    if [ "$OS" = linux ] && has_desktop "$CUR"; then say "desktop: $BIN_DIR/eak-desktop"; fi
    if [ "$OS" = macos ] && [ -n "$(mac_app_dir)" ]; then say "desktop: $(mac_app_dir)/EAK.app"; fi
    say "files: $ROOT"
  fi
  [ ! -f "$SRC_INFO" ] || say "note: a source-built EAK is also installed (record: $SRC_INFO)"
  [ ! -f "$DATA/eak/VERSION" ] || say "note: an older prebuilt install exists in $DATA/eak (the next install replaces it)"
  exit 0
fi

# ------------------------------------------------------------------ activation (shared by install, update, rollback)
# Points current at versions/$1; the commands and the desktop app follow it. Returns non-zero on failure.
activate() {
  ln -sfn "versions/$1" "$ROOT/current" || return 1
  mkdir -p "$BIN_DIR" || return 1
  for b in eak eak-mcp; do rm -f "$BIN_DIR/$b"; ln -s "$ROOT/current/bin/$b" "$BIN_DIR/$b" || return 1; done
  if [ "$OS" = linux ]; then
    if has_desktop "$1"; then
      printf '#!/bin/sh\n%s\nexec "%s/current/app/AppRun" "$@"\n' "$MARK" "$ROOT" > "$BIN_DIR/eak-desktop" || return 1
      chmod 755 "$BIN_DIR/eak-desktop"
      mkdir -p "$DATA/applications" "$DATA/icons/hicolor/128x128/apps" || return 1
      icon="$(find "$ROOT/current/app" -maxdepth 6 -name '*.png' -path '*128x128*' 2>/dev/null | head -n1)"
      [ -z "$icon" ] || cp "$icon" "$DATA/icons/hicolor/128x128/apps/eak.png" || return 1
      printf '[Desktop Entry]\n%s\nType=Application\nName=EAK\nComment=Electronics Agent Kit\nExec=%s\nIcon=%s\nTerminal=false\nCategories=Development;Electronics;\n' \
        "$MARK" "$BIN_DIR/eak-desktop" "$DATA/icons/hicolor/128x128/apps/eak.png" > "$DATA/applications/eak.desktop" || return 1
    elif ours_bin "$BIN_DIR/eak-desktop"; then
      rm -f "$BIN_DIR/eak-desktop" "$DATA/applications/eak.desktop"
    fi
  elif has_desktop "$1"; then
    dest="$(mac_app_dir)"
    if [ -z "$dest" ]; then dest=/Applications; [ -w "$dest" ] || { dest="$HOME/Applications"; mkdir -p "$dest" || return 1; }; fi
    if [ -e "$dest/EAK.app" ] && ! is_eak_bundle "$dest/EAK.app"; then
      printf 'eak-install: %s/EAK.app is not an EAK app bundle; not replacing it\n' "$dest" >&2; return 1
    fi
    pkill -f "EAK.app/Contents/MacOS" 2>/dev/null || true
    rm -rf "$dest/EAK.app.new"
    ditto "$ROOT/versions/$1/EAK.app" "$dest/EAK.app.new" || return 1
    rm -rf "$dest/EAK.app" || return 1
    mv "$dest/EAK.app.new" "$dest/EAK.app" || return 1
    xattr -dr com.apple.quarantine "$dest/EAK.app" 2>/dev/null || true
    printf '%s\n' "$dest" > "$ROOT/app-location"
  fi
}

LOCK=""; TMP=""; STAGE=""
cleanup() { rm -rf "$TMP" "$STAGE" "$LOCK"; }
trap cleanup EXIT
trap 'exit 130' INT TERM
lock() {
  mkdir -p "$ROOT/versions" || die "cannot create $ROOT"
  mkdir "$ROOT/.lock" 2>/dev/null || die "another EAK install is running" "If none is, remove the stale lock: rm -r '$ROOT/.lock'"
  LOCK="$ROOT/.lock"
}

# ------------------------------------------------------------------ rollback
if [ "$CMD" = rollback ]; then
  CUR="$(link_tag current)"; PREV="$(link_tag previous)"
  [ -n "$CUR" ] || die "EAK is not installed by this installer; there is nothing to roll back"
  [ -n "$PREV" ] || die "no previous version is kept, so there is nothing to roll back to" "One is kept after an install or update that changes the version."
  lock
  say "Rolling back EAK $CUR -> $PREV"
  activate "$PREV" || { activate "$CUR" || true; die "rollback failed; EAK $CUR is still active"; }
  ln -sfn "versions/$CUR" "$ROOT/previous"
  say "EAK $PREV is active again. Run 'rollback' once more to return to $CUR."
  exit 0
fi

# ------------------------------------------------------------------ uninstall
if [ "$CMD" = uninstall ]; then
  found=0
  for b in eak eak-mcp eak-desktop; do
    if ours_bin "$BIN_DIR/$b"; then rm -f "$BIN_DIR/$b"; found=1; fi
  done
  if [ "$OS" = linux ]; then
    pkill -f "$ROOT/" 2>/dev/null || true
    if grep -q "^$MARK" "$DATA/applications/eak.desktop" 2>/dev/null; then
      rm -f "$DATA/applications/eak.desktop" "$DATA/icons/hicolor/128x128/apps/eak.png"
    fi
  else
    dest="$(mac_app_dir)"
    if [ -n "$dest" ] && is_eak_bundle "$dest/EAK.app"; then
      pkill -f "EAK.app/Contents/MacOS" 2>/dev/null || true
      rm -rf "$dest/EAK.app" || say "could not remove $dest/EAK.app; run: sudo rm -rf '$dest/EAK.app'"
      found=1
    fi
  fi
  if [ -d "$ROOT" ]; then rm -rf "$ROOT"; found=1; fi
  if [ "$found" = 1 ]; then say "EAK removed. Your projects and settings were not touched."
  else say "EAK is not installed by this installer; nothing was removed."; fi
  [ ! -f "$SRC_INFO" ] || say "A source-built EAK is still installed; remove it with: curl -fsSL https://raw.githubusercontent.com/$REPO/main/install.sh | bash -s -- --source --uninstall"
  exit 0
fi

# ------------------------------------------------------------------ install / update: checks
say "EAK installer: $CMD on $OS-$ARCH"
CUR="$(link_tag current)"
if [ "$CMD" = update ]; then
  [ -n "$CUR" ] || die "EAK is not installed by this installer, so there is nothing to update" "Install it with: curl -fsSL $RAW | sh"
  has_desktop "$CUR" || CLI_ONLY=1 # an update keeps the components the install has
fi
[ ! -f "$SRC_INFO" ] || die "a source-built EAK is already installed (record: $SRC_INFO)" \
  "Both would own $BIN_DIR/eak. Remove it first: curl -fsSL https://raw.githubusercontent.com/$REPO/main/install.sh | bash -s -- --source --uninstall"
for b in eak eak-mcp; do
  # The older prebuilt installer wrote ~/.local/bin/eak as a desktop launcher (exec .../app/AppRun): ours to replace.
  if [ -e "$BIN_DIR/$b" ] && ! ours_bin "$BIN_DIR/$b" && ! grep -q '/app/AppRun' "$BIN_DIR/$b" 2>/dev/null && [ "$FORCE" != 1 ]; then
    die "$BIN_DIR/$b exists and was not installed by this installer" "Remove it, or run again with --force to replace it."
  fi
done

missing=""
need() { command -v "$1" >/dev/null 2>&1 || missing="$missing $1"; }
[ -n "${EAK_ASSET_DIR:-}" ] || need curl
need tar; need mktemp; need awk
if command -v sha256sum >/dev/null 2>&1; then SHA=sha256sum; elif command -v shasum >/dev/null 2>&1; then SHA="shasum -a 256"; else missing="$missing sha256sum-or-shasum"; fi
if [ "$OS" = macos ] && [ "$CLI_ONLY" != 1 ]; then need hdiutil; need ditto; fi
[ -z "$missing" ] || die "missing required tools:$missing" "Install them with your package manager and run the installer again."
if [ "$OS" = linux ]; then
  glibc="$(ldd --version 2>&1 | head -n1 | grep -oE '[0-9]+\.[0-9]+$' || echo 0)"
  [ "$(printf '%s\n2.35\n' "$glibc" | sort -t. -k1,1n -k2,2n | head -n1)" = 2.35 ] \
    || die "glibc $glibc is older than 2.35, which the release binaries need" "Use Ubuntu 22.04+, Debian 12+, Fedora 36+ or similar, or build from source."
fi

# ------------------------------------------------------------------ resolve the release
api() {
  tok="${GITHUB_TOKEN:-${GH_TOKEN:-}}"
  if [ -n "$tok" ]; then curl -fsSL --proto '=https' --tlsv1.2 -H "Authorization: Bearer $tok" "https://api.github.com/repos/$REPO/$1"
  else curl -fsSL --proto '=https' --tlsv1.2 "https://api.github.com/repos/$REPO/$1"; fi
}
if [ -n "${EAK_ASSET_DIR:-}" ]; then
  TAG="${VERSION:-local}"; FORCE=1
  say "using local release files in $EAK_ASSET_DIR (as $TAG)"
elif [ -n "$VERSION" ]; then
  TAG="$VERSION"
else
  # EAK_RELEASES_JSON (a saved releases API response) lets CI test this lookup.
  if [ -n "${EAK_RELEASES_JSON:-}" ]; then rels="$(cat "$EAK_RELEASES_JSON")"; else rels="$(api 'releases?per_page=30')"; fi || die "could not query the GitHub releases API for $REPO" \
    "Check your network, or pin a version: --version v0.2.0-rc.1 (GITHUB_TOKEN lifts a rate limit)."
  # Newest release whose tag is v<digit>... and that is not a draft (pre-releases count, as in install.ps1).
  # Each release object has "tag_name" before its own "draft"; escaped quotes (\") inside a body never match.
  TAG="$(printf '%s\n' "$rels" | grep -oE '(^|[^\\])"(tag_name|draft)": *("[^"]*"|true|false)' \
    | awk '/"tag_name"/ { t = $0; sub(/^.*"tag_name": *"/, "", t); sub(/"$/, "", t); next }
           /"draft"/ { if (t ~ /^v[0-9]/ && $0 ~ /false$/) { print t; exit } t = "" }')"
  [ -n "$TAG" ] || die "no versioned EAK release (tag v*) is published in $REPO"
fi
say "release: $TAG (active now: ${CUR:-none})"
if [ "$TAG" = "$CUR" ] && [ "$FORCE" != 1 ]; then
  say "EAK $TAG is already installed and active; nothing to do (--force reinstalls it)."
  exit 0
fi

# ------------------------------------------------------------------ download and verify everything first
lock
TMP="$(mktemp -d "${TMPDIR:-/tmp}/eak-install.XXXXXX")"
fetch() {
  if [ -n "${EAK_ASSET_DIR:-}" ]; then cp "$EAK_ASSET_DIR/$1" "$TMP/$1" 2>/dev/null
  else curl -fsSL --proto '=https' --tlsv1.2 --retry 3 -o "$TMP/$1" "https://github.com/$REPO/releases/download/$TAG/$1"; fi
}
fetch SHA256SUMS || die "release $TAG was not found, or it has no SHA256SUMS" "See https://github.com/$REPO/releases. Nothing was changed."
ASSETS="$CLI_ASSET"; [ "$CLI_ONLY" = 1 ] || ASSETS="$ASSETS $DESK_ASSET"
for a in $ASSETS; do
  say "downloading $a"
  fetch "$a" || die "release $TAG has no file $a for $OS-$ARCH" "Nothing was changed."
  want="$(awk -v n="$a" '{f=$2; sub(/^\*/, "", f)} f == n {print $1; exit}' "$TMP/SHA256SUMS")"
  [ -n "$want" ] || die "SHA256SUMS of $TAG has no entry for $a" "Nothing was changed."
  # shellcheck disable=SC2086 # $SHA is a command with arguments
  got="$($SHA "$TMP/$a" | awk '{print $1}')"
  [ "$got" = "$want" ] || die "SHA-256 mismatch for $a" "expected $want" "got      $got" "The file is corrupt or was tampered with. Nothing was changed."
  say "  sha256 OK $got"
done

# ------------------------------------------------------------------ stage the new version (the active one is untouched)
STAGE="$ROOT/versions/.stage.$$"
mkdir -p "$STAGE/bin"
tar -xzf "$TMP/$CLI_ASSET" -C "$STAGE/bin" || die "could not unpack $CLI_ASSET" "Nothing was changed."
for b in eak eak-mcp; do [ -x "$STAGE/bin/$b" ] || die "$CLI_ASSET has no executable $b" "Nothing was changed."; done
"$STAGE/bin/eak" --help >/dev/null 2>&1 || die "the $TAG eak CLI does not run on this machine ('eak --help' failed)" "Nothing was changed."
if [ "$CLI_ONLY" != 1 ]; then
  if [ "$OS" = linux ]; then
    chmod +x "$TMP/$DESK_ASSET"
    (cd "$STAGE" && "$TMP/$DESK_ASSET" --appimage-extract >/dev/null 2>&1) || die "could not unpack $DESK_ASSET" "Nothing was changed."
    mv "$STAGE/squashfs-root" "$STAGE/app" || die "unpacking $DESK_ASSET produced no files" "Nothing was changed."
    [ -x "$STAGE/app/AppRun" ] || die "$DESK_ASSET has no AppRun" "Nothing was changed."
  else
    mkdir "$TMP/mnt"
    printf 'Y\n' | hdiutil attach -nobrowse -readonly -quiet -mountpoint "$TMP/mnt" "$TMP/$DESK_ASSET" >/dev/null \
      || die "could not mount $DESK_ASSET" "Nothing was changed."
    app="$(find "$TMP/mnt" -maxdepth 1 -name '*.app' | head -n1)"
    if [ -n "$app" ]; then ditto "$app" "$STAGE/EAK.app" || app=""; fi
    hdiutil detach -quiet "$TMP/mnt" || true
    { [ -n "$app" ] && is_eak_bundle "$STAGE/EAK.app"; } || die "$DESK_ASSET does not contain the EAK app" "Nothing was changed."
  fi
fi
printf 'tag=%s\nrepo=%s\ninstalled_at=%s\n' "$TAG" "$REPO" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$STAGE/RELEASE"

# ------------------------------------------------------------------ switch
OLD=""
if [ -e "$ROOT/versions/$TAG" ]; then OLD="$ROOT/versions/.old.$$"; mv "$ROOT/versions/$TAG" "$OLD"; fi
mv "$STAGE" "$ROOT/versions/$TAG"; STAGE=""
if ! activate "$TAG"; then
  rm -rf "$ROOT/versions/$TAG"
  [ -z "$OLD" ] || mv "$OLD" "$ROOT/versions/$TAG"
  if [ -n "$CUR" ]; then activate "$CUR" || true; die "could not activate $TAG; EAK $CUR is still the active version"; fi
  rm -f "$ROOT/current"; die "could not activate $TAG; nothing is installed"
fi
[ -z "$OLD" ] || rm -rf "$OLD"
if [ -n "$CUR" ] && [ "$CUR" != "$TAG" ]; then ln -sfn "versions/$CUR" "$ROOT/previous"; fi
# Keep only the active version and the rollback version.
PREV="$(link_tag previous)"
for d in "$ROOT/versions"/*; do
  n="$(basename "$d")"
  [ "$n" = "$TAG" ] || [ "$n" = "$PREV" ] || rm -rf "$d"
done
# The older prebuilt installer kept its app in $DATA/eak (app/, VERSION); this install replaces it.
if [ -f "$DATA/eak/VERSION" ]; then rm -rf "$DATA/eak/app" "$DATA/eak/VERSION"; say "removed the older prebuilt install in $DATA/eak"; fi

say ""
say "EAK $TAG is installed${PREV:+ (rollback keeps $PREV)}."
say "  CLI: $BIN_DIR/eak and $BIN_DIR/eak-mcp"
if [ "$CLI_ONLY" != 1 ]; then
  if [ "$OS" = linux ]; then say "  Desktop app: EAK in your applications menu, or run $BIN_DIR/eak-desktop"
  else say "  Desktop app: $(mac_app_dir)/EAK.app (unsigned: if macOS blocks it, right-click > Open once)"; fi
fi
case ":$PATH:" in *":$BIN_DIR:"*) ;; *) say "  Add $BIN_DIR to your PATH to run eak from any terminal." ;; esac
say "  Update: curl -fsSL $RAW | sh -s -- update"
say "  Roll back: curl -fsSL $RAW | sh -s -- rollback"
say "  Uninstall: curl -fsSL $RAW | sh -s -- uninstall"
