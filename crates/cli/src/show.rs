//! What `weirctl` prints for people. (With `--json` it prints the daemon's
//! answers as they are instead.)

use weir_protocol::*;

/// Engine status and a one-line summary.
pub fn status(st: &FullState) {
    let e = &st.engine;
    println!(
        "engine: {} | {} Hz / {} frames | {} strips, {} buses, {} devices, {} apps{}",
        e.state,
        e.sample_rate,
        e.quantum,
        st.mixer.strips.len(),
        st.mixer.buses.len(),
        st.devices.len(),
        st.apps.len(),
        e.error
            .as_ref()
            .map(|x| format!(" | error: {x}"))
            .unwrap_or_default()
    );
}

/// The effects a strip has switched on, for the state table.
pub fn strip_fx(s: &Strip) -> String {
    let limiter = format!("lim {:+.0}", s.limiter.ceiling_db);
    let fx: Vec<&str> = [
        (s.denoise.enabled, "ns"),
        (s.gate.enabled, "gate"),
        (s.eq.enabled, "eq"),
        (s.compressor.enabled, "comp"),
        (s.limiter.enabled, limiter.as_str()),
        (s.ducking.enabled, "duck"),
        (s.insert.enabled, "ext"),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect();
    if fx.is_empty() {
        "-".into()
    } else {
        fx.join(",")
    }
}

/// The effects a bus has switched on, for the state table.
fn bus_fx(b: &Bus) -> String {
    let mut fx = Vec::new();
    if b.eq.enabled {
        fx.push("eq".to_string());
    }
    if b.limiter.enabled {
        fx.push(format!("lim {:+.0}", b.limiter.ceiling_db));
    }
    if b.delay_ms > 0.0 {
        fx.push(format!("dly {:.0}ms", b.delay_ms));
    }
    if b.insert.enabled {
        fx.push("ext".to_string());
    }
    if fx.is_empty() {
        "-".into()
    } else {
        fx.join(",")
    }
}

/// A downmix in a few words, for what `bus` and `state` print.
pub fn downmix_summary(d: &Downmix) -> String {
    let mut parts = vec![d.method.label().to_lowercase()];
    if !d.method.is_part() {
        parts.push(format!("center {}", mix_level_label(d.center_db)));
        if d.method == DownmixMethod::Standard {
            parts.push(format!(
                "surrounds {}",
                mix_level_label(d.surround_db).to_lowercase()
            ));
        }
        if d.lfe {
            parts.push("subwoofer kept".into());
        }
    }
    parts.join(", ")
}

/// Where a strip's or bus's external effects sit and whether they are
/// connected, for what `strip`, `bus` and `state` print.
fn external_effects(insert: &Insert, target: StripOrBus, st: &FullState) -> String {
    let connected = st.inserts.iter().any(|i| i.target == target && i.connected);
    let status = match (connected, insert.fallback) {
        (true, _) => "connected",
        (false, InsertFallback::PassThrough) => "not connected, so passing the sound through",
        (false, InsertFallback::Silence) => "not connected, so silent",
    };
    format!("{}, {status}", insert.position.label().to_lowercase())
}

/// The devices a strip's or bus's external effects use, named `name`.
fn external_effects_devices(name: &str) -> String {
    let (to, from) = Insert::device_names(name);
    format!("out through '{to}', back through '{from}'")
}

/// A bus name with the strip's send level after it, when it is not 0 dB.
fn with_send(name: String, db: f32) -> String {
    if db.abs() < 0.05 {
        name
    } else {
        format!("{name} ({db:+.1} dB)")
    }
}

/// The buses `s` plays in, with their send levels.
pub fn routes(s: &Strip, mixer: &MixerState) -> Vec<String> {
    s.routes
        .iter()
        .map(|b| {
            let name = mixer
                .bus(*b)
                .map_or_else(|| b.to_string(), |b| b.name.clone());
            with_send(name, s.send_db(*b))
        })
        .collect()
}

/// Every strip and bus, as tables.
pub fn state(st: &FullState) {
    let e = &st.engine;
    println!(
        "Engine: {}{}{}",
        e.state,
        if e.sample_rate > 0 {
            format!(", {} Hz / {} frames", e.sample_rate, e.quantum)
        } else {
            String::new()
        },
        e.error
            .as_ref()
            .map(|x| format!(" ({x})"))
            .unwrap_or_default()
    );
    let mark = |on: bool, text: &str| if on { text } else { "." }.to_string();
    let kind = |k: &dyn std::fmt::Debug| format!("{k:?}").to_lowercase();
    let device = |d: &Option<String>| d.clone().unwrap_or_else(|| "-".into());

    println!("\nSTRIPS");
    let mut t = Table::new(
        &[
            "ID", "Name", "Kind", "Layout", "Gain", "M", "S", "Pan", "Effects", "Routes", "Device",
        ],
        &[0, 4, 7],
    );
    for s in &st.mixer.strips {
        t.row(vec![
            s.id.to_string(),
            s.name.clone(),
            kind(&s.kind),
            s.layout.label(),
            format!("{:+.1} dB", s.gain_db),
            mark(s.mute, "M"),
            mark(s.solo, "S"),
            format!("{:.2}", s.pan),
            strip_fx(s),
            routes(s, &st.mixer).join(", "),
            device(&s.device),
        ]);
    }
    t.print();

    println!("\nBUSES");
    let mut t = Table::new(
        &[
            "ID", "Name", "Kind", "Layout", "Gain", "M", "Mono", "Effects", "Device",
        ],
        &[0, 4],
    );
    for b in &st.mixer.buses {
        t.row(vec![
            b.id.to_string(),
            b.name.clone(),
            kind(&b.kind),
            b.layout.label(),
            format!("{:+.1} dB", b.gain_db),
            mark(b.mute, "M"),
            mark(b.mono, "mono"),
            bus_fx(b),
            device(&b.device),
        ]);
    }
    t.print();
    for b in st.mixer.buses.iter().filter(|b| !b.downmix.is_default()) {
        println!("  {} downmix: {}", b.name, downmix_summary(&b.downmix));
    }
    let strips = st
        .mixer
        .strips
        .iter()
        .filter(|s| s.insert.enabled)
        .map(|s| {
            let at = external_effects(&s.insert, StripOrBus::Strip(s.id), st);
            format!("  {}: {at}", s.name)
        });
    let buses = st.mixer.buses.iter().filter(|b| b.insert.enabled).map(|b| {
        let at = external_effects(&b.insert, StripOrBus::Bus(b.id), st);
        format!("  {}: {at}", b.name)
    });
    let lines: Vec<String> = strips.chain(buses).collect();
    if !lines.is_empty() {
        println!("\nEXTERNAL EFFECTS\n{}", lines.join("\n"));
    }
    println!();
    defaults(st);
    system_volumes(st);
}

/// The system's default output and microphone, by strip, bus or device.
pub fn defaults(st: &FullState) {
    let named = |d: &Option<DefaultDevice>| match d {
        None => "nothing yet".to_string(),
        Some(d) => {
            if let Some(s) = d.strip.and_then(|id| st.mixer.strip(id)) {
                format!("the strip '{}'", s.name)
            } else if let Some(b) = d.bus.and_then(|id| st.mixer.bus(id)) {
                format!("the bus '{}'", b.name)
            } else {
                let description = st
                    .devices
                    .iter()
                    .find(|x| x.name == d.device)
                    .map_or(d.device.as_str(), |x| x.description.as_str());
                format!("'{description}', past Weir")
            }
        }
    };
    println!(
        "Applications without a rule play into {}.",
        named(&st.system_defaults.output)
    );
    println!(
        "Applications listen to {}.",
        named(&st.system_defaults.input)
    );
}

/// The system's own volume on our devices, which Weir sets only when
/// asked, when it is turning any of them down.
fn system_volumes(st: &FullState) {
    let describe = |v: &SystemVolume| {
        if v.mute {
            "muted".to_string()
        } else {
            format!("at {:.0}% ({:.1} dB)", v.percent(), v.volume_db)
        }
    };
    let sv = &st.system_volumes;
    let strips = sv.strips.iter().filter_map(|(id, v)| {
        let s = st.mixer.strip(*id)?;
        v.is_reducing()
            .then(|| format!("{} {}", s.name, describe(v)))
    });
    let buses = sv.buses.iter().filter_map(|(id, v)| {
        let b = st.mixer.bus(*id)?;
        v.is_reducing()
            .then(|| format!("{} {}", b.name, describe(v)))
    });
    let notes: Vec<String> = strips.chain(buses).collect();
    if !notes.is_empty() {
        println!();
        println!(
            "The system's volume control has turned these devices down: {}",
            notes.join(", ")
        );
    }
}

/// A strip after a change, with a line for each effect that is on.
pub fn strip(s: &Strip, st: &FullState) {
    println!(
        "strip {} '{}': {:+.1} dB{}{} pan {:.2}, effects: {}",
        s.id,
        s.name,
        s.gain_db,
        if s.mute { " MUTE" } else { "" },
        if s.solo { " SOLO" } else { "" },
        s.pan,
        strip_fx(s)
    );
    if s.gate.enabled {
        let g = &s.gate;
        println!(
            "  gate: opens above {:.0} dB, closes to {:.0} dB; attack {} ms, hold {} ms, release {} ms",
            g.threshold_db, g.range_db, g.attack_ms, g.hold_ms, g.release_ms
        );
    }
    if s.compressor.enabled {
        let c = &s.compressor;
        println!(
            "  compressor: {}:1 above {:.0} dB, attack {} ms, release {} ms, lift {:+.1} dB{}",
            c.ratio,
            c.threshold_db,
            c.attack_ms,
            c.release_ms,
            c.makeup(),
            if c.auto_makeup { " (auto)" } else { "" }
        );
    }
    if s.limiter.enabled {
        println!("  {}", limiter_line(&s.limiter));
    }
    if s.ducking.enabled {
        let d = &s.ducking;
        let names = |ids: Vec<String>| {
            if ids.is_empty() {
                "nothing".to_string()
            } else {
                ids.join(", ")
            }
        };
        let m = &st.mixer;
        let when = names(
            d.triggers
                .iter()
                .map(|t| m.strip(*t).map_or(t.to_string(), |s| s.name.clone()))
                .collect(),
        );
        let mixes = if d.buses.is_empty() {
            "every mix".to_string()
        } else {
            names(
                d.buses
                    .iter()
                    .map(|b| m.bus(*b).map_or(b.to_string(), |b| b.name.clone()))
                    .collect(),
            )
        };
        println!(
            "  ducking: down {:.0} dB in {mixes} while {when} is heard (above {:.0} dB)",
            d.amount_db, d.threshold_db
        );
    }
    if s.upmix != Upmix::Off || s.subwoofer {
        println!(
            "  upmix: {}{}",
            s.upmix.label().to_lowercase(),
            if s.subwoofer {
                ", bass on the subwoofer"
            } else {
                ""
            }
        );
    }
    if s.insert.enabled {
        let at = external_effects(&s.insert, StripOrBus::Strip(s.id), st);
        println!("  external effects: {at}");
        println!("    {}", external_effects_devices(&s.name));
    }
    if let Some(line) = clip_light_line(&s.clip_light) {
        println!("  {line}");
    }
    if s.denoise.enabled {
        println!(
            "  noise suppression: {:.0}%, {}",
            s.denoise.amount * 100.0,
            s.denoise.suppressor.label()
        );
        let v = &s.denoise.voice_gate;
        if v.enabled && s.denoise.suppressor.hears_voices() {
            println!(
                "  voice gate: opens at {:.0}% sure of a voice, closes to {:.0} dB; attack {} ms, hold {} ms, release {} ms",
                v.threshold * 100.0,
                v.range_db,
                v.attack_ms,
                v.hold_ms,
                v.release_ms
            );
        } else if v.enabled {
            println!(
                "  voice gate: on, but {} can't tell a voice from noise, so it stays open",
                s.denoise.suppressor.label()
            );
        }
        if st.engine.sample_rate != 0 && st.engine.sample_rate != Denoise::SAMPLE_RATE {
            println!(
                "  note: noise suppression only works at 48000 Hz; the engine runs at {} Hz",
                st.engine.sample_rate
            );
        }
    }
}

/// A bus after a change.
pub fn bus(b: &Bus, st: &FullState) {
    println!(
        "bus {} '{}': {:+.1} dB{}{}{}",
        b.id,
        b.name,
        b.gain_db,
        if b.mute { " MUTE" } else { "" },
        if b.mono { " MONO" } else { "" },
        if b.eq.enabled { " EQ" } else { "" },
    );
    if b.limiter.enabled {
        println!("  {}", limiter_line(&b.limiter));
    }
    if b.delay_ms > 0.0 {
        println!("  delay {:.1} ms", b.delay_ms);
    }
    if !b.downmix.is_default() {
        println!("  downmix: {}", downmix_summary(&b.downmix));
    }
    if b.insert.enabled {
        let at = external_effects(&b.insert, StripOrBus::Bus(b.id), st);
        println!("  external effects: {at}");
        println!("    {}", external_effects_devices(&b.name));
    }
    if let Some(line) = clip_light_line(&b.clip_light) {
        println!("  {line}");
    }
}

/// A CLIP light that does not stay lit until clicked, as most do.
fn clip_light_line(l: &ClipLight) -> Option<String> {
    match (l.enabled, l.clears_after()) {
        (false, _) => Some("CLIP light: off".into()),
        (true, Some(s)) => Some(format!(
            "CLIP light: goes out {s} s after the last time over 0 dB"
        )),
        (true, None) => None,
    }
}

/// A limiter that is on, for what `strip` and `bus` print.
fn limiter_line(l: &Limiter) -> String {
    format!(
        "limiter: never over {:+.1} dB, back up in {:.0} ms",
        l.ceiling_db, l.release_ms
    )
}

/// The devices hardware strips and buses can use.
pub fn devices(devices: &[DeviceInfo]) {
    let mut t = Table::new(&["Kind", "Name (use this)", "Channels", "Description"], &[]);
    for d in devices {
        let channels: Vec<&str> = d.channels.iter().map(|p| p.as_str()).collect();
        t.row(vec![
            format!("{:?}", d.kind).to_lowercase(),
            d.name.clone(),
            channels.join(" "),
            d.description.clone(),
        ]);
    }
    t.print();
}

/// Where hotkeys' sounds play, in words.
fn sounds_where(settings: &Settings, st: &FullState) -> String {
    let named = |name: &str| {
        st.devices
            .iter()
            .find(|d| d.name == name)
            .map_or(name.to_string(), |d| d.description.clone())
    };
    let now = sounds_device(settings.sounds_device.as_deref(), &st.mixer, &st.devices);
    match (&settings.sounds_device, now) {
        (Some(chosen), Some(now)) if *chosen == now => named(&now),
        (Some(chosen), Some(now)) => {
            format!("{} ({} is not plugged in)", named(&now), named(chosen))
        }
        (None, Some(now)) => format!("{}, the first bus's device", named(&now)),
        (_, None) => "nothing: no bus has a device plugged in".into(),
    }
}

/// The sounds hotkeys can play, and where they play.
pub fn sounds(st: &FullState) {
    let mut t = Table::new(&["Sound", "Length", "From"], &[1]);
    for s in &st.hotkeys.sounds {
        t.row(vec![
            s.name.clone(),
            s.length(),
            if s.builtin { "Weir" } else { "you" }.into(),
        ]);
    }
    t.print();
    println!(
        "They play on {}, at {:+.1} dB.",
        sounds_where(&st.settings, st),
        st.settings.sounds_volume_db
    );
}

/// The applications playing sound.
pub fn apps(apps: &[AppStream], mixer: &MixerState) {
    if apps.is_empty() {
        println!("(no application is playing sound)");
        return;
    }
    let mut t = Table::new(
        &["ID", "Application", "Strip", "Volume", "Plays to"],
        &[0, 3],
    );
    for a in apps {
        let volume = match (a.volume_db, a.mute) {
            (_, true) => "muted".to_string(),
            (Some(db), false) => format!("{db:+.1} dB"),
            (None, false) => "-".to_string(),
        };
        t.row(vec![
            a.id.to_string(),
            a.name.clone(),
            a.strip
                .and_then(|id| mixer.strip(id))
                .map_or("-".into(), |s| s.name.clone()),
            volume,
            match (&a.target, &a.media_name) {
                (Some(t), Some(m)) => format!("{t} [{m}]"),
                (Some(t), None) => t.clone(),
                (None, _) => "(nowhere)".into(),
            },
        ]);
    }
    t.print();
}

/// The application rules, marking the ones whose application is playing.
pub fn rules(st: &FullState) {
    if st.app_rules.is_empty() {
        println!("(no rules)");
    }
    for r in &st.app_rules {
        let to = match &r.strip {
            None => "leave alone".to_string(),
            Some(name) => match st.mixer.find_strip(name) {
                Some(s) => s.name.clone(),
                None => format!("{name} (not in this setup)"),
            },
        };
        let playing = if st.apps.iter().any(|a| r.matches(a)) {
            "  (playing)"
        } else {
            ""
        };
        println!("{:<24} -> {to}{playing}", r.app);
    }
}

/// The applications heard lately, newest first, with when, where they
/// last played, and whether they have a rule.
pub fn seen_apps(st: &FullState) {
    if st.seen_apps.is_empty() {
        println!("(no application heard lately)");
        return;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let mut t = Table::new(&["Application", "Program", "Heard", "Last in", "Rule"], &[]);
    for s in &st.seen_apps {
        let playing = st.apps.iter().any(|a| a.name.eq_ignore_ascii_case(&s.name));
        let rule = st
            .app_rules
            .iter()
            .find(|r| r.matches_app(&s.name, s.binary.as_deref()));
        t.row(vec![
            s.name.clone(),
            s.binary.clone().unwrap_or_else(|| "-".into()),
            if playing {
                "playing now".into()
            } else {
                heard_ago(now, s.last_seen_ms)
            },
            s.strip.clone().unwrap_or_else(|| "-".into()),
            match rule {
                Some(r) => r.strip.clone().unwrap_or_else(|| "leave alone".into()),
                None => "-".into(),
            },
        ]);
    }
    t.print();
}

/// The daemon's settings, in words.
pub fn settings(settings: &Settings, st: &FullState) {
    let held = |v: Option<u32>, unit: &str| {
        v.map_or("PipeWire decides".to_string(), |v| {
            format!("held at {v} {unit}")
        })
    };
    let solo = match settings.solo {
        SoloMode::Exclusive => "silences the other strips in every mix".to_string(),
        SoloMode::Cue(b) => format!(
            "cue on {}",
            st.mixer.bus(b).map_or(b.to_string(), |x| x.name.clone())
        ),
    };
    let tray = if settings.tray {
        settings.tray_icon.label().to_lowercase()
    } else {
        "off".into()
    };
    println!("sample rate:  {}", held(settings.sample_rate, "Hz"));
    println!("buffer size:  {}", held(settings.quantum, "frames"));
    println!("solo:         {solo}");
    println!("meter rate:   {} per second", settings.meter_rate_hz);
    println!("startup:      {}", settings.startup.label().to_lowercase());
    let login = match settings.start_at_login {
        Some(true) => "yes",
        Some(false) => "no",
        None => "not available (Weir's service is not installed)",
    };
    println!("at login:     {login}");
    println!("tray icon:    {tray}");
    let popup = match settings.hotkey_popup {
        HotkeyPopup::Popup => "the desktop's popup",
        HotkeyPopup::Notification => "a notification",
        HotkeyPopup::Nothing => "nothing",
    };
    println!("hotkeys show: {popup}");
    println!(
        "sounds:       {:+.1} dB on {}",
        settings.sounds_volume_db,
        sounds_where(settings, st)
    );
    let updates = match (settings.update_check, &settings.skipped_version) {
        (Some(true), Some(v)) => format!("checked at start, {v} skipped"),
        (Some(true), None) => "checked at start".into(),
        (Some(false), _) => "not checked".into(),
        (None, _) => "not checked (not asked yet)".into(),
    };
    println!("updates:      {updates}");
    println!(
        "running at:   {} Hz, {} frames",
        st.engine.sample_rate, st.engine.quantum
    );
}

/// Whether a newer Weir is out, and how to get it.
pub fn update(u: &UpdateStatus, settings: &Settings) {
    let checks = match settings.update_check {
        Some(true) => "on: Weir asks GitHub each time it starts",
        Some(false) => "off",
        None => "off (not asked yet)",
    };
    println!("this Weir:    {}", env!("CARGO_PKG_VERSION"));
    println!("checks:       {checks}");
    if u.checking {
        println!("checking now…");
    }
    match u.checked_at_ms {
        Some(at) => println!("last checked: {}", utc_time(at)),
        None => println!("last checked: not since Weir started"),
    }
    if let Some(e) = &u.error {
        println!("problem:      {e}");
    }
    let Some(latest) = &u.latest else {
        return;
    };
    let skipped = settings.skipped_version.as_deref() == Some(latest.version.as_str());
    let state = match (u.newer, skipped) {
        (true, true) => "newer, but you chose to skip it",
        (true, false) => "newer",
        (false, _) => "you have it",
    };
    println!("newest:       {} ({state})", latest.version);
    println!("              {}", latest.url);
    if u.newer {
        println!("to update:    {}", u.how_to_update);
        if !latest.notes.trim().is_empty() {
            println!();
            for line in latest.notes.trim().lines() {
                println!("  {line}");
            }
        }
    }
}

/// The ways of coloring meters, one per line: each band's color and
/// where the next begins.
pub fn meter_colors(list: &[MeterColors]) {
    for c in list {
        let mut bands = String::new();
        for (k, color) in c.colors.iter().enumerate() {
            bands.push_str(color);
            if let Some(line) = c.breaks_db.get(k) {
                bands.push_str(&format!(" |{line:+} dB| "));
            }
        }
        let whose = if c.builtin { "  (Weir's own)" } else { "" };
        println!("{:<20} {bands}{whose}", c.name);
    }
}

/// What can be undone and redone, the next undo marked.
pub fn history(h: &HistoryInfo) {
    if h.undo.is_empty() && h.redo.is_empty() {
        println!("(nothing to undo or redo)");
    }
    for e in h.redo.iter().rev() {
        println!("  redo  {}", e.label);
    }
    for (k, e) in h.undo.iter().enumerate() {
        println!("{} undo  {}", if k == 0 { ">" } else { " " }, e.label);
    }
}

/// An equalizer's bands, one per line.
pub fn bands(bands: &[EqBand]) {
    if bands.is_empty() {
        println!("  (no bands)");
    }
    for (i, b) in bands.iter().enumerate() {
        let gain = if b.kind.uses_gain() {
            format!("{:+5.1} dB", b.gain_db)
        } else {
            "        ".into()
        };
        println!(
            "  {:>2}. {:<11} {:>7.0} Hz  {}  Q {:<5.2}{}",
            i + 1,
            b.kind.label(),
            b.freq_hz,
            gain,
            b.q,
            if b.enabled { "" } else { "  (off)" }
        );
    }
}

/// The equalizer presets, noting which are the user's own.
pub fn eq_presets(presets: &[EqPreset]) {
    for p in presets {
        println!(
            "{:<30} {} band{}{}",
            p.name,
            p.bands.len(),
            if p.bands.len() == 1 { "" } else { "s" },
            if p.builtin { "" } else { "  (yours)" }
        );
    }
}

/// One `meters` notification, on a line or a few: peaks per strip and
/// bus, and what the limiters, compressors, ducking, gates and voice gates
/// are doing.
pub fn meters(m: &Meters) {
    let fmt = |v: &[f32]| {
        v.iter()
            .map(|x| format!("{x:6.1}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let line = |label: &str, items: Vec<String>| {
        if !items.is_empty() {
            println!("{label} {}", items.join(", "));
        }
    };
    line(
        "limiters",
        m.limiters
            .iter()
            .filter(|(_, db)| **db < -0.05)
            .map(|(id, db)| format!("b{id} limiting {db:.1} dB"))
            .collect(),
    );
    line(
        "compressors",
        m.compressors
            .iter()
            .map(|(id, c)| {
                format!(
                    "s{id} in {:.0} dB, turning down {:.1} dB",
                    c.level_db, -c.reduction_db
                )
            })
            .collect(),
    );
    line(
        "ducking",
        m.ducking
            .iter()
            .filter(|(_, db)| **db < -0.05)
            .map(|(id, db)| format!("s{id} down {:.1} dB", -db))
            .collect(),
    );
    let strips: Vec<String> = m
        .strips
        .iter()
        .map(|(id, v)| format!("s{id}[{}]", fmt(v)))
        .collect();
    let buses: Vec<String> = m
        .buses
        .iter()
        .map(|(id, v)| format!("b{id}[{}]", fmt(v)))
        .collect();
    let gates: Vec<String> = m
        .gates
        .iter()
        .map(|(id, g)| {
            let state = if g.reduction_db > -0.5 {
                "open".to_string()
            } else {
                format!("turning down {:.0} dB", -g.reduction_db)
            };
            format!("s{id} in {:.0} dB, {state}", g.level_db)
        })
        .collect();
    if gates.is_empty() {
        println!("meters {} | {}", strips.join(" "), buses.join(" "));
    } else {
        println!(
            "meters {} | {} | gates {}",
            strips.join(" "),
            buses.join(" "),
            gates.join(", ")
        );
    }
    line(
        "voices",
        m.voices
            .iter()
            .map(|(id, v)| {
                let state = if v.reduction_db > -0.5 {
                    String::new()
                } else {
                    format!(", turning down {:.0} dB", -v.reduction_db)
                };
                format!("s{id} {:.0}% voice{state}", v.voice * 100.0)
            })
            .collect(),
    );
}

/// The hotkeys, what they do, and what is wrong with any of them.
pub fn hotkeys(info: &HotkeysInfo, mixer: &MixerState) {
    println!("{}", info.keys.message);
    if info.hotkeys.is_empty() && info.groups.is_empty() {
        println!("(no hotkeys)");
        return;
    }
    let table = |hotkeys: Vec<&Hotkey>| {
        let mut t = Table::new(&["ID", "Name", "Keys", "What it does"], &[0]);
        for h in hotkeys {
            // The desktop's keys when it says, since they can be changed
            // there.
            let keys = match info.keys.assigned.get(&h.id) {
                Some(given) => given
                    .iter()
                    .filter(|k| !k.is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
                None => h.keys.join(", "),
            };
            let keys = if keys.is_empty() { "-".into() } else { keys };
            let keys = if h.enabled {
                keys
            } else {
                format!("{keys} (off)")
            };
            let mut does = describe_hotkey(h, mixer);
            if let Some(sounds) = h.sounds.describe() {
                does.push_str("; ");
                does.push_str(&sounds);
            }
            t.row(vec![h.id.to_string(), h.name.clone(), keys, does]);
        }
        t
    };
    // The list in its order: hotkeys in no group in tables between the
    // groups, and each group with its own.
    let order = hotkey_order(&info.order, &info.hotkeys, &info.groups);
    let mut items = order.iter().peekable();
    while let Some(item) = items.next() {
        match *item {
            HotkeyListItem::Hotkey(id) => {
                let mut ids = vec![id];
                while let Some(&&HotkeyListItem::Hotkey(id)) = items.peek() {
                    ids.push(id);
                    items.next();
                }
                println!();
                table(
                    ids.iter()
                        .filter_map(|id| info.hotkeys.iter().find(|h| h.id == *id))
                        .collect(),
                )
                .print();
            }
            HotkeyListItem::Group(id) => {
                let Some(g) = info.groups.iter().find(|g| g.id == id) else {
                    continue;
                };
                println!();
                let state = if g.enabled { "" } else { ", switched off" };
                println!("Group '{}' (id {}{state}):", g.name, g.id);
                let members: Vec<&Hotkey> =
                    info.hotkeys.iter().filter(|h| h.group == g.id).collect();
                if members.is_empty() {
                    println!("(no hotkeys)");
                } else {
                    table(members).print();
                }
            }
        }
    }
    for p in &info.problems {
        let name = info
            .hotkeys
            .iter()
            .find(|h| h.id == p.hotkey)
            .map_or("Hotkeys", |h| h.name.as_str());
        println!("{name}: {}", p.problem);
    }
}

/// What a file to import holds, and what importing each item would meet,
/// with the options that deal with it.
pub fn import_inspection(seen: &ImportInspection) {
    let mut from = String::from("Exported");
    if !seen.weir_version.is_empty() {
        from.push_str(&format!(" by Weir {}", seen.weir_version));
    }
    if let Some(when) = &seen.exported {
        from.push_str(&format!(" on {when}"));
    }
    println!("{from}.");
    println!();
    let mut t = Table::new(&["ID", "What", "Name", "Notes"], &[]);
    for i in &seen.items {
        let mut notes = Vec::new();
        if let Some(reason) = &i.broken {
            notes.push(format!("cannot be imported: {reason}"));
        }
        for m in &i.missing {
            let (word, flag) = match m.kind {
                TargetKind::Strip => ("strip", "--map-strip"),
                TargetKind::Bus => ("bus", "--map-bus"),
            };
            notes.push(format!(
                "this mixer has no {word} '{}': {flag} \"{}=YOURS\"",
                m.name, m.name
            ));
        }
        if i.taken {
            let free = i.free_name.as_deref().unwrap_or("another name");
            notes.push(format!(
                "you have one called that (keep both as '{free}', or replace)"
            ));
        }
        for k in &i.keys_taken {
            notes.push(format!("{} is '{}''s here", k.keys, k.by));
        }
        if let Some(note) = &i.note {
            notes.push(note.clone());
        }
        t.row(vec![
            i.id.clone(),
            i.kind.word().to_string(),
            i.name.clone(),
            notes.join("; "),
        ]);
    }
    t.print();
    for p in &seen.problems {
        println!("Not read: {p}");
    }
}

/// What an import did.
pub fn import_result(r: &ImportResult, saved_look: bool) {
    if r.imported.is_empty() {
        println!("Nothing was imported.");
    } else {
        println!("Imported:");
        for i in &r.imported {
            println!("  {i}");
        }
    }
    if !r.skipped.is_empty() {
        println!("Left out:");
        for s in &r.skipped {
            println!("  {s}");
        }
    }
    for n in &r.notes {
        println!("{n}");
    }
    if saved_look {
        println!("The window look is saved for the next time the window opens.");
    }
    if let Some(dir) = &r.backup {
        println!("Copies of what was replaced are in {dir}");
    }
}

/// What safe mode holds back, how to bring each back, and what came back.
pub fn safe_mode(safe: &SafeMode) {
    if !safe.on {
        println!("Weir is not in safe mode.");
        return;
    }
    println!("{}", safe.reason());
    if safe.held.is_empty() {
        println!("Everything is back. Leave safe mode with: weirctl safe-mode leave");
    } else {
        println!();
        let mut t = Table::new(&["Held back", "Bring back with", "Meanwhile"], &[]);
        for item in &safe.held {
            t.row(vec![
                item.label(),
                safe_item_word(item),
                item.held_note(safe.audio).to_string(),
            ]);
        }
        t.print();
    }
    if !safe.brought_back.is_empty() {
        let back: Vec<String> = safe
            .brought_back
            .iter()
            .map(SafeItem::in_sentence)
            .collect();
        println!("\nBrought back, the latest last: {}.", back.join(", "));
    }
}

/// How `weirctl safe-mode bring-back` names `item`.
fn safe_item_word(item: &SafeItem) -> String {
    match item {
        SafeItem::Strip(n) => format!("--strip {}", quoted(n)),
        SafeItem::Bus(n) => format!("--bus {}", quoted(n)),
        other => serde_json::to_value(other)
            .ok()
            .and_then(|v| v.as_str().map(|s| s.replace('_', "-")))
            .unwrap_or_default(),
    }
}

/// `name` as typed in a shell: in quotes when it has a space.
fn quoted(name: &str) -> String {
    if name.contains(|c: char| c.is_whitespace() || "'\"$`\\".contains(c)) {
        format!("'{}'", name.replace('\'', "'\\''"))
    } else {
        name.to_string()
    }
}

/// Columns lined up to their widest entry, for the listings.
struct Table {
    rows: Vec<Vec<String>>,
    /// The columns aligned to the right, such as numbers.
    right: Vec<usize>,
}

impl Table {
    fn new(headers: &[&str], right: &[usize]) -> Self {
        Self {
            rows: vec![headers.iter().map(|h| h.to_string()).collect()],
            right: right.to_vec(),
        }
    }

    fn row(&mut self, cells: Vec<String>) {
        self.rows.push(cells);
    }

    /// The table as text, one line per row, with two spaces between
    /// columns and none after the last.
    fn render(&self) -> String {
        let columns = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        let widths: Vec<usize> = (0..columns)
            .map(|c| {
                self.rows
                    .iter()
                    .filter_map(|r| r.get(c))
                    .map(|cell| cell.chars().count())
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        let mut out = String::new();
        for row in &self.rows {
            let cells: Vec<String> = row
                .iter()
                .zip(&widths)
                .enumerate()
                .map(|(c, (cell, &w))| {
                    if self.right.contains(&c) {
                        format!("{cell:>w$}")
                    } else {
                        format!("{cell:<w$}")
                    }
                })
                .collect();
            out.push_str(cells.join("  ").trim_end());
            out.push('\n');
        }
        out
    }

    fn print(&self) {
        print!("{}", self.render());
    }
}

/// A strip or bus to record, in words.
fn source_words(t: &TrackSource) -> String {
    match t {
        TrackSource::Strip(n) => format!("strip {n}"),
        TrackSource::Bus(n) => format!("bus {n}"),
    }
}

/// What the recorder is doing.
pub fn recording(r: &RecordingStatus, s: &RecorderSettings) {
    if r.recording {
        let part = match r.next_part_in {
            Some(next) => format!(", part {} (the next in {})", r.part, clock(next)),
            None if r.part > 1 => format!(", part {}", r.part),
            None => String::new(),
        };
        println!("recording:  {}{part}", clock(r.seconds));
        println!("in:         {}", r.folder);
        for t in &r.tracks {
            let file = std::path::Path::new(&t.file)
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
            println!("  {:<24} {file}", source_words(&t.source));
        }
        let free = r
            .free_bytes
            .map(|f| format!(", {} free", size_words(f)))
            .unwrap_or_default();
        println!("written:    {}{free}", size_words(r.bytes));
        if r.lost_seconds > 0.0 {
            println!(
                "lost:       {:.1} s, kept as silence: the computer could not keep up",
                r.lost_seconds
            );
        }
    } else {
        println!("not recording");
        println!("records:    {}", tracks_words(&s.tracks));
        println!("into:       {}", r.folder);
        if let Some(at) = r.started_at_ms {
            println!(
                "last:       {} long, started {}, {}",
                clock(r.seconds),
                utc_time(at),
                size_words(r.bytes)
            );
        }
    }
    if !r.missing.is_empty() {
        let names: Vec<String> = r.missing.iter().map(source_words).collect();
        println!("not here:   {}", names.join(", "));
    }
    if let Some(e) = &r.error {
        println!("problem:    {e}");
    }
}

fn tracks_words(tracks: &[TrackSource]) -> String {
    if tracks.is_empty() {
        return "nothing yet: weirctl record strip NAME".into();
    }
    tracks
        .iter()
        .map(source_words)
        .collect::<Vec<_>>()
        .join(", ")
}

/// How recordings are made.
pub fn recorder(s: &RecorderSettings) {
    let folder = if s.folder.is_empty() {
        "Weir recordings in your Music folder".to_string()
    } else {
        s.folder.clone()
    };
    let layout = match s.layout {
        RecordLayout::Files => "a file per track",
        RecordLayout::Multitrack => "one .mka file holding every track",
    };
    println!("records:   {}", tracks_words(&s.tracks));
    println!("folder:    {folder}");
    println!("names:     {}", s.names);
    println!(
        "format:    {}, {}",
        s.format.label(),
        s.format.quality_label(s.quality())
    );
    println!("as:        {layout}");
    match s.split_minutes {
        0 => println!("new files: never"),
        m => println!("new files: every {m} minutes"),
    }
    if s.format == RecordFormat::Wav {
        println!("bwf:       {}", if s.bwf { "on" } else { "off" });
    }
    if s.format.max_channels() < 3 {
        println!(
            "surround:  folded into stereo{}",
            if s.fold_limiter {
                ", through a limiter"
            } else {
                ", no limiter"
            }
        );
    }
    println!("number:    {:03} next", s.next_number);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_line_up_whatever_the_width() {
        let mut t = Table::new(&["ID", "Name", "Kind"], &[0]);
        t.row(vec!["1".into(), "Mic".into(), "hardware".into()]);
        t.row(vec![
            "12".into(),
            "A very long name".into(),
            "virtual".into(),
        ]);
        assert_eq!(
            t.render(),
            "ID  Name              Kind\n 1  Mic               hardware\n12  A very long name  virtual\n"
        );
    }
}
