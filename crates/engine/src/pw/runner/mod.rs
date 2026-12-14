//! The PipeWire thread: owns the main loop, the engine filter, the virtual
//! device nodes and the links, and reconciles all of them with the mixer
//! state it is given.
//!
//! Everything here runs on that one thread, driven by PipeWire's callbacks
//! and by [`EngineCommand`]s from the daemon. After anything changes,
//! [`Runner::reconcile`] brings PipeWire in line with the wanted state, in
//! order: the engine node's ports, the real-time snapshot, the virtual
//! devices ([`devices`]), the links ([`links`]), and the reports back to
//! the daemon. Application streams have a module of their own ([`apps`]),
//! and so do the parts of external effects that are neither ports nor
//! plain devices and links ([`effects`]).

mod apps;
mod devices;
mod effects;
mod links;

use super::engine::{EngineCommand, EngineError, EngineEvent, EngineOptions};
use super::filter::{Direction, Filter, FilterShared};
use super::graph::Graph;
use super::volume::AppVolume;
use super::{ENGINE_NODE_NAME, RETURN_NODE_NAME};
use crate::dsp::handoff::Handoff;
use crate::dsp::params::attach_record_taps;
use crate::dsp::record::RecordTap;
use crate::dsp::sounds::SoundBank;
use crate::dsp::{build_rt_params, PortPtr, PortResolver, RtParams};
use devices::{DeviceKey, PendingMove, VirtualNode};
use effects::{PendingRelink, Returns};
use pipewire::context::ContextRc;
use pipewire::core::CoreRc;
use pipewire::link::Link;
use pipewire::main_loop::MainLoopRc;
use pipewire::metadata::{Metadata, MetadataListener};
use pipewire::node::{Node, NodeListener};
use pipewire::properties::PropertiesBox;
use pipewire::registry::RegistryRc;
use pipewire::types::ObjectType;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use tracing::{debug, error, info, warn};
use weir_protocol::{
    AppStream, BusId, ChannelPosition, DeviceInfo, EngineStatus, Insert, InsertStatus, MixerState,
    StripId, StripOrBus, SystemDefaults, SystemVolumes,
};

/// `errno` values PipeWire reports errors with.
const EPIPE: i32 = 32;
const ENOENT: i32 = 2;

/// How many replaced snapshots to keep alive. The real-time thread may still
/// be running the one before the latest, and it must never be the one to
/// free a snapshot, so old ones are dropped here, long after.
const OLD_SNAPSHOTS_KEPT: usize = 64;

/// One port of the engine node: a strip's or bus's channel, or one of its
/// channels going to its external effects; or of the return node: one
/// coming back from them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PortKey {
    Strip(StripId, usize),
    Bus(BusId, usize),
    ToEffects(Owner, usize),
    FromEffects(Owner, usize),
    /// The hotkey sounds' output: 0 left, 1 right.
    Sounds(usize),
}

/// A strip or a bus, as the owner of ports and virtual devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Owner {
    Strip(StripId),
    Bus(BusId),
}

impl Owner {
    /// The strip or bus `target` is.
    fn of(target: StripOrBus) -> Self {
        match target {
            StripOrBus::Strip(id) => Owner::Strip(id),
            StripOrBus::Bus(id) => Owner::Bus(id),
        }
    }

    /// Its `channel`'s port.
    fn port(self, channel: usize) -> PortKey {
        match self {
            Owner::Strip(id) => PortKey::Strip(id, channel),
            Owner::Bus(id) => PortKey::Bus(id, channel),
        }
    }

    /// The same, as the protocol names it.
    fn target(self) -> StripOrBus {
        match self {
            Owner::Strip(id) => StripOrBus::Strip(id),
            Owner::Bus(id) => StripOrBus::Bus(id),
        }
    }

    /// `strip` or `bus`, for port names.
    fn kind(self) -> &'static str {
        match self {
            Owner::Strip(_) => "strip",
            Owner::Bus(_) => "bus",
        }
    }

    /// Its id.
    fn id(self) -> u32 {
        match self {
            Owner::Strip(id) | Owner::Bus(id) => id,
        }
    }
}

/// A strip or bus with external effects on: who, its name, and its
/// channels.
struct WithEffects {
    owner: Owner,
    name: String,
    positions: Vec<ChannelPosition>,
}

