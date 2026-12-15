//! Weir's virtual devices: a playback device for each virtual strip, which
//! applications choose as their output, and a microphone for each virtual
//! bus, which applications record from. Each strip and bus with external
//! effects on has two more: "to effects", a microphone the effects program
//! records from, and "from effects", a playback device it plays into.
//!
//! Each is a `support.null-audio-sink` adapter the runner creates and
//! destroys as strips and buses come and go. Renaming a strip or changing
//! its layout means remaking its device, so the applications playing into
//! it are noted first and moved back once the new one appears; the links
//! to external effects' devices are noted and made again the same way.

use super::{with_effects, Owner, Runner};
use crate::pw::{
    from_effects_node_name, to_effects_node_name, virtual_input_node_name, virtual_output_node_name,
};
use pipewire::node::Node;
use pipewire::properties::PropertiesBox;
use std::time::{Duration, Instant};
use tracing::{debug, error, info, warn};
use weir_protocol::{device_description, BusKind, ChannelPosition, Insert, StripId, StripKind};

/// How long to wait for a recreated device before giving up on moving its
/// applications back.
const PENDING_MOVE_TIMEOUT: Duration = Duration::from_secs(5);

/// Which of Weir's virtual devices: a virtual strip's or bus's own, or
/// one of the two a strip's or bus's external effects use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum DeviceKey {
    Own(Owner),
    ToEffects(Owner),
    FromEffects(Owner),
}

/// A virtual device this program created.
pub(super) struct VirtualNode {
    pub(super) proxy: Node,
    name: String,
    description: String,
    positions: Vec<ChannelPosition>,
}

/// An application to put back on its strip once the strip's device has been
/// recreated, which happens when the strip is renamed or its layout changes.
pub(super) struct PendingMove {
    app: u32,
    strip: StripId,
    /// The `object.serial` of the device's node before it was recreated,
    /// to wait for a new one. Not its id: PipeWire hands the old id straight
    /// to the new node.
    old_serial: Option<u64>,
    until: Instant,
}

/// A virtual device the mixer state calls for.
struct Wanted {
    key: DeviceKey,
    /// `node.name`, such as `weir.input.2`.
    name: String,
    /// What the system shows, such as "Music (Weir)".
    description: String,
    /// `Audio/Sink` for a strip or "from effects",
    /// `Audio/Source/Virtual` for a bus or "to effects".
    class: &'static str,
    positions: Vec<ChannelPosition>,
}

impl Runner {
    /// The virtual devices the mixer state calls for.
    fn wanted_devices(&self) -> Vec<Wanted> {
        let strips = self
            .state
            .strips
            .iter()
            .filter(|s| s.kind == StripKind::Virtual)
            .map(|s| Wanted {
                key: DeviceKey::Own(Owner::Strip(s.id)),
                name: virtual_input_node_name(s.id),
                description: device_description(&s.name),
                class: "Audio/Sink",
                positions: s.layout.positions(),
            });
        let buses = self
            .state
            .buses
            .iter()
            .filter(|b| b.kind == BusKind::Virtual)
            .map(|b| Wanted {
                key: DeviceKey::Own(Owner::Bus(b.id)),
                name: virtual_output_node_name(b.id),
                description: device_description(&b.name),
                class: "Audio/Source/Virtual",
                positions: b.layout.positions(),
            });
        let effects = with_effects(&self.state).into_iter().flat_map(|w| {
            let target = w.owner.target();
            let (to_effects, from_effects) = Insert::device_names(&w.name);
            [
                Wanted {
                    key: DeviceKey::ToEffects(w.owner),
                    name: to_effects_node_name(target),
                    description: to_effects,
                    class: "Audio/Source/Virtual",
                    positions: w.positions.clone(),
                },
                Wanted {
                    key: DeviceKey::FromEffects(w.owner),
                    name: from_effects_node_name(target),
                    description: from_effects,
                    class: "Audio/Sink",
                    positions: w.positions,
                },
            ]
        });
        strips.chain(buses).chain(effects).collect()
    }

