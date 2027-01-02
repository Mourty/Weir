# Contributing to Weir

Weir is open source, but it is not open to outside code. Changes to it
come from its maintainer and from people the maintainer invites. Pull
requests from anyone else are closed without review, whatever they
contain, so please don't spend your time on one.

What is welcome, and matters a lot:

* **Bug reports.** Say what you did, what you expected and what happened
  instead. **Report a problem…** in Weir's About window opens a new report
  with the details one needs filled in: Weir's version, your system,
  PipeWire's version and the latest problems Weir noticed. **Copy details
  for a bug report** there copies the same. When Weir crashed, its crash
  window has **Report on GitHub**, which fills in a crash report; every
  report is also kept in `~/.local/state/weir/crash.log`. If the daemon
  stopped, the window's **Copy the message** button copies what it said;
  the whole log is in `~/.local/state/weir/daemon.log`, or `journalctl
  --user -u weir` if it runs as a service.
* **Ideas.** Open an issue with **An idea** and say what you are trying to
  get done. Ideas from issues have shaped a good part of Weir, such as
  the limiter on strips, rules made from apps heard before, and choosing
  where everything else plays.
* **Reports from real hardware.** Weir has mostly been developed against
  a headless PipeWire, so how it does with your sound card, USB headset or
  unusual setup, good or bad, is especially useful.

Weir's [license](LICENSE) lets anyone change it and share their own
version under the same license, so forks are fine; they are just not
merged back.

The rest of this file is how Weir is built, tested and released, for
invited contributors, for forks, and for the curious.
[How Weir works](docs/ARCHITECTURE.md) is the map of the code; read it
before a larger change.

## Building

