Ouroboros Synth for macOS (Apple Silicon and Intel)

The app:  drag "Ouroboros Synth.app" to Applications.
Plugins:  copy "Ouroboros Synth.clap" to ~/Library/Audio/Plug-Ins/CLAP
          and "Ouroboros Synth.vst3" to ~/Library/Audio/Plug-Ins/VST3

@FIRST_OPEN@
If macOS still refuses, run:
  xattr -dr com.apple.quarantine "/Applications/Ouroboros Synth.app"
(and the same for the plugins) in Terminal.

Keyboards and controllers: plug them in and play, before or after opening the app.
Sound goes to the Mac's default output, and the Audio in module hears its default
input (System Settings > Sound). macOS asks to use the microphone for that.

Patches are saved in ~/Library/Application Support/ouroboros-synth/patches.
