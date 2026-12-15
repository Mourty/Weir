//! Application streams: following their own volumes (and the system
//! volumes of Weir's devices), setting those volumes, and moving streams
//! onto strips. Also the system's default output and microphone, which
//! live in the same metadata as streams' targets.

use super::Runner;
use crate::pw::engine::EngineCommand;
use crate::pw::{
    bus_of_virtual_output, strip_of_virtual_input, virtual_input_node_name,
    virtual_output_node_name, volume,
};
use libspa::param::ParamType;
use libspa::pod::Pod;
use pipewire::metadata::{Metadata, MetadataListener};
use pipewire::node::Node;
use pipewire::registry::GlobalObject;
use pipewire::spa::utils::dict::DictRef;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tracing::{debug, error, info, warn};
use weir_protocol::{
    db_to_linear, linear_to_db, BusKind, DefaultDevice, StripId, StripKind, StripOrBus,
    SystemDefaults, SystemVolume, SystemVolumes, GAIN_MAX_DB, GAIN_MIN_DB,
};

/// Where the session manager writes the default output and microphone it
/// settled on. The `configured` ones beside them are what was asked for,
/// which may be a device that is not there.
const DEFAULT_OUTPUT_KEY: &str = "default.audio.sink";
const DEFAULT_INPUT_KEY: &str = "default.audio.source";
/// Where a request for a default goes. The session manager remembers it,
/// and comes back to that device whenever it is there.
const CHOSEN_OUTPUT_KEY: &str = "default.configured.audio.sink";
const CHOSEN_INPUT_KEY: &str = "default.configured.audio.source";

/// How long after letting go of a stream a target set for it by someone
/// else is taken as the session manager putting it back.
const LET_GO_WATCH: Duration = Duration::from_secs(5);

/// Application streams just let go of (their target set to "-1").
///
/// A stream that has just appeared may be let go of before the session
/// manager has put it where it remembers: it then sets its own target
/// (`target.node` in WirePlumber 0.4, `target.object` in 0.5) and saves
/// that place again, and in 0.5 also moves the stream there. So when a
/// target for such a stream shows up within [`LET_GO_WATCH`], that same key
/// is set to "-1", which leaves "-1" as the last word, both for where it
/// plays and for what is saved. The same key, because PipeWire says
/// nothing about a value set to what it already is, and the session
/// manager only saves what it hears about.
#[derive(Debug, Default)]
pub(super) struct LettingGo {
    since: HashMap<u32, Instant>,
    /// Let go of these again, from the command loop: the stream and the
    /// key the session manager set.
    again: Vec<(u32, &'static str)>,
}

impl LettingGo {
    /// Take in one change of the metadata; true when a stream needs letting
    /// go of again.
    fn take(&mut self, subject: u32, key: Option<&str>, value: Option<&str>) -> bool {
        let now = Instant::now();
        self.since
            .retain(|_, t| now.duration_since(*t) < LET_GO_WATCH);
        let key = match key {
            Some("target.object") => "target.object",
            Some("target.node") => "target.node",
            _ => return false,
        };
        let placed = value.is_some_and(|v| v != "-1");
        // Once only: a person moving it right afterwards wins.
        if placed && self.since.remove(&subject).is_some() {
            self.again.push((subject, key));
            return true;
        }
        false
    }
}

/// The default output and microphone, by `node.name`, as the metadata says.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct DefaultNames {
    output: Option<String>,
    input: Option<String>,
}

impl DefaultNames {
    /// Take in one change of the metadata: subject 0 is the whole system.
    /// A missing key means every property went.
    fn take(&mut self, subject: u32, key: Option<&str>, value: Option<&str>) -> bool {
        if subject != 0 {
            return false;
        }
        let slot = match key {
            Some(DEFAULT_OUTPUT_KEY) => &mut self.output,
            Some(DEFAULT_INPUT_KEY) => &mut self.input,
            Some(_) => return false,
            None => {
                let changed = *self != Self::default();
                *self = Self::default();
                return changed;
            }
        };
        let name = value.and_then(name_in);
        let changed = *slot != name;
        *slot = name;
        changed
    }
}

/// The device name in a default's value, `{ "name": "alsa_output.x" }`.
fn name_in(value: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(value).ok()?;
    v.get("name")?.as_str().map(str::to_string)
}

