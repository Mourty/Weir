# How Weir works

This is for people who want to change Weir, or just see how it is put
together. It explains the parts, how sound gets through them, and why they
are built the way they are. The code's own comments go into the detail;
this is the map.

## The parts

```
          weir (window)     weirctl     your scripts, a Stream Deck plugin ...
                 \             |              /
                  JSON-RPC over a Unix socket, one message per line
                                |
                          weir-daemon
          state, config, undo history, app rules, tray icon
                                |
                          weir-engine
       the PipeWire thread, and the real-time mixer in one pw_filter
                                |
                             PipeWire
```

Weir is a **daemon** that does the work and **thin clients** that talk to
it. The window has no special access: everything it does goes through the
same [control protocol](API.md) as `weirctl` or anyone's script, so that
protocol is complete by construction and exercised every time someone moves
a fader. It also means the audio devices stay put while the window is
closed, and the tray icon can live in the process that keeps running.

The code is a Cargo workspace of six crates:

| Crate | Builds | What it is |
|---|---|---|
| `crates/protocol` | a library | The data model, every request and notification, and the maths clients must agree with the engine on (equalizer curves, the compressor's curve, scenes). No PipeWire, no UI. |
| `crates/engine` | a library | The PipeWire side and the real-time mixer. `dsp` is pure Rust and testable without PipeWire; `pw` owns the PipeWire connection. |
| `crates/record` | a library | Writing recordings: WAV, FLAC, MP3, Opus and Ogg Vorbis files, and Matroska (`.mka`) files holding several tracks. |
| `crates/daemon` | `weir-daemon` | The state, the configuration files, undo, application rules, scenes and setups, the socket server and the tray icon. |
| `crates/cli` | `weirctl` | The command line client. |
| `crates/gui` | `weir` | The window, in egui. |

## Sound through PipeWire

Every bit of mixing happens in **one PipeWire node**, a `pw_filter` called
"Weir", with an input port for each strip channel and an output port for
each bus channel. PipeWire calls it once per cycle, on its real-time
thread, with a buffer for every port; the filter mixes them all in that one
callback. Nothing is added to PipeWire's own latency.

Around it, the daemon creates **virtual devices** and **links**:

```
 Firefox ──▶ [weir.input.3 "Browser (Weir)"] ──monitor──▶ ┌─────────────┐ ──▶ [headset]              A1
 Spotify ──▶ [weir.input.2 "Music (Weir)"]   ──monitor──▶ │ Weir engine │
 [microphone] ──────────────────────────────────────────▶ │  pw_filter  │ ──▶ [weir.output.3 "Stream Mic (Weir)"] ──▶ Discord   B1
                                                          └─────────────┘
```

* A **virtual strip** is a `support.null-audio-sink` adapter with
  `media.class = Audio/Sink`: a playback device applications can choose.
  Its monitor ports feed the engine's inputs for that strip.
* A **virtual bus** is the same adapter as `Audio/Source/Virtual`: a
  microphone applications can record from, fed by the engine's outputs.
* A **hardware** strip or bus links the engine's ports straight to the
  device's.
* A strip or bus with **external effects** on gets two more adapters:
  "*name* to effects (Weir)" (`weir.to-effects.strip.N`, like a virtual
  bus), fed from the engine's `to_effects_*` ports, which an effects
  program records from, and "*name* from effects (Weir)"
  (`weir.from-effects.strip.N`, like a virtual strip), which it plays
  into. The monitor of "from effects" does not go back into the engine but
  into a second node, "Weir effects return" (`weir.effects-return`, also a
  `pw_filter`), with a port per channel of each, which exists while any
  external effects are on. Each cycle, the return node leaves what came
  back in a lock-free hand-off (`dsp/handoff.rs`), and the engine takes it
  on its next cycle. So there is no loop for PipeWire to see: the engine
  coming back into itself would be one, which PipeWire runs only when
  every step of it is a link, and many effects programs, filter chains and
  `pw-loopback` among them, record and play through two nodes with no link
  between them, which froze the engine. In a patchbay, it reads as a line,
  out of Weir, through the effects and back into Weir, with no wire
  doubling back (`runner/effects.rs`).
* Device descriptions leave out colons ("Music - Chat (Weir)" for a strip
  called "Music: Chat"): JACK programs such as Carla, which see PipeWire
  through its JACK library, take everything before a colon for the
  program's name, and would draw all devices of strips whose names begin
  the same way as one block.
* The engine and the return node share a `node.group`, so one clock always
  drives both, and Weir's devices join them through their links. Both
  have `node.autoconnect = false`, so the session manager leaves their
  wiring to Weir.

The PipeWire side runs on a thread of its own (`pw/runner`). It keeps a
mirror of PipeWire's registry, and whenever anything changes, on either
side, it **reconciles**: it brings the engine's ports, the real-time
parameters, the virtual devices and the links in line with the mixer state
the daemon wants, in that order. So a device unplugged and plugged back in
is simply linked again, a link of Weir's removed in a patchbay is made
again, and a strip added in the window gets its device, ports and links
from the same code that set everything up at the start.

PipeWire itself can go away: an update or a crash restarts it, and every
client's connection breaks. The thread keeps one main loop for its life,
and a `Connection` (context, core, registry, the runner) for as long as
PipeWire is there. When the core reports the connection lost, the runner
hands back what the daemon wants (the mix, options, sounds, record taps),
the connection is dropped, and the thread tries again after 0.5, 1, 2,
then every 5 seconds, taking in the daemon's commands meanwhile. A new
connection starts from what is wanted by then, and the same reconcile
sets it all up again. While waiting, the engine's state is `waiting`,
and its snapshot is the wanted mix without ports, so meters read silence;
it is swapped in only once the old engine node is gone, so the real-time
thread is never the one to free a snapshot.

Two things about PipeWire shape that code. It **reuses ids**, both of nodes
and of application streams, so nodes are told apart by `object.serial` and
applications by id and name together. And a strip's device has to be
**recreated** when the strip is renamed or its layout changes; the runner
remembers which applications were playing into it (`pending_moves`) and
moves them back once the new device is there. External effects' devices
are remade the same way, and the links other programs had with them are
noted and made again (`pending_relinks`), as lingering links that belong
to PipeWire, like the ones they replace.

Whether anything plays into a "from effects" device, or straight into the
return node, is read from the links in the registry mirror. It decides,
in the snapshot, whether the strip or bus carries on with what comes back
or with its fallback, and the daemon passes it on so the window can warn
about effects that are not connected.

## The real-time mixer

The rules on PipeWire's real-time thread are strict: **no allocation, no
locks, no system calls, no logging**, because any of them can stall the
audio. The whole design of `engine/src/dsp` follows from that.

**Parameters arrive as snapshots.** The daemon's thread turns the mixer
state into an immutable `RtParams`: every level as a linear gain, every
route as a matrix of coefficients from the strip's channels to the bus's
speakers, every effect's settings in the form the real-time code wants.
Every buffer the real-time code will need is allocated here. The snapshot
is published through an `ArcSwap`, and the real-time thread picks up the
newest one at the start of each cycle, with one atomic load.

**Changes never click.** Every level, pan, mute and route ramps linearly
over 10 ms, and a new snapshot takes over the ramps where the old one left
them. Effects switched on or off crossfade, and an equalizer whose bands
change crossfades from the old filters to the new ones.

**Effect state outlives snapshots.** Filter memories, envelopes and the
noise suppressor's frames must carry on across a change of settings, and
some of them are too big to copy. They live in an `FxState` per strip and
bus, which each new snapshot shares by `Arc` with the one before, and which
only the real-time thread touches.

**One cycle**, for each block of samples:

1. Every bus output, and every output to external effects, is cleared.
2. Each strip runs its chain: **noise suppression**, **gate**,
   **equalizer**, **compressor**, then its **fader**, mute and pan, and its
   **limiter** when it is on. Its meter reads here. It is then added into each bus it is routed to,
   through that bus's matrix, at its level in that bus's mix, ducked in the
   mixes its ducking covers, with its subwoofer and upmix feeds.
3. Each bus folds to **mono** if asked, runs its **equalizer**, applies its
   **fader**, then its **limiter** and its **delay**, and meters what
   comes out.
4. The sounds hotkeys play go to the engine's own stereo output,
   `hotkey_sounds`, which the daemon links straight to the device chosen
   for them, past every bus, so nothing recording a bus hears them.

**Hotkeys' sounds** are decoded once by the daemon (Weir's own four are
made in code; the person's own files are read with symphonia) into a
`SoundBank` that rides in every snapshot. Playing one is a `PlayRequest`
in a small ring of atomics, filled under a lock by any thread and emptied
without one by the real-time thread at the start of each cycle, into at
most eight voices. A voice reads its sound at its own sample rate,
interpolating, so a change of rate rebuilds nothing; a new bank stops what
plays from the old one.

**External effects** can sit between any two of those stages of a strip
or bus, or after a strip's fader: there the sound is copied to the
outputs to "to effects", and replaced by what came back through "from
effects", taken from the return node's hand-off. After a strip's fader,
the fader is applied before sending, and what comes back is mixed at
unity, ducking and send levels still applying. A strip's limiter works the
same way: while it is on (or fading out after being switched off), the
fader is applied in the chain, after any external effects there, the
limiter runs on the result, and the strip goes into the mixes at unity, so
its ceiling holds in every one of them.

**Recording** taps a strip after its fader, as its meter reads it, and a
bus as it plays. Each recorded strip or bus has a `RecordTap`, a ring of
atomics holding eight seconds, which the real-time thread writes every
cycle: silence when its strip is quiet, muted or gone, so every track of a
recording has the same length. If the recorder falls behind and a ring
fills, that cycle's samples are dropped and counted, and the recorder puts
as much silence in their place, so the tracks keep time. Taps find their
strip or bus by name when a snapshot is built, never by id, since another
setup can give the id to another strip.

**Meters** are atomics the real-time thread raises to each new peak; the
daemon reads and resets them 30 times a second. The **spectrum** behind
the equalizer curve works the same way in spirit: while a window watches a
strip, the real-time thread copies its equalizer's input and output, mixed
to mono, into a ring of atomics, and the daemon runs an 8192-point FFT over
them 30 times a second and folds the result into 192 points for the window.
Nothing is copied when nobody watches.

### Channels

Every strip and bus has its own layout, from mono to 7.1 or any list of
speaker positions, and `dsp/mapping.rs` decides how each strip channel
lands on each bus speaker: the same position goes to the same speaker; a
mono strip goes to both fronts; what a bus has no speaker for is
**downmixed** (the ITU-R BS.775 standard, a Pro Logic II matrix, or one
part only); and speakers a strip has no channel for can be filled by
**upmixing** (center fill, all-channel stereo, passive surround).

### The effects

| Effect | How it works |
|---|---|
| Equalizer | Up to 16 bands, each a trapezoidal state variable filter, the same shapes as the Audio EQ Cookbook's biquads but well behaved when changed quickly. The maths is in the protocol crate, so the window draws exactly the curve the engine applies. |
| Noise suppression | Three suppressors, all working on 10 ms frames at 48 kHz, which is why it needs that rate. RNNoise 0.2 (2024) is Xiph's C library, built from the release's source in `crates/rnnoise` with `cc` (its network is a 5 MB C file), with x86 picking SSE4.1 or AVX2 at run time; it looks a frame ahead, so delays its strip by 30 ms. RNNoise's 2017 network is the pure Rust `nnnoiseless`, which cannot load the newer network. WebRTC's suppressor is the pure Rust `sonora`, set to "high"; its lowest band (where a voice is) comes out a frame late, the higher bands about 3 ms sooner. Each strip's bank holds all three for every channel, made when suppression is first switched on, so choosing another allocates nothing: the new one is fed the last two frames and takes over at a frame's end, fading in over the ramp. The original is delayed to line up with whichever is in use, which keeps the amount control from comb filtering. The voice gate (contributed by alexgrist) uses the RNNoise suppressors' voice activity, which comes with each frame they give back, so it adds no delay: each frame a suppressor gives back is judged by its most voiced channel before any of it plays, and one gain for all channels moves per sample with the noise gate's attack, hold and release, closing 0.1 below the threshold. Settings saved without a suppressor mean RNNoise 2017, so strips from before the choice sound the same; new strips get RNNoise 2024. |
| Gate | A peak detector with attack, hold and release, which closes 4 dB below its threshold so a level hovering around it does not make it flutter. |
| Compressor | A feed-forward compressor with a 6 dB soft knee, and a lift that can be worked out from the threshold and ratio. Its curve is in the protocol crate, for the window's graph. |
| Ducking | Each strip's level after its fader, gated by its gate, is compared with a threshold; the strips it ducks are turned down in the mixes their ducking names. |
| Limiter | Looks 1.5 ms ahead, with the channels of a strip or bus linked so the image does not shift. |
| Delay | A line per channel, long enough for 500 ms at the highest rate Weir asks for. It is allocated zeroed, so the system only hands out the pages a rate actually uses, and a change of delay crossfades from the old time to the new one. |
| External effects | Not an effect itself: the sound goes out and comes back, crossfading over 10 ms between what comes back, the sound as it went out, and silence, as programs connect and go. |

`dsp/process.rs` has a test `Rig` that drives the processor without
PipeWire, and the tests read like the behavior they check: a gate closes
on noise and opens for speech, switching the equalizer on does not click,
the limiter holds its ceiling without touching quieter audio.

## The daemon

**One source of truth.** `Controller` holds the mixer state, what the
engine reports (devices, applications, the engine's status, system
volumes), the settings and the undo history, behind one lock. Clients only
ever send requests and mirror what they are told.

**Every request** arrives on the socket (`server.rs`, one tokio task per
connection), has the names in it resolved to ids (`controller/names.rs`),
and is handled in `controller/handlers.rs`. **Every change to the mixer**
goes through `Controller::mutate`, which:

1. applies the change to a copy of the state, and **normalizes** it:
   values into their ranges, references to strips and buses that are gone
   removed;
2. records the state from before for **undo** (a run of changes to the same
   fields of the same thing within 1.5 s is one step; 100 steps are kept);
3. hands the new state to the **engine**;
4. marks the configuration to be **saved** (at most every half second,
   written to a new file and renamed over the old one, so a crash cannot
   leave half a file);
5. and **notifies** every subscribed client.

**Configuration** lives in `~/.config/weir` as TOML. The file carries a
version; when a change would alter what an old file means, the version goes
up and `config.rs` gains a migration step, with a test. At startup the
daemon keeps a copy of the configuration in `backups/`, the last ten.

**Application rules** are applied as applications appear: the first
matching rule moves an application once, retrying a few times if the
session manager moves it back, and then leaves it alone, so moving it by
hand is respected. A rule keeps its strip's name (`set_app_rules` is one
of the requests that take names, `names::takes_names`); when the mixer has
no strip of that name the rule waits, and loading a setup applies the
rules afresh. Renames reach the rules as they reach hotkeys.

