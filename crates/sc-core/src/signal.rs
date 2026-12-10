use crate::graph::{Connection, ModuleInstance, PortAddr, PortState};
use sc_schema::{Catalog, ModuleKind, PortGender, PortRole};
use std::collections::{BTreeMap, HashSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalEvent {
    pub instance_id: String,
    pub port_id: String,
    pub old_state: PortState,
    pub new_state: PortState,
}

fn port_supports_signal(catalog: &Catalog, connector: &str, prefix: &str) -> bool {
    catalog
        .find_connector(connector)
        .is_some_and(|c| c.signals.iter().any(|s| s == prefix || s.starts_with(prefix)))
}

fn port_active_by_state(inst: &ModuleInstance, port_id: &str) -> bool {
    let Some(port) = inst.ports.get(port_id) else {
        return false;
    };
    match &port.requires_state {
        Some(req) => &inst.current_state == req,
        None => true,
    }
}

pub fn resolve_signals(
    catalog: &Catalog,
    instances: &mut BTreeMap<String, ModuleInstance>,
    connections: &[Connection],
) -> Vec<SignalEvent> {
    // Simpan state lama untuk diff
    let mut old_states: BTreeMap<PortAddr, PortState> = BTreeMap::new();
    for (inst_id, inst) in instances.iter() {
        for (port_id, port) in &inst.ports {
            old_states.insert(PortAddr::new(inst_id, port_id), port.state);
        }
    }

    // Peta koneksi 1-on-1 (plug <-> socket)
    let mut link_map: BTreeMap<PortAddr, PortAddr> = BTreeMap::new();
    for c in connections {
        link_map.insert(c.plug.clone(), c.socket.clone());
        link_map.insert(c.socket.clone(), c.plug.clone());
    }

    // Awal: Connected jika ada di link_map, selain itu Disconnected
    let mut new_states: BTreeMap<PortAddr, PortState> = BTreeMap::new();
    for addr in old_states.keys() {
        let st = if link_map.contains_key(addr) {
            PortState::Connected
        } else {
            PortState::Disconnected
        };
        new_states.insert(addr.clone(), st);
    }

    // 1. Propagasi POWER (power:ac, power:dc)
    // Kumpulkan semua source yang powered
    let mut queue: VecDeque<PortAddr> = VecDeque::new();
    let mut visited: HashSet<PortAddr> = HashSet::new();

    for (inst_id, inst) in instances.iter() {
        if !inst.powered {
            continue;
        }
        for (port_id, port) in &inst.ports {
            if port.role == PortRole::Source
                && port_supports_signal(catalog, &port.connector, "power:")
                && port_active_by_state(inst, port_id)
            {
                let addr = PortAddr::new(inst_id, port_id);
                if visited.insert(addr.clone()) {
                    queue.push_back(addr);
                }
            }
        }
    }

    while let Some(curr) = queue.pop_front() {
        // Jika port ini terhubung ke sisi lain via kabel
        if let Some(peer) = link_map.get(&curr) {
            if visited.insert(peer.clone()) {
                queue.push_back(peer.clone());
            }
        }

        // Jika berada di dalam cable module, teruskan ke ujung lain kabel
        if let Some(inst) = instances.get(&curr.instance_id) {
            if inst.kind == ModuleKind::Cable {
                for other_pid in inst.ports.keys() {
                    if other_pid != &curr.port_id {
                        let other = PortAddr::new(&curr.instance_id, other_pid);
                        if visited.insert(other.clone()) {
                            queue.push_back(other);
                        }
                    }
                }
            } else {
                // Propagasi melalui routes yang dideklarasikan module (mis. power strip / PSU chain)
                for route in &inst.routes {
                    if route.from == curr.port_id {
                        let target = PortAddr::new(&curr.instance_id, &route.to);
                        if inst.ports.contains_key(&route.to) && visited.insert(target.clone()) {
                            queue.push_back(target);
                        }
                    }
                }
            }
        }
    }

    // Semua port power yang terhubung & terjangkau sumber daya menjadi LinkUp
    for addr in &visited {
        if link_map.contains_key(addr) {
            if let Some(inst) = instances.get(&addr.instance_id) {
                if let Some(port) = inst.ports.get(&addr.port_id) {
                    if port_supports_signal(catalog, &port.connector, "power:") {
                        new_states.insert(addr.clone(), PortState::LinkUp);
                    }
                }
            }
        }
    }

    // 2. Propagasi USB & Network melalui kabel
    // Telusuri dari tiap socket module ke socket module seberang melalui cable
    let socket_addrs: Vec<PortAddr> = instances
        .iter()
        .flat_map(|(iid, inst)| {
            inst.ports
                .iter()
                .filter(|(_, p)| p.gender == PortGender::Socket)
                .map(move |(pid, _)| PortAddr::new(iid, pid))
        })
        .collect();

    for addr_a in &socket_addrs {
        let Some(addr_b) = trace_other_module_socket(addr_a, instances, &link_map) else {
            continue;
        };
        let (inst_a, port_a) = match (
            instances.get(&addr_a.instance_id),
            instances
                .get(&addr_a.instance_id)
                .and_then(|i| i.ports.get(&addr_a.port_id)),
        ) {
            (Some(i), Some(p)) => (i, p),
            _ => continue,
        };
        let (inst_b, port_b) = match (
            instances.get(&addr_b.instance_id),
            instances
                .get(&addr_b.instance_id)
                .and_then(|i| i.ports.get(&addr_b.port_id)),
        ) {
            (Some(i), Some(p)) => (i, p),
            _ => continue,
        };

        let active_a = port_active_by_state(inst_a, &addr_a.port_id);
        let active_b = port_active_by_state(inst_b, &addr_b.port_id);
        if !active_a || !active_b {
            continue;
        }

        // Aturan USB: satu ujung host, satu ujung device; host harus powered
        let is_usb = port_supports_signal(catalog, &port_a.connector, "usb")
            && port_supports_signal(catalog, &port_b.connector, "usb");
        if is_usb {
            let usb_ok = match (port_a.role, port_b.role) {
                (PortRole::Host, PortRole::Device) => inst_a.powered,
                (PortRole::Device, PortRole::Host) => inst_b.powered,
                _ => false,
            };
            if usb_ok {
                new_states.insert(addr_a.clone(), PortState::LinkUp);
                new_states.insert(addr_b.clone(), PortState::LinkUp);
                mark_cable_between(addr_a, &addr_b, instances, &link_map, &mut new_states);
            }
        }

        // Aturan Network: dua ujung peer; kedua module harus powered
        let is_net = port_supports_signal(catalog, &port_a.connector, "network")
            && port_supports_signal(catalog, &port_b.connector, "network");
        if is_net
            && port_a.role == PortRole::Peer
            && port_b.role == PortRole::Peer
            && inst_a.powered
            && inst_b.powered
        {
            new_states.insert(addr_a.clone(), PortState::LinkUp);
            new_states.insert(addr_b.clone(), PortState::LinkUp);
            mark_cable_between(addr_a, &addr_b, instances, &link_map, &mut new_states);
        }
    }

    // Terapkan hasil ke instances & kumpulkan SignalEvent
    let mut events = Vec::new();
    for (addr, new_st) in new_states {
        let old_st = *old_states.get(&addr).unwrap_or(&PortState::Disconnected);
        if let Some(inst) = instances.get_mut(&addr.instance_id) {
            if let Some(port) = inst.ports.get_mut(&addr.port_id) {
                port.state = new_st;
            }
        }
        if old_st != new_st {
            events.push(SignalEvent {
                instance_id: addr.instance_id,
                port_id: addr.port_id,
                old_state: old_st,
                new_state: new_st,
            });
        }
    }

    events
}

fn trace_other_module_socket(
    start: &PortAddr,
    instances: &BTreeMap<String, ModuleInstance>,
    link_map: &BTreeMap<PortAddr, PortAddr>,
) -> Option<PortAddr> {
    let plug_near = link_map.get(start)?;
    let cable_inst = instances.get(&plug_near.instance_id)?;
    if cable_inst.kind != ModuleKind::Cable {
        return None;
    }
    let other_end_id = cable_inst
        .ports
        .keys()
        .find(|pid| *pid != &plug_near.port_id)?;
    let plug_far = PortAddr::new(&cable_inst.id, other_end_id);
    let target_socket = link_map.get(&plug_far)?;
    Some(target_socket.clone())
}

fn mark_cable_between(
    addr_a: &PortAddr,
    addr_b: &PortAddr,
    instances: &BTreeMap<String, ModuleInstance>,
    link_map: &BTreeMap<PortAddr, PortAddr>,
    new_states: &mut BTreeMap<PortAddr, PortState>,
) {
    if let Some(plug_a) = link_map.get(addr_a) {
        if instances
            .get(&plug_a.instance_id)
            .is_some_and(|i| i.kind == ModuleKind::Cable)
        {
            new_states.insert(plug_a.clone(), PortState::LinkUp);
        }
    }
    if let Some(plug_b) = link_map.get(addr_b) {
        if instances
            .get(&plug_b.instance_id)
            .is_some_and(|i| i.kind == ModuleKind::Cable)
        {
            new_states.insert(plug_b.clone(), PortState::LinkUp);
        }
    }
}
