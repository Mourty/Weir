//! `weir-daemon`: owns the audio engine, the configuration and the control
//! socket. The window, `weirctl` and any other client talk to it over
//! JSON-RPC. Its parts are in the library beside it (`lib.rs`); this puts
//! them together and runs them.

use weir_daemon::{
    config, controller, defaults, diagnostics, display, hotkeys, logins, server, tray, updates,
};

use anyhow::{Context, Result};
use clap::Parser;
use controller::Controller;
use ksni::TrayMethods;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::signal::unix::{signal, Signal, SignalKind};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tracing::{debug, error, info, warn};
use tray::{MixerTray, TrayCommand};
use weir_engine::{Engine, EngineEvent};
use weir_protocol::{AppRule, MixerState, Notification, Startup};

#[derive(Parser, Debug)]
#[command(name = "weir-daemon", version, about = "Weir mixer daemon")]
struct Args {
    /// Configuration file (default: ~/.config/weir/config.toml).
    #[arg(long)]
    config: Option<PathBuf>,
    /// Control socket path (default: $XDG_RUNTIME_DIR/weir/control.sock).
    #[arg(long)]
    socket: Option<PathBuf>,
    /// Run without connecting to PipeWire (control API only; for development).
    #[arg(long)]
    no_engine: bool,
    /// Ignore the saved configuration and start from the built-in default.
    #[arg(long)]
    reset_config: bool,
    /// Do not show a system tray icon, whatever the configuration says.
    #[arg(long)]
    no_tray: bool,
    /// Do not open the mixer window, whatever the configuration says.
    #[arg(long)]
    no_window: bool,
    /// Start in safe mode: strips, buses and the parts of Weir most likely
    /// to make it crash held back, to bring back one at a time.
    #[arg(long)]
    safe: bool,
}

/// Why the main loop stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Exit,
    /// Restart: opening the mixer window once back (`window`), in safe
    /// mode (`safe`).
    Restart {
        window: bool,
        safe: bool,
    },
}

use weir_daemon::{crash_test, CRASH_TEST_ENV};

/// Set for the restarted service when it is to open the mixer window
/// whatever its startup setting says.
const OPEN_WINDOW_ENV: &str = "WEIR_OPEN_WINDOW";

/// Set for the restarted service when it is to start in safe mode, as
/// `--safe` does.
const SAFE_MODE_ENV: &str = "WEIR_SAFE_MODE";

/// Set on the program a restart starts. It keeps the process id, so the
/// tray's usual bus name would be the one the old icon just gave up, and
/// GNOME's tray, seeing it come back at once, lost the icon altogether.
const RESTARTED_ENV: &str = "WEIR_RESTARTED";

/// The longest the daemon may take to shut down before it is ended by force.
/// Comfortably above the sum of the limits of the individual steps.
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(5);

/// How often the configuration is saved, when something changed.
const SAVE_INTERVAL: Duration = Duration::from_millis(500);

/// How long to wait at startup for a desktop to open the window on. Started
/// at login, the daemon usually comes up a few seconds before the desktop.
const WINDOW_WAIT: Duration = Duration::from_secs(120);

