use bevy::prelude::*;
use bevy::render::primitives::Aabb;
use sc_schema::PartDef;
use std::collections::{HashMap, HashSet};

/// State runtime untuk satu instance part (Hinge atau Press).
#[derive(Debug, Clone)]
pub struct PartRuntime {
    pub id: String,
    pub module_instance: String,
    pub def: PartDef,
    pub t: f32,
    pub target_t: f32,
}

impl PartRuntime {
    pub fn from_def(module_instance: impl Into<String>, def: PartDef) -> Self {
        let start = match &def {
            PartDef::Hinge { start, .. } => start.clamp(0.0, 1.0),
            PartDef::Press { .. } => 0.0,
        };
        Self {
            id: def.id().to_string(),
            module_instance: module_instance.into(),
            def,
            t: start,
            target_t: start,
        }
    }

    pub fn step(&mut self, dt: f32, reduced_motion: bool) {
        self.t = self.t.clamp(0.0, 1.0);
        self.target_t = self.target_t.clamp(0.0, 1.0);
        if reduced_motion {
            self.t = self.target_t;
            return;
        }
        let speed = match self.def {
            PartDef::Hinge { .. } => 8.0,
            PartDef::Press { .. } => 40.0,
        };
        let alpha = 1.0 - (-speed * dt.max(0.0)).exp();
        self.t = (self.t + (self.target_t - self.t) * alpha).clamp(0.0, 1.0);
    }

    pub fn compute_hinge_rotation(&self, rest_rot: Quat) -> Quat {
        match &self.def {
            PartDef::Hinge {
                axis,
                min_deg,
                max_deg,
                ..
            } => {
                let ax = Vec3::from_array(*axis).normalize_or(Vec3::X);
                let t = self.t.clamp(0.0, 1.0);
                let deg = min_deg + (max_deg - min_deg) * t;
                rest_rot * Quat::from_axis_angle(ax, deg.to_radians())
            }
            PartDef::Press { .. } => rest_rot,
        }
    }

    pub fn compute_press_translation(&self, rest_pos: Vec3) -> Vec3 {
        match &self.def {
            PartDef::Press { axis, travel_m, .. } => {
                let ax = Vec3::from_array(*axis).normalize_or(Vec3::NEG_Y);
                let t = self.t.clamp(0.0, 1.0);
                rest_pos + ax * (*travel_m) * t
            }
            PartDef::Hinge { .. } => rest_pos,
        }
    }
}

/// Terapkan ulang daftar parts (mis. saat hot-reload) sambil mempertahankan nilai `t` dan `target_t`
/// untuk hinge dengan `id` yang sama agar lid tidak menutup sendiri.
pub fn reapply_parts(
    existing: &[PartRuntime],
    module_instance: &str,
    new_defs: &[PartDef],
) -> Vec<PartRuntime> {
    let mut old_hinges: HashMap<&str, (f32, f32)> = HashMap::new();
    for p in existing {
        if p.module_instance == module_instance && matches!(p.def, PartDef::Hinge { .. }) {
            old_hinges.insert(p.id.as_str(), (p.t, p.target_t));
        }
    }
    new_defs
        .iter()
        .cloned()
        .map(|def| {
            let mut rt = PartRuntime::from_def(module_instance, def);
            if matches!(rt.def, PartDef::Hinge { .. }) {
                if let Some(&(old_t, old_target)) = old_hinges.get(rt.id.as_str()) {
                    rt.t = old_t.clamp(0.0, 1.0);
                    rt.target_t = old_target.clamp(0.0, 1.0);
                }
            }
            rt
        })
        .collect()
}