/// Every strip and bus with external effects on, in mixer order.
fn with_effects(state: &MixerState) -> Vec<WithEffects> {
    let on = |insert: &Insert| insert.enabled;
    let strips = state
        .strips
        .iter()
        .filter(|s| on(&s.insert))
        .map(|s| WithEffects {
            owner: Owner::Strip(s.id),
            name: s.name.clone(),
            positions: s.layout.positions(),
        });
    let buses = state
        .buses
        .iter()
        .filter(|b| on(&b.insert))
        .map(|b| WithEffects {
            owner: Owner::Bus(b.id),
            name: b.name.clone(),
            positions: b.layout.positions(),
        });
    strips.chain(buses).collect()
}

/// A port this program added to one of its nodes.
struct LocalPort {
    ptr: PortPtr,
    name: String,
    position: ChannelPosition,
}

/// Finds the engine node's ports for the snapshot builder, and external
/// effects' hand-offs and whether they are connected.
struct PortMap<'a> {
    ports: &'a HashMap<PortKey, LocalPort>,
    handoffs: &'a HashMap<Owner, Arc<Handoff>>,
    inserts: &'a [InsertStatus],
}

impl PortMap<'_> {
    fn get(&self, key: PortKey) -> PortPtr {
        self.ports.get(&key).map_or(std::ptr::null_mut(), |p| p.ptr)
    }
}

impl PortResolver for PortMap<'_> {
    fn strip_port(&self, strip: StripId, channel: usize) -> PortPtr {
        self.get(PortKey::Strip(strip, channel))
    }
    fn bus_port(&self, bus: BusId, channel: usize) -> PortPtr {
        self.get(PortKey::Bus(bus, channel))
    }
    fn insert_send_port(&self, target: StripOrBus, channel: usize) -> PortPtr {
        self.get(PortKey::ToEffects(Owner::of(target), channel))
    }
    fn insert_handoff(&self, target: StripOrBus) -> Option<Arc<Handoff>> {
        self.handoffs.get(&Owner::of(target)).cloned()
    }
    fn insert_connected(&self, target: StripOrBus) -> bool {
        self.inserts
            .iter()
            .any(|i| i.target == target && i.connected)
    }
    fn sound_port(&self, channel: usize) -> PortPtr {
        self.get(PortKey::Sounds(channel))
    }
}

/// Everything the PipeWire thread keeps.
struct Runner {
    /// The mix the daemon wants.
    state: MixerState,
    options: EngineOptions,
    /// What PipeWire has, as far as we know.
    graph: Graph,
    core: CoreRc,
    registry: RegistryRc,
    main_loop: MainLoopRc,
    /// The engine node.
    filter: Filter,
    /// The engine node's ports.
    ports: HashMap<PortKey, LocalPort>,
    /// Ports scheduled for removal once the snapshot that dropped them has
    /// been published.
    stale_ports: Vec<LocalPort>,
    /// Weir's virtual devices.
    virtual_nodes: HashMap<DeviceKey, VirtualNode>,
    /// Links this program made, by (output port, input port) global id.
    links: HashMap<(u32, u32), Link>,
    /// The global ids of those links, once PipeWire has announced them, to
    /// notice when one is removed from outside.
    link_ids: HashMap<u32, (u32, u32)>,
    /// Bound proxies for application streams, kept alive so their parameter
    /// listeners keep firing.
    app_nodes: HashMap<u32, (Node, NodeListener)>,
    /// Each application's own volume, updated by those listeners. Shared with
    /// the callbacks, which run on this same thread.
    app_volumes: Rc<RefCell<BTreeMap<u32, AppVolume>>>,
    /// Lets callbacks hand work back to the command loop instead of
    /// re-entering the runner while it is already borrowed.
    self_tx: pipewire::channel::Sender<EngineCommand>,
    /// PipeWire's `default` metadata, where application targets and the
    /// system's default devices are set.
    metadata: Option<Metadata>,
    /// Follows that metadata for the default devices.
    metadata_listener: Option<MetadataListener>,
    /// The default output and microphone the session manager settled on,
    /// by `node.name`, updated by that listener.
    defaults: Rc<RefCell<apps::DefaultNames>>,
    /// Application streams just let go of, watched for a moment in case
    /// the session manager puts back where it had them; see
    /// [`apps::LettingGo`].
    letting_go: Rc<RefCell<apps::LettingGo>>,
    on_event: Rc<dyn Fn(EngineEvent) + Send>,
    /// Set when the state or the port set changed, cleared by `publish_params`.
    params_dirty: bool,
    /// Recently replaced snapshots, kept alive so the real-time thread never
    /// frees one.
    old_params: VecDeque<Arc<RtParams>>,
    /// The sounds hotkeys play, for every snapshot from now on.
    sounds: Arc<SoundBank>,
    /// The device they play on, by `node.name`.
    sounds_device: Option<String>,
    /// Where strips and buses are recorded to, while they are.
    record_taps: Vec<Arc<RecordTap>>,
    /// What was last reported to the daemon, to report only changes.
    last_devices: Vec<DeviceInfo>,
    last_apps: Vec<AppStream>,
    last_status: Option<EngineStatus>,
    last_system_volumes: SystemVolumes,
    last_defaults: SystemDefaults,
    /// Applications to put back on strips whose devices are being remade.
    pending_moves: Vec<PendingMove>,
    /// Whether each strip's and bus's external effects are connected, as
    /// the snapshot and the daemon last heard.
    inserts: Vec<InsertStatus>,
    /// Links to external effects' devices being remade, to make again.
    pending_relinks: Vec<PendingRelink>,
    /// The node external effects come back into, while any strip or bus
    /// has them on.
    returns: Option<Returns>,
    /// Per strip or bus with external effects on, where what comes back
    /// waits for the engine.
    handoffs: HashMap<Owner, Arc<Handoff>>,
}