#[tokio::main]
async fn main() -> Result<()> {
    weir_protocol::crash::install("service");
    init_logging();
    let args = Args::parse();
    let paths = config::Paths::resolve(args.config.clone());
    let socket_path = args
        .socket
        .clone()
        .unwrap_or_else(weir_protocol::default_socket_path);

    back_up_config(&paths);
    let loaded = load_config(&paths, args.reset_config)?;
    let first_run = loaded.first_run;
    if loaded.split_setups {
        match config::split_setups(&paths) {
            Ok(done) => done
                .iter()
                .for_each(|d| info!("configuration upgraded: {d}")),
            Err(e) => warn!("could not part the saved setups into setups and scenes: {e:#}"),
        }
    }

    let safe = safe_mode_at_start(args.safe, &loaded.mixer);
    weir_protocol::crash::note_safe_mode(&safe);

    let (ev_tx, ev_rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = if args.no_engine {
        warn!("running without the audio engine (--no-engine)");
        None
    } else {
        let first = safe
            .engine_mixer(&loaded.mixer)
            .unwrap_or_else(|| loaded.mixer.clone());
        Some(
            Engine::spawn(first, move |ev| {
                let _ = ev_tx.send(ev);
            })
            .context("starting the audio engine")?,
        )
    };

    let controller = Arc::new(Controller::new_with(
        loaded.mixer,
        engine,
        paths,
        loaded.settings,
        loaded.app_rules,
        safe,
    ));
    controller.set_self();
    diagnostics::note_for_crashes(&controller.settings());
    controller.set_recorder_settings(loaded.recorder);
    controller.restore_current(loaded.scene, loaded.setup);
    controller.restore_let_go(loaded.let_go);
    controller.apply_engine_options();
    controller.push_sounds();
    controller.refresh_start_at_login();
    if first_run {
        controller.save_if_dirty();
    }
    spawn_background_tasks(&controller, ev_rx);
    hotkeys::start(&controller);

    let listener = server::bind(&socket_path).await?;
    let serve = tokio::spawn(server::serve(listener, controller.clone()));

    let (tray_tx, tray_rx) = tokio::sync::mpsc::unbounded_channel::<TrayCommand>();
    // Lets a client ask for the window over the control socket, not just the
    // tray, so a hotkey or a stream deck can raise the mixer.
    controller.set_window_sender(tray_tx.clone());
    let mut tray = ShownTray {
        handle: None,
        tx: tray_tx.clone(),
    };
    if !args.no_tray && controller.settings().tray {
        tray.handle = start_tray(&controller, tray_tx).await;
    }

    if std::env::var_os(OPEN_WINDOW_ENV).is_some() {
        open_window_when_ready(&controller, socket_path.clone(), false);
    } else if !args.no_window {
        match controller.settings().startup {
            Startup::Window => open_window_when_ready(&controller, socket_path.clone(), false),
            Startup::Minimized => open_window_when_ready(&controller, socket_path.clone(), true),
            startup @ Startup::TrayOnly => {
                info!("starting without a window ({})", startup.label())
            }
        }
    }

    // A login after a logout the service lived through is a start too.
    {
        let controller = controller.clone();
        let socket = socket_path.clone();
        tokio::spawn(logins::watch(move |login| {
            tokio::spawn(open_window_at_login(
                controller.clone(),
                socket.clone(),
                login,
            ));
        }));
    }

    // A part that stops because of a bug says so to the window at once.
    let crashed = Arc::new(tokio::sync::Notify::new());
    let wake = crashed.clone();
    weir_protocol::crash::on_crash(move || wake.notify_one());

    if let Some(test) = crash_test() {
        crash_on_purpose(test);
    }

    let mut signals = StopSignals::new()?;
    let outcome = run(
        &controller,
        &socket_path,
        &mut signals,
        serve,
        tray_rx,
        &mut tray,
        &crashed,
    )
    .await;

    // From here on, every step has a time limit, and the watchdog covers
    // anything that still manages to hang. The session manager waits for
    // this process before it can log out or power off.
    start_shutdown_watchdog(SHUTDOWN_LIMIT);
    shut_down(&controller, tray.handle, &socket_path).await;

    // A stop that arrived while shutting down for a restart cancels the
    // restart: coming back now would only hold up whoever asked us to stop.
    if let Outcome::Restart { window, safe } = outcome {
        if signals.stop_pending().await {
            info!("asked to stop while restarting, so not restarting");
        } else {
            return restart(window, safe);
        }
    }
    info!("bye");
    Ok(())
}

/// Log to standard output, at `info` unless `RUST_LOG` says otherwise, and
/// keep the latest warnings and errors for bug reports.
fn init_logging() {
    use std::io::IsTerminal;
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        // Colors only on a terminal: in a log file or the journal the codes
        // show up as clutter.
        .with(tracing_subscriber::fmt::layer().with_ansi(std::io::stdout().is_terminal()))
        .with(diagnostics::Problems)
        .init();
}

/// Keep a copy of the configuration from before this run touches anything,
/// `--reset-config` included.
fn back_up_config(paths: &config::Paths) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    match config::backup(&paths.config_file, &paths.backups_dir, now) {
        Ok(Some(path)) => info!("backed up the configuration to {}", path.display()),
        Ok(None) => {}
        Err(e) => warn!("could not back up the configuration: {e:#}"),
    }
}

/// What the daemon starts from.
struct Loaded {
    settings: config::Settings,
    mixer: MixerState,
    app_rules: Vec<AppRule>,
    let_go: Vec<String>,
    scene: Option<String>,
    setup: Option<String>,
    recorder: weir_protocol::RecorderSettings,
    /// There was no configuration, so this is the default layout.
    first_run: bool,
    /// Saved setups hold whole mixers still; see [`config::split_setups`].
    split_setups: bool,
}