/// The value a default is written as.
fn default_value(device: &str) -> String {
    serde_json::json!({ "name": device }).to_string()
}

impl Runner {
    /// Bind a node and follow its volume: an application stream's, for its
    /// slider, or one of Weir's devices', to show what the system set.
    pub(super) fn watch_volume<P: AsRef<DictRef>>(&mut self, obj: &GlobalObject<P>) {
        if self.app_nodes.contains_key(&obj.id) {
            return;
        }
        let node: Node = match self.registry.bind(obj) {
            Ok(n) => n,
            Err(e) => {
                warn!("could not bind node {}: {e}", obj.id);
                return;
            }
        };
        let id = obj.id;
        let volumes = self.app_volumes.clone();
        let tx = self.self_tx.clone();
        let listener = node
            .add_listener_local()
            .param(move |_seq, param_type, _index, _next, pod| {
                if param_type != ParamType::Props {
                    return;
                }
                let Some(parsed) = pod.and_then(|p| volume::parse_props(p.as_bytes())) else {
                    return;
                };
                let changed = volumes.borrow().get(&id) != Some(&parsed);
                if changed {
                    volumes.borrow_mut().insert(id, parsed);
                    // The runner may be busy right now; let the command
                    // loop tell the daemon.
                    let _ = tx.send(EngineCommand::AppsDirty);
                }
            })
            .register();
        node.subscribe_params(&[ParamType::Props]);
        self.app_nodes.insert(id, (node, listener));
    }

    /// The system volume of each of our virtual devices that reported one.
    pub(super) fn system_volumes(&self) -> SystemVolumes {
        let volumes = self.app_volumes.borrow();
        let mut out = SystemVolumes::default();
        for n in self.graph.nodes.values() {
            let Some(v) = volumes.get(&n.id) else {
                continue;
            };
            let Some(level) = v.level() else {
                continue;
            };
            let sv = SystemVolume {
                volume_db: linear_to_db(level),
                mute: v.mute,
            };
            if let Some(strip) = strip_of_virtual_input(&n.name) {
                out.strips.insert(strip, sv);
            } else if let Some(bus) = bus_of_virtual_output(&n.name) {
                out.buses.insert(bus, sv);
            }
        }
        out
    }

    /// Follow the default output and microphone in the `default` metadata.
    /// Also watches streams just let go of; see [`LettingGo`].
    pub(super) fn follow_defaults(&self, meta: &Metadata) -> MetadataListener {
        let defaults = self.defaults.clone();
        let letting_go = self.letting_go.clone();
        let tx = self.self_tx.clone();
        meta.add_listener_local()
            .property(move |subject, key, _type, value| {
                let changed = defaults.borrow_mut().take(subject, key, value);
                let again = letting_go.borrow_mut().take(subject, key, value);
                if changed || again {
                    // Tell the daemon from the command loop, outside this
                    // callback.
                    let _ = tx.send(EngineCommand::AppsDirty);
                }
                0
            })
            .register()
    }

    /// The default output and microphone, and the strip or bus each is the
    /// device of, when it is one of ours.
    pub(super) fn system_defaults(&self) -> SystemDefaults {
        let names = self.defaults.borrow();
        // Only a virtual strip or bus has a device of ours; a node that
        // merely looks like one belongs to nobody here.
        let device = |name: &Option<String>| {
            name.as_ref().map(|n| DefaultDevice {
                device: n.clone(),
                strip: strip_of_virtual_input(n).filter(|id| {
                    self.state
                        .strip(*id)
                        .is_some_and(|s| s.kind == StripKind::Virtual)
                }),
                bus: bus_of_virtual_output(n).filter(|id| {
                    self.state
                        .bus(*id)
                        .is_some_and(|b| b.kind == BusKind::Virtual)
                }),
            })
        };
        SystemDefaults {
            output: device(&names.output),
            input: device(&names.input),
        }
    }