/// What the daemon asked for, kept while PipeWire is away so that the next
/// connection starts from it.
#[derive(Default)]
struct Wanted {
    state: MixerState,
    options: EngineOptions,
    sounds: Arc<SoundBank>,
    sounds_device: Option<String>,
    record_taps: Vec<Arc<RecordTap>>,
}

impl Wanted {
    /// Take in a command that came while there is no connection. Only what
    /// the daemon wants is kept: applications and links went with PipeWire.
    fn take(&mut self, cmd: EngineCommand) {
        match cmd {
            EngineCommand::SetState(state) => self.state = state,
            EngineCommand::SetOptions(options) => self.options = options,
            EngineCommand::SetSounds(bank) => self.sounds = bank,
            EngineCommand::SetSoundsDevice(device) => self.sounds_device = device,
            EngineCommand::SetRecordTaps(taps) => self.record_taps = taps,
            EngineCommand::MoveApp { .. }
            | EngineCommand::SetAppVolume { .. }
            | EngineCommand::SetDefault { .. }
            | EngineCommand::SetSystemVolume { .. }
            | EngineCommand::AppsDirty
            | EngineCommand::FilterStateChanged
            | EngineCommand::LinkGone(..)
            | EngineCommand::Shutdown => {}
        }
    }
}

/// Where the thread is: connected, with a runner doing the work, or
/// waiting for PipeWire, holding what the daemon wants.
enum Phase {
    Connected(Rc<RefCell<Runner>>),
    Waiting(Wanted),
}

impl Phase {
    /// What the daemon wants, taken out to make a connection with.
    fn take_wanted(&mut self) -> Wanted {
        match self {
            Phase::Waiting(wanted) => std::mem::take(wanted),
            Phase::Connected(runner) => runner.borrow_mut().take_wanted(),
        }
    }
}

/// How long to wait before each try to connect again, once PipeWire has
/// gone: soon at first, since a restarted PipeWire is back within a second
/// or two, then every few seconds for as long as it takes.
const RECONNECT_DELAYS_MS: [u64; 4] = [500, 1000, 2000, 5000];

/// One connection to PipeWire and everything made on it. The fields drop in
/// order: the listeners, then the runner with Weir's nodes, links and
/// proxies, and only then the core they were made on.
struct Connection {
    _core_listener: pipewire::core::Listener,
    _registry_listener: pipewire::registry::Listener,
    runner: Rc<RefCell<Runner>>,
    _registry: RegistryRc,
    _core: CoreRc,
    _context: ContextRc,
}