/// Read the configuration, or start from the default layout when there is
/// none or `reset` asks for it. A file that cannot be read stops the
/// daemon: carrying on would save the default over it.
fn load_config(paths: &config::Paths, reset: bool) -> Result<Loaded> {
    let file = paths.config_file.display();
    let mut loaded = match (reset, config::load(&paths.config_file)) {
        (false, Ok(Some((cfg, report)))) => {
            for step in &report.migrated {
                info!("configuration upgraded: {step}");
            }
            if let Some(v) = report.from_newer {
                warn!(
                    "{file} was written by a newer Weir (format {v}); a copy is kept next to \
                     it, because saving from this version drops what it does not understand"
                );
            }
            Loaded {
                settings: cfg.settings,
                mixer: cfg.mixer,
                app_rules: cfg.app_rules,
                let_go: cfg.let_go,
                scene: cfg.current_scene,
                setup: cfg.current_setup,
                recorder: cfg.recorder,
                first_run: false,
                split_setups: report.split_setups,
            }
        }
        (false, Ok(None)) | (true, _) => {
            info!("no configuration found, using the default layout");
            Loaded {
                settings: config::Settings::default(),
                mixer: defaults::default_mixer(),
                app_rules: Vec::new(),
                let_go: Vec::new(),
                scene: None,
                setup: None,
                recorder: Default::default(),
                first_run: true,
                split_setups: false,
            }
        }
        (false, Err(e)) => {
            error!("{e:#}");
            anyhow::bail!("could not read configuration; fix or move {file} and retry");
        }
    };
    for fix in loaded.mixer.normalize() {
        warn!("config fixed: {fix}");
    }
    info!(
        "loaded {} strips and {} buses from {file}",
        loaded.mixer.strips.len(),
        loaded.mixer.buses.len(),
    );
    Ok(loaded)
}

/// The tasks that run for as long as the daemon does: engine events into
/// the controller, the meter tick, and saving the configuration a moment
/// after it changes rather than on every fader movement.
fn spawn_background_tasks(
    controller: &Arc<Controller>,
    mut events: UnboundedReceiver<EngineEvent>,
) {
    let c = controller.clone();
    // Each of these loops carries on past a bug, which is kept as a crash
    // report: one bad event must not leave the mixer deaf to the rest.
    tokio::spawn(async move {
        while let Some(ev) = events.recv().await {
            let _doing = weir_protocol::crash::doing("the engine's news");
            let _ = weir_protocol::crash::caught(|| c.on_engine_event(ev));
        }
    });

    let c = controller.clone();
    let hz = c.settings().meter_rate_hz.clamp(1, 120);
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(1000 / hz as u64));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let _doing = weir_protocol::crash::doing("meters");
            let _ = weir_protocol::crash::caught(|| c.tick());
        }
    });

    tokio::spawn(updates::run(controller.clone()));

    let c = controller.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(SAVE_INTERVAL);
        loop {
            interval.tick().await;
            let _doing = weir_protocol::crash::doing("saving");
            let _ = weir_protocol::crash::caught(|| c.save_if_dirty());
        }
    });
}

/// Show the tray icon. Failing to is not fatal: there may be no session bus,
/// or no desktop at all when running headless.
///
/// A missing tray is not a failure, only a wait. Started at login, the
/// daemon often comes up before the desktop's panel, and without
/// `assume_sni_available` ksni gives up on the icon for good the moment it
/// finds no tray. With it, the icon appears once the panel does.
async fn start_tray(
    controller: &Controller,
    tx: UnboundedSender<TrayCommand>,
) -> Option<ksni::Handle<MixerTray>> {
    let settings = controller.settings();
    let mut tray = MixerTray::new(tx, settings.startup, settings.tray_icon);
    let mixer = controller.mixer();
    (tray.strips, tray.buses) = (mixer.strips.len(), mixer.buses.len());
    tray.can_record = controller.can_record();
    tray.safe_mode = controller.safe_mode().on;
    // After a restart, the connection's own unique name, which is new.
    let restarted = std::env::var_os(RESTARTED_ENV).is_some();
    match tray
        .assume_sni_available(true)
        .disable_dbus_name(restarted)
        .spawn()
        .await
    {
        Ok(h) => {
            info!("tray icon started");
            h.update(|t| t.spawned()).await;
            Some(h)
        }
        Err(e) => {
            warn!("no tray icon: {e}");
            None
        }
    }
}