**The system's sound** (`controller/system_sound.rs`, engine
`runner/apps.rs`): the system's default output and microphone, and the
system volume of Weir's own devices. Both belong to WirePlumber, below
any desktop: the engine follows `default.audio.sink` and
`default.audio.source` in PipeWire's `default` metadata, and writes a
choice to `default.configured.audio.sink`/`source`, the keys every
desktop's sound settings write, so the session manager remembers it and
comes back to the strip or bus when Weir starts again. A system volume is
the device node's `Props` (`channelVolumes`, `mute`), scaled so the
balance between channels stays. Weir writes either only when asked: they
are not part of the mixer, so there is no undo, no scene and nothing in
Weir's files, and the desktop and its volume keys change them too. Only
`Audio/Sink` nodes can be the default output, which Weir's strips are.

Weir moves an application by setting `target.object` on its stream in the
same metadata, and WirePlumber (0.4 and 0.5 alike) saves every such target
as where that application goes from then on, keyed by its name, until
the target is set to `-1`: no chosen place, so it follows the default.
A rule's moves are saved like any other, so an application whose rule is
taken away would keep going to the rule's strip and never follow the
default. So taking away a rule that placed an application (`rules.rs`,
`note_rules_taken_away`) sets its streams to `-1` at once, or, when it is
not playing, puts it on the config's `let_go` list until it next plays.
`move_app` with `default_output` does the same by hand.

