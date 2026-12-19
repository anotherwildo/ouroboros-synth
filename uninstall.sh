#!/bin/sh
# Removes what install.sh put in place. Your saved patches stay in
# ~/.local/share/ouroboros-synth.
rm -f "$HOME/.local/bin/ouroboros-synth" "$HOME/.clap/Ouroboros Synth.clap"
rm -rf "$HOME/.vst3/Ouroboros Synth.vst3"
rm -f "$HOME/.local/share/applications/ouroboros-synth.desktop" "$HOME/.local/share/icons/hicolor/scalable/apps/ouroboros-synth.svg"
echo "Removed Ouroboros Synth."