    /// Create, remake or destroy virtual devices until there is exactly one
    /// for each virtual strip and bus, with its current name and layout.
    pub(super) fn ensure_virtual_nodes(&mut self) {
        let wanted = self.wanted_devices();
        let stale: Vec<DeviceKey> = self
            .virtual_nodes
            .keys()
            .filter(|k| !wanted.iter().any(|w| w.key == **k))
            .copied()
            .collect();
        for k in stale {
            if let Some(n) = self.virtual_nodes.remove(&k) {
                info!("destroying virtual device {}", n.name);
                let _ = self.core.destroy_object(n.proxy);
            }
        }
        for w in wanted {
            let up_to_date = self.virtual_nodes.get(&w.key).is_some_and(|n| {
                n.name == w.name && n.description == w.description && n.positions == w.positions
            });
            if up_to_date {
                continue;
            }
            if let Some(n) = self.virtual_nodes.remove(&w.key) {
                info!(
                    "recreating virtual device {} ({} -> {})",
                    n.name, n.description, w.description
                );
                match w.key {
                    DeviceKey::Own(Owner::Strip(id)) => self.move_back_later(id, &n.name),
                    DeviceKey::ToEffects(_) | DeviceKey::FromEffects(_) => {
                        self.relink_later(&n.name)
                    }
                    DeviceKey::Own(Owner::Bus(_)) => {}
                }
                let _ = self.core.destroy_object(n.proxy);
            }
            self.create_device(w);
        }
    }

    /// Note every application playing into strip `id`, whose device `name`
    /// is about to be remade: they would drop to the default output with
    /// it, so they go back once the new one is up.
    fn move_back_later(&mut self, id: StripId, name: &str) {
        let old_serial = self.graph.node_by_name(name).and_then(|g| g.serial);
        for a in self.last_apps.iter().filter(|a| a.strip == Some(id)) {
            debug!("will move app {} back onto strip {id}", a.id);
            self.pending_moves.push(PendingMove {
                app: a.id,
                strip: id,
                old_serial,
                until: Instant::now() + PENDING_MOVE_TIMEOUT,
            });
        }
    }

    /// Ask PipeWire for the device `w` describes.
    fn create_device(&mut self, w: Wanted) {
        let positions: Vec<&str> = w.positions.iter().map(|p| p.as_str()).collect();
        let mut props = PropertiesBox::new();
        props.insert("factory.name", "support.null-audio-sink");
        props.insert("node.name", w.name.as_str());
        props.insert("node.description", w.description.as_str());
        props.insert("node.nick", w.description.as_str());
        props.insert("media.class", w.class);
        props.insert("audio.channels", w.positions.len().to_string());
        props.insert("audio.position", format!("[ {} ]", positions.join(" ")));
        props.insert("monitor.channel-volumes", "true");
        props.insert("node.virtual", "true");
        props.insert("object.linger", "false");
        match self.core.create_object::<Node>("adapter", &props) {
            Ok(proxy) => {
                info!(
                    "created virtual device {} ({}, {})",
                    w.name, w.description, w.class
                );
                self.virtual_nodes.insert(
                    w.key,
                    VirtualNode {
                        proxy,
                        name: w.name,
                        description: w.description,
                        positions: w.positions,
                    },
                );
            }
            Err(e) => error!("could not create virtual device {}: {e}", w.name),
        }
    }

    /// Move applications back onto recreated devices that have now appeared.
    pub(super) fn finish_pending_moves(&mut self) {
        if self.pending_moves.is_empty() {
            return;
        }
        let now = Instant::now();
        let mut waiting = Vec::new();
        for m in std::mem::take(&mut self.pending_moves) {
            if now > m.until {
                warn!(
                    "gave up moving app {} back to strip {}: its device did not come back",
                    m.app, m.strip
                );
                continue;
            }
            let name = virtual_input_node_name(m.strip);
            let ready = self
                .graph
                .node_by_name(&name)
                .is_some_and(|n| n.serial.is_some() && n.serial != m.old_serial);
            if ready {
                self.move_app(m.app, Some(m.strip));
            } else {
                waiting.push(m);
            }
        }
        self.pending_moves = waiting;
    }
}