**Applications heard** (`seen_apps.rs`) are kept so rules can be made for
ones not playing now. Each list of applications the engine reports is
compared with the one before, by name: a name not playing before starts
(or adds) an entry, one gone stops it, and either stamps the time; a
volume change, which also brings a new list, changes nothing, so neither
a notification nor a save. The strip an application last played into is
kept by name, follows renames, and survives the moment a stream ending
is connected nowhere. Entries go after 90 days or past 200. The list has
a file of its own, `seen-apps.json`, saved like the configuration but
outside it, its backups and exports: it belongs to the computer. A file
that cannot be read is copied into `backups/` and the list starts afresh.

**Scenes and setups** (`protocol/library.rs`) are two halves that do not
overlap. A `Setup` is what is there: the strips and buses in order, with
name, kind, layout, device, color, CLIP light settings and external
effects, which belong here because switching them on makes devices other
programs are wired to. A `Scene` is how it sounds: everything else of a
strip and bus, a bus's delay included. `Scene::apply` describes the
whole mix: each strip and bus it has a mix for, found by name only,
takes it, and every other one gets the mix a new one of its kind would
have, unrouted. `load_setup` builds the setup's mixer at that default
(`Setup::mixer`) and applies a scene to it if asked, all as one
whole-mixer change (`replace_mixer`). The library the daemon sends lists
each scene's and setup's members, so a client can say beforehand what a
scene would miss in a setup. Before 1.2.0 a setup was a whole mixer
whose mix was mostly passed over; config version 4 parts those files
once, at startup, into a setup and a scene (`split_setups`), and turns
app rules' ids into names.