/// The tray icon, if one is shown, and what its menu sends commands with.
struct ShownTray {
    handle: Option<ksni::Handle<MixerTray>>,
    tx: UnboundedSender<TrayCommand>,
}

impl ShownTray {
    /// Put up a new tray icon in place of the old one, for a new look.
    ///
    /// GNOME's AppIndicator extension, told that an icon shown as a
    /// picture now has a name, draws the named one over the picture rather
    /// than instead of it, until the icon is shown afresh. A new icon is
    /// that, and does no harm elsewhere.
    async fn renew(&mut self, controller: &Controller) {
        if let Some(old) = self.handle.take() {
            if tokio::time::timeout(Duration::from_secs(1), old.shutdown())
                .await
                .is_err()
            {
                warn!("the old tray icon did not go away in time");
            }
        }
        self.handle = start_tray(controller, self.tx.clone()).await;
    }
}

/// The signals that stop the daemon, and the one that restarts it.
///
/// SIGTERM, SIGINT and SIGHUP all mean "stop". SIGHUP in particular is what
/// a session sends alongside SIGTERM when it ends, so it must never mean
/// anything else: treating it as "restart" once let the daemon replace
/// itself in the middle of a shutdown and hold the shutdown up. Restarting
/// has its own signal, SIGUSR1, as well as the tray entry.
struct StopSignals {
    term: Signal,
    int: Signal,
    hup: Signal,
    usr1: Signal,
}

impl StopSignals {
    fn new() -> Result<Self> {
        Ok(Self {
            term: signal(SignalKind::terminate())?,
            int: signal(SignalKind::interrupt())?,
            hup: signal(SignalKind::hangup())?,
            usr1: signal(SignalKind::user_defined1())?,
        })
    }

    /// Whether a stop signal has arrived and not been seen yet, without
    /// waiting for one.
    async fn stop_pending(&mut self) -> bool {
        tokio::select! {
            biased;
            _ = self.term.recv() => true,
            _ = self.int.recv() => true,
            _ = self.hup.recv() => true,
            _ = std::future::ready(()) => false,
        }
    }
}