impl Connection {
    /// Connect to PipeWire, make the engine node and start mixing as
    /// `wanted` says, taking it. On failure it is left as it was.
    fn open(
        mainloop: &MainLoopRc,
        shared: &Arc<FilterShared>,
        self_tx: &pipewire::channel::Sender<EngineCommand>,
        on_event: &Rc<dyn Fn(EngineEvent) + Send>,
        wanted: &mut Wanted,
    ) -> Result<Self, String> {
        let mut props = PropertiesBox::new();
        props.insert("application.name", "Weir");
        props.insert("application.id", "org.weir.daemon");
        let context = match ContextRc::new(mainloop, Some(props)) {
            Ok(c) => c,
            Err(e) => return Err(format!("context: {e}")),
        };
        let core = match context.connect_rc(None) {
            Ok(c) => c,
            Err(e) => return Err(format!("connect (is PipeWire running?): {e}")),
        };
        let registry = match core.get_registry_rc() {
            Ok(r) => r,
            Err(e) => return Err(format!("registry: {e}")),
        };
        let filter = match Filter::new(mainloop.loop_(), shared.clone(), ENGINE_NODE_NAME) {
            Ok(f) => f,
            Err(e) => return Err(format!("engine node: {e}")),
        };
        let wanted = std::mem::take(wanted);
        shared.connected_again();
        if wanted.options.sample_rate.is_some() || wanted.options.quantum.is_some() {
            filter.set_timing(wanted.options.sample_rate, wanted.options.quantum);
        }

        let runner = Rc::new(RefCell::new(Runner {
            state: wanted.state,
            options: wanted.options,
            graph: Graph::default(),
            core: core.clone(),
            registry: registry.clone(),
            main_loop: mainloop.clone(),
            filter,
            ports: HashMap::new(),
            stale_ports: Vec::new(),
            virtual_nodes: HashMap::new(),
            links: HashMap::new(),
            link_ids: HashMap::new(),
            app_nodes: HashMap::new(),
            app_volumes: Rc::new(RefCell::new(BTreeMap::new())),
            self_tx: self_tx.clone(),
            metadata: None,
            metadata_listener: None,
            defaults: Rc::default(),
            letting_go: Rc::default(),
            on_event: on_event.clone(),
            params_dirty: true,
            old_params: VecDeque::new(),
            sounds: wanted.sounds,
            sounds_device: wanted.sounds_device,
            record_taps: wanted.record_taps,
            last_devices: Vec::new(),
            last_apps: Vec::new(),
            last_status: None,
            last_system_volumes: SystemVolumes::default(),
            last_defaults: SystemDefaults::default(),
            pending_moves: Vec::new(),
            inserts: Vec::new(),
            pending_relinks: Vec::new(),
            returns: None,
            handoffs: HashMap::new(),
        }));

        let core_listener = {
            let ml = mainloop.clone();
            let shared = shared.clone();
            core.add_listener_local()
                .info(move |info| {
                    if let Ok(mut v) = shared.server_version.lock() {
                        *v = Some(info.version().to_string());
                    }
                })
                .error(move |id, seq, res, message| {
                    if res == -ENOENT && message.contains("unknown resource") {
                        // We asked to destroy an object the server had already
                        // removed (e.g. links of a vanished node). Harmless.
                        debug!("PipeWire: {message}");
                        return;
                    }
                    error!("PipeWire core error id={id} seq={seq} res={res}: {message}");
                    // The connection is gone, PipeWire most likely with it:
                    // the loop stops, and `run` connects again.
                    if id == pipewire::core::PW_ID_CORE && res == -EPIPE {
                        ml.quit();
                    }
                })
                .register()
        };

        let registry_listener = {
            let r1 = runner.clone();
            let r2 = runner.clone();
            registry
                .add_listener_local()
                .global(move |obj| r1.borrow_mut().on_global(obj))
                .global_remove(move |id| r2.borrow_mut().on_global_remove(id))
                .register()
        };

        runner.borrow_mut().reconcile();
        Ok(Self {
            _core_listener: core_listener,
            _registry_listener: registry_listener,
            runner,
            _registry: registry,
            _core: core,
            _context: context,
        })
    }

    /// Remove Weir's links and devices from PipeWire right away, so the
    /// server does not wait for the disconnect to notice.
    fn tear_down(&self) {
        let mut r = self.runner.borrow_mut();
        let links: Vec<_> = r.links.drain().map(|(_, l)| l).collect();
        for l in links {
            let _ = r.core.destroy_object(l);
        }
        let nodes: Vec<_> = r.virtual_nodes.drain().map(|(_, n)| n.proxy).collect();
        for n in nodes {
            let _ = r.core.destroy_object(n);
        }
    }
}

