#!/usr/bin/env sh
set -eu

BIN_NAME="reel-cli"
REPO="${REEL_CLI_REPO:-ParthJadhav/reel-cli}"
INSTALL_DIR="${REEL_CLI_INSTALL_DIR:-$HOME/.local/bin}"
VERSION="${REEL_CLI_VERSION:-latest}"
DOWNLOADER=""

say() {
  printf '%s\n' "$*"
}

fail() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

have() {
  command -v "$1" >/dev/null 2>&1
}

with_sudo() {
  if [ "$(id -u)" -eq 0 ]; then
    "$@"
  elif have sudo; then
    sudo "$@"
  else
    fail "sudo is required to install missing system packages"
  fi
}

choose_downloader() {
  if have curl; then
    DOWNLOADER="curl"
  elif have wget; then
    DOWNLOADER="wget"
  else
    fail "install curl or wget, then run this installer again"
  fi
}

download() {
  if [ "$DOWNLOADER" = "curl" ]; then
    curl -fsSL "$1" -o "$2"
  else
    wget -q "$1" -O "$2"
  fi
}

ensure_install_dir() {
  mkdir -p "$INSTALL_DIR"
}

ensure_path() {
  case ":$PATH:" in
    *":$INSTALL_DIR:"*) return 0 ;;
  esac

  export PATH="$INSTALL_DIR:$PATH"

  shell_name=$(basename "${SHELL:-sh}")
  case "$shell_name" in
    zsh) profile="${ZDOTDIR:-$HOME}/.zshrc" ;;
    bash) profile="$HOME/.bashrc" ;;
    *) profile="$HOME/.profile" ;;
  esac

  touch "$profile" 2>/dev/null || return 0
  if ! grep -F "$INSTALL_DIR" "$profile" >/dev/null 2>&1; then
    {
      printf '\n'
      printf 'export PATH="%s:$PATH"\n' "$INSTALL_DIR"
    } >>"$profile"
    say "Added $INSTALL_DIR to PATH in $profile."
  fi
}

install_linux_ffmpeg() {
  if have apt-get; then
    with_sudo apt-get update
    with_sudo apt-get install -y ffmpeg python3 ca-certificates
  elif have dnf; then
    with_sudo dnf install -y ffmpeg python3 ca-certificates
  elif have yum; then
    with_sudo yum install -y ffmpeg python3 ca-certificates
  elif have pacman; then
    with_sudo pacman -Sy --needed --noconfirm ffmpeg python ca-certificates
  elif have zypper; then
    with_sudo zypper --non-interactive install ffmpeg python3 ca-certificates
  elif have apk; then
    with_sudo apk add --no-cache ffmpeg python3 ca-certificates
  else
    fail "could not find a supported Linux package manager for FFmpeg"
  fi
}

install_yt_dlp_binary() {
  ensure_install_dir
  ensure_path
  if ! have python3; then
    fail "python3 is required for yt-dlp; install python3, then run this installer again"
  fi
  say "Installing yt-dlp..."
  download "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp" "$INSTALL_DIR/yt-dlp"
  chmod 0755 "$INSTALL_DIR/yt-dlp"
}

install_runtime_tools() {
  os=$(uname -s)

  if ! have ffmpeg || ! have ffprobe; then
    say "Installing FFmpeg..."
    case "$os" in
      Darwin)
        if have brew; then
          brew install ffmpeg
        else
          fail "Homebrew is required to install FFmpeg automatically on macOS"
        fi
        ;;
      Linux)
        install_linux_ffmpeg
        ;;
      *)
        fail "unsupported operating system: $os"
        ;;
    esac
  fi

  if ! have yt-dlp; then
    if [ "$os" = "Darwin" ] && have brew; then
      say "Installing yt-dlp..."
      brew install yt-dlp
    else
      install_yt_dlp_binary
    fi
  fi
}

target_triple() {
  os=$(uname -s)
  arch=$(uname -m)

  case "$os:$arch" in
    Darwin:arm64 | Darwin:aarch64) printf '%s\n' "aarch64-apple-darwin" ;;
    Darwin:x86_64) printf '%s\n' "x86_64-apple-darwin" ;;
    Linux:x86_64 | Linux:amd64) printf '%s\n' "x86_64-unknown-linux-gnu" ;;
    *) fail "no prebuilt reel-cli release for $os/$arch yet" ;;
  esac
}

release_base_url() {
  if [ "$VERSION" = "latest" ]; then
    printf 'https://github.com/%s/releases/latest/download\n' "$REPO"
  else
    printf 'https://github.com/%s/releases/download/%s\n' "$REPO" "$VERSION"
  fi
}

install_from_homebrew_if_available() {
  if [ "$(uname -s)" != "Darwin" ] || ! have brew; then
    return 1
  fi
  if [ "${REEL_CLI_NO_BREW:-0}" = "1" ]; then
    return 1
  fi

  say "Installing reel-cli with Homebrew..."
  if brew install ParthJadhav/tap/reel-cli; then
    "$BIN_NAME" --doctor
    say "Installed reel-cli with Homebrew."
    return 0
  fi

  say "Homebrew formula was not available; falling back to the GitHub release."
  return 1
}

install_reel_cli() {
  target=$(target_triple)
  base_url=$(release_base_url)
  archive_name="$BIN_NAME-$target.tar.gz"
  archive_url="$base_url/$archive_name"
  tmp_dir=$(mktemp -d 2>/dev/null || mktemp -d -t reel-cli)
  archive_path="$tmp_dir/$archive_name"

  say "Installing $BIN_NAME from $archive_url..."
  if ! download "$archive_url" "$archive_path"; then
    rm -rf "$tmp_dir"
    fail "could not download $archive_url"
  fi

  tar -xzf "$archive_path" -C "$tmp_dir"
  if [ ! -f "$tmp_dir/$BIN_NAME" ]; then
    rm -rf "$tmp_dir"
    fail "release archive did not contain $BIN_NAME"
  fi

  ensure_install_dir
  cp "$tmp_dir/$BIN_NAME" "$INSTALL_DIR/$BIN_NAME"
  chmod 0755 "$INSTALL_DIR/$BIN_NAME"
  rm -rf "$tmp_dir"
}

main() {
  choose_downloader
  ensure_install_dir
  ensure_path

  if install_from_homebrew_if_available; then
    exit 0
  fi

  install_runtime_tools
  install_reel_cli

  "$INSTALL_DIR/$BIN_NAME" --doctor
  say "Installed $BIN_NAME to $INSTALL_DIR/$BIN_NAME."
}

main "$@"
