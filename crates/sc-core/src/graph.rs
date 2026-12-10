use crate::behavior::{BehaviorRuntime, RenderEffect};
use crate::signal::{resolve_signals, SignalEvent};
use sc_schema::{
    Catalog, ModuleKind, ModuleManifest, PortGender, PortRole, RouteDef,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PortAddr {
    pub instance_id: String,
    pub port_id: String,
}

impl PortAddr {
    pub fn new(instance_id: impl Into<String>, port_id: impl Into<String>) -> Self {
        Self {
            instance_id: instance_id.into(),
            port_id: port_id.into(),
        }
    }
}

impl fmt::Display for PortAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.instance_id, self.port_id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortState {
    Disconnected,
    Connected,
    LinkUp,
}

#[derive(Debug, Clone)]
pub struct RuntimePort {
    pub id: String,
    pub connector: String,
    pub gender: PortGender,
    pub role: PortRole,
    pub requires_state: Option<String>,
    pub state: PortState,
}

#[derive(Debug, Clone)]
pub struct ModuleInstance {
    pub id: String,
    pub module_id: String,
    pub kind: ModuleKind,
    pub current_state: String,
    pub powered: bool,
    pub vars: BTreeMap<String, Value>,
    pub ports: BTreeMap<String, RuntimePort>,
    pub routes: Vec<RouteDef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    pub plug: PortAddr,
    pub socket: PortAddr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectError {
    InstanceNotFound(String),
    PortNotFound(PortAddr),
    GenderMismatch {
        a: PortGender,
        b: PortGender,
    },
    ConnectorMismatch {
        plug_connector: String,
        socket_connector: String,
    },
    PortAlreadyOccupied(PortAddr),
    SameInstance(String),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InstanceNotFound(id) => write!(f, "Instance '{}' tidak ditemukan", id),
            Self::PortNotFound(addr) => write!(f, "Port '{}' tidak ditemukan", addr),
            Self::GenderMismatch { a, b } => {
                write!(f, "Gender port tidak cocok ({:?} tidak bisa ke {:?})", a, b)
            }
            Self::ConnectorMismatch {
                plug_connector,
                socket_connector,
            } => write!(
                f,
                "Tipe konektor tidak kompatibel ('{}' vs '{}')",
                plug_connector, socket_connector
            ),
            Self::PortAlreadyOccupied(addr) => {
                write!(f, "Port '{}' sudah terpasang kabel lain", addr)
            }
            Self::SameInstance(id) => {
                write!(f, "Tidak bisa menghubungkan instance '{}' ke dirinya sendiri", id)
            }
        }
    }
}

pub struct CoreWorld {
    pub catalog: Catalog,
    pub manifests: BTreeMap<String, ModuleManifest>,
    pub instances: BTreeMap<String, ModuleInstance>,
    pub connections: Vec<Connection>,
    pub behavior: BehaviorRuntime,
}

impl CoreWorld {
    pub fn new(catalog: Catalog) -> Self {
        Self {
            catalog,
            manifests: BTreeMap::new(),
            instances: BTreeMap::new(),
            connections: Vec::new(),
            behavior: BehaviorRuntime::new(),
        }
    }

    pub fn register_manifest(&mut self, manifest: ModuleManifest) {
        self.manifests.insert(manifest.id.clone(), manifest);
    }

    pub fn spawn(&mut self, instance_id: impl Into<String>, module_id: &str) -> Result<(), ConnectError> {
        let instance_id = instance_id.into();
        let manifest = self
            .manifests
            .get(module_id)
            .ok_or_else(|| ConnectError::InstanceNotFound(module_id.to_string()))?;

        let mut ports = BTreeMap::new();
        for p in &manifest.ports {
            ports.insert(
                p.id.clone(),
                RuntimePort {
                    id: p.id.clone(),
                    connector: p.connector.clone(),
                    gender: p.gender,
                    role: p.role,
                    requires_state: p.requires_state.clone(),
                    state: PortState::Disconnected,
                },
            );
        }

        // Untuk kabel, ends[0] dan ends[1] menjadi port plug ("end_a", "end_b" atau end.id)
        if manifest.kind == ModuleKind::Cable {
            for (idx, end) in manifest.ends.iter().enumerate() {
                let default_id = if idx == 0 { "end_a" } else { "end_b" };
                let pid = end.id.clone().unwrap_or_else(|| default_id.to_string());
                ports.insert(
                    pid.clone(),
                    RuntimePort {
                        id: pid,
                        connector: end.connector.clone(),
                        gender: end.gender,
                        role: PortRole::Peer,
                        requires_state: None,
                        state: PortState::Disconnected,
                    },
                );
            }
        }

        let (initial_state, vars) = match &manifest.behavior {
            Some(b) => (b.initial.clone(), b.vars.clone()),
            None => (
                if manifest.kind == ModuleKind::Utility {
                    "on".to_string()
                } else {
                    "off".to_string()
                },
                BTreeMap::new(),
            ),
        };

        let powered = manifest.kind == ModuleKind::Utility || initial_state != "off";

        self.instances.insert(
            instance_id.clone(),
            ModuleInstance {
                id: instance_id,
                module_id: manifest.id.clone(),
                kind: manifest.kind,
                current_state: initial_state,
                powered,
                vars,
                ports,
                routes: manifest.routes.clone(),
            },
        );

        Ok(())
    }

