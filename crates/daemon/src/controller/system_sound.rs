//! The system's side of sound that Weir also offers: which device is the
//! system's default output and microphone, and the system volume of
//! Weir's own devices. Both belong to the system, so they are not part of
//! the mixer: no undo, no scenes, nothing saved by Weir. Weir changes them
//! only when asked; the desktop and its volume keys change them too.

use super::handlers::unknown;
use super::Controller;
use serde_json::Value;
use weir_engine::{virtual_input_node_name, virtual_output_node_name};
use weir_protocol::crash::Locked;
use weir_protocol::*;

impl Controller {
    pub(super) fn set_default_output(&self, p: DefaultOutputParams) -> Result<Value, RpcError> {
        let device = {
            let inner = self.inner.locked();
            match (p.strip, p.device) {
                (Some(id), None) => {
                    let s = inner.mixer.strip(id).ok_or_else(|| unknown("strip", id))?;
                    if s.kind != StripKind::Virtual {
                        return Err(RpcError::application(format!(
                            "'{}' is a hardware strip: only a virtual strip can be where \
                             applications play",
                            s.name
                        )));
                    }
                    virtual_input_node_name(id)
                }
                (None, Some(name)) => {
                    known_device(&inner.devices, &name, DeviceKind::Sink, "playback device")?;
                    name
                }
                _ => return Err(RpcError::invalid_params("give either strip or device")),
            }
        };
        self.set_default(false, device)
    }

    pub(super) fn set_default_input(&self, p: DefaultInputParams) -> Result<Value, RpcError> {
        let device = {
            let inner = self.inner.locked();
            match (p.bus, p.device) {
                (Some(id), None) => {
                    let b = inner.mixer.bus(id).ok_or_else(|| unknown("bus", id))?;
                    if b.kind != BusKind::Virtual {
                        return Err(RpcError::application(format!(
                            "'{}' is a hardware bus: only a virtual bus can be what \
                             applications listen to",
                            b.name
                        )));
                    }
                    virtual_output_node_name(id)
                }
                (None, Some(name)) => {
                    known_device(&inner.devices, &name, DeviceKind::Source, "input device")?;
                    name
                }
                _ => return Err(RpcError::invalid_params("give either bus or device")),
            }
        };
        self.set_default(true, device)
    }

    fn set_default(&self, input: bool, device: String) -> Result<Value, RpcError> {
        self.engine()
            .ok_or_else(|| RpcError::engine("engine disabled"))?
            .set_default(input, device)
            .map_err(|e| RpcError::engine(e.to_string()))?;
        Ok(Value::Null)
    }

    pub(super) fn set_system_volume(&self, p: SystemVolumeParams) -> Result<Value, RpcError> {
        if p.percent.is_some() && p.volume_db.is_some() {
            return Err(RpcError::invalid_params(
                "give percent or volume_db, not both",
            ));
        }
        if p.percent.is_none()
            && p.volume_db.is_none()
            && p.percent_delta.is_none()
            && p.mute.is_none()
        {
            return Err(RpcError::invalid_params(
                "set percent, volume_db, percent_delta or mute",
            ));
        }
        let (target, now) = {
            let inner = self.inner.locked();
            let (target, name, virtual_, now) = match (p.strip, p.bus) {
                (Some(id), None) => {
                    let s = inner.mixer.strip(id).ok_or_else(|| unknown("strip", id))?;
                    let now = inner.system_volumes.strips.get(&id).copied();
                    (
                        StripOrBus::Strip(id),
                        s.name.clone(),
                        s.kind == StripKind::Virtual,
                        now,
                    )
                }
                (None, Some(id)) => {
                    let b = inner.mixer.bus(id).ok_or_else(|| unknown("bus", id))?;
                    let now = inner.system_volumes.buses.get(&id).copied();
                    (
                        StripOrBus::Bus(id),
                        b.name.clone(),
                        b.kind == BusKind::Virtual,
                        now,
                    )
                }
                _ => return Err(RpcError::invalid_params("give either strip or bus")),
            };
            if !virtual_ {
                return Err(RpcError::application(format!(
                    "'{name}' plays on a device of its own: change its volume in the \
                     system's sound settings"
                )));
            }
            let now = now.ok_or_else(|| {
                RpcError::application(format!(
                    "the system has not shown a volume for '{name}' yet"
                ))
            })?;
            (target, now)
        };
        let volume_db = new_volume_db(now, p.percent, p.volume_db, p.percent_delta);
        let mute = p.mute.map(|f| f.apply(now.mute));
        self.engine()
            .ok_or_else(|| RpcError::engine("engine disabled"))?
            .set_system_volume(target, volume_db, mute)
            .map_err(|e| RpcError::engine(e.to_string()))?;
        Ok(Value::Null)
    }
}

/// Whether the devices list has `name` going the right way.
fn known_device(
    devices: &[DeviceInfo],
    name: &str,
    kind: DeviceKind,
    word: &str,
) -> Result<(), RpcError> {
    // Monitors are listed with inputs, for hardware strips to record what
    // a device plays; the system's microphone is never one of them.
    let found = devices
        .iter()
        .any(|d| d.name == name && d.kind == kind && !d.name.ends_with(".monitor"));
    if found {
        Ok(())
    } else {
        Err(RpcError::application(format!(
            "no {word} called '{name}' is plugged in"
        )))
    }
}

/// The new volume in dB, from what is set now and what was asked: a
/// percentage or a level, then a step in percentage points. None when only
/// the mute changes.
fn new_volume_db(
    now: SystemVolume,
    percent: Option<f32>,
    volume_db: Option<f32>,
    percent_delta: Option<f32>,
) -> Option<f32> {
    let base = match (percent, volume_db) {
        (Some(p), _) => Some(p),
        (None, Some(db)) => Some(
            SystemVolume {
                volume_db: db,
                mute: false,
            }
            .percent(),
        ),
        (None, None) => percent_delta.map(|_| now.percent()),
    }?;
    let wanted = (base + percent_delta.unwrap_or(0.0)).clamp(0.0, 100.0);
    Some(SystemVolume::db_of_percent(wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(percent: f32) -> SystemVolume {
        SystemVolume {
            volume_db: SystemVolume::db_of_percent(percent),
            mute: false,
        }
    }

    fn percent_of(db: Option<f32>) -> f32 {
        SystemVolume {
            volume_db: db.expect("a volume"),
            mute: false,
        }
        .percent()
    }

    #[test]
    fn volumes_are_worked_out_on_the_systems_scale() {
        let now = at(70.0);
        assert!((percent_of(new_volume_db(now, Some(40.0), None, None)) - 40.0).abs() < 0.1);
        assert!((percent_of(new_volume_db(now, None, None, Some(-10.0))) - 60.0).abs() < 0.1);
        assert!((percent_of(new_volume_db(now, Some(95.0), None, Some(10.0))) - 100.0).abs() < 0.1);
        assert_eq!(new_volume_db(now, None, Some(0.0), None), Some(0.0));
        // Above 100% is not offered; below 0 is silence.
        assert_eq!(new_volume_db(now, None, Some(6.0), None), Some(0.0));
        assert_eq!(
            new_volume_db(now, Some(-5.0), None, None),
            Some(METER_FLOOR_DB)
        );
        // Low volumes stay what they are, below the faders' -60 dB.
        assert!((percent_of(new_volume_db(now, Some(4.0), None, None)) - 4.0).abs() < 0.1);
        assert_eq!(new_volume_db(now, None, None, None), None);
    }
}