**The tray icon** is in the daemon, because the daemon is what keeps
running when the window is closed. It talks to the rest through a channel,
since its callbacks run on their own task. Its bus name is normally
`org.kde.StatusNotifierItem-PID-1`, but a restart keeps the process id, and
GNOME's tray extension lost the icon when that name came back at once. So
after a restart (`WEIR_RESTARTED`) the tray registers under its
connection's unique name, which Plasma, GNOME, Cinnamon and COSMIC all
accept. A new icon look puts up a new icon (`ShownTray::renew`), since
GNOME's extension draws a named icon over the picture it showed before.
Menu entries carry pictures or `-symbolic` names: COSMIC draws every named
menu icon in one color, so a color icon becomes a white shape. While
recording, the color icon has the red dot drawn into its pictures: GNOME
and Cinnamon draw no overlay icon, and Plasma cuts an overlay picture to
its top-left quarter on a scaled display. The one-color icon, which goes
by name, gets an overlay by name (`media-record`), which Plasma draws
right.

**Hotkeys** (`hotkeys/`) are steps, each an ordinary request, so a hotkey
can do whatever the protocol can and needs nothing of its own in the
engine. The controller keeps the list (`controller/hotkeys.rs`: checking,
saving to `hotkeys.json`, noticing strips that are not there), and the
groups with it: every change goes through `edit_hotkeys`, which changes a
copy, saves it, and only then takes it. The list's order is its own, `order`,
places for each hotkey in no group and each group, so they can be
arranged among each other; `HotkeyList::tidy` keeps it agreeing with the
hotkeys and groups after every change, and puts those in its order. A
hotkey's keys work while it and its group are both on (`hotkey_works`),
which is all the keys layer is told. A **runner**
(`hotkeys/runner.rs`) does the work. It is one task with a mailbox that
key presses, its own repeat and fade timers and a change of hotkeys all
arrive in; a client pressing a hotkey calls it directly, under its lock,
so the answer comes once the steps are done. Steps keep strips and buses
by name (`protocol/targets.rs` finds them in any request), looked up just
before each step runs (`step_by_id`): ids belong to one mixer, and each
setup is a whole mixer of its own, where the same id may be another strip.
A change that renames a strip renames it in the hotkeys too
(`names::renames`, `follow_renames`), unless it put another mixer in place,
as loading a setup does (`replace_mixer`; the undo history remembers which
steps did, `Step::whole`). Steps run through the same
handler as requests, but without their own undo step: the runner records
each press as one, from the mixer before the keys went down to the mixer
once they are up and its fades are over. Putting back on release
(`hotkeys/restore.rs`) compares the mixer before the press with the mixer
right after the hotkey's own steps, as JSON with strips and buses matched
by id, and sets back only those places. Undo steps recorded while the key
was held are rewritten the same way, so undoing a fader moved while
talking does not open the microphone again.

The **keys** (`hotkeys/keys/`) come one of two ways. On Wayland no program
may watch the keyboard, so Weir asks the desktop through the XDG desktop
portal's global shortcuts (`portal.rs`, with `ashpd`): it suggests keys,
the desktop decides and says when they go down and up, and people can
change them in the desktop's settings. Each hotkey is one shortcut, which
takes one suggestion, so only its first keys are suggested; people add
more to the same entry in the desktop's settings, and the window shows
what the desktop reports. A portal session can bind only once, so a change
of hotkeys closes it and opens a new one, binding the whole list even when
empty: the desktop forgets shortcuts left out, which is how a removed
hotkey leaves its settings. A new session starts with the shortcuts the
desktop already has, and a switched-off hotkey stays bound if it is one of
them, so its keys are not lost, but is not bound for the first time while
off, so examples added switched off do not make the desktop ask about
keys. Shortcut ids carry a hash of the suggested keys, so changed keys are
offered afresh.