/// The daemon's life: serve clients, act on the tray, keep the tray up to
/// date, until something says to stop or restart.
async fn run(
    controller: &Arc<Controller>,
    socket_path: &Path,
    signals: &mut StopSignals,
    mut serve: tokio::task::JoinHandle<()>,
    mut tray_rx: UnboundedReceiver<TrayCommand>,
    tray: &mut ShownTray,
    crashed: &tokio::sync::Notify,
) -> Outcome {
    // Keeps the tray's icon, menu and tooltip in step with the mixer.
    let mut notes = controller.subscribe();
    // WEIR_CRASH_TEST=service: the main loop itself, so the whole service.
    let whole_crash = crash_test().is_some_and(|t| t == "service");
    let crash_soon = tokio::time::sleep(Duration::from_secs(3));
    tokio::pin!(crash_soon);
    let mut notes_open = true;
    let showing = Showing::default();
    loop {
        tokio::select! {
            // Checked in order, so a stop that arrives together with a
            // restart request always wins.
            biased;
            _ = signals.term.recv() => {
                info!("terminated");
                return Outcome::Exit;
            }
            _ = signals.int.recv() => {
                info!("interrupted");
                return Outcome::Exit;
            }
            _ = signals.hup.recv() => {
                info!("hung up, which means the session is ending");
                return Outcome::Exit;
            }
            _ = signals.usr1.recv() => {
                info!("restarting on SIGUSR1");
                let window = controller.window_attached();
                return Outcome::Restart { window, safe: false };
            }
            _ = &mut serve => {
                error!("server task ended");
                return Outcome::Exit;
            }
            _ = &mut crash_soon, if whole_crash => {
                panic!("a crash on purpose ({CRASH_TEST_ENV}=service)");
            }
            _ = crashed.notified() => {
                for report in weir_protocol::crash::take_fresh() {
                    error!("{} stopped because of a bug: {} (at {})",
                        report.part, report.message, report.at);
                    controller.tell_crash(report);
                }
            }
            command = tray_rx.recv() => match command {
                Some(TrayCommand::Show) => {
                    showing.show(controller, socket_path, Opening::Mixer);
                }
                Some(TrayCommand::ShowRecorder) => {
                    showing.show(controller, socket_path, Opening::Recorder);
                }
                Some(TrayCommand::StartRecording | TrayCommand::StopRecording) => {
                    let on = command == Some(TrayCommand::StartRecording);
                    // Stopping waits for the files to be finished.
                    let c = controller.clone();
                    tokio::task::spawn_blocking(move || {
                        if let Err(e) = c.record(on) {
                            warn!("the tray could not {} recording: {e}",
                                if on { "start" } else { "stop" });
                        }
                    });
                }
                Some(TrayCommand::SetStartup(mode)) => set_startup(controller, mode),
                Some(TrayCommand::Restart { window, safe }) => {
                    info!("restarting{}", if safe { " in safe mode" } else { "" });
                    // The window closes for the restart, so an open one
                    // comes back with it.
                    let window = window || controller.window_attached();
                    return Outcome::Restart { window, safe };
                }
                Some(TrayCommand::LeaveSafeMode) => controller.leave_safe_mode(),
                Some(TrayCommand::Exit) => {
                    info!("quitting at the tray's request");
                    return Outcome::Exit;
                }
                None => return Outcome::Exit,

            },
            note = notes.recv(), if notes_open && tray.handle.is_some() => {
                let Some(handle) = tray.handle.as_ref() else { continue };
                match note {
                    Ok(Notification::SettingsChanged(s)) => {
                        let new_look = handle
                            .update(|t| {
                                let new_look = t.icon != s.tray_icon;
                                (t.startup, t.icon) = (s.startup, s.tray_icon);
                                new_look
                            })
                            .await;
                        if new_look == Some(true) {
                            tray.renew(controller).await;
                        }
                    }
                    Ok(Notification::EngineChanged(e)) => {
                        handle.update(|t| t.engine_state = e.state).await;
                    }
                    Ok(Notification::StateChanged(m)) => {
                        let counts = (m.strips.len(), m.buses.len());
                        handle.update(|t| (t.strips, t.buses) = counts).await;
                    }
                    Ok(Notification::RecordingChanged(r)) => {
                        let now = r.recording.then_some((r.seconds, r.tracks.len()));
                        handle.update(|t| t.recording = now).await;
                    }
                    Ok(Notification::RecorderChanged(r)) => {
                        let can = !r.tracks.is_empty();
                        handle.update(|t| t.can_record = can).await;
                    }
                    Ok(Notification::SafeModeChanged(s)) => {
                        handle.update(|t| t.safe_mode = s.on).await;
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => notes_open = false,
                }
            }
        }
    }
}

/// Safe mode as the service starts: everything held back when asked for
/// (`--safe`, or a restart in safe mode), or when the service stopped
/// because of a bug soon after its last start, or while in safe mode;
/// otherwise off.
fn safe_mode_at_start(asked: bool, mixer: &MixerState) -> weir_protocol::SafeMode {
    use weir_protocol::{SafeMode, SafeWhy};
    let asked = asked || std::env::var_os(SAFE_MODE_ENV).is_some();
    let safe = if asked {
        SafeMode::everything(SafeWhy::Asked, mixer, None)
    } else if let Some(crash) = weir_protocol::crash::safe_mode_wanted("service") {
        SafeMode::everything(SafeWhy::Service, mixer, crash.brought_back)
    } else {
        return SafeMode::default();
    };
    warn!(
        "{} Bring things back from the window, or with weirctl safe-mode.",
        safe.reason()
    );
    safe
}

/// Change the startup mode, as the tray's menu asked, the way a client's
/// request would, so clients hear about it.
fn set_startup(controller: &Controller, mode: Startup) {
    info!("startup mode is now {mode:?}");
    let patch = weir_protocol::SettingsPatch {
        startup: Some(mode),
        ..Default::default()
    };
    let mut subs = controller::Subscriptions::default();
    if let Err(e) = controller.handle(weir_protocol::Request::SetSettings(patch), &mut subs) {
        warn!("could not change the startup mode: {e}");
    }
    controller.save_if_dirty();
}

/// Close the window, save, stop the engine and the tray, and remove the
/// socket, each within a time limit.
async fn shut_down(
    controller: &Controller,
    tray: Option<ksni::Handle<MixerTray>>,
    socket_path: &Path,
) {
    // Close the window before the mixer it is showing goes away, and give it
    // a moment to act on that. No window attached means nothing to wait for.
    controller.quit_windows();
    let deadline = tokio::time::Instant::now() + Duration::from_millis(1000);
    while controller.window_attached() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // A recording finishes its files before the engine goes.
    tokio::task::block_in_place(|| controller.stop_recording());
    controller.stop_hearing_apps();
    controller.save_if_dirty();
    if let Some(engine) = controller.engine() {
        engine.shutdown(Duration::from_secs(2));
    }
    if let Some(handle) = tray {
        // The session bus may already be gone when the session is ending.
        if tokio::time::timeout(Duration::from_secs(1), handle.shutdown())
            .await
            .is_err()
        {
            warn!("the tray icon did not go away in time");
        }
    }
    let _ = std::fs::remove_file(socket_path);
}

/// Replace this process with a fresh copy of itself, with the same
/// arguments. Replacing rather than forking means whatever started us (a
/// shell, or systemd) keeps supervising the same pid. With `window`, the
/// new one opens the mixer window whatever its startup setting says, and
/// without, as that setting says; with `safe`, it starts in safe mode, and
/// without, it does not, even if this one was started with `--safe`.
/// Returns only if that fails.
fn restart(window: bool, safe: bool) -> Result<()> {
    use std::os::unix::process::CommandExt;
    // `--no-window` comes from a window that started the service, so as
    // not to get a second one. That window has closed for the restart.
    let rest: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| a != "--safe" && a != "--no-window")
        .collect();
    // From an AppImage, start the AppImage file again rather than the copy
    // mounted from it, so that a newer AppImage put in its place is what
    // runs, and let go of the old mount.
    if let Some(appimage) = weir_protocol::appimage::appimage().filter(|a| a.file.is_file()) {
        allow_to_run(&appimage.file);
        let held = let_go_of_the_mount();
        let error = restart_command(&appimage.file, &["weir-daemon"], &rest, window, safe).exec();
        // Rather than stop, start this version again from its mount, which
        // has to stay then.
        warn!(
            "could not start {}: {error}; starting this version again",
            appimage.file.display()
        );
        hold_on_to(&held);
    }
    let exe = weir_protocol::own_exe().context("finding our own binary to restart")?;
    let error = restart_command(&exe, &[], &rest, window, safe).exec();
    anyhow::bail!("could not restart {}: {error}", exe.display());
}