/// Kumpulkan hanya node TERLUAR yang namanya diawali `prefix` (berhenti turun ke anak begitu cocok).
pub fn find_outermost_prefix_nodes<'a, F, I>(
    roots: I,
    prefix: &str,
    mut get_name_and_children: F,
) -> Vec<(Entity, String)>
where
    I: IntoIterator<Item = Entity>,
    F: FnMut(Entity) -> Option<(&'a str, Vec<Entity>)>,
{
    let mut out = Vec::new();
    let mut stack: Vec<Entity> = roots.into_iter().collect();
    while let Some(ent) = stack.pop() {
        let Some((name, children)) = get_name_and_children(ent) else {
            continue;
        };
        if name.starts_with(prefix) {
            out.push((ent, name.to_string()));
            // Berhenti turun ke anak agar mesh multi-material di bawahnya tidak bergerak dua kali.
            continue;
        }
        for c in children {
            stack.push(c);
        }
    }
    out
}

#[derive(Component)]
pub struct PartNodeBinding {
    pub part_key: String, // "<module_instance>::<part_id>::<node_name>"
    pub part_id: String,
    pub module_instance: String,
    pub rest_pos: Vec3,
    pub rest_rot: Quat,
}

#[derive(Resource, Default)]
pub struct PartsState {
    pub runtimes: Vec<PartRuntime>,
    pub active_drag: Option<ActivePartDrag>,
    pub reduced_motion: bool,
    pub registered_modules: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct ActivePartDrag {
    pub part_key: String,
    pub part_id: String,
    pub module_instance: String,
    pub is_hinge: bool,
    pub start_cursor: Vec2,
    pub start_t: f32,
    pub moved_px: f32,
}

impl PartsState {
    pub fn is_dragging(&self) -> bool {
        self.active_drag.is_some()
    }

    pub fn part_t(&self, module_instance: &str, part_id: &str) -> Option<f32> {
        self.runtimes
            .iter()
            .find(|r| r.module_instance == module_instance && r.id == part_id)
            .map(|r| r.t)
    }

    pub fn sync_module_parts(&mut self, module_instance: &str, defs: &[PartDef]) {
        let updated = reapply_parts(&self.runtimes, module_instance, defs);
        self.runtimes
            .retain(|r| r.module_instance != module_instance);
        self.runtimes.extend(updated);
        self.registered_modules.insert(module_instance.to_string());
    }
}

pub struct PartsPlugin;

impl Plugin for PartsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PartsState>().add_systems(
            Update,
            (
                bind_part_nodes_system,
                parts_interaction_system,
                step_and_apply_parts_system,
                update_hinge_indicator_system,
            )
                .chain(),
        );
    }
}

#[derive(Component)]
struct HingeIndicatorBadge {
    module_instance: String,
    part_id: String,
}

fn update_hinge_indicator_system(
    mut commands: Commands,
    parts_state: Res<PartsState>,
    ui_vis: Res<crate::UiVisibilityState>,
    q_cam: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    q_bindings: Query<(&PartNodeBinding, &GlobalTransform)>,
    mut q_badges: Query<(
        &HingeIndicatorBadge,
        &mut Node,
        &Children,
    )>,
    mut q_texts: Query<&mut Text>,
) {
    let Ok((cam, cam_gt)) = q_cam.get_single() else {
        return;
    };

    // Spawn badge untuk hinge yang belum punya badge
    for rt in &parts_state.runtimes {
        if !matches!(rt.def, PartDef::Hinge { .. }) {
            continue;
        }
        let exists = q_badges
            .iter()
            .any(|(b, _, _)| b.module_instance == rt.module_instance && b.part_id == rt.id);
        if !exists {
            commands
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        padding: UiRect::axes(Val::Px(7.0), Val::Px(3.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.14, 0.06, 0.20, 0.85)),
                    BorderColor(Color::srgb(0.85, 0.45, 1.0)),
                    HingeIndicatorBadge {
                        module_instance: rt.module_instance.clone(),
                        part_id: rt.id.clone(),
                    },
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new("Klik/Drag Lid"),
                        TextFont {
                            font_size: 11.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                });
        }
    }

    let show_labels = ui_vis.labels_visible();
    for (badge, mut node, children) in q_badges.iter_mut() {
        if !show_labels {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        }
        let Some((_, gtr)) = q_bindings
            .iter()
            .find(|(b, _)| b.module_instance == badge.module_instance && b.part_id == badge.part_id)
        else {
            node.display = Display::None;
            continue;
        };
        let Some(rt) = parts_state
            .runtimes
            .iter()
            .find(|r| r.module_instance == badge.module_instance && r.id == badge.part_id)
        else {
            node.display = Display::None;
            continue;
        };
        let world_pos = gtr.translation() + Vec3::new(0.0, 0.08, 0.0);
        let Ok(vp) = cam.world_to_viewport(cam_gt, world_pos) else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
        let next_left = vp.x - 42.0;
        let next_top = vp.y - 16.0;
        let moved = match (node.left, node.top) {
            (Val::Px(lx), Val::Px(ty)) => (lx - next_left).abs() > 0.35 || (ty - next_top).abs() > 0.35,
            _ => true,
        };
        if moved {
            node.left = Val::Px(next_left);
            node.top = Val::Px(next_top);
        }
        let pct = (rt.t * 100.0).round() as i32;
        let next_txt = format!("Lid {}% (Klik/Drag)", pct);
        for &child in children {
            if let Ok(mut t) = q_texts.get_mut(child) {
                if t.0 != next_txt {
                    t.0 = next_txt.clone();
                }
            }
        }
    }
}