/// The PipeWire thread's body: connect, then run the main loop until told
/// to stop. Sends on `ready_tx` once first connected, or why it could not.
///
/// When the connection is lost, usually because PipeWire stopped or
/// restarted, the thread keeps what the daemon asks for meanwhile, tries
/// again until PipeWire is back, and then sets everything up afresh: the
/// engine node, Weir's devices and links, from the mix as it is by then.
pub(super) fn run(
    initial: MixerState,
    rx: pipewire::channel::Receiver<EngineCommand>,
    self_tx: pipewire::channel::Sender<EngineCommand>,
    shared: Arc<FilterShared>,
    on_event: Box<dyn Fn(EngineEvent) + Send>,
    ready_tx: std::sync::mpsc::Sender<Result<(), String>>,
) -> Result<(), EngineError> {
    pipewire::init();
    let on_event: Rc<dyn Fn(EngineEvent) + Send> = Rc::from(on_event);
    let mainloop = match MainLoopRc::new(None) {
        Ok(m) => m,
        Err(e) => {
            let msg = format!("main loop: {e}");
            let _ = ready_tx.send(Err(msg.clone()));
            return Err(EngineError::PipeWire(msg));
        }
    };
    {
        let tx = self_tx.clone();
        if let Ok(mut cb) = shared.state_cb.lock() {
            *cb = Some(Box::new(move || {
                let _ = tx.send(EngineCommand::FilterStateChanged);
            }));
        }
    }

    let phase = Rc::new(RefCell::new(Phase::Waiting(Wanted {
        state: initial,
        ..Wanted::default()
    })));
    let stopping = Rc::new(std::cell::Cell::new(false));
    let _rx = {
        let phase = phase.clone();
        let stopping = stopping.clone();
        let shared = shared.clone();
        let ml = mainloop.clone();
        rx.attach(mainloop.loop_(), move |cmd| {
            if let EngineCommand::Shutdown = cmd {
                stopping.set(true);
                ml.quit();
                return;
            }
            let runner = match &mut *phase.borrow_mut() {
                Phase::Connected(runner) => runner.clone(),
                Phase::Waiting(wanted) => {
                    let mix = matches!(
                        cmd,
                        EngineCommand::SetState(_) | EngineCommand::SetOptions(_)
                    );
                    wanted.take(cmd);
                    if mix {
                        shared.rest(&wanted.state, wanted.options.solo);
                    }
                    return;
                }
            };
            runner.borrow_mut().on_command(cmd);
        })
    };
    // Waits between tries to connect: the loop runs, taking in commands,
    // until the timer stops it.
    let retry = {
        let ml = mainloop.clone();
        mainloop.loop_().add_timer(move |_| ml.quit())
    };

    let mut ready_tx = Some(ready_tx);
    let mut tries = 0usize;
    loop {
        let mut wanted = phase.borrow_mut().take_wanted();
        match Connection::open(&mainloop, &shared, &self_tx, &on_event, &mut wanted) {
            Ok(connection) => {
                *phase.borrow_mut() = Phase::Connected(connection.runner.clone());
                match ready_tx.take() {
                    Some(tx) => {
                        let _ = tx.send(Ok(()));
                        info!("engine connected to PipeWire");
                    }
                    None => info!("connected to PipeWire again; the engine is back"),
                }
                tries = 0;
                mainloop.run();
                // The runner leaves `phase` first, so that it goes with the
                // connection, before the core it was made on.
                let wanted = phase.borrow_mut().take_wanted();
                *phase.borrow_mut() = Phase::Waiting(wanted);
                if stopping.get() {
                    connection.tear_down();
                    break;
                }
                // The engine node goes with it, so its real-time thread is
                // done with the snapshot before `rest` replaces it.
                drop(connection);
                warn!("lost the connection to PipeWire; connecting again once it is back");
                shared.lost();
                if let Phase::Waiting(wanted) = &*phase.borrow() {
                    shared.rest(&wanted.state, wanted.options.solo);
                }
                report_lost(&shared, &on_event);
            }
            Err(why) => {
                *phase.borrow_mut() = Phase::Waiting(wanted);
                if let Some(tx) = ready_tx.take() {
                    let _ = tx.send(Err(why.clone()));
                    return Err(EngineError::PipeWire(why));
                }
                debug!("PipeWire is not back yet: {why}");
            }
        }
        let delay = RECONNECT_DELAYS_MS[tries.min(RECONNECT_DELAYS_MS.len() - 1)];
        tries += 1;
        let _ = retry.update_timer(Some(std::time::Duration::from_millis(delay)), None);
        mainloop.run();
        if stopping.get() {
            break;
        }
    }
    info!("engine thread stopped");
    Ok(())
}

/// Tell the daemon what is left once PipeWire has gone: no engine, no
/// devices, no applications, and no external effects connected.
fn report_lost(shared: &FilterShared, on_event: &Rc<dyn Fn(EngineEvent) + Send>) {
    on_event(EngineEvent::Status(shared.status()));
    on_event(EngineEvent::Devices(Vec::new()));
    on_event(EngineEvent::Apps(Vec::new()));
    on_event(EngineEvent::SystemVolumes(SystemVolumes::default()));
    on_event(EngineEvent::SystemDefaults(SystemDefaults::default()));
    on_event(EngineEvent::Inserts(Vec::new()));
}