/// Weir started again as `exe` with `first` and then `rest` as arguments.
fn restart_command(
    exe: &Path,
    first: &[&str],
    rest: &[String],
    window: bool,
    safe: bool,
) -> std::process::Command {
    let mut command = std::process::Command::new(exe);
    // A crash on purpose is for the run it was asked of.
    command
        .args(first)
        .args(rest)
        .env_remove(CRASH_TEST_ENV)
        .env(RESTARTED_ENV, "1");
    for (env, on) in [(OPEN_WINDOW_ENV, window), (SAFE_MODE_ENV, safe)] {
        if on {
            command.env(env, "1");
        } else {
            command.env_remove(env);
        }
    }
    command
}

/// Let `file` run, as its owner would before opening it: a newer AppImage
/// put in place of the old one has usually just been downloaded, and a
/// download is never allowed to run at first.
fn allow_to_run(file: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::metadata(file) else {
        return;
    };
    let mode = meta.permissions().mode();
    if mode & 0o100 != 0 {
        return;
    }
    // Run for whoever may read it.
    let wanted = mode | (mode & 0o444) >> 2;
    match std::fs::set_permissions(file, std::fs::Permissions::from_mode(wanted)) {
        Ok(()) => info!("allowed {} to run", file.display()),
        Err(e) => warn!("could not allow {} to run: {e}", file.display()),
    }
}

/// Close, in the program this one becomes, every file it inherited past
/// standard input, output and error. An AppImage stays mounted while any
/// process holds the pipe its starter hands down; a restart that kept it
/// would keep the old version mounted beside the new one until Weir quits.
/// Weir's own files are already marked to close. Gives the files it marked,
/// for [`hold_on_to`].
fn let_go_of_the_mount() -> Vec<i32> {
    let Ok(fds) = std::fs::read_dir("/proc/self/fd") else {
        return Vec::new();
    };
    let fds: Vec<i32> = fds
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
        .filter(|fd| *fd > 2)
        .collect();
    let mut marked = Vec::new();
    for fd in fds {
        // SAFETY: setting a flag on a descriptor number; one already
        // closed (such as the one read_dir used) just fails.
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFD);
            if flags >= 0 && flags & libc::FD_CLOEXEC == 0 {
                libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
                marked.push(fd);
            }
        }
    }
    marked
}