fn bind_part_nodes_system(
    mut commands: Commands,
    parts_state: Res<PartsState>,
    q_roots: Query<(Entity, &crate::ModuleVisualRoot)>,
    q_names: Query<(&Name, &Transform, Option<&Children>), Without<PartNodeBinding>>,
    q_children: Query<&Children>,
    mut bound_parts: Local<std::collections::HashSet<(String, String)>>,
    mut last_counts: Local<(usize, usize)>,
) {
    if parts_state.runtimes.is_empty() {
        return;
    }
    let cur_counts = (q_roots.iter().len(), parts_state.runtimes.len());
    if cur_counts != *last_counts {
        *last_counts = cur_counts;
        bound_parts.clear();
    }
    for (root_ent, mroot) in q_roots.iter() {
        let mod_parts: Vec<&PartRuntime> = parts_state
            .runtimes
            .iter()
            .filter(|r| {
                r.module_instance == mroot.instance_id
                    && !bound_parts.contains(&(mroot.instance_id.clone(), r.id.clone()))
            })
            .collect();
        if mod_parts.is_empty() {
            continue;
        }
        let Ok(root_children) = q_children.get(root_ent) else {
            continue;
        };
        let initial_roots: Vec<Entity> = root_children.iter().copied().collect();

        for pr in mod_parts {
            match &pr.def {
                PartDef::Hinge { node, .. } => {
                    let mut stack = initial_roots.clone();
                    while let Some(ent) = stack.pop() {
                        if let Ok((name, tr, ch)) = q_names.get(ent) {
                            if name.as_str() == node {
                                commands.entity(ent).insert(PartNodeBinding {
                                    part_key: format!("{}::{}::{}", mroot.instance_id, pr.id, name),
                                    part_id: pr.id.clone(),
                                    module_instance: mroot.instance_id.clone(),
                                    rest_pos: tr.translation,
                                    rest_rot: tr.rotation,
                                });
                                bound_parts.insert((mroot.instance_id.clone(), pr.id.clone()));
                                break;
                            }
                            if let Some(c) = ch {
                                stack.extend(c.iter().copied());
                            }
                        } else if let Ok(c) = q_children.get(ent) {
                            stack.extend(c.iter().copied());
                        }
                    }
                }
                PartDef::Press { node_prefix, .. } => {
                    let matched = find_outermost_prefix_nodes(
                        initial_roots.iter().copied(),
                        node_prefix,
                        |e| {
                            q_names.get(e).ok().map(|(n, _, ch)| {
                                (
                                    n.as_str(),
                                    ch.map(|c| c.iter().copied().collect()).unwrap_or_default(),
                                )
                            })
                        },
                    );
                    if !matched.is_empty() {
                        bound_parts.insert((mroot.instance_id.clone(), pr.id.clone()));
                    }
                    for (ent, nname) in matched {
                        if let Ok((_, tr, _)) = q_names.get(ent) {
                            commands.entity(ent).insert(PartNodeBinding {
                                part_key: format!("{}::{}::{}", mroot.instance_id, pr.id, nname),
                                part_id: pr.id.clone(),
                                module_instance: mroot.instance_id.clone(),
                                rest_pos: tr.translation,
                                rest_rot: tr.rotation,
                            });
                        }
                    }
                }
            }
        }
    }
}