Plasma's portal backend falls short in three ways: it takes one suggestion,
never changes a known shortcut's keys, and forgets a shortcut left out of a
binding only if the same session bound it, which a new session never has.
So on Plasma Weir also talks to Plasma's own shortcut service, kglobalaccel
(`kde.rs`), as System Settings does, for its own component only: it forgets
shortcuts no hotkey has (`unregister`), gives a hotkey's shortcut all its
keys when they change in Weir (`setForeignShortcutKeys`, after asking
`globalShortcutsByKey` whether another program has one), frees a
switched-off hotkey's keys (`setInactive`; binding again takes them back),
and reads keys as Qt key codes rather than as text in the desktop's
language. Keys changed in System Settings come back into the hotkey's
`keys`, so the two never pull against each other: Weir only sends keys that
changed in Weir since the last binding. A hotkey keeps its shortcut id when
its keys change, and a change of keys alone needs no new binding. The
portal files shortcuts under the program's name and refuses them without
one, but works the name out only for programs started from the application
menu, not for the daemon started at login. So the daemon first tells the
portal it is `weir` (its `Register` call), which the portal takes only
because `weir.desktop` is installed. A portal that restarts forgets both
the name and the shortcuts, so Weir starts over when it does. On X11 Weir
grabs the keys on the root window itself (`x11.rs`, with `x11rb`), with and
without Caps Lock and Num Lock, and asks XKB not to repeat held keys as
presses. Anywhere else hotkeys are pressed only by name, which the
desktop's own shortcuts can do with `weirctl hotkey run`. At login the
daemon waits for the desktop first, as it does for the window.
`WEIR_HOTKEYS=desktop`, `x11` or `none` picks the way, for testing.

**What a press shows and plays.** After each press, repeat and letting go,
the runner plays the hotkey's sound for it, if any (`controller/sounds.rs`
asks the engine), and hands the steps it did to `hotkeys/popup.rs`, which
reads what they left in the mixer, rather than what they asked for, so a
toggle says where it got to: "Mic muted", or a bar for one volume. Its own
task sends that to KDE Plasma's on-screen display (`org.kde.osdService` on
`org.kde.plasmashell`: `showText`, and `mediaPlayerVolumeChanged` for a
bar), the popup its volume keys use, which shows over full-screen games
and takes no focus; where there is none, or when asked for, it is a
notification marked transient, replacing Weir's last. When several wait,
as a held volume key makes them, only the newest is shown. A window of
Weir's own was ruled out: on Wayland it cannot place itself or stay above
a game. Where sounds play is worked out again whenever the settings, the
mixer or the devices change (`sounds_device`, shared with the window so
both say the same): the device chosen while it is plugged in, otherwise
the first bus's.

**Starting at login** is systemd's to keep, not the configuration's:
Weir starts at login when its user unit, `weir.service`, is enabled. The
daemon asks `systemctl --user is-enabled` when it starts and after
changing it with `enable` or `disable` (in `login.rs`), so the setting
cannot drift from what systemd will actually do. It never uses `--now`:
the daemon asking is already running.

A logout does not always stop the daemon: the systemd user manager, and
everything the session started, outlives it when the next login comes
within logind's `UserStopDelaySec` (10 s by default). Then nothing starts
at that login, the unit included (the manager never left
`default.target`), and the window closed with the old desktop. So the
daemon watches logind for a new graphical login of its own user
(`logins.rs`, `SessionNew` on the system bus) and treats it as a start:
once the new desktop's tray is back (the desktop has handed the user
manager its display by then), or 10 s on where there is no tray to wait
for, it opens the window as `startup` says, unless one is open. It
spawns the window with the manager's display variables, not its own,
which belong to the old desktop.

**From an AppImage** (`weir_protocol::appimage`), nothing is installed.
The AppImage's starter mounts the image, sets `APPIMAGE` (the file) and
`APPDIR` (the mount), and runs `packaging/appimage/AppRun`, which starts
the window, the service (`weir-daemon` as first word) or `weirctl` (that
word, or a link of that name). The mount stays while any process holds
the read end of a pipe the starter hands down, so the service the window
starts outlives the window. Those variables count only when Weir's own
file is inside `APPDIR`, since a terminal opened from another AppImage
passes them on too. Then:

* `login::AppImageLogin` writes its own `~/.config/systemd/user/weir.service`
  from the installed one's template, with `ExecStart` naming the AppImage
  (quoted for systemd) and a first line marking it as Weir's. At each
  start it points that unit at the AppImage's current path. Being in the
  person's folder, that unit hides an installed one, so an installed
  Weir's `login::InstalledLogin` removes it at startup once the AppImage
  it names is gone (keeping start at login on, now with the installed
  unit), and when start at login is turned on there.
* `restart` starts the AppImage file, not the mounted copy, so a newer
  AppImage put in its place is what runs. It allows the file to run (a
  download never is) and marks every inherited file to close first,
  letting go of the old mount. If the file still cannot be started, it
  holds on to the mount and starts the mounted copy again.
* The tray gives the folder of icons inside the AppImage as its icon
  theme path, where the panel finds the one-color icon. Plasma looks in
  its `hicolor` folders; GNOME's tray extension only at files right in it
  (it has no theme index), so `weir-symbolic.svg` is there as well.
* The window offers once to write a menu entry (`app/appimage.rs`:
  `~/.local/share/applications/weir.desktop`, marked `X-Weir-AppImage`,
  and the icons), which the desktop portal's hotkeys need off Plasma. It
  also keeps that entry pointing at the AppImage's current path.
