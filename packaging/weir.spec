# RPM package definition for Fedora and Nobara.
#
# The easy way to build and install this is from the top of the checkout:
#
#   make rpm-install
#
# which creates the source tarball, builds the package and hands it to dnf.
# See the README for the prerequisites. To build the package without
# installing it, run `make rpm`.
#
# Note: this builds with plain cargo, so it downloads crates from the network
# during the build. That works with rpmbuild on your own machine, in GitHub's
# build containers, and on COPR with "internet access during builds" on.
# Offline build services need a `cargo vendor` tarball as a second Source.

# Fall back gracefully when systemd-rpm-macros or the AppStream macros are
# not installed.
%{!?_userunitdir: %global _userunitdir %{_prefix}/lib/systemd/user}
%{!?_metainfodir: %global _metainfodir %{_datadir}/metainfo}

# The release profile is built without debug info, so there is no debuginfo to
# extract into a subpackage. Fedora's own rpm macros export RUSTFLAGS
# containing -Cdebuginfo=2, so this has to be set explicitly, and %build,
# %install and %check must pass exactly the same cargo settings. If they
# differ, cargo sees a different fingerprint and rebuilds the whole tree
# again, which on GitHub's builders costs a quarter of an hour.
%global debug_package %{nil}
%global cargo_env CARGO_PROFILE_RELEASE_DEBUG=false
%global cargo_flags --release --locked

Name:           weir
Version:        1.6.0
Release:        %{?_release}%{!?_release:1}%{?dist}
Summary:        Voicemeeter-style audio mixer for PipeWire

# Weir's own license. Weir 1.4.1 and earlier were MIT, whose notice comes
# along as LICENSE-MIT. The libraries built into it are listed, with their
# licenses, in THIRD-PARTY-LICENSES.txt.
License:        GPL-3.0-or-later
URL:            https://github.com/Mourty/Weir
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  cargo >= 1.95
BuildRequires:  rust >= 1.95
BuildRequires:  clang
# libopus, built into Weir for recording in Opus, builds with CMake.
BuildRequires:  cmake
BuildRequires:  make
BuildRequires:  pkgconfig(libpipewire-0.3)
BuildRequires:  desktop-file-utils
BuildRequires:  libappstream-glib

Requires:       pipewire
Requires:       wireplumber

%description
Weir is a mixer for PipeWire in the style of Voicemeeter. It presents
vertical input strips with faders, peak meters, mute, solo, pan and per-bus
routing buttons, and output buses that are either real devices or virtual
microphones that other applications can capture from.

It installs three programs: weir-daemon (the mixing daemon), weir (the mixer
window) and weirctl (a command line client that exposes the same control API
for scripts and stream decks).

%prep
%autosetup -n weir-%{version}

%build
%{cargo_env} make %{?_smp_mflags} CARGO_FLAGS="%{cargo_flags}"

%install
%{cargo_env} make install \
    CARGO_FLAGS="%{cargo_flags}" \
    DESTDIR=%{buildroot} \
    PREFIX=%{_prefix} \
    SYSTEMD_USER_DIR=%{_userunitdir}

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/%{name}.desktop
appstream-util validate-relax --nonet %{buildroot}%{_metainfodir}/io.github.mourty.weir.metainfo.xml
%{cargo_env} cargo test --workspace %{cargo_flags}

%files
%license %{_datadir}/licenses/weir/LICENSE
%license %{_datadir}/licenses/weir/LICENSE-MIT
%license %{_datadir}/licenses/weir/nnnoiseless-BSD-3-Clause.txt
%license %{_datadir}/licenses/weir/RNNoise-BSD-3-Clause.txt
%license %{_datadir}/licenses/weir/THIRD-PARTY-LICENSES.txt
%license %{_datadir}/licenses/weir/LAME-COPYING.txt
%{_bindir}/weir
%{_bindir}/weir-daemon
%{_bindir}/weirctl
%{_datadir}/applications/%{name}.desktop
%{_datadir}/icons/hicolor/scalable/apps/%{name}.svg
%{_datadir}/icons/hicolor/symbolic/apps/%{name}-symbolic.svg
%{_metainfodir}/io.github.mourty.weir.metainfo.xml
%{_userunitdir}/weir.service
%dir %{_datadir}/doc/%{name}
%doc %{_datadir}/doc/%{name}/README.md
%doc %{_datadir}/doc/%{name}/docs/