fn parts_interaction_system(
    mouse_btn: Res<ButtonInput<MouseButton>>,
    q_window: Query<&Window>,
    q_cam: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    drag: Res<crate::DragState>,
    dev_edit: Res<crate::dev_edit::DevEditState>,
    mut parts_state: ResMut<PartsState>,
    q_aabbs: Query<(Entity, &Aabb, &GlobalTransform)>,
    q_parents: Query<&Parent>,
    q_bindings: Query<&PartNodeBinding>,
) {
    if dev_edit.active || dev_edit.password_modal_open {
        parts_state.active_drag = None;
        return;
    }
    let Ok(window) = q_window.get_single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        // Pointer hilang -> lepas active drag
        parts_state.active_drag = None;
        return;
    };

    if mouse_btn.just_released(MouseButton::Left) || !mouse_btn.pressed(MouseButton::Left) {
        if let Some(active) = parts_state.active_drag.take() {
            if active.is_hinge && active.moved_px < 5.0 {
                if let Some(rt) = parts_state
                    .runtimes
                    .iter_mut()
                    .find(|r| r.module_instance == active.module_instance && r.id == active.part_id)
                {
                    rt.target_t = if rt.target_t > 0.5 { 0.0 } else { 1.0 };
                }
            } else if !active.is_hinge {
                if let Some(rt) = parts_state
                    .runtimes
                    .iter_mut()
                    .find(|r| r.module_instance == active.module_instance && r.id == active.part_id)
                {
                    rt.target_t = 0.0;
                }
            }
        }
        return;
    }

    // Jika sedang drag kabel/plug, kabel punya prioritas lebih tinggi
    if drag.active_plug.is_some() {
        return;
    }

    let ps = &mut *parts_state;
    if let Some(ref mut active) = ps.active_drag {
        let dy = active.start_cursor.y - cursor.y; // naik = positif (lebih terbuka)
        active.moved_px = active.moved_px.max(active.start_cursor.distance(cursor));
        if active.is_hinge && active.moved_px >= 5.0 {
            let new_t = (active.start_t + dy / 260.0).clamp(0.0, 1.0);
            if let Some(rt) = ps
                .runtimes
                .iter_mut()
                .find(|r| r.module_instance == active.module_instance && r.id == active.part_id)
            {
                rt.target_t = new_t;
                rt.t = new_t;
            }
        }
        return;
    }

    if !mouse_btn.just_pressed(MouseButton::Left) {
        return;
    }

    let Ok((camera, cam_tr)) = q_cam.get_single() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(cam_tr, cursor) else {
        return;
    };

    // Raycast ke seluruh AABB model, hasil TERDEKAT yang menentukan
    let mut best_t = f32::INFINITY;
    let mut best_ent: Option<Entity> = None;
    for (ent, aabb, gtr) in q_aabbs.iter() {
        let inv = gtr.compute_matrix().inverse();
        let ro = inv.transform_point3(ray.origin);
        let rd = inv.transform_vector3(*ray.direction);
        let min = Vec3::from(aabb.min());
        let max = Vec3::from(aabb.max());
        if let Some(t_hit) = ray_aabb_intersect(ro, rd, min, max) {
            if t_hit < best_t {
                best_t = t_hit;
                best_ent = Some(ent);
            }
        }
    }

    let Some(mut cur_ent) = best_ent else {
        return;
    };
    // Naik ke parent sampai ketemu PartNodeBinding
    let mut found_binding: Option<&PartNodeBinding> = None;
    for _ in 0..16 {
        if let Ok(b) = q_bindings.get(cur_ent) {
            found_binding = Some(b);
            break;
        }
        if let Ok(p) = q_parents.get(cur_ent) {
            cur_ent = p.get();
        } else {
            break;
        }
    }

    let Some(b) = found_binding else {
        return;
    };
    let Some(rt) = parts_state
        .runtimes
        .iter_mut()
        .find(|r| r.module_instance == b.module_instance && r.id == b.part_id)
    else {
        return;
    };
    let is_hinge = matches!(rt.def, PartDef::Hinge { .. });
    if !is_hinge {
        rt.target_t = 1.0;
    }
    parts_state.active_drag = Some(ActivePartDrag {
        part_key: b.part_key.clone(),
        part_id: b.part_id.clone(),
        module_instance: b.module_instance.clone(),
        is_hinge,
        start_cursor: cursor,
        start_t: rt.t,
        moved_px: 0.0,
    });
}

fn step_and_apply_parts_system(
    time: Res<Time>,
    mut parts_state: ResMut<PartsState>,
    mut q_nodes: Query<(&PartNodeBinding, &mut Transform)>,
) {
    let dt = time.delta_secs();
    let reduced = parts_state.reduced_motion;
    for rt in &mut parts_state.runtimes {
        rt.step(dt, reduced);
    }
    for (binding, mut tr) in q_nodes.iter_mut() {
        let Some(rt) = parts_state
            .runtimes
            .iter()
            .find(|r| r.module_instance == binding.module_instance && r.id == binding.part_id)
        else {
            continue;
        };
        match rt.def {
            PartDef::Hinge { .. } => {
                let next_rot = rt.compute_hinge_rotation(binding.rest_rot);
                if !tr.rotation.abs_diff_eq(next_rot, 1e-5) {
                    tr.rotation = next_rot;
                }
            }
            PartDef::Press { .. } => {
                let next_pos = rt.compute_press_translation(binding.rest_pos);
                if tr.translation.distance_squared(next_pos) > 1e-10 {
                    tr.translation = next_pos;
                }
            }
        }
    }
}