impl Runner {
    /// What the daemon wants, taken out for the next connection once this
    /// one is over.
    fn take_wanted(&mut self) -> Wanted {
        Wanted {
            state: std::mem::take(&mut self.state),
            options: self.options,
            sounds: std::mem::take(&mut self.sounds),
            sounds_device: self.sounds_device.take(),
            record_taps: std::mem::take(&mut self.record_taps),
        }
    }

    /// Something appeared in PipeWire.
    fn on_global<P: AsRef<pipewire::spa::utils::dict::DictRef>>(
        &mut self,
        obj: &pipewire::registry::GlobalObject<P>,
    ) {
        let tracked = self.graph.add_global(obj);
        if let Some(l) = self.graph.links.get(&obj.id) {
            let key = (l.out_port, l.in_port);
            if self.links.contains_key(&key) {
                self.link_ids.insert(obj.id, key);
            }
        }
        if obj.type_ == ObjectType::Metadata && self.graph.default_metadata == Some(obj.id) {
            match self.registry.bind::<Metadata, _>(obj) {
                Ok(m) => {
                    self.metadata_listener = Some(self.follow_defaults(&m));
                    self.metadata = Some(m);
                }
                Err(e) => warn!("could not bind default metadata: {e}"),
            }
        }
        // Application streams, for their volume sliders, and our own
        // virtual devices, to show the volume the system set on them. The
        // return node is no device and has no volume.
        if obj.type_ == ObjectType::Node
            && self.graph.nodes.get(&obj.id).is_some_and(|n| {
                n.media_class == "Stream/Output/Audio"
                    || (n.name.starts_with(super::VIRTUAL_PREFIX) && n.name != RETURN_NODE_NAME)
            })
        {
            self.watch_volume(obj);
        }
        if tracked {
            self.reconcile();
        }
    }

    /// Something went away in PipeWire.
    fn on_global_remove(&mut self, id: u32) {
        // The session manager restarting takes its metadata, and the
        // defaults with it, until it makes them again.
        if self.graph.default_metadata == Some(id) {
            self.metadata_listener = None;
            self.metadata = None;
            *self.defaults.borrow_mut() = apps::DefaultNames::default();
            self.emit_devices_apps();
        }
        self.app_nodes.remove(&id);
        self.app_volumes.borrow_mut().remove(&id);
        if self.graph.remove_global(id) {
            // Whether it went with a device or was removed by someone else
            // is only clear once the removals that came with it are in.
            if let Some((out_port, in_port)) = self.link_ids.remove(&id) {
                let _ = self
                    .self_tx
                    .send(EngineCommand::LinkGone(out_port, in_port));
            }
            let Runner { links, graph, .. } = &mut *self;
            links.retain(|(o, i), _| graph.ports.contains_key(o) && graph.ports.contains_key(i));
            self.reconcile();
        }
    }

    /// Carry out a command from the daemon.
    fn on_command(&mut self, cmd: EngineCommand) {
        match cmd {
            EngineCommand::SetState(state) => {
                self.state = state;
                self.params_dirty = true;
                self.reconcile();
            }
            EngineCommand::SetOptions(options) => {
                let old = std::mem::replace(&mut self.options, options);
                if (old.sample_rate, old.quantum) != (options.sample_rate, options.quantum) {
                    let any = |v: Option<u32>| v.map_or("any".to_string(), |v| v.to_string());
                    info!(
                        "holding PipeWire at {} Hz, {} frames",
                        any(options.sample_rate),
                        any(options.quantum)
                    );
                    self.filter.set_timing(options.sample_rate, options.quantum);
                }
                if old.solo != options.solo {
                    self.params_dirty = true;
                    self.reconcile();
                }
            }
            EngineCommand::SetSounds(bank) => {
                self.sounds = bank;
                self.publish_params();
            }
            EngineCommand::SetRecordTaps(taps) => {
                self.record_taps = taps;
                self.publish_params();
            }
            EngineCommand::SetSoundsDevice(device) => {
                if self.sounds_device != device {
                    info!(
                        "hotkey sounds play on {}",
                        device.as_deref().unwrap_or("nothing")
                    );
                    self.sounds_device = device;
                    self.params_dirty = true;
                    self.reconcile();
                }
            }
            EngineCommand::MoveApp { app, strip } => self.move_app(app, strip),
            EngineCommand::SetAppVolume {
                app,
                volume_db,
                mute,
            } => self.set_app_volume(app, volume_db, mute),
            EngineCommand::SetDefault { input, device } => self.set_default(input, &device),
            EngineCommand::SetSystemVolume {
                target,
                volume_db,
                mute,
            } => self.set_system_volume(target, volume_db, mute),
            EngineCommand::AppsDirty => {
                self.let_go_again();
                self.emit_devices_apps();
            }
            EngineCommand::FilterStateChanged => self.emit_status(),
            EngineCommand::LinkGone(out_port, in_port) => self.link_gone(out_port, in_port),
            // Handled by the command loop, which owns the main loop.
            EngineCommand::Shutdown => {}
        }
    }