* `diagnostics::Install::AppImage` gives bug reports and the update
  notifier their words.

**Export and import** (`transfer.rs` for the files,
`controller/transfer.rs` for the requests) is the daemon's, so `weirctl`
and plugins get it as the window does. A `.zip` holds a manifest and one
JSON file per thing, in a folder per kind; each file says what it holds,
its format (`EXPORT_FORMAT`, now 1) and the Weir that wrote it, so a file
can be read alone, and a later format is refused rather than half read,
while a later Weir reads this one. Ids mean nothing on another computer, so
strips and buses go by name in files, as hotkeys keep them anyway: the
walker over a request's strips and buses (`visit_targets`) finds the names
a mixer lacks on import. A hotkey's may be in a setup, saved here or in the
file (`place_in_setups`), and then it only says which; others the person
maps to strips of their own or leaves out. Importing is two requests:
`inspect_import` checks each thing against what is here (names taken, keys
taken, strips missing, damage) without changing anything, and
`import_settings` reads and checks the file again with the choices made,
copies what it will replace into `backups/import-DATE`, and goes through
the usual paths: library files, `edit_eq_presets`, `set_app_rules`,
`edit_hotkeys` (one save for all the hotkeys), `set_settings`. The window's
look lives in the window's `gui.toml`, so the window hands it in to export
and takes it back in a `window_look` notification; the file dialogs are the
desktop's own, through the portal's FileChooser.

**Recordings** (`recorder.rs`, `controller/recorder.rs`) are written by a
thread of their own, which reads the taps ten times a second and hands the
samples to `weir-record`. It writes each track up to where the current
part ends, and starts the next part only when every track has reached it,
so parts line up to the sample. A new part comes every `split_minutes`,
before a WAV file reaches 4 GB, and when the sample rate changes. Stopping
reads what the taps still hold, pads every track to the same length and
finishes the files before `set_recording` answers. Files are written under
their real names and kept playable as they grow (a WAV header's sizes are
brought up to date every five seconds; the other formats play as far as
they got), so a crash leaves a file that plays up to near where it
stopped. The `.mka` writer is Weir's own: one
track per strip or bus, blocks interleaved in clusters of about a second,
`CodecDelay` and `DiscardPadding` so MP3 and Opus start and end on the
right sample. MP3 is LAME (built in by the `mp3lame-sys` crate), FLAC is
flacenc in Rust, Opus and Vorbis are libopus and libvorbis, built in
too. A track wider than its format holds (surround in an MP3) is folded
into stereo on the recorder's thread by the engine's `StereoFold`: the
weights come from `channel_matrix` for a stereo bus with the standard
downmix, so the file sounds as the mixer plays it, and the bus limiter
follows unless `fold_limiter` is off. The limiter's lookahead is cut
from the start and flushed at each file's end, so the track stays the
same length as the others and in step with them. The recorder's settings live in the configuration; strips and buses
are ticked by name and follow renames.