pub(crate) fn ray_aabb_intersect(ro: Vec3, rd: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut tmin = 0.0f32;
    let mut tmax = f32::INFINITY;
    for i in 0..3 {
        if rd[i].abs() < 1e-8 {
            if ro[i] < min[i] || ro[i] > max[i] {
                return None;
            }
        } else {
            let inv = 1.0 / rd[i];
            let mut t1 = (min[i] - ro[i]) * inv;
            let mut t2 = (max[i] - ro[i]) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some(tmin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hinge_clamps_t_and_combines_with_non_identity_rest_rotation() {
        let rest = Quat::from_rotation_y(0.5);
        let def = PartDef::Hinge {
            id: "lid".into(),
            node: "Piv".into(),
            axis: [1.0, 0.0, 0.0],
            min_deg: 0.0,
            max_deg: -110.0,
            start: 1.5, // clamped to 1.0
            grab: vec![],
        };
        let mut rt = PartRuntime::from_def("laptop", def);
        assert_eq!(rt.t, 1.0);
        rt.t = -0.5;
        let rot0 = rt.compute_hinge_rotation(rest);
        assert!(rot0.angle_between(rest) < 1e-5);

        rt.t = 1.0;
        let rot1 = rt.compute_hinge_rotation(rest);
        let expected = rest * Quat::from_axis_angle(Vec3::X, (-110.0f32).to_radians());
        assert!(rot1.angle_between(expected) < 1e-5);
    }

    #[test]
    fn press_returns_exactly_to_rest_position() {
        let rest_pos = Vec3::new(0.1, 0.2, 0.3);
        let def = PartDef::Press {
            id: "keys".into(),
            node_prefix: "K_".into(),
            axis: [0.0, -1.0, 0.0],
            travel_m: 0.0012,
        };
        let mut rt = PartRuntime::from_def("laptop", def);
        rt.target_t = 1.0;
        rt.step(1.0, true);
        assert!((rt.compute_press_translation(rest_pos) - (rest_pos + Vec3::new(0.0, -0.0012, 0.0))).length() < 1e-6);

        rt.target_t = 0.0;
        rt.step(1.0, true);
        assert_eq!(rt.compute_press_translation(rest_pos), rest_pos);
    }

    #[test]
    fn find_outermost_prefix_nodes_stops_descending_into_matching_children() {
        let root = Entity::from_raw(1);
        let key_outer = Entity::from_raw(2);
        let key_inner_mat = Entity::from_raw(3);
        let mut tree: HashMap<Entity, (&str, Vec<Entity>)> = HashMap::new();
        tree.insert(root, ("Body", vec![key_outer]));
        tree.insert(key_outer, ("Key_A", vec![key_inner_mat]));
        tree.insert(key_inner_mat, ("Key_A_mat0", vec![]));

        let found = find_outermost_prefix_nodes([root], "Key_", |e| {
            tree.get(&e).map(|(n, c)| (*n, c.clone()))
        });
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, key_outer);
    }

    #[test]
    fn reapply_parts_preserves_hinge_t_for_same_id() {
        let old = vec![PartRuntime {
            id: "lid".into(),
            module_instance: "m1".into(),
            def: PartDef::Hinge {
                id: "lid".into(),
                node: "Piv".into(),
                axis: [1.0, 0.0, 0.0],
                min_deg: 0.0,
                max_deg: -110.0,
                start: 0.0,
                grab: vec![],
            },
            t: 0.75,
            target_t: 0.8,
        }];
        let new_defs = vec![PartDef::Hinge {
            id: "lid".into(),
            node: "Piv".into(),
            axis: [1.0, 0.0, 0.0],
            min_deg: 0.0,
            max_deg: -100.0,
            start: 0.0,
            grab: vec![],
        }];
        let reapplied = reapply_parts(&old, "m1", &new_defs);
        assert_eq!(reapplied[0].t, 0.75);
        assert_eq!(reapplied[0].target_t, 0.8);
    }
}