%changelog
* Sat Jan 02 2027 Mourty <Mourt2@proton.me> - 1.6.0-1
- Noise suppression has a voice gate: it turns the strip down whenever
  the suppressor does not hear a voice, such as keyboard clicks and
  breaths between words, with the noise gate's controls. It is off
  until switched on. Based on alexgrist's work.
- Hotkeys no longer make an older desktop shortcut service (before
  xdg-desktop-portal 1.21, as on Kubuntu 24.04) crash again and again
  when there are no hotkeys, or none switched on. Reported by KaKi87.
- The libraries Weir is built from are up to date, with security fixes
  in the one it uses to talk to the desktop.

* Mon Dec 14 2026 Mourty <Mourt2@proton.me> - 1.5.0-1
- Strips can have a safety limiter too, as buses do: it holds one loud
  source down, such as a game or a browser tab, without turning down
  everything else on the bus. Suggested by ZEROX7.
- Each strip and bus chooses how its CLIP light works: lit until
  clicked, going out by itself after a few seconds, or switched off.
- Noise suppression has a choice of three: RNNoise 0.2, the newest and
  strongest, which new strips use; RNNoise's 2017 network, which
  strips made before keep until another is picked; and WebRTC's, the
  lightest on the processor.
- Weir shows and sets where applications without a rule play and what
  applications listen to, the system's default output and microphone:
  from App rules, a strip's or bus's menu, or Preferences. Suggested by
  Blacki73 and MajorMaxdom.
- Weir's own strips and buses show their system volume, the one the
  volume keys change on the strip everything else plays into, and can
  change it.
- Removing an application's rule now sends it back to where everything
  else plays. Before, the system kept putting it on the rule's old
  strip. An application moved somewhere by hand has "Play where
  everything else plays" in its menu for the same.
- The user guide explains how to show Weir's devices in Plasma's volume
  icon.
- The libraries Weir is built from are up to date.

* Mon Nov 16 2026 Mourty <Mourt2@proton.me> - 1.4.2-1
- Weir is now free software under the GNU GPL, version 3 or later, so a
  changed Weir that is shared must come with its source. Weir 1.4.1 and
  earlier stay under the MIT license, and the example clients keep it.
- Logging out of an X11 desktop with the mixer open no longer shows a
  crash report at the next login, and the mixer opens again after
  logging back in. Reported by haikarat.
- When PipeWire restarts, Weir connects again and plays on, where it
  used to stay silent until Weir was restarted.
- Opening Weir while its mixer window has stopped responding replaces
  that window, where every new window used to close straight away.
- MP3 recordings of a surround strip or bus are as loud as a stereo bus
  plays it: surround is folded into stereo the way the mixer does, and a
  new setting, on by default, keeps the fold from clipping. They came
  out several dB quieter before.
- Hotkey sounds from Ogg Vorbis files end where they should, without the
  short bit of extra sound the encoder leaves at the end.
- The libraries Weir is built from are up to date, with security updates
  in those it uses to read settings files and to check for updates. MP3s
  are now made with LAME 4.0.

* Thu Nov 12 2026 Mourty <Mourt2@proton.me> - 1.4.1-1
- Ready-made AppImages for x86_64 and 64-bit ARM, and RPM and .deb
  packages for 64-bit ARM. The ARM builds have not been tried on an ARM
  computer yet.
- From an AppImage, Weir starts at login, offers to add itself to the
  application menu, and Restart Weir starts the AppImage file, so an
  update takes effect.
- Restart Weir brings the mixer back when it was open, and otherwise
  does as When Weir starts says; it used to leave only the tray icon.
- Logging out and straight back in opens the mixer again.
- Tray: the icon stays after Restart Weir on GNOME, switching it to one
  color draws cleanly, the recording dot sits right on scaled displays
  and shows on GNOME and Cinnamon, and the menu's icons show on COSMIC.
- Hotkey notifications show on GNOME.
- Recent changes unfold inside the "…" menu instead of opening beside it.
- The red outline around a strip being recorded is no longer cut off.