    /// One of our links was removed while both its ports are still there:
    /// someone removed it, in a patchbay perhaps, so it is made again.
    fn link_gone(&mut self, out_port: u32, in_port: u32) {
        let ports_there =
            self.graph.ports.contains_key(&out_port) && self.graph.ports.contains_key(&in_port);
        if ports_there
            && !self.graph.has_link(out_port, in_port)
            && self.links.remove(&(out_port, in_port)).is_some()
        {
            info!("link {out_port} -> {in_port} was removed; making it again");
            self.reconcile();
        }
    }

    /// Bring ports, snapshot, virtual nodes and links in line with `state`
    /// and the current graph. Cheap and idempotent. A new snapshot is only
    /// published when the state or the port set changed, so registry chatter
    /// does not flood the real-time thread.
    fn reconcile(&mut self) {
        let inserts_changed = self.check_inserts();
        if self.params_dirty {
            self.ensure_ports();
            self.ensure_returns();
            self.publish_params();
            self.publish_returns();
            self.remove_stale_ports();
        }
        self.ensure_virtual_nodes();
        self.finish_pending_moves();
        self.finish_relinks();
        self.ensure_links();
        self.emit_devices_apps();
        if inserts_changed {
            (self.on_event)(EngineEvent::Inserts(self.inserts.clone()));
        }
        self.emit_status();
    }

    /// The name of a port: `strip_2_FL`, with a number after the position
    /// when a layout repeats one.
    fn port_name(prefix: &str, id: u32, positions: &[ChannelPosition], index: usize) -> String {
        let pos = positions[index];
        let dup = positions[..index].iter().filter(|p| **p == pos).count();
        if dup == 0 {
            format!("{prefix}_{id}_{pos}")
        } else {
            format!("{prefix}_{id}_{pos}_{dup}")
        }
    }

    /// Give the engine node an input port per strip channel and an output
    /// port per bus channel. Ports that are no longer wanted, or changed,
    /// go to `stale_ports`.
    fn ensure_ports(&mut self) {
        let mut wanted: Vec<(PortKey, Direction, String, ChannelPosition)> = Vec::new();
        for s in &self.state.strips {
            let positions = s.layout.positions();
            for (c, &pos) in positions.iter().enumerate() {
                wanted.push((
                    PortKey::Strip(s.id, c),
                    Direction::Input,
                    Self::port_name("strip", s.id, &positions, c),
                    pos,
                ));
            }
        }
        for b in &self.state.buses {
            let positions = b.layout.positions();
            for (c, &pos) in positions.iter().enumerate() {
                wanted.push((
                    PortKey::Bus(b.id, c),
                    Direction::Output,
                    Self::port_name("bus", b.id, &positions, c),
                    pos,
                ));
            }
        }
        // External effects: `to_effects_strip_2_FL` out. They come back
        // into the return node (see `effects`).
        for w in with_effects(&self.state) {
            let (kind, id, positions) = (w.owner.kind(), w.owner.id(), &w.positions);
            for (c, &pos) in positions.iter().enumerate() {
                wanted.push((
                    PortKey::ToEffects(w.owner, c),
                    Direction::Output,
                    Self::port_name(&format!("to_effects_{kind}"), id, positions, c),
                    pos,
                ));
            }
        }
        // Hotkey sounds, while they have somewhere to play.
        if self.sounds_device.is_some() {
            for (c, pos) in [ChannelPosition::FL, ChannelPosition::FR]
                .into_iter()
                .enumerate()
            {
                wanted.push((
                    PortKey::Sounds(c),
                    Direction::Output,
                    format!("hotkey_sounds_{pos}"),
                    pos,
                ));
            }
        }
        for (key, dir, name, pos) in wanted {
            let needs_new = match self.ports.get(&key) {
                Some(existing) => existing.name != name || existing.position != pos,
                None => true,
            };
            if !needs_new {
                continue;
            }
            // A changed port is replaced after the new snapshot no longer
            // references the old one.
            if let Some(old) = self.ports.remove(&key) {
                self.stale_ports.push(old);
            }
            match self.filter.add_port(dir, &name, pos) {
                Ok(ptr) => {
                    debug!("added port {name}");
                    self.ports.insert(
                        key,
                        LocalPort {
                            ptr,
                            name,
                            position: pos,
                        },
                    );
                }
                Err(e) => error!("could not add port {name}: {e}"),
            }
        }
        // Ports whose strip/bus (or channel) vanished, or whose external
        // effects were switched off.
        let sounds = self.sounds_device.is_some();
        let keep = |key: &PortKey, state: &MixerState| match *key {
            PortKey::Strip(id, c) => state
                .strip(id)
                .is_some_and(|s| c < s.layout.channel_count()),
            PortKey::Bus(id, c) => state.bus(id).is_some_and(|b| c < b.layout.channel_count()),
            PortKey::ToEffects(owner, c) | PortKey::FromEffects(owner, c) => {
                // The engine has only the first; the return node keeps its
                // own.
                let (insert, channels) = match owner {
                    Owner::Strip(id) => match state.strip(id) {
                        Some(s) => (s.insert, s.layout.channel_count()),
                        None => return false,
                    },
                    Owner::Bus(id) => match state.bus(id) {
                        Some(b) => (b.insert, b.layout.channel_count()),
                        None => return false,
                    },
                };
                insert.enabled && c < channels
            }
            PortKey::Sounds(_) => sounds,
        };
        let stale: Vec<PortKey> = self
            .ports
            .keys()
            .filter(|k| !keep(k, &self.state))
            .copied()
            .collect();
        for k in stale {
            if let Some(p) = self.ports.remove(&k) {
                self.stale_ports.push(p);
            }
        }
    }