    /// Ask for `device` to be the default output, or microphone when
    /// `input`. The session manager settles on it once it is there, and
    /// remembers it across restarts.
    pub(super) fn set_default(&mut self, input: bool, device: &str) {
        let Some(meta) = self.metadata.as_ref() else {
            warn!("cannot set the default device: default metadata not available");
            return;
        };
        let key = if input {
            CHOSEN_INPUT_KEY
        } else {
            CHOSEN_OUTPUT_KEY
        };
        info!("making {device} the system's {key}");
        meta.set_property(
            0,
            key,
            Some("Spa:String:JSON"),
            Some(&default_value(device)),
        );
    }

    /// Set the system volume of a virtual strip's or bus's own device, as
    /// the desktop's volume control does. Only ever when asked.
    pub(super) fn set_system_volume(
        &mut self,
        target: StripOrBus,
        volume_db: Option<f32>,
        mute: Option<bool>,
    ) {
        let name = match target {
            StripOrBus::Strip(id) => virtual_input_node_name(id),
            StripOrBus::Bus(id) => virtual_output_node_name(id),
        };
        let Some(id) = self.graph.node_by_name(&name).map(|n| n.id) else {
            warn!("cannot set the system volume of {name}: not in the graph");
            return;
        };
        let Some((node, _)) = self.app_nodes.get(&id) else {
            warn!("cannot set the system volume of {name}: not watched");
            return;
        };
        // Keep the balance between channels the system may have set: scale
        // them so the loudest lands on the new volume.
        let now = self
            .app_volumes
            .borrow()
            .get(&id)
            .map(|v| v.channel_volumes.clone())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| vec![1.0; 2]);
        let volumes = match volume_db {
            Some(db) => {
                // Not the faders' floor: the system's scale goes lower.
                let wanted = SystemVolume::linear_of_db(db);
                let loudest = now.iter().copied().fold(0.0f32, f32::max);
                if loudest > 0.0 {
                    now.iter().map(|v| v / loudest * wanted).collect()
                } else {
                    vec![wanted; now.len()]
                }
            }
            None => Vec::new(),
        };
        let Some(bytes) = volume::build_props(&volumes, mute) else {
            return;
        };
        let Some(pod) = Pod::from_bytes(&bytes) else {
            error!("built an invalid volume pod for {name}");
            return;
        };
        info!("setting the system volume of {name}: {volume_db:?} dB, mute {mute:?}");
        node.set_param(ParamType::Props, 0, pod);
    }

    /// Write a new volume onto an application stream.
    pub(super) fn set_app_volume(&mut self, app: u32, volume_db: Option<f32>, mute: Option<bool>) {
        // Our own devices are watched too, but their volume is set only by
        // `set_system_volume`.
        let is_app = self
            .graph
            .nodes
            .get(&app)
            .is_some_and(|n| n.media_class == "Stream/Output/Audio");
        let Some((node, _)) = self.app_nodes.get(&app).filter(|_| is_app) else {
            warn!("cannot set the volume of {app}: not a known application stream");
            return;
        };
        // Reuse the stream's own channel count so we do not change its shape.
        let channels = self
            .app_volumes
            .borrow()
            .get(&app)
            .map(|v| v.channel_volumes.len())
            .filter(|n| *n > 0)
            .unwrap_or(2);
        let volumes = match volume_db {
            Some(db) => vec![db_to_linear(db.clamp(GAIN_MIN_DB, GAIN_MAX_DB)); channels],
            None => Vec::new(),
        };
        let Some(bytes) = volume::build_props(&volumes, mute) else {
            return;
        };
        let Some(pod) = Pod::from_bytes(&bytes) else {
            error!("built an invalid volume pod for {app}");
            return;
        };
        debug!("setting volume of {app}: {volume_db:?} dB, mute {mute:?}");
        node.set_param(ParamType::Props, 0, pod);
    }

    /// Let go again of streams the session manager put back right after
    /// they were let go of.
    pub(super) fn let_go_again(&mut self) {
        let again = std::mem::take(&mut self.letting_go.borrow_mut().again);
        let Some(meta) = self.metadata.as_ref() else {
            return;
        };
        for (app, key) in again {
            if self.graph.nodes.contains_key(&app) {
                info!("the session manager put app {app} back ({key}); letting go of it again");
                meta.set_property(app, key, None, Some("-1"));
            }
        }
    }

    /// Point an application at one of our virtual inputs.
    ///
    /// The session manager reads `target.object` from the default metadata
    /// and resolves it against the target node's `object.serial`. Older
    /// WirePlumber releases also fall back to matching `node.name`, but newer
    /// ones do not, and an unresolvable target sends the application to the
    /// system default output instead. So send the serial, and only fall back
    /// to the name when the serial is somehow missing. The value is a plain
    /// string, not JSON: a quoted one matches nothing.
    ///
    /// With no strip, the target becomes "-1": no chosen place, so the
    /// stream follows the default output. WirePlumber (0.4 and 0.5) also
    /// saves every target set here as where that application goes from
    /// then on, and "-1" is how it forgets one.
    pub(super) fn move_app(&mut self, app: u32, strip: Option<StripId>) {
        let Some(meta) = self.metadata.as_ref() else {
            warn!("cannot move app {app}: default metadata not available");
            return;
        };
        if !self.graph.nodes.contains_key(&app) {
            warn!("cannot move app {app}: unknown node");
            return;
        }
        let Some(strip) = strip else {
            info!("letting app {app} play on the default output (target.object -1)");
            meta.set_property(app, "target.object", None, Some("-1"));
            self.letting_go
                .borrow_mut()
                .since
                .insert(app, Instant::now());
            return;
        };
        // Moved somewhere on purpose: no longer watched for being put back.
        self.letting_go.borrow_mut().since.remove(&app);
        let name = virtual_input_node_name(strip);
        let Some(node) = self.graph.node_by_name(&name) else {
            warn!("cannot move app {app}: {name} is not in the graph yet");
            return;
        };
        let target = match node.serial {
            Some(serial) => serial.to_string(),
            None => {
                warn!("{name} has no object.serial; falling back to its name");
                name.clone()
            }
        };
        info!("moving app {app} to {name} (target.object {target})");
        meta.set_property(app, "target.object", None, Some(&target));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_put_back_is_let_go_of_once_more() {
        let mut l = LettingGo::default();
        l.since.insert(52, Instant::now());
        // Our own "-1", and other streams and keys, change nothing.
        assert!(!l.take(52, Some("target.object"), Some("-1")));
        assert!(!l.take(53, Some("target.node"), Some("41")));
        assert!(!l.take(52, Some("media.title"), Some("x")));
        // The session manager restoring its place: once.
        assert!(l.take(52, Some("target.node"), Some("41")));
        assert_eq!(l.again, [(52, "target.node")]);
        assert!(!l.take(52, Some("target.object"), Some("77")));
        // Too late counts as someone moving it.
        l.since
            .insert(60, Instant::now() - LET_GO_WATCH - Duration::from_millis(1));
        assert!(!l.take(60, Some("target.object"), Some("77")));
    }

    #[test]
    fn defaults_follow_the_metadata() {
        let mut d = DefaultNames::default();
        assert!(d.take(
            0,
            Some(DEFAULT_OUTPUT_KEY),
            Some(r#"{"name":"weir.input.3"}"#)
        ));
        assert_eq!(d.output.as_deref(), Some("weir.input.3"));
        // The same value again changes nothing; another subject or key is
        // not ours.
        assert!(!d.take(
            0,
            Some(DEFAULT_OUTPUT_KEY),
            Some(r#"{ "name": "weir.input.3" }"#)
        ));
        assert!(!d.take(57, Some(DEFAULT_OUTPUT_KEY), Some(r#"{"name":"x"}"#)));
        assert!(!d.take(0, Some("target.object"), Some("12")));
        assert!(d.take(
            0,
            Some(DEFAULT_INPUT_KEY),
            Some(r#"{"name":"weir.output.2"}"#)
        ));
        assert_eq!(d.input.as_deref(), Some("weir.output.2"));
        // A removed key, then everything gone.
        assert!(d.take(0, Some(DEFAULT_OUTPUT_KEY), None));
        assert_eq!(d.output, None);
        assert!(d.take(0, None, None));
        assert_eq!(d, DefaultNames::default());
    }

    #[test]
    fn default_values_read_back() {
        let v = default_value("alsa_output.usb-Arctis \"7\"");
        assert_eq!(name_in(&v).as_deref(), Some("alsa_output.usb-Arctis \"7\""));
        assert_eq!(name_in("not json"), None);
    }
}