* Sat Nov 07 2026 Mourty <Mourt2@proton.me> - 1.4.0-1
- Show a crash report when part of Weir stops: what happened, ready to
  send as a GitHub issue with personal details hidden, and kept in
  ~/.local/state/weir/crash.log. The service now carries on past most
  bugs, and Restart Weir brings back what stopped.
- Add safe mode: after a crash at startup, or when asked, Weir starts
  with the parts most likely at fault held back, to bring back one at a
  time and find which one it was.
- Show any character the system's fonts have, such as other scripts,
  symbols and colored emoji, and draw text more sharply. Building Weir
  now needs Rust 1.95.
- Fix the window closing at once with the desktop's font, a full bus
  list and an unplugged device. Reported and first fixed by
  NeonLightning. Strips and buses now keep their faders in line however
  much their labels hold.
- Refuse damaged sound files, oversized imports and files that never
  end instead of crashing, give repeated strip and bus names a number,
  and save settings so a power cut cannot empty them.
- Make Restart Weir start the new version after an update, where it
  used to quit, and say to use it after installing one.

- Add a recorder: strips and buses as heard in the mix, each on its own
  track, in WAV, FLAC, MP3, Opus or Ogg Vorbis, as a folder of files or
  one Matroska file, with names from a pattern, new files every so many
  minutes if wanted, and time stamps in WAV files for editors. Start it
  in the Recorder window, from the tray or with a hotkey; the mixer
  marks what is recording.
- Show a dB scale beside each meter and a number above it: the level
  now, or the highest peak until clicked.
- Let meters be drawn in colors of your choosing, in as many bands as
  you like, kept as sets that export and import.
- Remember applications heard before, so app rules can be made for them
  while they are not playing. Asked for by NeonLightning.
- Say when a new version of Weir is out, if asked to. Weir asks once,
  looks at startup, and never installs anything itself.
- Help with reporting a problem: About shows the details a report needs,
  copies them, and opens a new report with them filled in. Licenses…
  shows the licenses of everything built into Weir.
- Give Preferences a window of its own, with pages.
- Show the tray icon in color on KDE Plasma too, which drew it in one
  color whatever Preferences said.

* Sun Oct 11 2026 Mourty <Mourt2@proton.me> - 1.2.0-1
- Add hotkeys: keyboard shortcuts for anything the mixer does, such as
  push to talk, muting or loading a scene, that work with the window
  closed and in full-screen games, in order and in groups, and listed in
  Plasma's System Settings.
- Let hotkeys tell you they worked: a beep, a click or a sound of your
  own, played on a device you choose and never heard by your stream,
  and the desktop's own volume popup, such as "Mic muted".
- Export settings to a file and import them, all or a few at a time:
  scenes, setups, hotkeys and their sounds, equalizer presets, app rules
  and preferences.
- Part setups from scenes: a setup is which strips and buses there are,
  a scene is how they sound. A setup loads alone or with any scene, and
  each old setup's mix becomes a scene of the same name.
- Add a delay of up to half a second on each bus, to line up outputs
  that lag, such as a Bluetooth speaker. Contributed by SemmyEM.
- Keep the strip and bus menus open while typing into their fields.
- Keep app rules' strips by name, so a rule waits for a setup that has
  its strip.

* Thu Oct 01 2026 Mourty <Mourt2@proton.me> - 1.1.0-1
- Add external effects: a strip's or bus's sound goes out to another
  program, such as Carla or EasyEffects, and comes back, at any point of
  its chain, with a badge showing whether the program is connected.
- Make links of Weir's own again when they are removed in a patchbay.

* Wed Sep 30 2026 Mourty <Mourt2@proton.me> - 1.0.2-1
- Show the tray icon and open the window when Weir starts at login before
  the desktop is ready.
- Keep the window from freezing while it is minimized, which stopped it
  closing at shutdown.
- Keep to one mixer window: starting Weir again brings the open one forward.

* Wed Sep 30 2026 Mourty <Mourt2@proton.me> - 1.0.1-1
- Add a package for Arch Linux and builds on COPR for Fedora and Nobara.
  Weir itself is unchanged.

* Wed Sep 30 2026 Mourty <Mourt2@proton.me> - 1.0.0-1
- First release.