You need Rust 1.95 or newer, a C compiler, `make`, `pkg-config`, CMake
(libopus, for recording in Opus, builds with it), and clang with
PipeWire's development files, from which the bindings are generated at
build time. The [install steps](README.md#install) put all
of them in place, for each system Weir has been tested on, including how
to get a new enough Rust where the system's own is older.

```sh
cargo build --workspace          # debug builds of everything
make                             # release builds, as installed
```

## Before a change goes in

All four must pass:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets     # no warnings
cargo test --workspace                     # needs no PipeWire
docs/check_examples.py --socket ...        # see below, when the protocol or CLI changed
```

GitHub runs the first three on every pull request, together with the
checks below, and shows the result on the pull request.

After adding or updating a dependency, run `make licenses` (it needs
`cargo install cargo-about --version 0.9.3 --locked --features cli`) and
commit `packaging/licenses/THIRD-PARTY-LICENSES.txt`. Packages carry that
file, because the libraries' licenses ask for their notices to go with
every copy of Weir. The checks fail when a library comes under a license
that `packaging/licenses/about.toml` does not accept, or when the licenses
Weir's libraries come under change: look at what the new one asks of Weir
before accepting it. New versions, or new libraries under licenses already
there, only leave a note; the file must be current in a release's pull
request.

### Dependabot

Dependabot (`.github/dependabot.yml`) opens a pull request on the first of
each month with new versions of the libraries, and one with new versions
of the GitHub Actions the workflows use. A new version must be a week old
before it is offered. egui and its parts come in their own pull request,
and so does each library's new major version, since those may need code
changes. A pull request whose checks pass can be merged as it is; one
that fails needs the code brought up to date in it first. Dependabot
does not touch `fuzz/Cargo.lock`: after an update, give it the same
versions as `Cargo.lock`. zbus's major versions are left out until the
window's other users of it (accesskit, ksni) move, so the window does
not carry two.

The workflows name each GitHub Action by the full commit it runs, with
its version in a comment after it
(`actions/checkout@3d3c42e… # v7.0.1`), not by a version tag. A tag can
be moved to other code by whoever controls the action's repository, or
by someone who broke into it, and every workflow naming that tag would
run it the next time; a commit cannot change. Dependabot updates both
the commit and the comment. A new action, or a version changed by hand,
takes the commit of a release at least a week old, read from the
action's own repository (`git ls-remote --tags https://github.com/OWNER/REPO`;
an annotated tag's commit is on the line ending in `^{}`), never from a
fork. Checkouts set `persist-credentials: false`: nothing in them pushes
to GitHub, so the token has no reason to stay in `.git/config`.

Updating by hand (`cargo update`) takes whatever is newest, even a
release from today: hold anything less than a week old back to an
older release with `cargo update -p NAME@NEW --precise OLD`, as
Dependabot would.

Security fixes are separate: with **Dependabot security updates** on in
the repository's settings, a fix arrives as its own pull request as soon
as an advisory names a fixed version, whatever the date.

Weir builds on Rust 1.95 (`rust-version` in `Cargo.toml`), the oldest its
window library, egui, supports, so standard library methods newer than
that are not available. Updating a dependency can raise the minimum; check
that a change still builds with it:

```sh
rustup toolchain install 1.95
cargo +1.95 build --workspace --locked
```

## Running it from the checkout

Give the daemon its own configuration and socket, so it does not touch
your installed Weir:

```sh
cargo build --release
./target/release/weir-daemon --config /tmp/weir-dev/config.toml --socket /tmp/weir-dev/c.sock --no-window
./target/release/weir --socket /tmp/weir-dev/c.sock --no-spawn
./target/release/weirctl --socket /tmp/weir-dev/c.sock state
```

`RUST_LOG=debug` makes the daemon say more. `qpwgraph` or `pw-link -l`
shows the engine node, `Weir`, with a port per strip and bus channel, the
virtual devices (`weir.input.N`, `weir.output.N`) and the links the daemon
keeps.

## Trying it without a sound card

A headless PipeWire runs everything but real devices, which is how most of
Weir has been tested:

```sh
export XDG_RUNTIME_DIR=/tmp/weir-xdg; mkdir -p -m 700 $XDG_RUNTIME_DIR
pipewire &
dbus-daemon --session --fork --print-address > $XDG_RUNTIME_DIR/bus
DBUS_SESSION_BUS_ADDRESS=$(cat $XDG_RUNTIME_DIR/bus) wireplumber &
Xvfb :99 -screen 0 1600x1000x24 & export DISPLAY=:99     # for the window

./target/release/weir-daemon --config /tmp/weir/config.toml --socket /tmp/weir/c.sock --no-window --no-tray &
pw-play --target weir.input.2 some.wav &                  # plays into strip 2
./target/release/weirctl --socket /tmp/weir/c.sock watch --meters
LIBGL_ALWAYS_SOFTWARE=1 ./target/release/weir --socket /tmp/weir/c.sock --no-spawn &
```

Things that trip this up:

* Socket paths longer than about 100 bytes fail to bind; keep them short.
* WirePlumber restores a stream's last volume, so a test tone can arrive
  quieter than expected: `weirctl app-volume <id> --gain 0`.
* With no window manager, new windows open at the top left over the mixer,
  and `xdotool windowfocus --sync` is needed before typing.
* `xdotool windowclose` destroys the window under winit, which crashes it;
  that is the test, not Weir.
* `WEIR_CRASH_TEST` makes Weir crash on purpose, to try crash reports:
  `service` (the whole daemon), `part` (one of its threads), `audio` (the
  real-time thread) or `request` (answering `ping`) for the daemon, a few
  seconds after it starts; `window` or `window-part` for the window. Point
  `XDG_STATE_HOME` somewhere else to keep the reports out of your own.
  `service`, `audio` and `window` count as crashes at startup, so the next
  start is in safe mode; `weirctl safe-mode leave` or a plain restart ends
  it.

## Checking the documentation's examples

`docs/check_examples.py` runs every example in [the API reference](docs/API.md)
and [the command line reference](docs/CLI.md) against a running daemon,
resetting the mixer before each. Run it after changing the protocol or
`weirctl`. It needs a daemon with a fresh configuration, and an application
called Firefox playing, for the application examples:

```sh
./target/release/weir-daemon --config /tmp/weir-docs/config.toml --socket /tmp/weir-docs/c.sock --no-window --no-tray &
cat /dev/zero | pw-cat --playback --target weir.input.3 -P '{ application.name = "Firefox" }' - &
docs/check_examples.py --socket /tmp/weir-docs/c.sock
```

## Fuzzing

`fuzz/` hands made-up and damaged input to everything that reads what
comes from outside: control socket lines, settings to import, Weir's own
files, hotkey sounds, other text, and mixers for the mixing code. It
needs Rust nightly and cargo-fuzz, and is run by hand, not in the checks:

```sh
make fuzz TARGET=import      # ten minutes; fuzz/README.md has the rest
```

Run the targets for what a change reads, when it reads something new from
outside. [fuzz/README.md](fuzz/README.md) says what counts as a crash and
where a found input goes once it is fixed.

## Rules that keep Weir working

* **The real-time thread** (`engine/src/dsp/process.rs` and everything it
  calls) never allocates, locks, makes system calls or logs. Parameters
  reach it as an immutable `RtParams` snapshot through `ArcSwap`; state
  that must survive a new snapshot (filter memories, envelopes) lives in
  `FxState`, shared between snapshots by `Arc` and touched only by that
  thread. Buffers are allocated when the snapshot is built. Every change of
  level ramps, and effects switched on or off crossfade, so nothing clicks.
* **The daemon is the source of truth.** Clients send requests and mirror
  notifications. Every change to the mixer goes through
  `Controller::mutate`, which normalizes the state, records undo, hands it
  to the engine and tells every client. Give a new request that changes the
  mixer an undo label in `controller/undo_labels.rs`.
* **Protocol types are the schema.** New fields get `#[serde(default)]`
  (and usually `skip_serializing_if`), so old configuration files and old
  clients keep working. Changes are patches of `Option`s; on/off fields use
  `Flag`, which takes `"toggle"`; values dials change get a `*_delta_*`
  field. `describe` generates JSON Schemas from these types, so their doc
  comments are documentation too.
* **A change to what the configuration means** raises `CONFIG_VERSION` in
  `daemon/src/config.rs`, with a migration step and a test.
* **Weir never sets the system's volume** on its own devices. It shows it;
  only application streams' volumes are set, and only when asked.
* **PipeWire reuses ids**, of nodes and of applications. Tell nodes apart
  by `object.serial`, and applications by id and name together.
* **Renaming a strip, or changing its layout, recreates its device.** The
  runner moves its applications back afterwards (`pending_moves`).
* **A bug should cost one request, not the daemon.** Lock with
  `crash::Locked::locked` rather than `lock().unwrap()`, and run work done
  for someone else, or a loop that must keep going, inside
  `crash::caught`, with `crash::doing` naming it for the report.
* **Input from outside is someone else's.** Read files a person names
  with `config::read_limited`, which takes only ordinary files of a
  bounded size (`/dev/zero` says it is empty and never ends). Run other
  people's parsers of such files (Symphonia, the zip crate) inside
  `crash::guarded`, which turns their panics into an error about the file
  without a crash report. Limit what a file may unpack to, counted as it
  is read.

## Adding a feature, end to end

1. The model and its patch in `protocol`, with `normalize` bringing values
   into range and removing references to strips or buses that are gone.
2. The engine: the real-time part, with tests through the `Rig` in
   `dsp/process.rs`, and a meter if it has something worth showing.
3. The daemon: handling the request, its undo label, and storing it, with
   a configuration migration if needed.
4. `weirctl`: its options and what it prints.
5. The window.
6. The documentation: `docs/API.md` (with examples, checked by
   `docs/check_examples.py`), `docs/CLI.md`, `docs/USER_GUIDE.md`, and the
   README if it changes what Weir is.

## Style

* **American spelling** everywhere: color, equalizer, analyze, gray.
* **Comments say why**, in plain sentences; the code says what. Match the
  amount of commenting in the file you are in.
* **Text people read** in the window, the command line or the docs is
  short and friendly, explains any jargon, and says what a control does to
  the sound. The people Weir is for are often new to Linux audio.
* **Colors** come from `theme::p()`, the palette in use, which follows the
  desktop's light or dark setting. A new color goes into both `DARK` and
  `LIGHT` in `theme.rs`, never as a literal where it is drawn; check it on
  both.
* **egui's fonts lack many symbols**: `▸ ▾ ↓ → ✓ ✕` show as boxes, while
  `× · • … › ± − ⚙` work. Draw anything else with the painter, or use words.
* **Icons** (`packaging/weir.svg` and `weir-symbolic.svg`) stay plain shapes
  and gradients, with no masks, clip paths or filters, which KDE may not
  draw. The one-color icon is filled shapes with the `ColorScheme-Text`
  class, so Plasma and GNOME can recolor it. After changing the color icon,
  `make icons` redraws the PNG built into the window.
* **Commit messages** have a short subject in the imperative ("Add a
  limiter to buses"), then a body saying what changed and why, wrapped at
  72 columns.

## Installing and packaging

`make install` installs into `~/.local`, and `make uninstall` removes
exactly that. `make rpm` builds an RPM from the last commit into
`~/rpmbuild/RPMS`, and `make rpm-install` installs it with dnf. `make deb`
builds a `.deb` from the working tree into `target/deb` (it needs
`dpkg-dev`). Both packages hold what `make install` puts down; the RPM spec
in `packaging/weir.spec` also lists those files, so change it with the
Makefile. `make rpm-install` numbers its package by date and time, so dnf
counts it as newer than a released package of the same version: run
`sudo dnf remove weir` before installing a downloaded one.

`make appimage-dir` lays out an AppImage's contents in
`target/appimage/AppDir`: what `make install` puts down under `/usr`,
less the guides and the login unit, plus `packaging/appimage/AppRun`.
`make appimage` packs them with
[appimagetool](https://github.com/AppImage/appimagetool), which it does
not install (`make appimage APPIMAGETOOL=/path/to/appimagetool`), and
with `zsyncmake` (`sudo apt install zsync`) also writes the `.zsync` file
updaters use. It builds for the computer it runs on.

GitHub builds the packages whenever a pull request changes the
packaging, and on demand from **Actions → Packages → Run workflow**. Each
run keeps them as downloads on its page for two weeks, for trying before a
release: each a zip named after the one file in it, under a table that
says which is for which system. Every run also gathers and checks the
files a release would get; only a release signs and attaches them. It builds the RPM, the `.deb` and the AppImage twice, for x86_64
and for 64-bit ARM (on GitHub's ARM runners, free for public repositories), and
an Arch Linux package for x86_64 in an Arch container, from
`packaging/aur/PKGBUILD`, which is also the recipe for the
[AUR](https://aur.archlinux.org/packages/weir). The recipe also lists
`aarch64`, so Arch Linux ARM users can build it from the AUR, but nothing
here builds or tests it that way. The **Checks** workflow runs clippy and
the tests on ARM too.

C code built into Weir, such as RNNoise in `crates/rnnoise`, has parts
only ARM compiles. To try them on an x86 computer before pushing, build
for ARM and run the tests in qemu (on Ubuntu: `apt install
gcc-aarch64-linux-gnu qemu-user`, then `rustup target add
aarch64-unknown-linux-gnu`):

```sh
export CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER="qemu-aarch64 -L /usr/aarch64-linux-gnu"
cargo test -p weir-rnnoise --target aarch64-unknown-linux-gnu
```

The crates that use PipeWire need ARM's PipeWire libraries too, so leave
those to the ARM jobs.

[COPR](https://copr.fedorainfracloud.org/coprs/mourt/Weir/), Fedora's
build service, also builds the RPM for every current Fedora release and
keeps it in a repository that Fedora and Nobara users can subscribe to.
It makes the source RPM with `.copr/Makefile` and builds only tags: a
GitHub webhook (**Settings → Webhooks**, sending only **Branch or tag
creation**) tells it when a tag is created. `.copr/Makefile` also refuses
any commit that is not tagged with the spec's version, so a build of a
branch fails instead of publishing unreleased code as a release.

## Making a release

1. Choose the new version number, such as `1.1.0`, and put it in three
   places: `version` in `Cargo.toml`, `Version:` and a new `%changelog`
   entry in `packaging/weir.spec`, and a new `<release>` in
   `packaging/io.github.mourty.weir.metainfo.xml`, which software centers
   show as the release notes.
   Run `make licenses` too, and commit
   `packaging/licenses/THIRD-PARTY-LICENSES.txt` if it changed: the
   checks insist that a release's notices are current.
2. Merge that to `main` and wait for the checks to pass.
3. On GitHub, open **Releases → Draft a new release**. Under **Choose a
   tag**, type `v1.1.0` (the version with a `v` in front) and pick
   **Create new tag on publish**. Give it a title, write what changed (or
   press **Generate release notes**), and press **Publish release**.
4. The **Packages** workflow builds the RPMs, the `.deb` files, the
   AppImages (with their `.zsync` files, for updaters) and the Arch
   package and attaches them to the release, with a `SHA256SUMS` file, in
   about twenty minutes.
   It refuses to start if the tag and the version numbers disagree.
   It also signs an attestation for each package (listed on the
   **Actions** tab under **Attestations**). Only files the workflow built
   carry one, so never attach packages to a release by hand: if a release
   run fails, fix the workflow, delete the release and its tag, and
   publish again.
5. At the same time COPR builds the new tag for each Fedora release; its
   **Builds** tab shows the progress. To repeat a failed build, use
   **Resubmit** on that build, which keeps its tag. To start one by hand,
   use **Rebuild** on the package with the tag, such as `v1.1.0`, as
   **Committish**; anything that is not a release tag is refused.
6. The Arch package is built from the release's source as GitHub serves
   it, and its recipe goes to the AUR, with the version and checksum set
   by the workflow. If only the PKGBUILD changes between releases, raise
   `pkgrel` in it, merge, and run **Actions → Packages → Run workflow**
   with **Publish the current version's release to the AUR** ticked; set
   `pkgrel` back to 1 with the next version.

Publishing to the AUR needs an SSH key: the public half on the
maintainer's AUR account (**My Account → SSH Public Key**), the private
half in the repository's secret `AUR_SSH_KEY` (**Settings → Secrets and
variables → Actions**). Make one just for this, without a passphrase:

```sh
ssh-keygen -t ed25519 -N "" -C "Weir AUR releases" -f weir-aur
```

`weir-aur.pub` is the public half and `weir-aur` the private one. Delete
both files once they are pasted in. Without the secret, the workflow
still builds the Arch package but skips the AUR, with a warning.

Work by invited contributors is released under the
[GNU General Public License](LICENSE), version 3 or any later version, like
the rest of Weir. Work on the examples in `examples/` is released under the
[MIT license](examples/LICENSE), like the rest of that folder.