**Update checks** (`updates.rs`) are Weir's only network access, and only
when the person said yes (`update_check`, asked once by the window):
about 20 seconds after the daemon starts, with two retries if the network
is not up, and whenever `check_for_update` asks. A task waits on a
`Notify` for asked checks and runs each on a blocking thread with `ureq`
(rustls, the system's certificates through the platform verifier, the
environment's proxy). It reads GitHub's `releases/latest`, passes over a
release with no packages attached yet (the release workflow attaches them
some minutes after publishing), and compares versions as numbers. A failed
check keeps what the last one found. How to update comes from how Weir was
installed (`diagnostics::Install`). `WEIR_UPDATE_URL` points the check
elsewhere, for testing. Nothing is ever downloaded or installed.

**Bug reports** start with `diagnostics` (`diagnostics.rs`): how Weir was
installed, told by where the daemon's program is and, under `/usr`, by
asking rpm, dpkg or pacman once; the system; PipeWire's library and server
versions (the server's from the core's `info` event); WirePlumber's; where
the log goes; and the last 20 warnings and errors, which a logging layer
(`Problems`) keeps as they are logged. Clients add the desktop, which only
they see, and `report::bug_report` in the protocol words it all, so the
About window and `weirctl report` say the same, the home folder written as
`~`. The window's **Report a problem…** opens GitHub's new issue form
(`.github/ISSUE_TEMPLATE/bug_report.yml`) with the details in its `details`
field, cut short if the address would grow too long for a browser.

**Crashes** are reported, not just suffered (`weir_protocol::crash`). Both
programs install a panic hook at the start. It writes a report to
`~/.local/state/weir/crash.log` in full (the version, the system, which
program and which part, the message and where, Weir's own frames picked
from the backtrace, a few settings that matter, and the last 20 log lines
a logging layer keeps) and adds it to `crash-pending.json` until the
window has shown it. The same place panicking again in one run is reported
once, since some loops carry on past a panic. The window does not report
its X server or its window going away (a logout on an X11 desktop, or
another program destroying the window): winit 0.30 then panics where it
expects an X call never to fail, so a panic in winit's X11 code naming a
broken connection ends the window quietly with exit code 1, as Xlib does
when it notices first, and one naming BadWindow or BadDrawable closes it
with 0 (`display_lost.rs`). The window shows a report at once when the
daemon sends `crashed` or one of its own threads panicked, and otherwise
at its next start; hiding personal details (`Report::text`) replaces the
home folder with `~` and hides the user name, file and folder names in the
home folder outside Weir's own, and web addresses past their site.
**Report on GitHub** fills in `.github/ISSUE_TEMPLATE/crash.yml`.

The daemon keeps going past a bug where it can: each request runs inside
`crash::caught`, so a panic becomes an error answer, and so do the
loops that take the engine's news, tick the meters, save, and run
hotkeys. Locks are taken with `crash::Locked::locked`, which ignores
poisoning, so one caught panic does not make every later request panic
too. A panic cannot unwind out of PipeWire's real-time callback (it
would end the process), so `on_process` catches it, keeps the report, and
from then on fills the outputs with silence until a restart, since the
mixer's state may be half updated. The daemon also waits on the windows
it starts: one that ends with 101, a panic, gets a desktop notification
saying so. `restart` (and the window's **Restart Weir**) restarts the
daemon through its main loop, as the tray does, and can ask the new one
to open the window. The window closes for a restart, so an open one is
always asked back; a restart also drops `--no-window` (the window that
started the service passes it), so with no window open the new one opens
it as **When Weir starts** says. `WEIR_CRASH_TEST` makes Weir crash on purpose:
`service`, `part`, `audio` or `request` in the daemon, `window` or
`window-part` in the window.

**Safe mode** (`weir_protocol::safe`) answers crashes that may come from
one setup: it holds parts of Weir back, and brings them back one at a
time. A report carries the program's uptime, an id, and whether it was in
safe mode with what came back last. At startup each program asks
`crash::safe_mode_wanted` whether its newest report ended it (the whole
program, or the daemon's audio part) within `EARLY_CRASH_SECS` or while
in safe mode; each report is answered once (`safe-mode-answered-PROGRAM`
in the state folder), so a start in safe mode does not repeat. The daemon
keeps one `SafeMode` in a `watch` channel: `SafeMode::everything` when it
starts in it (`--safe`, `WEIR_SAFE_MODE` from a restart, or its own early
crash), or what the window asks for with `enter_safe_mode` after its own
(its look, meters and lists, and every strip and bus, still playing:
`audio` false). Held-back strips and buses are left out of the mixer the
engine is given (`SafeMode::engine_mixer`, in `push_state` and at
`Engine::spawn`), with routes to them cleared by `normalize`, and so are
external effects. The keys task and the update check wait in
`Controller::until_back`; the user's sounds are not decoded; rules are not
applied; recording and hotkey presses are refused. `bring_back` sets each
part up as at the start. Items name strips and buses, renames are
followed, and the window draws a card in place of each held-back strip or
bus, and takes Weir's own look, plain meters and no lists while those are
held back. Nothing held back is written differently: the files never know
about safe mode.

**Input from outside** is read as if made to break Weir. Files a person
names (a sound to add, settings to import) are read only when they are
ordinary files of a bounded size (`config::read_limited`); an export may
unpack to 256 MB at most, counted as it is read; a control socket line may
be 16 MB. Other people's parsers of such files run inside
`crash::guarded`, so a damaged sound file is an error about that file
rather than a crash, at startup too. `normalize` makes every strip's and
bus's id and name its own, since a damaged file can repeat them and
everything else finds them by one or the other. `fuzz/` (cargo-fuzz, run by
hand) hands all of this made-up input: socket lines run on a controller of
its own, imports, Weir's own files, sounds, other text, and mixers played by
the mixing code through the `fuzzing` feature of `weir-engine`, which the
daemon's library half (`lib.rs`) and that feature exist for.

## The protocol

The protocol crate's types *are* the protocol. `describe` returns JSON
Schemas generated from them, with their doc comments as descriptions, so
the schemas and the Rust types cannot disagree. A few conventions keep it
friendly and compatible:

* New fields get `#[serde(default)]`, and usually
  `skip_serializing_if`, so old configuration files and old clients keep
  working, and messages stay small.
* Changes are patches: every field an `Option`, absent meaning unchanged.
  Fields that can be cleared use a double option, so `null` and absent
  differ.
* On/off fields in patches are a `Flag`, which also takes `"toggle"`, and
  values that dials change have a `*_delta_*` twin.
* Strips and buses can be named instead of numbered anywhere, resolved by
  the daemon before the request is parsed.
* Replies are built with `to_json`, which keeps 32-bit floats as short as
  they are (`6.7`, not `6.699999809265137`).

## The window

The window (`crates/gui`) is an egui application and a client like any
other. A connection thread sends its requests and a reader thread mirrors
notifications into shared state; each frame, the window copies what it
needs and draws.

There is one window at a time. Subscribing to the `window` topic is how a
connection says it is the window, and the daemon gives that place to one
connection only. Keeping it must not depend on a window being well: a
window whose drawing stopped, while its connection thread carried on,
would keep the place, and the tray's Show the mixer, a window started from
the menu and opening at login would all go to it, with nothing on screen.
So the window answers every `show_window` with a `ping`, sent from its
drawing loop, and the daemon counts pings from the window's connection
only. Before trusting an open window (the tray, `show_window`, a second
window, login) it asks it forward and waits up to 3 s for that answer
(`Controller::window_shown`); one that does not answer loses the place
there and then, its process is ended if it is named `weir`, it is told to
quit, and a new window takes its place. The place is taken by the
controller rather than by the old window's connection, which may be stuck:
a process that was stopped or hangs stops reading, and once the socket's
buffer is full the daemon's writes to it wait. Every write to a client
therefore has a time limit (30 s); a window let go that way is ended too
(`Controller::window_hangs`). Requests to bring the window up go one at a
time (`Showing` in `main.rs`): clicks on the tray icon while a check or a
new window is under way are passed over, or each would open a window. And
a window told to quit never connects again, however long it takes to
close: connected to a service started after, it would take the place of
the window that service opens.

Two things keep it feeling immediate. A control being dragged keeps its own
value for a moment after the last change, so an echo of an older value
from the daemon cannot pull it back under the pointer, and it sends at most
every 40 ms. And meters are animated in the window between the daemon's
readings, falling smoothly and holding their peaks.

Each strip's and bus's settings window is a separate native window (an
egui viewport), so it can sit on another screen. Colors come from two
palettes, dark and light, and the window follows the desktop's preference
through the XDG desktop portal.

Meter colors are kept by the daemon like equalizer presets, so they can be
exported and shared, but which ones a window draws with is the window's own
preference, like its theme. While they are edited in Preferences, the
window draws every meter from its copy at once and sends it to the daemon
at most four times a second; it keeps its copy over the daemon's until a
second after the last send, so the daemon's answer to an older send cannot
pull a line back under the pointer. Weir's own colors, Default, are drawn
in each theme's shades of green, yellow and red rather than the fixed
colors the daemon lists.

The Hotkeys window and the hotkey editor (`hotkeys/`) are viewports too.
Most hotkeys are made in a simple form (`hotkeys/simple.rs`): one action
on one strip or bus, turned into steps, and read back from them, so a
hotkey opens in the form it was made in; any other opens with all its
options, as a list of steps and as JSON. Requests bring the window no
replies, so after Save the editor stays open until the daemon's hotkeys
change, or shows the error the daemon sent after it saved.

The Recorder window (`app/recorder.rs`) only asks: what to record and how
are the daemon's settings, and starting and stopping are requests, so the
window can close while a recording goes on. It works out the next files'
names itself, with the protocol's `recording_files`, so they follow a
pattern as it is typed; the pattern is sent when the field is left, never
half typed. While recording, the mixer outlines each strip and bus
recorded, outside its frame so the color band and a bus's own outline
stay as they are. The tray, in the daemon, follows `recording_changed`:
a red dot over its icon (a drawn overlay, since icon themes differ) and
a Stop item; its "Open the recorder" asks the window with
`show_recorder`, or starts it with `--recorder`.

## Testing

* `cargo test --workspace` runs over 250 unit tests without PipeWire:
  the real-time processor through its test rig, every effect,
  the protocol's parsing and maths, the daemon's request handling, undo,
  configuration migrations, crash reports, and the window's logic.
* A headless PipeWire runs everything but real devices; `CONTRIBUTING.md`
  says how. The daemon, the window and `weirctl` all work against it.
* `docs/check_examples.py` runs every example in the API and command line
  references against a running daemon, so the documentation cannot drift
  from the code.

## Why it is built this way

**Why not an existing tool?** Pulsemeeter links PipeWire's own loopbacks
from Python, with no real-time engine of its own; jack_mixer has strips and
meters but JACK ports only, which applications cannot choose as an output;
qpwgraph, Helvum and Sonusmix route but do not mix; PipeWire's own
`module-loopback` and `filter-chain` are building blocks configured in
files, with no live control. PipeWire's client API offers everything
needed, so Weir uses it directly.

**Why one engine node?** The alternative was a PipeWire stream per strip
and bus, letting the session manager do the linking. That makes choosing
devices simpler, but mixing across many nodes within one cycle depends on
how PipeWire schedules them, and the safe way around that is a ring buffer
that adds a cycle of latency, as `module-loopback` does. One node mixing
everything in one callback is sample-aligned and adds nothing, and its
correctness is easy to argue.

**Why Rust and egui?** Real-time audio without a garbage collector, safe
concurrency between the audio and control threads, and one language for
all of it. The `pipewire` crate has no safe `pw_filter` wrapper, so the
engine carries a small unsafe one (`pw/filter.rs`). egui makes custom
controls such as faders and meters easy to draw, and the window a pure
function of the state.

**Why external effects rather than plugins?** Hosting LV2, CLAP or VST
plugins means loading other people's code into the real-time thread,
plugin windows, presets and crash isolation: a project of its own, which
Carla already is. A send and a return per strip or bus lets Carla,
EasyEffects or anything else that PipeWire can link do the effects, for
the price of one cycle of latency, and keeps Weir a mixer.

**Why hotkeys in the daemon?** The daemon is what keeps running when the
window is closed, and a hotkey that only worked while the window was open
would be a surprise. Steps as requests, rather than a list of actions of
their own, mean anything new in the protocol can be a hotkey's step at
once, and that a script, a Stream Deck button and a key can share one.

**Why setups and scenes apart?** With one kind of saved state, every
combination of hardware and mood needs its own copy: gaming on the
headset, gaming on speakers, streaming on the headset. Apart, a few of each
combine freely, and hotkeys, scenes and app rules, which all go by names,
work with any setup that has the names they use.

**Why only a local socket?** It needs no password: only the user running
Weir can open it. A TCP listener could be added in the server alone, if
remote control is ever wanted.

## What is next

* Testing on more real hardware; most of the newer features have been
  developed against a headless PipeWire.
* Mouse side buttons and MIDI controllers as hotkeys' keys.
* An OpenDeck plugin, as its own project on top of the protocol.
* Perhaps: a routing matrix view for many strips, and positioning sources
  in a sound field.
