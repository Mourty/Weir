# Weir user guide

This guide explains everything in Weir's window. If you are new, read
[The idea](#the-idea) and [First steps](#first-steps); the rest you can
look up when you need it.

![The mixer window](images/mixer.png)

## Contents

* [The idea](#the-idea)
* [First steps](#first-steps)
* [Getting sound into Weir](#getting-sound-into-weir)
* [A tour of the window](#a-tour-of-the-window)
* [Who hears what](#who-hears-what)
* [Effects](#effects)
* [Surround sound](#surround-sound)
* [Scenes and setups](#scenes-and-setups)
* [Recording](#recording)
* [Hotkeys](#hotkeys)
* [Export and import](#export-and-import)
* [Names, colors and order](#names-colors-and-order)
* [Undo](#undo)
* [Preferences](#preferences)
* [New versions](#new-versions)
* [Running Weir as an AppImage](#running-weir-as-an-appimage)
* [Weir in the background](#weir-in-the-background)
* [Mouse and keyboard](#mouse-and-keyboard)
* [Where Weir keeps things](#where-weir-keeps-things)
* [When something is wrong](#when-something-is-wrong)
* [Safe mode](#safe-mode)

## The idea

Weir sits between your applications and microphones on one side and your
speakers, headphones and virtual microphones on the other, and lets you
decide how loud each thing is, and where it goes.

```
 Spotify ──▶ Music strip ───┐                       ┌──▶ Headset bus ──▶ your headphones
 Firefox ──▶ Browser strip ─┼──▶ routing buttons ───┤
 your mic ─▶ Mic strip ─────┘                       └──▶ Stream Mic bus ─▶ Discord, OBS
```

* A **strip** is something coming in. A *virtual* strip is a playback
  device of its own, such as "Music (Weir)", that applications can choose
  in their sound settings. A *hardware* strip captures from a real device,
  such as your microphone.
* A **bus** is somewhere sound goes. A *hardware* bus plays to a real
  device, such as your headset. A *virtual* bus is a microphone of its own,
  such as "Stream Mic (Weir)", that Discord, OBS or a browser can record
  from.
* The **routing buttons** on each strip, labeled `A1`, `B1` and so on,
  send it to buses. Every bus hears its own mix of the strips sent to it.

So you can hear your music and your game without your own voice, while
your stream hears your voice with the music underneath, quieter. That is
the kind of thing Weir is for.

## First steps

The first time Weir starts, it sets up four strips and three buses:

| Strips | | Buses | |
|---|---|---|---|
| **Mic** | your microphone | **Headset** (A1) | what you hear |
| **Music** | an app device | **Speakers** (A2) | a second output, spare |
| **Browser** | an app device | **Stream Mic** (B1) | a microphone for other programs |
| **Soundboard** | an app device | | |

Music, Browser and Soundboard go to both Headset and Stream Mic. Mic goes
only to Stream Mic, so you do not hear yourself.

To get going:

1. On the **Mic** strip, pick your microphone from the device list under
   its name.
2. On the **Headset** bus, pick your headphones or speakers.
3. Put your applications on strips: pick "Music (Weir)" or "Browser (Weir)"
   as the output device in each application's sound settings, or use the
   **Apps** menu at the top right (see below).
4. In Discord, OBS, or wherever others should hear you, choose **Stream Mic
   (Weir)** as the microphone.

That is all. Change who hears what with the `A1` and `B1` buttons beside
each fader.

## Getting sound into Weir

**Applications** play into Weir by choosing one of its strips as their
output device. There are three ways:

* In the application's own settings, or the system's volume control, pick
  the strip's device, such as "Music (Weir)".
* In Weir's **Apps** menu at the top right, which lists everything playing
  sound, pick an application and a strip under **Move to**. On a virtual
  strip, clicking an application's name does the same. **Play where
  everything else plays** in the same menu sends it back to the system's
  default output.
* Let a **rule** do it every time. In the **Apps** menu, pick an application
  and **Always play … into** a strip; or open **Rules…** from the same menu
  to see and change them all. A rule moves an application as soon as it
  starts playing. Move it by hand afterwards and it stays where you put it.
  A rule set to **leave alone** keeps Weir's hands off it. Remove a rule
  (or set it to leave alone) and the application plays where everything
  else plays again: at once if it is playing, otherwise the next time it
  starts. Rules remember
  the strip's name, so they work in every setup: in a setup without that
  strip the rule waits, shown as "(not in this setup)".

The **App rules** window also lists the applications **playing now** and
those **seen before**: everything Weir heard play in the last 90 days, with
when and the strip it last played into. **+ Rule** beside one makes a rule
for it, on that strip, so an application you use only now and then (a
game, a video call) need not be started first. **Find an app** narrows the
list. **×** forgets one application, and **Clear history…** forgets them
all; rules stay either way. The list stays on this computer and is not
part of an export. For an application Weir has never heard, type its name
under the rules and use **+ Rule by name**.

**Everything else into one strip.** An application with no rule plays on
the system's default output. The last line of the rules, **Everything
else**, picks which strip that is (or a device, past Weir), and so does
**Everything else plays here** in a virtual strip's **…** menu. Every
application without a rule then plays into that strip, while rules still
move the ones you name to their own strips. This is the same setting as
the default output in the desktop's sound settings, so the desktop shows
the change, and your volume keys now turn that strip up and down (see
[the system's volume on Weir's devices](#the-systems-volume-on-weirs-devices)).
The strip shows a pill reading **everything else** with that volume on
it. Two kinds slip past: an application once moved somewhere, in Weir or
in the desktop's sound settings, goes back there each time it starts,
because the system remembers (choose **Play where everything else plays**
in its menu once, or give it a rule); and one that picks its own output in
its settings, such as Discord or many games, ignores the default (a rule
still moves it). While Weir is not running its devices are gone, so the
system plays on your speakers or headphones; it comes back to the strip
when Weir does.

**Applications listen to a virtual bus.** In the same way, **Applications
listen here** in a virtual bus's **…** menu makes it the system's default
microphone, which calls and recording applications use unless one is
picked in their own settings. The bus then says **applications listen
here** in place of "virtual microphone".

**Applications with their own output setting.** Many applications, such
as Discord, OBS and most games, let you pick an output device in their own
settings. Where there is one, picking a Weir strip there, such as "Chat
(Weir)", is the steadiest way: the application keeps to its own choice. A
rule moves it too, and wins, but when a rule and the application's own
setting disagree, the application may behave oddly. One application can
also play several streams under different names, and each needs its own
rule. Discord, for example, at the time of writing plays its notification
sounds as "discord" and calls as "WEBRTC VoiceEngine": its own output
setting moves only the calls, and **Everything else** reaches only the
sounds. The **Apps** menu shows each name while it plays. Other versions
of an application, or other systems, may behave differently.

**Weir's devices in Plasma's volume icon.** System Settings › Sound lists
Weir's devices, but the volume icon in Plasma's panel hides them until
you ask: open it, click the menu button at its top right, and tick
**Show virtual devices**. The round button beside a device makes it the
default output.

![Show virtual devices in Plasma's volume icon](images/plasma-virtual-devices.png)

Each virtual strip lists the applications playing into it. Under each name
is a slider for that application's own volume, with its own mute: the same
volume the system's volume control shows for it, so the two always agree.
(Preferences can hide the sliders.)

**Microphones and other inputs** come in through hardware strips: pick the
device from the list under the strip's name. A device that is unplugged
keeps its place, grayed out with "not plugged in" under it, and is used
again as soon as it comes back.

<a id="the-systems-volume-on-weirs-devices"></a>
**The system's volume on Weir's devices.** Weir's own devices also appear
in the system's volume control, with a volume of their own: everything
through one is turned down before (for a strip) or after (for a bus)
Weir's own fader. A virtual strip or bus shows it as a rounded **System**
pill with a speaker, filled as far as the volume goes, set apart from the
applications' thin green sliders below it:

* On the strip where everything else plays it is always there, reading
  **everything else**, because your volume keys and the desktop's volume
  control change it.
* Elsewhere it shows only when something turned the device down or muted
  it, in yellow, for example **System 70%**. Nothing in Weir does that by
  itself; often it is an application such as Discord turning a
  microphone down.

Drag the pill sideways or scroll on it to change the volume, double-click
it for 100%, or click it for a small window with a wider slider,
**Mute** and **Back to 100%**. The percentage is the one the desktop's
volume control shows, and a change in either shows in the other. Weir
changes this volume only when you do; it is not part of undo or scenes.

## A tour of the window

### The top

The bar along the top shows whether the engine is running, and at what
sample rate and buffer size. "held" beside one means Weir is holding
PipeWire at it (see [Preferences](#preferences)). An error from the last
thing you did appears here for a few seconds.

On the right:

* **Recorder** opens the [recorder](#recording). While it records, it is a
  red **REC** with how long and how many tracks.
* **+ Strip** and **+ Bus** add one.
* **Apps** lists the applications playing, and holds the rules.
* **Scenes** keep how things sound, and **Setups** which strips and buses
  there are (see [Scenes and setups](#scenes-and-setups)).
* **Hotkeys** lists the keys that do things in the mixer from anywhere
  (see [Hotkeys](#hotkeys)).
* **…** has undo and redo, **Recent changes**, **Export settings…** and
  **Import settings…**, **Preferences**, **About** and **Quit window**.
  **About** says which version you have, holds **Licenses…**, which opens
  the folder with Weir's license and those of the libraries it is built
  from, and helps with [reporting a problem](#when-something-is-wrong).

Under it, **Faders show** chooses what the strip faders set: their own
level, or their level in one bus's mix (see [Who hears what](#who-hears-what)).

### A strip

From top to bottom:

* **The caption**, such as "VIRTUAL INPUT · STEREO", with six dots in front.
  Drag it to move the strip. While the strip is
  [recorded](#recording), a red **REC** ends it and a red outline goes
  around the strip.
* **The name.** Click it to rename the strip. With
  [external effects](#external-effects) on, a badge beside it says whether
  they are working: **EXT** while they are connected, a yellow **EXT !**
  while they are not. Click it for their settings.
* **The source**: a device list on a hardware strip, or the applications
  playing into a virtual one.
* **Pan**, from left to right. Double-click it to center it.
* **The meter and the fader.** The meter shows the level after the strip's
  effects, fader and limiter, one bar per channel, with a mark that holds each peak
  for a moment, and a scale in dB beside it. It is green, yellow from
  -12 dB and red from 0 dB, unless you pick other colors (see
  [Preferences](#preferences)). Above it, a number says how loud it is
  now, in dB, red at 0 dB and over; Preferences can make it the highest
  peak instead, which holds until you click it. Drag the fader, scroll
  over it for 1 dB steps, or double-click it for 0 dB; hold Shift while
  dragging for fine control.
* **Routing buttons**, one per bus, beside the fader: lit when the strip is
  sent to that bus. See [Who hears what](#who-hears-what).
* **The ceiling handle**, a small triangle left of the meter, while the
  strip's safety limiter is on (see
  [Safety limiter](#safety-limiter-and-clip-lights)).
* **CLIP**, the level, and **LIM**. The level can be typed into. CLIP
  lights up when the strip reaches full scale: something is too loud and
  will distort (see [clip lights](#safety-limiter-and-clip-lights)). LIM
  lights while the strip's limiter is holding it down; click it for the
  limiter's settings.
* **Effect switches**: **NS**, **Gate** and **EQ**, and **⚙**, which opens
  the strip's settings window. See [Effects](#effects).
* **M** (mute), **S** (solo) and **…**, a menu with the settings window,
  the channel layout, moving and coloring the strip, resetting the fader
  and pan, its [hotkeys](#hotkeys), its CLIP light, the safety limiter,
  and removing it.

### A bus

* **The caption**, with the bus's label, such as "A1 HW OUT · STEREO", and
  **the name**, as on a strip.
* **The device** it plays to, or, on a virtual bus, a note that other
  programs can record from it.
* **Show mix on faders**, which turns the strip faders into this bus's mix.
* **Receives from**: the strips sent to it. Strips that are muted, or
  silenced by solo, are dimmed. Hover over the list for all of them.
* **The ceiling handle**, a small triangle left of the meter, which sets the
  safety limiter (see [Safety limiter](#safety-limiter-and-clip-lights)).
* **The meter and the fader**, as on a strip.
* **CLIP**, the level, and **LIM**, which lights while the limiter is
  holding the bus down.
* **EQ** and **⚙**, and **M** (mute), **mono** and **…**, a menu like a
  strip's that also holds the [delay](#bus-delay).

## Who hears what

Each routing button beside a strip's fader sends that strip to one bus.
Click it to switch it on or off.

Every bus gets its own mix, so a strip can also be louder in one than in
another: music quiet in your headphones and louder on your stream, say.
A strip's level in a bus's mix is on top of its fader.

* **Right-click** a routing button to type in the level for that mix.
* Or choose that bus under **Faders show**, at the top. The strip faders
  then set each strip's level in that mix alone, in the bus's color, and
  strips not sent to it are grayed out. **Main levels** goes back.

A routing button shows the level when it is not 0 dB, such as `B1 −5 dB`,
so you can see at a glance which mixes differ. Switching a route off and on
again keeps its level.

**Solo** (**S**) plays only the soloed strips. By default every other strip
goes silent everywhere. Preferences can instead make solo only change one
bus's mix, such as your headphones, so you can listen to a strip on its own
without your stream noticing.

## Effects

Every strip has noise suppression, a noise gate, an equalizer, a compressor
and ducking. Every bus has an equalizer. Both have a safety limiter, and can also
send their sound to another program for effects Weir does not have, and
take it back: see [External effects](#external-effects). They are all off
until you switch them on.

Under each strip's fader are switches for the three used most: **NS**
(noise suppression), **Gate** and **EQ**. The **Gate** button dims while
the gate is closed, so you can see it working. **⚙** opens the strip's
settings window, which holds everything; it turns purple while the
compressor is on, and brightens while it is working. Right-clicking any of
the switches opens the window too.

### The settings window

Each strip and bus has a settings window of its own, which can sit on
another screen while you work. Along the top is the **signal chain**: every
step the sound goes through, in order, lit where it is on.

* A strip: noise suppression, gate, equalizer, compressor, fader, safety
  limiter, ducking, upmix.
* A bus: downmix, equalizer, fader, safety limiter, delay.

**Ext FX**, external effects, sits in the chain wherever you put them.

Click a step to go to its settings. The equalizer fills the middle of the
window, and everything else has a section down the left that folds away.
A section's header says what it is set to, and has an **On**/**Off** switch
where the effect can be switched off.

![A strip's settings window](images/settings.png)

### Noise suppression

Takes steady background noise out of a voice: fans, hum, hiss, a noisy
room. It keeps voices and removes most of everything else. That also means
it mangles music, so keep it on microphones.

There are three suppressors to choose from in the section:

* **RNNoise 2024** (RNNoise 0.2): a small neural network trained on
  speech, the newest. It keeps a voice the clearest and removes the most.
  New strips start with it. It delays the strip by 30 ms.
* **RNNoise 2017**: the same kind of network, older, which every strip had
  before there was a choice. Strips made then keep it, so an update does
  not change how your microphone sounds; pick another whenever you like.
  It delays the strip by 20 ms.
* **WebRTC**: the suppressor in browsers' voice calls. It is gentle and the
  lightest on the processor, good on steady noise such as fans and hiss,
  but lets clicks and keyboards through. It delays the strip by 20 ms.

Try each while you talk with some noise around you, and keep the one that
sounds best with your microphone and room. Switching fades from one to the
other, so it can be done live.

**Amount** below 100% mixes some of the original back in, which can sound
more natural. Noise suppression only works when PipeWire runs at 48 kHz,
which is the usual rate; the window tells you if it is not (see
[Preferences](#preferences) to hold PipeWire there).

#### The voice gate

Suppression takes out steady noise, but short sounds between your words,
such as keyboard clicks, a mouse, or a breath, can still come through,
more so with RNNoise 2017. The **voice gate**, inside the noise
suppression settings, turns the strip down whenever the suppressor does
not hear a voice. It is off until you switch it on, so a strip sounds the
same as before until you do.

It works like the [noise gate](#the-noise-gate), with one difference: the
noise gate goes by how loud the strip is, the voice gate by whether what it
hears sounds like a voice. So a loud click does not open it, and a quiet
word does. Its bar shows how sure the suppressor is, right now, that it
hears a voice, with the **threshold** as a white line: the gate opens when
the bar reaches it. The bar is pink while the gate is open and gray while
it is closed.

1. Switch the voice gate on, and type or click between a few sentences.
2. If clicks still come through, raise the **threshold**; if the start of
   quiet words gets cut, lower it. 50% suits most voices.

**Turn down by**, **attack**, **hold** and **release** work as on the
noise gate. The voice gate needs one of the RNNoise suppressors: WebRTC
cannot tell a voice from noise, so with it the gate stays open.

### The noise gate

Silences a strip while it is quieter than a threshold, such as your
microphone while you are not talking, so the room between your sentences
goes quiet. To set it up:

1. Switch the gate on and open the settings window.
2. Stay quiet and watch the level bar: that is your room's noise.
3. Talk normally: the bar jumps up.
4. Drag **threshold** so the white line sits between the two, a little
   above the noise.

**Turn down by** says how far the gate turns the strip down while closed:
90 dB is silence, while something like 15 dB only takes the edge off.
**Hold** keeps it open through the short gaps between words; raise it if
the ends of your sentences get cut off. **Attack** and **release** are how
quickly it opens and closes.

### The equalizer

Shapes the tone: less boom, more clarity, no hum. The settings window draws
it as a curve, from deep bass on the left to treble on the right, with a
numbered handle for each band.

* **Drag** a handle to move a band: left and right for its frequency, up and
  down to boost or cut.
* **Scroll** over a handle to make the band wider or narrower.
* **Double-click** the curve to add a band, or a handle to flatten it.
* **Right-click** a handle to change its type, switch it off or remove it.
  **Delete** removes the selected band.
* The table under the curve has every band's exact values, and can be
  typed into.

The band types are bell (boost or cut around a frequency), low and high
shelf (everything below or above), low and high pass (cut everything below
or above), notch (take out one narrow frequency, such as mains hum) and
band pass. Up to 16 bands.

**Preset** has starting points: for voices (clarity, broadcast, removing
rumble, taming harsh "s" sounds), for mains hum at 50 Hz (Europe) or 60 Hz
(North America), and for listening (bass, treble, loudness, footsteps in
games). **Save as preset…** keeps your own, which then appear on every strip
and bus; **export** beside one of yours in the menu saves it to a file, to
share it. Switching the equalizer off keeps the bands, so you can compare.

Behind the curve runs the sound itself, live: gray is what goes into the
equalizer and blue what comes out, so you can see what each band does as
well as hear it. The **Spectrum** buttons choose both, only the output, or
none. The scale on the right belongs to the spectrum, the one on the left
to the curve. Like most analyzers it leans up by 4.5 dB per octave: music
and speech carry less energy the higher they go, and without the lean
everything would slope down to the right.

### The compressor

Evens out a voice: it turns the strip down while it is louder than a
**threshold**, then lifts the whole strip back up, so quiet words are
easier to hear and shouting does not blast anyone's ears.

* **Threshold**: where it starts working. The white dot on the graph is the
  level going in right now; put the threshold a little below your normal
  speaking level.
* **Ratio**: how hard it works above the threshold. At 4 : 1, every 4 dB
  over comes out as 1 dB over. 2 to 4 sounds natural; 8 and up is heavy.
* **Attack** and **release**: how quickly it turns down and lets go. A
  slower attack lets the start of each word through, which keeps speech
  crisp.
* **Lift**: how far it turns the strip back up afterwards. **Set the lift
  automatically** works it out from the threshold and ratio.

The graph shows the level going in along the bottom and coming out up the
side; the dim diagonal is what you would get with the compressor off. The
**turning down** bar shows how hard it is working.

### Ducking

Turns one strip down while another is heard. The classic use is music that
dips while you talk, so your stream can still hear you. Open the settings
window of the strip that should get quieter (the music), and switch on
**Ducking**:

* **While this is heard**: the strips that turn it down, usually your
  microphone. A strip counts as heard while it is louder than **heard
  above** (under **Timing**), and, if its gate is on, while the gate is
  open.
* **Turn down by**: how far.
* **Only in these mixes**: where it happens. Duck the music in `B1` only,
  and your stream hears it dip while you still hear it at full level.
* **Timing**: how quickly it goes down, how long it waits after you stop
  before coming back up (so it does not bob between words), and how slowly
  it comes back.

While a strip is being ducked, its routing buttons for those mixes get an
amber ring and show by how much. The microphone's own settings window lists
the strips it ducks.

### Safety limiter and clip lights

Every bus and every strip has a **safety limiter**: a brake that stops it
from ever going over a ceiling, turning it down just enough, for just as
long as it needs to. On a bus, it is what keeps a sudden shout or a loud
sound effect from distorting your stream.

The small triangle left of the meter is the ceiling, with a dashed line
across the meter at the same level. A bus always has the triangle; a strip
has it while its limiter is on.

* **Drag** the triangle to move the ceiling. **Scroll** over it for
  half-decibel steps, and **double-click** it to put it back at -1 dB.
* While the limiter is working, an amber bar hangs from the triangle, as
  long as the amount it is turning the sound down by, and **LIM** lights
  up.
* **Click** LIM to open the limiter's settings: on or off, the ceiling, and
  **release**, how quickly the sound comes back up afterwards.
* **Right-click** the triangle or LIM for the same, without the window.
  The **…** menu has it too.

Virtual buses start with the limiter on, at -1 dB: whatever records them
would distort anything louder, and nobody listening to your stream can tell
you it happened. Hardware buses and strips start with it off. The limiter
looks 1.5 ms ahead, so it catches a peak before it happens, and delays the
strip or bus by those 1.5 ms while it is on.

**A strip's limiter** holds down that one source, after its fader, in
every bus it plays in. A bus's limiter turns down the whole mix, so one
loud game explosion also ducks your voice and the music on that bus for a
moment; a limiter on the game's strip turns down only the game, and the
rest of the mix carries on as it was. It is also one place to cap a strip
that plays in several buses. Set its ceiling to the loudest you want that
strip to get: a game at -12 dB, say, stays under -12 dB however loud it
gets, while its quieter moments play as they are. Pushing the fader past
the ceiling makes the limiter work harder rather than the strip louder.

The **CLIP** light under every fader lights up when that strip or bus goes
over full scale, the loudest a sound card or a recording can carry, and
stays lit until you click it, so you notice even if you looked away.
Right-click it, or open **CLIP light** in the strip's or bus's **…** menu,
to change that for that strip or bus alone:

* **Goes out after** a number of seconds, from half a second to ten
  minutes, counted from the last time it went over: it stays lit while the
  strip keeps clipping, and goes out once it has been fine for that long.
* **Stays lit until clicked**, as it starts.
* Untick **CLIP light** to have none at all, for a strip that is meant to
  be loud, say. Its place stays empty; right-click there to bring it back.

These choices are part of the [setup](#scenes-and-setups), like colors.
A strip with its limiter on lights CLIP only when it goes over full scale,
as a bus does, not when the limiter holds it at exactly 0 dB.

### Bus delay

A bus can hold its sound back by up to half a second. It is for playing
the same music on two outputs that do not take equally long, such as
speakers next to a Bluetooth speaker, which is usually 100 to 250 ms
behind: put the delay on the faster bus until the two line up.

Open the bus's settings window and unfold **Delay**: drag the slider, click
the number to type an exact value, or use the **-1 ms** and **+1 ms**
buttons to nudge it while you listen. The bus's **…** menu has a quick
Delay field too: drag it, or click it to type. Changing the delay while
music plays blends from the old one to the new one, so there is no click.
The signal chain at the top of the window shows a **Delay** stage when it
is on. Everything on that bus is delayed, so a video's sound plays that
much after its picture.

![A bus's delay in its settings window](images/bus-delay.png)

### External effects

Weir's own effects are the ones voices need most. For anything else, such
as a reverb, a pitch shifter or a plugin you already have, a strip or bus
can send its sound out to another program and take it back:
[Carla](https://kx.studio/Applications:Carla), which loads LV2, VST and
other plugins, [EasyEffects](https://github.com/wwmm/easyeffects), or
anything else that works with PipeWire. Coming from Voicemeeter, this is
Weir's version of its inserts.

Switch on **External effects** in the strip's or bus's settings window.
Weir then makes two devices for it, named after it:

* **"Mic to effects (Weir)"**, a microphone the effects program records
  from (**Out** in the settings window);
* **"Mic from effects (Weir)"**, an output it plays into (**Back**).

Connect the program to them in its own settings, or with a patchbay such
as Carla's or qpwgraph. What comes back carries on through the rest of the
chain.

**Connecting Carla, step by step.** Say you want a reverb on Music:

1. Switch on **External effects** for Music. Its badge shows a yellow
   **EXT !** until the effects are connected.
2. In Carla, click **Add Plugin** and load your reverb.
3. Open Carla's **Patchbay** tab. Each program and device is a block, with
   its inputs on the left and its outputs on the right.
4. Find **Music to effects (Weir)**. Drag a wire from each of its outputs,
   left and right, to the reverb's inputs.
5. Drag a wire from each of the reverb's outputs to the inputs of
   **Music from effects (Weir)**.

The badge turns into a blue **EXT**, and Music plays through the reverb.
With Weir's own wires, the blocks make a line: Weir's engine, **Weir
Engine**, into "Music to effects", through the reverb, into "Music from
effects", and on into **Weir effects return**, where the sound comes back
into Weir. Weir draws the wires to and from its own blocks itself, and
draws them again if one is removed, so there is nothing else to connect.
To keep the wiring for next time, save a project in Carla (**File ›
Save**) and open it again later.

**Where they go.** **Ext FX** sits in the signal chain along the top of
the settings window. Drag it to another gap to move it, or choose under
**Where**. A strip's can go anywhere from before noise suppression to just
after the fader; after the fader, the effects hear the strip as loud as it
is in the mix. A bus's can go anywhere from straight after its mix to after
the limiter.

**While nothing is connected**, the strip or bus either passes its sound
through, as if external effects were off, or stays silent, as you choose.
Silence suits a voice that should never be heard without its effects.

**At a glance**, a badge beside the name says whether they are working: a
blue **EXT** while something plays into "from effects", a yellow
**EXT !** while nothing does. Hover over it for what that means for the
sound, and click it for the settings. **Ext FX** in the signal chain lights
up in the same colors.

**Renaming** a strip or bus with external effects on renames its two
devices too, so Weir asks first. Whatever is connected to them is
connected again, but a program that finds devices by name when it starts,
such as Carla opening a saved project, will need connecting to the new
names.

The trip out and back adds a few milliseconds of delay, on top of whatever
the effects program adds.

![External effects in a strip's settings window](images/external-effects.png)

## Surround sound

Every strip and bus has its own channel layout: mono, stereo, quad, 5.1 or
7.1, set when adding it or from its **…** menu. Weir connects different
layouts sensibly on its own: a mono microphone plays in both ears, a stereo
strip on 5.1 speakers plays on the front pair. Two settings decide the
rest.

### Downmix: more channels than speakers

In a bus's settings window. It decides how the bus plays channels it has no
speaker for, such as a 5.1 film on stereo headphones:

* **Standard**: the center goes into both front speakers, and each surround
  into the front on its side. This is what TVs and players do (ITU-R
  BS.775). **Center** and **Surrounds** set how loud those are, in the
  steps the broadcast standard uses; -3 dB is standard, and a louder center
  makes dialog clearer.
* **Matrix surround** (also called Lt/Rt): folds the surrounds in so that a
  receiver or soundbar with Pro Logic II, or anything like it, can pull them
  back out. Use it for a bus that feeds such a receiver.
* **Keep the subwoofer channel**: mixes the LFE channel into the front
  speakers. Standard downmixes leave it out.
* **Front only**, **Center only**, **Subwoofer only**, **Surrounds only**:
  play just that part of a strip, on the bus's two speakers. With one bus
  per stereo device, several stereo devices can make up one surround
  system.

### Upmix: more speakers than channels

In a strip's settings window. It decides how a strip plays on a bus with
more speakers than it has channels, such as stereo music on 7.1 speakers:

* **Off**: stereo plays on the front left and right only. The default.
* **Center fill**: the center speaker also plays what left and right have
  in common, which anchors voices to the screen.
* **All-channel stereo**: the left channel on every left speaker, the right
  on every right one, and the center too. Loud and even; good for music
  around a room.
* **Passive surround**: the classic matrix decode. What differs between left
  and right (room sound, crowds, effects) goes to the surround speakers,
  slightly delayed so it stays behind you, and the center gets what the two
  share. Films and TV that carry surround inside stereo come alive.
* **Bass on the subwoofer**: also plays everything below 120 Hz on the
  subwoofer, for strips without a subwoofer channel of their own.

Upmixing only fills speakers nothing else plays.

### Coming from Voicemeeter

Voicemeeter sets these per bus, as bus modes. Here is where each one is in
Weir:

| Voicemeeter bus mode | In Weir |
|---|---|
| Normal | Nothing to set: strips play on the speakers they have. |
| Mix Down B (surrounds in phase) | A stereo bus with the **Standard** downmix. |
| Mix Down A (surrounds out of phase) | A stereo bus with the **Matrix surround** downmix. |
| Stereo Repeat | **All-channel stereo** upmix on the strips. |
| TV Mix | **Passive surround** upmix on the strips, with **Bass on the subwoofer**. |
| UpMix 2.1 / 4.1 / 6.1 | A bus with that layout, **All-channel stereo** upmix and **Bass on the subwoofer**. |
| Center Only / LFE Only / Rear Only | **Center only**, **Subwoofer only** or **Surrounds only** downmix on a stereo bus. |
| Composite | Not needed: every bus already has its own mix of every strip. |

## Scenes and setups

The **Scenes** and **Setups** menus at the top keep what you set up, in two
halves:

* **Setups** keep what is there: which strips and buses there are, in
  which order, and their devices, layouts, names, colors, CLIP lights and
  external effects. Nothing about how they sound. Make one for each place or set of
  hardware: "Desk", "Headset", "Laptop".
* **Scenes** keep how it sounds: every fader, mute, route, route level and
  effect, and a bus's delay. Make one for each thing you do: "Gaming",
  "Streaming", "Late night". Loading one never changes which devices are
  used, so the same scene works with any setup that has strips of the same
  names.

A scene describes the whole mix. Strips and buses it has no mix for, such
as one added after it was saved, start at their default when it loads: the
fader at 0 dB, unmuted, effects off and **nothing routed**.

In the **Setups** menu, click a setup's name to load it on its own: its
strips and buses, with nothing routed. Rest the pointer on it instead to
see your scenes beside it, and pick one to load the setup with that scene,
in one go. A scene with a mix for strips or buses the setup does not have
says so in yellow ("1 missing", the names when you point at it). It still
loads, and does what it can with the strips that are there. The Scenes
menu says the same against the mixer you have now.

![The Setups menu, with the scenes beside a setup](images/setups-menu.png)

Weir 1.2.0 told the two apart. Before, a setup kept the whole mixer, but
loading one kept the levels you had, so most of what it held about the
sound was never used. The first time 1.2.0 starts, each saved setup keeps
only what is there, and the mix it held becomes a scene of the same name
(with a number after it if you have a scene of that name already), so
nothing is lost. Copies of the old files are in
`~/.config/weir/backups/setups-before-scenes/`.

Click a name to load it; the one last loaded or saved is highlighted.
**save** beside a name replaces it with how things are now, and **delete**
removes it; both ask first. **export** saves it to a file, to share or to
keep (see [Export and import](#export-and-import)). **Save … as** saves
under a new name, and says as you type if the name will not do. Loading
can be undone.

## Recording

Weir records strips and buses, each its own track: a strip as you hear it
in the mix, after its effects and fader, and a bus as it plays. Record your
microphone, the game and the stream's mix at once, and line them up in an
editor afterwards: every track starts and ends at the same moment.

Open the recorder with **Recorder** in the top bar, or **Recorder…** in a
strip's or bus's **…** menu.

![The recorder](images/recorder.png)

1. **Tick what to record** under **Tracks**: a box for each strip and bus,
   with a small meter to see that sound is arriving. A strip's or bus's
   **…** menu has **Record** too. Ticked strips and buses stay ticked by
   name, so a [setup](#scenes-and-setups) without one just leaves it out.
2. Click **Record**. The window may be closed while it records: the service
   does the recording, and goes on until you stop it.
3. Click **Stop**, and the files are finished.

While it records, the top bar shows a red **REC** with how long and how
many tracks (click it to open the recorder), each strip and bus recorded
has a red outline and a **REC** badge, and the tray icon has a red dot
with **Stop recording** in its menu. The recorder says how big the files
are so far and how much room is left. Should the computer fall behind,
what was lost is silence in the files, so the tracks still line up, and
the recorder says how much.

**Settings**, which apply from the next recording:

* **Save as**: **A folder of files, one per track**, the usual choice, or
  **One file holding every track (.mka)**, as OBS records several tracks.
  Some editors open only the first track of a `.mka` file.
* **Format** and **Quality**:

  | Format | | Quality |
  |---|---|---|
  | **WAV** | Uncompressed: the biggest files, opened by everything. | 16 or 24 bits |
  | **FLAC** | Lossless, about half the size of WAV. | 16 or 24 bits |
  | **MP3** | Small files that play anywhere. Stereo at most: surround is folded into stereo. | 128 to 320 kbps |
  | **Opus** | The smallest files for the quality. | 64 to 256 kbps |
  | **Ogg Vorbis** | Small files, an open format. | 128 to 320 kbps |

  With WAV, **Write when each file starts (Broadcast Wave)** puts the time
  into each file, so editors that read it can line them up by when they
  were recorded.

  MP3 holds two channels at most, so a 5.1 or 7.1 strip or bus is folded
  into stereo the way a stereo bus with the standard downmix folds it: the
  front left and right as they are, the center and the surrounds at -3 dB,
  the subwoofer left out. It comes out as loud as you hear it on a stereo
  bus. Moments loud in every channel at once can then add up past the
  top, so **Keep surround folded to stereo from clipping**, on unless you
  switch it off, runs it through a limiter like a bus's safety limiter
  (ceiling -1 dB). FLAC, WAV, Opus and Ogg Vorbis keep every channel.
* **Save in**: the folder, `Weir recordings` in your Music folder unless
  you pick another with **Change…** or type one. **Open the folder**, at
  the bottom, shows it in the file manager.
* **File names**: where in the folder each file goes, and what it is
  called. The list has a few ready-made, or type your own, adding parts
  with the buttons under it: `{date}`, `{time}`, `{number}` (counting
  recordings), `{track}` (the strip's or bus's name), `{part}` and
  `{setup}`. A `/` makes a folder. The default, `{date} {time}/{track}`,
  makes a folder for each recording with a file for each track. Under it,
  **Next recording** shows the names the next one will get.
* **Start new files every … minutes**: long recordings in parts, with
  nothing lost between them. Every track starts its next part at the same
  moment. WAV files also start anew before they reach 4 GB, the most a WAV
  file can hold.

A [hotkey](#hotkeys) can start and stop recording: pick **Start or stop
recording** under **Do this**. Its popup says **Recording** or **Recording
stopped**.

## Hotkeys

A hotkey is keys that do something in the mixer, whichever window is in
front, even a full-screen game: mute your microphone, push to talk, turn
the music down, load a scene.

![The Hotkeys window](images/hotkeys.png)

**Hotkeys** at the top opens the list. The line at the top says how keys
reach Weir on your desktop (see
[Your desktop and the keys](#your-desktop-and-the-keys)). For each hotkey:

* the **dots** at its left move it: drag it to another place in the list,
  or into a group. A blue line shows where it will go, wherever the
  pointer is in the list.
* the **switch** turns its keys on or off. Off, it can still be pressed by
  name.
* its **keys**, one set to a line, and what it does. **while held**,
  **repeats** and **cycles** say how it behaves, and **sounds** that it
  plays some: point at it to see which.
* **Try** does what pressing and letting go of its keys would.
* **Edit** changes it, and **×** removes it, after asking.

With no hotkeys yet, **Add a few examples** adds push to talk, muting the
microphone, music up and down, dipping the music to talk over it, and
bringing up the window, all switched off: switch on the ones you want, and
change their keys if you like. Push to talk beeps up as you press it and
down as you let go, so you hear when you are live.

Hotkeys find strips and buses by their names, and one list serves every
[setup](#scenes-and-setups): a hotkey for "Music" works on the strip
called Music in whichever setup is loaded. In a setup with no strip of
that name, that part of the hotkey does nothing, and the list says so; it
works again once you load a setup that has one. Renaming a strip renames
it in your hotkeys too.

### Groups

A group keeps hotkeys together, and switches them on and off together: a
group for streaming, say, switched on only while you stream. **+ Add
group** under the list adds one; type its name and press Enter. Each
group is a box holding its hotkeys, and groups and hotkeys in no group can
go in any order.

* Drag a hotkey into a group's box to put it in the group. The group can
  also be picked under **Group** when editing a hotkey. Dragging a hotkey
  out of the box takes it out of its group.
* A group's **switch** turns all its hotkeys' keys on or off. Its hotkeys
  are faded while it is off, and each keeps its own switch for when the
  group is on again.
* Drag a group by the dots on its header to put it in another place.
  **Rename** changes its name, and **×** removes it, after asking; its
  hotkeys stay, in no group.

### Making a hotkey

Click **+ Add hotkey**, or right-click a mute, solo, mono or routing button,
or a fader, and pick **Add a hotkey…**: the new hotkey starts out doing what
that control does. The same menu lists the hotkeys already on the control,
to change one. Each strip's and bus's **…** menu has them too, under
**Hotkeys**.

![Making a hotkey](images/hotkey-editor.png)

* **When I press**: press the keys you want, such as Ctrl or Alt with a
  letter. F keys, media keys and Pause can be used on their own. **Esc**
  stops recording. **+ Other keys** adds more keys that do the same, any
  of which work, such as a button on a gaming mouse. **Change** records a
  set again, and **×** takes it away. With no keys at all, a hotkey can
  still be pressed by name from `weirctl`, a script or a Stream Deck
  button.

  On GNOME and Hyprland, which let Weir suggest only one set of keys, more
  are added in the desktop's settings instead (see
  [below](#your-desktop-and-the-keys)): once saved, the hotkey lists every
  key the desktop has for it, **Suggest other keys** gives it the keys you
  press instead of all of those, and **No keys** takes them away.
* **Do this**: what it does, and to which strip or bus.
  * **Mute or unmute**, **Solo**, an effect, or **Send to a bus**: switch
    it each time, always on, always off, or on only **while held**, back
    as it was when you let go.
  * **Push to talk**: the strip is unmuted only while you hold the keys.
    When you let go, **Mute it**, or **Put the mute back how it was**, in
    which case the keys do nothing while it is already unmuted.
  * **Turn the volume up or down** by an amount at each press, again and
    again while the keys are held. **Set the volume** to a level, and put
    it back when you let go if you like. For a strip, **Fader** picks its
    own fader, or its level in one bus's mix: turn the music down on your
    stream and nowhere else.
  * **Change the equalizer preset**, **Load a scene**, **Start or stop
    recording**, or **Bring up the Weir window**.
* **Name**: optional. One is made up from what it does.

Each press is one step in [Undo](#undo): **Ctrl+Z** after a push to talk
takes back the whole of it.

### Sounds and popup

A hotkey can tell you it worked, so you need not look at the mixer, even
in a full-screen game.

* **Sounds**: pick one for **When pressed**, **When let go**, and, for a
  hotkey that repeats while held, **Each time it repeats**. Weir has four
  of its own: a click, a beep up, a beep down and a tick. **Play** beside a
  list lets you hear it. **Add a sound…** at the bottom of a list adds a
  `.wav`, `.mp3`, `.ogg` or `.flac` file of your own, up to 10 seconds, under the
  file's name, and picks it. The **×** beside a sound of your own in the
  list removes it from Weir, after saying which hotkeys play it; they
  play nothing there afterwards.
* **Show what it did when pressed**: after each press, Weir shows what the
  hotkey left behind, such as "Mic muted", or a bar for a volume as it
  goes up or down. Untick it for a hotkey you would rather keep quiet.

Where and how loud the sounds play, and how the popup shows, are set once
for all hotkeys in [Preferences](#preferences). Sounds go straight to that
device, past every bus, so your stream and recordings never hear them.

![Hotkeys in Preferences](images/hotkey-preferences.png)

### More options

**More options…** shows every step, since a hotkey can do several things
at once, such as dipping the music and unmuting the microphone. **+ Add a
step** picks one the same way as above, and **Up** and **Down** change
their order.

* **Each press** does every step, or only the next one, going round: one
  key to step through equalizer presets or scenes.
* **When I let go**: nothing, put back what pressing changed, or other
  steps of its own.
* **While held**: do it again every so many milliseconds.
* **As API requests** is the hotkey as Weir keeps it. Anything Weir's
  [control protocol](API.md#hotkeys) can do can be a step, and slow fades
  (`over_ms`) are set here. Weir checks it when you save.

**Fewer options** goes back to the simple form, when the hotkey fits it.

### Your desktop and the keys

On KDE Plasma, GNOME 48 and newer, and Hyprland, your desktop looks after
the keys. Each hotkey is one entry in its shortcut settings, under the
hotkey's name. The first time, the desktop asks you to confirm the keys
you pressed. Examples get their entry when you first switch them on, and
removing a hotkey removes its entry.

On Plasma the entries are in **System Settings › Keyboard › Shortcuts ›
Weir**, and **Keys in System Settings** under the list opens that page
(Plasma 6.5 and newer). Keys can be changed in either place: those you give
a hotkey in Weir go into its entry, and those you change there show up in
Weir. A key another program already uses is left out, and the list says
which program has it. A switched-off hotkey keeps its entry and keys, ready
for when you switch it back on, and lets go of the keys meanwhile, so other
programs can use them. Plasma shows the keys of a new hotkey as its
*default shortcut*, with a box to switch it off, and other keys as *custom
shortcuts*.

On GNOME and Hyprland, Weir can suggest only one set of keys for each
hotkey; give it more, or other ones, in the desktop's settings, and Weir
lists them. A switched-off hotkey keeps its entry and keys there, and the
desktop keeps those keys for it meanwhile.

On an X11 desktop, Weir watches the keys itself, and a key another program
already uses is reported in the list. Anywhere else, such as COSMIC on
Pop!_OS, hotkeys work only by name: add a shortcut in your desktop's
keyboard settings that runs `weirctl hotkey run "NAME"`. Such a shortcut
runs once per press, so a hotkey that acts while its keys are held, such
as push to talk, works there only as a tap; use one that switches on one
press and off the next instead. From an AppImage, link `weirctl` first
(see [Running Weir as an AppImage](#running-weir-as-an-appimage)).

## Export and import

To keep your settings safe, take them to another computer, or share some
of them, use **Export settings…** and **Import settings…** in the **…**
menu at the top right.

**Export settings…** lists everything you can take, in sections: scenes,
setups, hotkeys, sounds, equalizer presets and meter colors of your own,
the app rules,
and five parts of the preferences: the window's look, how the mixer
behaves, hotkey popups and sounds, audio timing (the sample rate and
latency), and whether Weir starts when you log in. Everything starts ticked. Untick what you want to leave out, or click
a section's box to tick or untick all of it. **Export…** asks where to save
the file, a `.zip`. A hotkey takes the sounds of your own it plays with it,
even if you untick them under Sounds.

To share one thing on its own, use **export** beside a scene or setup in
the Scenes and Setups menus, or beside one of your presets in the
equalizer's Preset menu, or **Export…** in a hotkey's editor or beside
your meter colors in Preferences. It is saved
as a `.json` file, or, for a hotkey that plays a sound of your own, as a
`.zip` with the sound.

![Importing settings](images/import.png)

**Import settings…** asks for a `.zip` or `.json` that Weir exported, then
shows what it holds, everything ticked:

* A **name you have already** is shown in yellow, with a choice: **Keep
  both**, the imported one under another name (one is suggested, and you
  can change it), **Replace mine**, or **Skip**.
* A **strip or bus this mixer does not have**, such as a hotkey that turns
  down "Music" when your strip is called "Media": at the top, pick one of
  yours to use instead, or leave what uses it out. A hotkey for a strip
  that one of your setups has, or a setup in the file, needs nothing
  picked: it says which setup it works with, since hotkeys find strips by
  name in whichever setup is loaded. If that setup is only in the file,
  import it too.
* **Hotkeys** can be added to yours, or replace all of yours, groups and
  order included. If one of your hotkeys has an imported hotkey's keys
  already, yours keeps them, and the imported one comes in without them.
* A **damaged file**, or one from a newer Weir, is shown in red with why,
  and cannot be ticked. The rest can still come in.
* **Audio timing** suits the sound hardware of the computer it came from,
  and **Start at login** switches that on or off on this one. In **Hotkey
  popups and sounds**, a device for sounds that is not plugged in here is
  kept, and used if it ever is; until then sounds play on the first bus's
  device.
* A hotkey whose sound you leave out comes in playing nothing there.

**Import** brings in what is ticked, then says what came in, and what was
left out and why. Scenes and setups are added to your lists, never loaded.
Before anything is replaced, a copy of it is kept in
`~/.config/weir/backups/`.

The files are plain text you can read and edit: one JSON file for each
thing, in a folder for each kind. [How they are laid
out](API.md#exported-files).

## Names, colors and order

* **Rename** a strip or bus by clicking its name. Applications playing into
  a renamed strip stay on it.
* **Color** one from its **…** menu: nine ready-made colors, or any other
  from the picker. The color runs along the top and fills the fader.
* **Move** one by dragging it by the dots and caption at its top; a line
  shows where it will land. **Move left** and **Move right** in the **…**
  menu go one step at a time. Buses are labeled `A1`, `A2`... (hardware)
  and `B1`, `B2`... (virtual) from left to right, so moving one can change
  its label.

## Undo

**Ctrl+Z** takes back the last change, and **Ctrl+Shift+Z** or **Ctrl+Y**
brings it back, in the mixer and in settings windows alike. One fader drag
is one step, however long it was. The **…** menu at the top names what the
next undo and redo are. Click **Recent changes** there to unfold the last
changes, newest first (the list scrolls when it is long), and click one
to jump back to before it. After removing a strip or bus, a
message at the bottom of the window offers to undo it.

The history covers changes made from anywhere, including `weirctl` and
other programs. It does not reach outside the mixer: moving an application,
or its own volume, is not part of it. It lasts until Weir stops.

## Preferences

**Preferences…** is in the **…** menu at the top right. It opens a window
of its own, with its pages down the left side.

**General**

* **Starting Weir**: **Start Weir when I log in**, and what Weir does
  when it starts: open the mixer window, start it minimized, or run in the
  tray without a window.
* **The system's sound**: where applications without a rule play (the
  system's default output) and what applications listen to (its default
  microphone), each a strip or bus of Weir's or a device past Weir. The
  rest of your speakers', headphones' and microphones' settings, such as
  which jack or Bluetooth headset and their own volumes, stay in the
  desktop's sound settings: **Open Sound settings** opens them.
* **Tray icon**: in color, or in one color that matches the panel like the
  desktop's own tray icons.
* **Updates**: **Tell me when a new version of Weir is out**, what the last
  check found, and **Check now**. See [New versions](#new-versions).

**Audio**

* **Sample rate**: leave it to PipeWire, or hold PipeWire at a rate while
  Weir runs. 48 kHz is recommended: noise suppression only works there.
* **Buffer size**: how many frames PipeWire works on at a time. Smaller
  means less delay, which you notice when listening to your own
  microphone, but costs more CPU and may crackle on a busy system.
* The hold ends as soon as Weir stops.

**Mixer**

* **Look**: follow the desktop's light or dark setting, or stay dark
  or light. Optionally use the desktop's accent color in place of Weir's
  teal, and its font. Weir switches along with the desktop, even while it
  is open. (This works through the desktop portal, which KDE Plasma and
  GNOME provide; on a desktop without one, Weir stays dark.)
* **Solo**: silence every strip that is not soloed, in every mix; or
  **Cue** on one bus, so soloing only changes what you hear there.
* **Under each bus**: how much of the list of strips feeding each bus to
  show: hidden, as many as fit, or the full list, scrolling.
* **Applications**: whether each application under a strip gets a volume
  slider.

**Meters**

* **A scale in dB** beside each meter, from +6 down to -48. Strips grow a
  little wider for it.
* **A number above each meter**, saying either:
  * **How loud it is now**: it follows the meter, steadied a little so the
    digits can be read. Red at 0 dB and over.
  * **The highest peak**: the loudest it has been since you last clicked
    the number, red once it reached 0 dB. Click it to start again.
* **Meter colors**: the colors meters are drawn in, as bands from the
  bottom up. **Default** is Weir's own: green, yellow from -12 dB, red from
  0 dB. It cannot be changed, so to make your own, pick the colors to start
  from and click **Save as…**, then change the copy on the tall meter
  below:
  * **Drag a line**, by the tab beside it, to move where one color gives way
    to the next. The tab says the level.
  * **Click the meter** to add a line there. The band it splits gets a
    second copy of its color, ready to change.
  * **Right-click a tab**, or drag it off sideways, to remove the line. The
    band below it grows to fill the space.
  * **Click the pencil** in a band to change its color.

  Every meter changes as you go, and the small meters beside the editor
  show quiet, middling and too-loud sound. **Rename…**, **Export…** and
  **Delete…** work on your own colors; deleting the ones in use puts meters
  back to Default. Up to 12 colors.

**Hotkeys and sounds**

* **When a hotkey is pressed**: what it shows. **The desktop's popup**,
  the small one your volume keys show, over everything, even a full-screen
  game (KDE Plasma has one; elsewhere Weir shows a notification instead),
  **A notification**, which goes away by itself and does not stay in your
  list of notifications, or **Nothing**.
* **Hotkeys' sounds**:
  * **Sounds play on**: the device hotkeys' sounds play on.
    **Automatic** is the device of your first bus, usually your
    headphones; pick another, such as speakers, if you like. If the one you
    pick is unplugged, sounds play on the first bus's device until it is
    back.
  * **Sound volume**, with **Test** to hear a click.
* **Your sounds**: the sounds you added, to **Play** or **Remove…** (it
  says which hotkeys play one first), and **Add a sound…**.

Audio, solo, hotkeys, startup and the tray icon are kept by the Weir
service, so they apply however Weir starts, including at login. The rest
belongs to the window.

## New versions

The first time the mixer window opens, a line under the top bar asks
whether Weir should tell you when a new version is out. **Yes, tell me**
or **No thanks**; it is never asked again, and Preferences › General
changes it later.

With it on, each time Weir starts it asks GitHub, where Weir lives, for
its newest release. That is the only time Weir goes online: GitHub sees
your computer's internet address, and nothing else is sent. When a newer
version is out, a window says so, with what is new and how to update the
way you installed Weir (Discover or `dnf` for COPR, the new `.rpm` or
`.deb` from the release page, your AUR helper, or `make install` again).
**Weir never installs anything itself.**

After installing it, choose **Restart Weir** in the tray menu, or log out
and back in. The old version keeps running until Weir starts again, and a
mixer window opened in between may not work with it.

* **Remind me later** asks again the next time Weir starts.
* **Skip this version** says nothing more about it; the next one is told
  about again. Preferences › General can undo it.
* **Never tell me again** switches checking off.

`weirctl update` says the same in a terminal, and `weirctl update --check`
asks GitHub now.

## Running Weir as an AppImage

The file ending in `.AppImage` on the release page is Weir in one file,
for any distribution with PipeWire: nothing is installed. Take the one for
your computer (`x86_64` for most PCs, `aarch64` for 64-bit ARM ones such as
a Raspberry Pi 5, not yet tried on one), allow it to run once (in the file manager,
**Properties › Permissions › Allow executing as program**, or `chmod +x
Weir-*.AppImage` in a terminal), and open it.

* **The application menu.** Nothing is in it at first, so the first time a
  line under the top bar asks whether to add Weir. That writes a menu
  entry and Weir's icons into your home folder (`~/.local/share`).
  **Preferences › General › AppImage** adds or removes it later. On
  desktops other than KDE Plasma, hotkeys need the entry too. If an
  installed Weir is in the menu already, nothing is asked.
* **Start at login** works as in an installed Weir: Weir writes its own
  login service, `~/.config/systemd/user/weir.service`, naming the
  AppImage.
* **Moving it.** If you move or rename the AppImage, open it once from its
  new place: Weir points the menu entry and start at login there.
* **weirctl** runs as `./Weir-*.AppImage weirctl …`, or as plain `weirctl`
  once you make a link to the AppImage. Preferences › General › AppImage
  shows the command to copy. Make the link again if you move the AppImage.
* **Updating.** Download the new AppImage and choose **Quit Weir** in the
  tray menu. Put the new file where you keep the old one, allow it to run,
  open it, and then delete the old one: Weir points its menu entry and
  start at login at the new file. (While Weir runs, a file manager cannot
  replace its AppImage; it says the file is in use.) An AppImage manager
  such as Gear Lever or AppImageUpdate can update it for you instead; then
  choose **Restart Weir** in the tray menu.
* **What it needs:** PipeWire 0.3.77 or newer with WirePlumber, and a
  system from 2024 or newer, such as Ubuntu 24.04, Fedora 40, Debian 13 or
  Linux Mint 22. It needs FUSE to open, which desktops have.
* **With an installed Weir too,** both share your settings, and only one
  service runs at a time: a window opened from either one shows the
  service already running. Quit Weir from the tray before switching.
  Start at login starts the copy it was last turned on in; if that was
  the AppImage and you delete it, the installed Weir takes over again
  the next time it starts.

## Weir in the background

Weir is two parts: the **service**, which does the mixing and owns the
virtual devices, and the **window**, which shows it. Closing the window
leaves the service running, so applications keep their devices and the
sound keeps flowing. Opening the window again picks up where it was.

**The tray icon** is the service's. Clicking it shows the mixer, opening it
if needed. Its menu has **Show the mixer**, **Start recording** (once
something is ticked to record) or, while recording, how long it has been
and **Stop recording**, **Open the recorder**, **When Weir starts**,
**Restart Weir** and **Quit Weir**. **Restart Weir** brings the mixer back
if it was open, and otherwise does as **When Weir starts** says. While
recording, the icon has a red dot. GNOME shows tray icons only with the **AppIndicator and
KStatusNotifierItem Support** extension, which Ubuntu has already; on
other GNOME systems, install it from your software center or
extensions.gnome.org.

**Starting at login.** Tick **Start Weir when I log in** in Preferences › General.
From your next login, the service starts on its own, so its devices are
there before any application looks for them. Together with **Tray only,
no window** just below it, Weir is ready at login without a window in the
way. The box is grayed out when Weir runs without its service installed,
such as straight from a build folder.

The same from a terminal is `systemctl --user enable weir`, and
`systemctl --user disable weir` to stop. The box shows the change from the
next time Weir starts.

## Mouse and keyboard

| Where | Do | And |
|---|---|---|
| Fader | drag | moves it; with Shift held, finely |
| | scroll | 1 dB steps |
| | double-click | back to 0 dB |
| Pan | drag / double-click | moves it / centers it |
| Application volume | drag, scroll, double-click | as a fader |
| Level under a fader | drag or click and type | sets the fader exactly |
| Routing button | click | send or stop sending |
| | right-click | the level in that mix, or a hotkey |
| Fader, M, S, mono | right-click | add a hotkey, or change one already on it |
| NS, Gate, EQ | click / right-click | switch / open the settings window |
| CLIP | click / right-click | clear it / how it clears, or switch it off |
| LIM | click / right-click | the limiter's settings / quick menu |
| Ceiling triangle | drag, scroll, double-click | ceiling; 0.5 dB steps; back to -1 dB |
| | right-click | the limiter's quick menu |
| Caption at the top | drag | move the strip or bus |
| Name | click | rename |
| Equalizer handle | drag | frequency and gain |
| | scroll | wider or narrower |
| | double-click | flatten the band |
| | right-click | its type, switch off, remove |
| Equalizer curve | double-click | add a band |
| Selected band | Delete | remove it |
| Signal chain step | click | go to its settings |
| Setup in the Setups menu | click / rest on it | load it alone / pick a scene to load with it |
| Anywhere | Ctrl+Z | undo |
| | Ctrl+Shift+Z or Ctrl+Y | redo |

## Where Weir keeps things

Your settings, which are kept when Weir is uninstalled:

| Where | What |
|---|---|
| `~/.config/weir/config.toml` | Your strips, buses, devices and levels, the app rules, and the preferences the service keeps. Saved as you go. |
| `~/.config/weir/scenes/` | Your scenes, one file each. |
| `~/.config/weir/setups/` | Your setups, one file each. |
| `~/.config/weir/eq-presets.toml` | Your equalizer presets. |
| `~/.config/weir/meter-colors.json` | Your meter colors. Which ones the window uses is in `gui.toml`. |
| `~/.config/weir/hotkeys.json` | Your hotkeys. |
| `~/.config/weir/sounds/` | Sounds you added for hotkeys, one file each, named after the sound. |
| `~/.config/weir/seen-apps.json` | The applications heard playing in the last 90 days, for the App rules window. |
| `~/.config/weir/gui.toml` | The window's own preferences, and the names of your devices, for showing them while they are unplugged. |
| `~/.config/weir/backups/` | Copies of `config.toml` from the last ten times Weir started with a changed one. To go back to one, quit Weir and copy it over `config.toml`. Also, in `import-` folders, copies of what each import replaced, and in `setups-before-scenes`, your setups as they were before Weir 1.2.0. |
| `~/.local/state/weir/daemon.log` | What the service said, when the window started it. |
| `~/.local/state/weir/crash.log` | Every crash report in full, newest last; past 2 MB it keeps its newer half. `crash-pending.json` beside it holds the reports the crash window has not shown yet. |

Recordings go to `Weir recordings` in your Music folder, or the folder
picked in the [recorder](#recording).

To start over completely, quit Weir and delete `~/.config/weir`.

## When something is wrong

**Reporting a problem.** Open **About** from the **…** menu. Under
**Something not working?** are the details a bug report needs: Weir's
version and how it was installed, the system, PipeWire's version, the
engine, the devices in use and the latest problems Weir noticed. Read them
over (your home folder's name shows as `~`) and change anything you like.
**Copy details for a bug report** copies them; **Report a problem…** opens
GitHub's page for a new issue in your browser with them filled in, for you
to say what went wrong. Nothing is sent until you send it there, and you
need a GitHub account. Without the window, `weirctl report` prints the same.

**When Weir crashes.** A crash is a bug in Weir, and Weir keeps a report of
it. When part of Weir stops while the rest runs on, the crash window opens
at once; when the window itself closed, or the whole service stopped, it
opens the next time Weir starts. If the service started the window, it
also shows a notification saying the window closed. The crash window
says what went wrong and where in Weir's code, with the last lines of
Weir's log and the few settings that most often matter:

* **Hide personal details** (ticked) shows your home folder as `~`, and
  hides your user name, the names of your files and folders, and web
  addresses past their site. What it hid is listed under it.
* **Report on GitHub** opens a new crash report on GitHub with the report
  filled in, for you to say what you were doing. Nothing is sent until
  you press Create there, and you need a GitHub account. A report too long
  for a link is copied instead, for you to paste.
* **Copy report** copies it, to send any other way.
* **Open the crash log** opens `~/.local/state/weir/crash.log`, which
  keeps every report in full, with nothing hidden, on this computer.
* **Restart Weir**, when part of it stopped, starts it again: the safest
  way to get everything working again. When the part that mixes the sound
  stopped, Weir stays silent until it restarts.
* **Restart in safe mode**, when part of the service stopped, starts it
  again in [safe mode](#safe-mode).

If Weir crashed soon after starting, it starts in safe mode the next time,
and the crash window says so.

A request from `weirctl` or a plugin that runs into a bug is answered with
an error saying so, and Weir carries on. The same bug happening again in
one run is reported once.

**The window says Weir's service stopped.** It shows what the service said
about why, with **Copy the message** for a bug report and **Try again**.
Everything it printed is in `~/.local/state/weir/daemon.log`. To watch it
start step by step, quit Weir and run `weir-daemon` in a terminal; press
Ctrl+C to stop it. If you enabled the service, its messages are in
`journalctl --user -u weir -n 50`.

**The top bar says "waiting for PipeWire to come back".** PipeWire, the
system's sound service, stopped or restarted: an update, a crash, or
`systemctl --user restart pipewire`. Weir's devices go with it. Weir
connects again by itself as soon as PipeWire is back, and sets your mix
up again as it was. Other programs lose their sound too, with or without
Weir: many play again once their sound starts afresh (the next song, or
pause and play), and some, such as Discord, only find their devices again
after you restart them. Their rules put them back on their strips. A
recording keeps going, without the time PipeWire was away.

**An application plays somewhere else.** PipeWire's session manager puts
new applications on the system's default output, except one moved
somewhere before: it remembers where each application was last moved, in
Weir or in the desktop's sound settings, and puts it there again. Move it
with the **Apps** menu, give it a rule, or choose **Play where everything
else plays** in its menu to send it back to the default output for good.
To send every application without a rule to one strip, make that strip
the default output (see [Getting sound into Weir](#getting-sound-into-weir)).

**An application is quiet.** Check its own volume slider under its strip,
and whether the strip shows a yellow **System** pill: the system's volume
control may have Weir's device turned down. Double-click the pill to put
it back to 100%.

**Noise suppression does nothing.** It only works at 48 kHz. The settings
window says when PipeWire runs at another rate; hold it at 48 kHz under
**Audio** in Preferences.

**Crackles or dropouts.** The buffer size may be too small for how busy the
computer is. Choose a larger one under **Audio** in Preferences, or let
PipeWire decide.

**You hear yourself.** Mic is probably sent to your headset bus: switch
off its `A1` routing button.

**Others do not hear you.** Check they use **Stream Mic (Weir)** as their
microphone, that Mic is sent to `B1`, and that neither is muted. The meters
on the Mic strip and the Stream Mic bus show where the sound stops.

**A strip shows a yellow EXT !, or is silent with external effects on.**
Nothing plays into its "from effects" device. Check that the effects
program is running, and that it records from "to effects" and plays into
"from effects". With **Silence** chosen for while nothing is
connected, the strip stays silent until it does.

**Known limitations.**

* Pan is a balance control: it turns the other side down rather than
  moving the sound across.
* A settings window remembers its size but not where it was on screen.
* Renaming a virtual strip, or changing its layout, recreates its device.
  Applications playing into it are put back, after a short gap. The same
  goes for the devices of external effects, and the programs connected to
  them.

## Safe mode

Weir runs on many different computers, and a bug may show only with one
setup: a device with an unusual channel layout, say, or a desktop font. In
safe mode, Weir starts with the parts most likely to be to blame held
back, so that it works, and you can bring them back one at a time to find
the one that makes it crash.

**When it starts.** By itself, when Weir's window or service crashed in
its first 30 seconds, or while in safe mode, the time before. Or when you
ask: **Restart in safe mode** in the tray menu, in the window's **…** menu,
or in the crash window; `weir --safe` from a terminal; or `weirctl restart
--safe`. Each crash leads to safe mode once: the start after that is a
normal one again.

**What it holds back**, each on its own:

* the window's look (it is dark, in Weir's own font and colors);
* meter scales, the numbers above meters, and meter colors;
* the lists under strips and buses (application volumes, and the strips
  each bus hears);
* each strip and each bus: the window shows a slim card with its name
  instead. After the service crashed, they are not set up either, so they
  make no sound; after only the window crashed, they play on;
* hotkeys, your own hotkey sounds, external effects, the recorder, app
  rules, and the check for a new version.

**Bringing things back.** A bar under the top bar says that Weir is in
safe mode and why. **What's held back…** opens the Safe mode window, which
lists everything with a **Bring back** button for each; a strip's or bus's
card has one too. Bring things back one at a time, and use Weir a little
after each. If it crashes again, the crash report says what came back
last, and safe mode then keeps that one back and says so, with **Bring
back all but** it in the bar. **Bring back all** brings everything back;
**Leave safe mode** does that and ends safe mode. The next time Weir
starts, it starts normally.

**Nothing is lost.** What safe mode holds back stays saved as it was, and
comes back as it was. Changes you make in safe mode are saved as usual,
held-back things included: a setting changed in Preferences while safe
mode holds it back shows once it comes back.

If you found what makes Weir crash, please report it from the crash
window: it is a bug, and the report says where.
