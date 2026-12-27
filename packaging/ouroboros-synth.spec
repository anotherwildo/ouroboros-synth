# Ouroboros Synth: the app plus the CLAP and VST3 plugins. Built on Fedora Copr
# from a source RPM made by .copr/Makefile. The build downloads the Rust crates
# pinned in Cargo.lock, so it runs with networking on (copr-cli --enable-net on),
# like Ouroboros: nih-plug pins two revisions of baseview, which `cargo vendor` can't bundle.
%global fallback_version 0.3.0
%global debug_package %{nil}

Name:           ouroboros-synth
Version:        %{?pkg_version}%{!?pkg_version:%{fallback_version}}
Release:        1%{?dist}
Summary:        A modular, repatchable virtual synth room

License:        GPL-3.0-or-later
URL:            https://github.com/anotherwildo/ouroboros-synth
Source0:        %{name}-%{version}.tar.gz

ExclusiveArch:  x86_64
BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  git-core
BuildRequires:  pkgconfig(jack)
BuildRequires:  pkgconfig(alsa)
BuildRequires:  pkgconfig(x11)
BuildRequires:  pkgconfig(x11-xcb)
BuildRequires:  pkgconfig(xcb)
BuildRequires:  pkgconfig(gl)
BuildRequires:  pkgconfig(wayland-client)
BuildRequires:  desktop-file-utils
Requires:       pipewire-jack-audio-connection-kit

%description
Ouroboros Synth is a modular synthesizer where any output can be patched into
any input or onto any knob, as a standalone app and as CLAP and VST3 plugins.
It has analog-style oscillators, wavetable, four-operator FM, additive,
plucked-string and modal physical models, granular and sample playback,
BeatPad's drum kits, ladder, state-variable, comb and vowel filters,
envelopes, LFOs, step sequencer, arpeggiator, Euclidean rhythms, a Turing
machine, logic, the Ouroboros looper's 18 effects, MIDI out to hardware synths
and CV/gate out for Eurorack. It comes with preset voices and ready-made maps
for the Akai MIDImix, Akai MPD218 and M-Audio Keystation 49.

%prep
%autosetup -n %{name}-%{version}

%build
export CARGO_HOME=$PWD/.cargo-home
cargo build --release --locked -p ouroboros-synth

%install
install -Dpm 0755 target/release/ouroboros-synth %{buildroot}%{_bindir}/ouroboros-synth
install -Dpm 0755 target/release/libouroboros_synth.so "%{buildroot}%{_prefix}/lib/clap/Ouroboros Synth.clap"
mkdir -p "%{buildroot}%{_prefix}/lib/vst3/Ouroboros Synth.vst3/Contents/x86_64-linux"
ln -s "../../../../clap/Ouroboros Synth.clap" \
    "%{buildroot}%{_prefix}/lib/vst3/Ouroboros Synth.vst3/Contents/x86_64-linux/Ouroboros Synth.so"
install -Dpm 0644 data/ouroboros-synth.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/ouroboros-synth.svg
desktop-file-install --dir=%{buildroot}%{_datadir}/applications data/ouroboros-synth.desktop

%check
export CARGO_HOME=$PWD/.cargo-home
cargo test --release --locked -p synth-core

%files
%license LICENSE
%doc README.md
%{_bindir}/ouroboros-synth
%dir %{_prefix}/lib/clap
"%{_prefix}/lib/clap/Ouroboros Synth.clap"
%dir %{_prefix}/lib/vst3
"%{_prefix}/lib/vst3/Ouroboros Synth.vst3"
%{_datadir}/applications/ouroboros-synth.desktop
%{_datadir}/icons/hicolor/scalable/apps/ouroboros-synth.svg

%changelog
* Sun Dec 27 2026 anotherwildo - 0.3.0-1
- Controller maps: import, export and share the macros' and volume's controls
- For Windows, with ASIO; keyboards and audio input in the Mac app

* Sun Dec 20 2026 anotherwildo - 0.2.0-1
- Ask the Tutor (Help tab, standalone app): learn Ouroboros Synth with a local AI tutor
  through Ollama, answering from its manual (optional: needs Ollama running)

* Sat Dec 19 2026 anotherwildo - 0.1.0-1
- First release: the modular synth room, presets, controller maps, CV and MIDI out