    /// Remove the ports `ensure_ports` and `ensure_returns` retired.
    fn remove_stale_ports(&mut self) {
        for p in std::mem::take(&mut self.stale_ports) {
            debug!("removing port {}", p.name);
            // SAFETY: the port came from this filter and the snapshot that
            // dropped it was published in `publish_params` above.
            unsafe { self.filter.remove_port(p.ptr) };
        }
        self.remove_stale_return_ports();
    }

    /// Build a snapshot of `state` and hand it to the real-time thread.
    fn publish_params(&mut self) {
        let shared = self.filter.shared();
        let params = {
            let current = shared.params.load();
            let ports = PortMap {
                ports: &self.ports,
                handoffs: &self.handoffs,
                inserts: &self.inserts,
            };
            let mut params =
                build_rt_params(&self.state, self.options.solo, &ports, Some(&current));
            if let Some(p) = Arc::get_mut(&mut params) {
                p.sounds = self.sounds.clone();
                attach_record_taps(p, &self.state, &self.record_taps);
            }
            params
        };
        let old = shared.params.swap(params);
        self.old_params.push_back(old);
        while self.old_params.len() > OLD_SNAPSHOTS_KEPT {
            self.old_params.pop_front();
        }
        self.params_dirty = false;
    }

    /// Tell the daemon about devices, applications, system volumes and the
    /// default devices, when they changed.
    fn emit_devices_apps(&mut self) {
        let devices = self.graph.devices();
        if devices != self.last_devices {
            self.last_devices = devices.clone();
            (self.on_event)(EngineEvent::Devices(devices));
        }
        let apps = self.graph.apps(&self.app_volumes.borrow());
        if apps != self.last_apps {
            self.last_apps = apps.clone();
            (self.on_event)(EngineEvent::Apps(apps));
        }
        let system = self.system_volumes();
        if system != self.last_system_volumes {
            self.last_system_volumes = system.clone();
            (self.on_event)(EngineEvent::SystemVolumes(system));
        }
        let defaults = self.system_defaults();
        if defaults != self.last_defaults {
            self.last_defaults = defaults.clone();
            (self.on_event)(EngineEvent::SystemDefaults(defaults));
        }
    }

    /// Tell the daemon how the engine is doing, when that changed.
    fn emit_status(&mut self) {
        // Asking PipeWire for the node id also records it for `status`.
        self.filter.node_id();
        let status = self.filter.shared().status();
        if self.last_status.as_ref() != Some(&status) {
            self.last_status = Some(status.clone());
            (self.on_event)(EngineEvent::Status(status));
        }
    }
}
