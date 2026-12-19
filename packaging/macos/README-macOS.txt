Ouroboros Synth for macOS (Apple Silicon and Intel)

The app:  drag "Ouroboros Synth.app" to Applications.
Plugins:  copy "Ouroboros Synth.clap" to ~/Library/Audio/Plug-Ins/CLAP
          and "Ouroboros Synth.vst3" to ~/Library/Audio/Plug-Ins/VST3

It isn't signed with an Apple developer account, so the first time you open
the app, right-click it and choose Open. If macOS still refuses, run:
  xattr -dr com.apple.quarantine "/Applications/Ouroboros Synth.app"
(and the same for the plugins) in Terminal.

Patches are saved in ~/Library/Application Support/ouroboros-synth/patches.