    /// Cek apakah dua port dapat dihubungkan tanpa mengubah state graf.
    pub fn can_connect(
        &self,
        a: &PortAddr,
        b: &PortAddr,
    ) -> Result<(PortAddr, PortAddr), ConnectError> {
        if a.instance_id == b.instance_id {
            return Err(ConnectError::SameInstance(a.instance_id.clone()));
        }

        let port_a = self
            .instances
            .get(&a.instance_id)
            .ok_or_else(|| ConnectError::InstanceNotFound(a.instance_id.clone()))?
            .ports
            .get(&a.port_id)
            .ok_or_else(|| ConnectError::PortNotFound(a.clone()))?;

        let port_b = self
            .instances
            .get(&b.instance_id)
            .ok_or_else(|| ConnectError::InstanceNotFound(b.instance_id.clone()))?
            .ports
            .get(&b.port_id)
            .ok_or_else(|| ConnectError::PortNotFound(b.clone()))?;

        // Cek gender berbeda: satu Plug, satu Socket
        let (plug_addr, plug_port, socket_addr, socket_port) = match (port_a.gender, port_b.gender) {
            (PortGender::Plug, PortGender::Socket) => (a.clone(), port_a, b.clone(), port_b),
            (PortGender::Socket, PortGender::Plug) => (b.clone(), port_b, a.clone(), port_a),
            (ga, gb) => return Err(ConnectError::GenderMismatch { a: ga, b: gb }),
        };

        // Cek kecocokan konektor di katalog
        let plug_def = self.catalog.find_connector(&plug_port.connector);
        let mates = plug_def.is_some_and(|def| def.mates_with == socket_port.connector);
        if !mates {
            return Err(ConnectError::ConnectorMismatch {
                plug_connector: plug_port.connector.clone(),
                socket_connector: socket_port.connector.clone(),
            });
        }

        // Satu socket = satu plug; satu plug = satu socket
        for conn in &self.connections {
            if conn.plug == plug_addr {
                return Err(ConnectError::PortAlreadyOccupied(plug_addr));
            }
            if conn.socket == socket_addr {
                return Err(ConnectError::PortAlreadyOccupied(socket_addr));
            }
        }

        Ok((plug_addr, socket_addr))
    }

    pub fn connect(&mut self, a: PortAddr, b: PortAddr) -> Result<Vec<SignalEvent>, ConnectError> {
        let (plug_addr, socket_addr) = self.can_connect(&a, &b)?;

        self.connections.push(Connection {
            plug: plug_addr,
            socket: socket_addr,
        });

        Ok(self.resolve())
    }

    pub fn disconnect(&mut self, addr: &PortAddr) -> Vec<SignalEvent> {
        let before = self.connections.len();
        self.connections
            .retain(|c| &c.plug != addr && &c.socket != addr);
        if self.connections.len() == before {
            return Vec::new();
        }
        self.resolve()
    }

    pub fn set_state(&mut self, instance_id: &str, new_state: &str) -> Vec<SignalEvent> {
        if let Some(inst) = self.instances.get_mut(instance_id) {
            inst.current_state = new_state.to_string();
            inst.powered = inst.kind == ModuleKind::Utility || new_state != "off";
        }
        self.resolve()
    }

    pub fn resolve(&mut self) -> Vec<SignalEvent> {
        let mut all_events = Vec::new();
        loop {
            let events = resolve_signals(&self.catalog, &mut self.instances, &self.connections);
            if events.is_empty() {
                break;
            }
            all_events.extend(events.iter().cloned());

            let mut any_state_changed = false;
            for ev in &events {
                let sig_event = if ev.old_state == PortState::LinkUp && ev.new_state != PortState::LinkUp {
                    Some(format!("signal.lost:{}", ev.port_id))
                } else if ev.old_state != PortState::LinkUp && ev.new_state == PortState::LinkUp {
                    Some(format!("signal.up:{}", ev.port_id))
                } else {
                    None
                };

                if let Some(ev_name) = sig_event {
                    if let Some(inst) = self.instances.get_mut(&ev.instance_id) {
                        if let Some(b_def) = self
                            .manifests
                            .get(&inst.module_id)
                            .and_then(|m| m.behavior.as_ref())
                        {
                            let (changed, _) =
                                self.behavior.dispatch_event(inst, b_def, &ev_name);
                            any_state_changed |= changed;
                        }
                    }
                }
            }

            if !any_state_changed {
                break;
            }
        }
        all_events
    }

    pub fn dispatch_ui_event(&mut self, instance_id: &str, event: &str) -> Vec<RenderEffect> {
        let Some(inst) = self.instances.get_mut(instance_id) else {
            return Vec::new();
        };
        let Some(b_def) = self
            .manifests
            .get(&inst.module_id)
            .and_then(|m| m.behavior.as_ref())
        else {
            return Vec::new();
        };

        let (changed, effects) = self.behavior.dispatch_event(inst, b_def, event);
        if changed {
            self.resolve();
        }
        effects
    }

    pub fn step(&mut self, dt: f64) -> Vec<RenderEffect> {
        let mut any_changed = false;
        let mut all_effects = Vec::new();

        for inst in self.instances.values_mut() {
            if let Some(b_def) = self
                .manifests
                .get(&inst.module_id)
                .and_then(|m| m.behavior.as_ref())
            {
                let (changed, effects) = self.behavior.tick_timers(inst, b_def, dt);
                any_changed |= changed;
                all_effects.extend(effects);
            }
        }

        if any_changed {
            self.resolve();
        }
        all_effects
    }

    pub fn port_state(&self, instance_id: &str, port_id: &str) -> Option<PortState> {
        self.instances
            .get(instance_id)
            .and_then(|i| i.ports.get(port_id))
            .map(|p| p.state)
    }
}