/// Undo [`let_go_of_the_mount`], for a restart from the mount after all.
fn hold_on_to(fds: &[i32]) {
    for &fd in fds {
        // SAFETY: as above.
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFD);
            if flags >= 0 {
                libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC);
            }
        }
    }
}

/// Open the window as the daemon starts, once there is a desktop to show it
/// on: at login the daemon comes up before the desktop, and a window
/// started then would find no screen and quit. By then the desktop may have
/// opened one itself, reopening what was open at logout; then there is no
/// need for another.
fn open_window_when_ready(controller: &Arc<Controller>, socket: PathBuf, minimized: bool) {
    let controller = controller.clone();
    tokio::spawn(async move {
        let deadline = tokio::time::Instant::now() + WINDOW_WAIT;
        let mut waiting = false;
        loop {
            let env = tokio::task::spawn_blocking(display::window_env)
                .await
                .ok()
                .flatten();
            // One the desktop reopened is brought forward, unless the
            // window is to start minimized; one that stopped answering is
            // closed, and a new one opened.
            if controller.window_attached() && (minimized || controller.window_shown().await) {
                info!("a mixer window is already open");
                return;
            }
            if let Some(env) = env {
                let opening = if minimized {
                    Opening::Minimized
                } else {
                    Opening::Mixer
                };
                spawn_window(&socket, opening, &env);
                return;
            }
            if tokio::time::Instant::now() >= deadline {
                warn!("no desktop appeared within {WINDOW_WAIT:?}, so the mixer window was not opened");
                return;
            }
            if !waiting {
                info!("waiting for the desktop before opening the mixer window");
                waiting = true;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
}

/// A new login while the service kept running (see [`logins`]): open the
/// window as "When Weir starts" says, once the new desktop is ready,
/// unless one is open by then. Plasma may reopen the window it had open
/// at logout; it gets a moment to.
async fn open_window_at_login(controller: Arc<Controller>, socket: PathBuf, login: logins::Login) {
    let opening = match controller.settings().startup {
        Startup::Window => Opening::Mixer,
        Startup::Minimized => Opening::Minimized,
        startup @ Startup::TrayOnly => {
            info!("not opening the mixer window ({})", startup.label());
            return;
        }
    };
    login.desktop_ready().await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    if controller.window_attached()
        && (opening == Opening::Minimized || controller.window_shown().await)
    {
        info!("a mixer window is already open");
        return;
    }
    match tokio::task::spawn_blocking(display::new_desktop_env)
        .await
        .ok()
        .flatten()
    {
        Some(env) => {
            spawn_window(&socket, opening, &env);
        }
        None => open_window_when_ready(&controller, socket, opening == Opening::Minimized),
    }
}

/// Brings the mixer window up for the tray and `show_window`, one request
/// at a time. Checking that an open window answers takes up to three
/// seconds and a new window a moment to connect, and requests meanwhile,
/// such as clicks on the tray icon in a row, would each open a window.
#[derive(Default, Clone)]
struct Showing(Arc<AtomicBool>);

impl Showing {
    /// Bring the open window forward, or open one when none answers, with
    /// the recorder too if `opening` says so. Does nothing while an earlier
    /// request is still under way.
    fn show(&self, controller: &Arc<Controller>, socket: &Path, opening: Opening) {
        if self.0.swap(true, Ordering::AcqRel) {
            debug!("already bringing the mixer window up");
            return;
        }
        let done = ShowingDone(self.0.clone());
        let c = controller.clone();
        let socket = socket.to_path_buf();
        tokio::spawn(async move {
            let _done = done;
            if c.window_shown().await {
                if opening == Opening::Recorder {
                    c.show_recorder();
                }
                return;
            }
            // By now there is a desktop: the tray is on it.
            let env = tokio::task::spawn_blocking(display::window_env)
                .await
                .ok()
                .flatten()
                .unwrap_or_default();
            if !spawn_window(&socket, opening, &env) {
                return;
            }
            let deadline = tokio::time::Instant::now() + WINDOW_CONNECTS;
            while !c.window_attached() && tokio::time::Instant::now() < deadline {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        });
    }
}

/// Ends a [`Showing`] request however its task ends.
struct ShowingDone(Arc<AtomicBool>);

impl Drop for ShowingDone {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// How long a mixer window just started gets to connect before another
/// request may start one more.
const WINDOW_CONNECTS: Duration = Duration::from_secs(10);

/// How the mixer window opens when the daemon starts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opening {
    Mixer,
    Minimized,
    /// With the recorder's window open too.
    Recorder,
}

/// Start the mixer window, with `env` added to its environment. Returns
/// false when the binary cannot be found, which is not fatal: the daemon is
/// perfectly usable without it.
fn spawn_window(socket: &Path, opening: Opening, env: &[(String, String)]) -> bool {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = weir_protocol::own_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("weir"));
        }
    }
    candidates.push(PathBuf::from("weir"));
    for candidate in candidates {
        // tokio's process driver reaps the child once we drop the handle.
        // Plain std::process would leave a zombie behind every time the
        // window is started, because nothing here ever waits on it.
        let mut cmd = tokio::process::Command::new(&candidate);
        // Without this the window would try to start a second daemon.
        cmd.arg("--no-spawn");
        if socket != weir_protocol::default_socket_path() {
            cmd.arg("--socket").arg(socket);
        }
        match opening {
            Opening::Mixer => {}
            Opening::Minimized => {
                cmd.arg("--minimized");
            }
            Opening::Recorder => {
                cmd.arg("--recorder");
            }
        }
        cmd.envs(env.iter().map(|(key, value)| (key, value)));
        cmd.env_remove(RESTARTED_ENV);
        match cmd
            .stdin(std::process::Stdio::null())
            .kill_on_drop(false)
            .spawn()
        {
            Ok(mut child) => {
                info!("started {}", candidate.display());
                // A window that panics ends with 101. It is gone before it
                // can say so, so this does, and its report waits for it.
                tokio::spawn(async move {
                    if let Ok(status) = child.wait().await {
                        if status.code() == Some(101) {
                            warn!("the mixer window closed because of a bug");
                            window_crash_notice().await;
                        }
                    }
                });
                return true;
            }
            Err(e) => debug!("could not start {}: {e}", candidate.display()),
        }
    }
    warn!("the mixer window (weir) was not found next to this binary or on PATH");
    false
}

/// Crash a part of the service a few seconds from now, as `test` asks
/// (see [`CRASH_TEST_ENV`]).
fn crash_on_purpose(test: String) {
    if !matches!(test.as_str(), "part" | "audio") {
        return;
    }
    warn!("{CRASH_TEST_ENV}={test}: crashing on purpose in 3 seconds");
    let started = std::thread::Builder::new()
        .name("crash test".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            if test == "audio" {
                weir_engine::crash_on_purpose();
            } else {
                panic!("a crash on purpose ({CRASH_TEST_ENV}=part)");
            }
        });
    if let Err(e) = started {
        warn!("could not start the crash test: {e}");
    }
}

/// Tell the desktop the mixer window closed because of a bug: a
/// notification that stays in its list, pointing to the report the window
/// shows when it opens again.
async fn window_crash_notice() {
    use ashpd::zbus;
    use std::collections::HashMap;
    use zbus::Variant as V;
    let Ok(connection) = zbus::Connection::session().await else {
        return;
    };
    let mut hints: HashMap<&str, V> = HashMap::new();
    hints.insert("desktop-entry", V::from("weir"));
    let actions: Vec<&str> = Vec::new();
    let sent = connection
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                "Weir",
                0u32,
                "weir",
                "Weir's window closed unexpectedly",
                "It ran into a bug. Open Weir again to see what went wrong, and to send a \
                 report if you like.",
                actions,
                hints,
                -1i32,
            ),
        )
        .await;
    if let Err(e) = sent {
        debug!("could not show a notification about the window: {e}");
    }
}

/// End the process after `limit`, whatever it is doing by then.
///
/// `_exit` skips destructors and exit handlers on purpose: whatever is stuck
/// may be holding the locks those would need. Exiting with status 0 keeps
/// systemd's `Restart=on-failure` from starting the daemon again after the
/// user chose to quit.
fn start_shutdown_watchdog(limit: Duration) {
    let spawned = std::thread::Builder::new()
        .name("shutdown-watchdog".into())
        .spawn(move || {
            std::thread::sleep(limit);
            error!("shutdown took longer than {limit:?}, exiting now");
            // SAFETY: _exit is async-signal-safe and takes no locks.
            unsafe { libc::_exit(0) };
        });
    if let Err(e) = spawned {
        warn!("no shutdown watchdog: {e}");
    }
}
