#!/bin/sh
# Install Ouroboros Synth for your user:
#   the app         ~/.local/bin/ouroboros-synth (+ menu entry and icon)
#   the plugins     ~/.clap/Ouroboros Synth.clap and ~/.vst3/Ouroboros Synth.vst3
# Run it from the unzipped release, or from the source folder (it builds first).
set -e
cd "$(dirname "$0")"
if [ -e "Ouroboros Synth.clap" ]; then
    src=.
else
    command -v cargo >/dev/null || { echo "Rust isn't installed: sudo dnf install cargo jack-audio-connection-kit-devel libX11-devel mesa-libGL-devel"; exit 1; }
    cargo run --release -p xtask -- bundle ouroboros-synth --release
    cp target/release/ouroboros-synth target/bundled/
    src=target/bundled
fi
mkdir -p "$HOME/.local/bin" "$HOME/.clap" "$HOME/.vst3" \
    "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/scalable/apps"
install -m 0755 "$src/ouroboros-synth" "$HOME/.local/bin/ouroboros-synth"
cp -f "$src/Ouroboros Synth.clap" "$HOME/.clap/"
rm -rf "$HOME/.vst3/Ouroboros Synth.vst3"
cp -r "$src/Ouroboros Synth.vst3" "$HOME/.vst3/"
d=data; [ -e ouroboros-synth.desktop ] && d=.
cp -f "$d/ouroboros-synth.desktop" "$HOME/.local/share/applications/"
cp -f "$d/ouroboros-synth.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/"
command -v update-desktop-database >/dev/null && update-desktop-database -q "$HOME/.local/share/applications" || true
echo "Installed. Open Ouroboros Synth from your app menu, or rescan plug-ins in your DAW and add it to an instrument track."
