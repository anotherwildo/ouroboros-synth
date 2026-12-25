# Ouroboros Synth

A modular, repatchable virtual synth room. Every module's outputs can go into any input, and onto any knob, so any patch can become any instrument. It runs as a standalone app and as a CLAP or VST3 plugin in any DAW, on Linux, macOS and Windows, and it is the Synth room of [Ouroboros Studio](https://github.com/anotherwildo/ouroboros-studio).

![The rack](docs/screenshot-rack.png)

## What's in the rack

| Kind | Modules |
| --- | --- |
| Oscillators & noise | VCO (band-limited saw, pulse, triangle, sine, sub; exp and linear FM, PWM, hard sync, drift), Supersaw, Noise (white, pink, brown, wander), LFO (free or tempo-synced) |
| Advanced voices | Wavetable (8 morphing waves), FM (4 operators, 8 algorithms), Additive (32 partials), Plucked string, Modal drum (membrane, bar, bell, wood, plate), Granular, Sampler, BeatPad drums |
| Filters | Ladder (24/12 dB, band-pass, high-pass), State-variable (4 outputs), Comb, Vowel |
| Envelopes & modulation | ADSR, Function (looping AD), VCA, Slew, Envelope follower |
| Sequencers & clocks | Clock, 16-step sequencer, Arpeggiator, Euclidean rhythms, Clock divider, Quantizer (10 scales), Turing machine |
| Logic & random | Sample & hold, Random, Logic (AND/OR/XOR/NOT), Comparator, Coin toss |
| Effects | Ouroboros FX (all 18 of the looper's effects), Stereo delay, Wavefolder, Ring modulator |
| Utilities | Mixer, Attenuverter & offset, Pan, Crossfade, Poly to mono, Mono to poly, Scope, Tuner |
| In & out | Keyboard, Main out, Audio in, MIDI CC, Macros, Transport, MIDI out, CV/gate out, To Ouroboros loop |

Modules marked POLY run once per voice (up to 16). Poly signals into a mono module are summed; mono signals into a poly one reach every voice. Cables may loop back for feedback.

## Patching

- **Cables:** drag from an output (square) to an input (round). Drag a plugged-in input to move its cable; shift-drag adds another. Right-click a jack to set a cable's amount or unplug it. Jack colours: yellow audio, blue pitch (1 V/oct), red gates, green modulation.
- **Patch matrix:** the same patch as a grid of outputs against inputs, plus a list of modulation onto knobs. Good for big patches and touch screens.
- **Knobs:** drag, scroll or double-click to reset. Right-click for MIDI learn, to route any output onto the knob, or to reset it.
- **Presets:** 17 voices built from the rack's modules, from a classic poly and an acid bass line to FM electric piano, wavetable pads, plucked strings, marimba, a generative patch, a granular cloud, Euclidean drums and a guitar synth filter. Each puts its main knobs on the eight macros, which show as automatable parameters in your DAW. Save your own patches, or import and export them as files.

![Patch matrix](docs/screenshot-matrix.png)

## Shared with the other apps

- **Ouroboros FX** is the Ouroboros looper's own effects code, so they sound the same in both.
- **BeatPad drums** is BeatPad's drum engine (`beatpad-core`), with the same kits, including kits you saved in BeatPad.
- **To Ouroboros loop** sends audio on its own output so an Ouroboros track can record it.
- The engine (`synth-core`) has no plugin or UI code, so Ouroboros Studio's Synth room runs exactly the same rack.

## Controllers and outside gear

- **Any MIDI keyboard or controller** plays it: notes, velocity, pitch bend, mod wheel, sustain and aftertouch. MIDI learn maps any knob, fader or pad to any knob or macro. Ready-made maps follow the factory settings of a few common controllers (Akai MIDImix and MPD218, M-Audio Keystation 49). For any other, the Controllers tab imports and exports maps for the macros and volume; find and share them in the [controller map library](https://williammaitland.net/controller-maps).
- **Hardware synths:** the MIDI out module sends notes (one per voice) and two CCs on the plugin's MIDI output. In the Linux app, connect it in qpwgraph or route it with MIDI Bridge; on macOS and Windows, use the plugin in a DAW for this.
- **Eurorack:** the CV/gate out module sends eight DC signals on the plugin's CV outputs. The macOS and Windows apps have no CV outputs, so use the plugin there. Use a DC-coupled audio interface and calibrate with the tuner.
- **Audio in:** run a guitar, mic or drum machine through the filters, granular and effects.
- **Clock:** sequencers, synced LFOs and delays follow the DAW's tempo and position, and keep running when it stops; or switch to the internal clock.

## Listen

Demos rendered straight from the presets (9 seconds each): [classic poly](docs/audio/classic-poly.mp3) · [acid bass line](docs/audio/acid-bass-line.mp3) · [FM electric piano](docs/audio/fm-electric-piano.mp3) · [wavetable pad](docs/audio/wavetable-pad.mp3) · [plucked strings](docs/audio/plucked-strings.mp3) · [generative ambient](docs/audio/generative-ambient.mp3) · [Euclidean drums](docs/audio/euclidean-drums.mp3) · [west coast bongo](docs/audio/west-coast-bongo.mp3)

## Install

**Linux:** download the zip from [Releases](https://github.com/anotherwildo/ouroboros-synth/releases), unzip it and run `./install.sh`. That installs the app (in your app menu), `Ouroboros Synth.clap` in `~/.clap` and `Ouroboros Synth.vst3` in `~/.vst3`. The app uses JACK, which PipeWire provides on Fedora.

From source: `./install.sh` builds first (Fedora: `sudo dnf install cargo jack-audio-connection-kit-devel alsa-lib-devel libX11-devel mesa-libGL-devel wayland-devel`).

**macOS:** a test build for Apple Silicon and Intel is at [mac-beta](https://github.com/anotherwildo/ouroboros-synth/releases/download/mac-beta/OuroborosSynth-macOS-beta.zip). It isn't signed with an Apple developer account, so the first time, open it once, then go to **System Settings > Privacy & Security** and click **Open Anyway**.

In the app, plug in a keyboard or controller and play; it doesn't matter whether the app is already open.

**Windows 10 or 11:** run `OuroborosSynth-…-Windows-Setup.exe` from the [latest release](https://github.com/anotherwildo/ouroboros-synth/releases) that has one. It installs the app and, if you leave them ticked, the CLAP and VST3 plugins. Until it's signed, Windows warns you: click **More info**, then **Run anyway**.

- The app plays every connected keyboard and controller, including ones you plug in later. If one does nothing, close other programs that use it: many work with one program at a time.
- Sound goes to Windows's default output, which adds some delay to what you play. For the least delay, pick your interface's own ASIO driver in the app's **Audio** menu (it shows once an ASIO driver is installed), then the smallest block size that doesn't crackle, and which of its inputs (for the Audio in module) and outputs to use. The plugin in a DAW, or [JACK](https://jackaudio.org) started before the app, work too.
- `%APPDATA%\ouroboros-synth\log.txt` says which devices were opened. Your patches are in the `patches` folder next to it.

## Building and testing

```
cargo test --release -p synth-core                                  # engine, every module, every preset
cargo run --release -p synth-core --example demos -- demos          # render the preset demos
cargo run --release -p xtask -- bundle ouroboros-synth --release    # CLAP, VST3 and the app
```

The tests play every preset and every module (mono and poly), check tuning, voice allocation, feedback loops, MIDI out, controller maps, state carried across edits, and that the heaviest presets use well under a fifth of one core with eight voices held.

## Support Wildo's World

Ouroboros Synth is free and open source (GPL-3.0-or-later). If you enjoy it, the Help tab has a link to support it with a donation.
