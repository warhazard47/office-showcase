use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Marker untuk cahaya utama & cahaya pengisi agar bisa diatur oleh mode kualitas grafis.
#[derive(Component)]
pub struct PrimarySunLight;

#[derive(Component)]
pub struct FillDirectionalLight;

/// Target untuk Frustum + Occlusion Culling ringan di sc-app.
#[derive(Component, Clone, Copy)]
pub struct OcclusionTarget {
    pub center: Vec3,
    pub radius: f32,
    pub is_occluder: bool,
}

/// Membangun suasana ruangan kantor kecil, meja kayu, deskmat teknis, kursi kantor, dan pencahayaan daylight.
/// Dioptimalkan dengan shared mesh handles, NotShadowCaster pada elemen latar, dan OcclusionTarget.
pub fn spawn_office_environment(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    // 1. Pencahayaan daylight kantor yang cerah, bersih, dan merata (1 shadow caster utama + ambient)
    let web_low_power = cfg!(target_arch = "wasm32");
    commands.spawn((
        DirectionalLight {
            illuminance: 13500.0,
            color: Color::srgb(1.0, 0.98, 0.95),
            shadows_enabled: !web_low_power,
            ..default()
        },
        Transform::from_xyz(1.3, 2.4, 1.4).looking_at(Vec3::new(0.0, 0.0, 0.0), Vec3::Y),
        PrimarySunLight,
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 4200.0,
            color: Color::srgb(0.90, 0.95, 1.0),
            shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(-1.4, 1.6, -1.0).looking_at(Vec3::new(0.0, 0.0, 0.0), Vec3::Y),
        if web_low_power {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        },
        FillDirectionalLight,
    ));
    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.95, 0.97, 1.0),
        brightness: if web_low_power { 1150.0 } else { 680.0 },
    });

    // 2. Lantai Kantor (y = -0.75) dengan tekstur ubin kotak-kotak abu-abu
    let floor_tex = images.add(build_tile_floor_texture());
    let floor_mat = materials.add(StandardMaterial {
        base_color_texture: Some(floor_tex),
        perceptual_roughness: 0.78,
        metallic: 0.05,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(10.0, 8.5))),
        MeshMaterial3d(floor_mat),
        Transform::from_xyz(0.0, -0.75, 0.2),
        NotShadowCaster,
    ));

    // 3. Dinding Ruangan Kantor Kecil + Wainscoting Slate-Gray + Jendela & Tirai Vertikal
    let wainscot_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.48, 0.53, 0.60),
        perceptual_roughness: 0.85,
        ..default()
    });
    let upper_wall_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.94, 0.96),
        perceptual_roughness: 0.90,
        ..default()
    });
    let trim_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.76, 0.80, 0.85),
        perceptual_roughness: 0.45,
        metallic: 0.2,
        ..default()
    });
    let window_glass_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.84, 0.91, 0.97),
        emissive: LinearRgba::rgb(0.32, 0.40, 0.48),
        perceptual_roughness: 0.2,
        ..default()
    });
    let blind_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.94, 0.95, 0.97),
        perceptual_roughness: 0.75,
        ..default()
    });

    // Grup Dinding Belakang (z = -2.65, diperluas) agar bisa di-cull sekaligus saat tampak atas
    commands
        .spawn((
            Transform::default(),
            Visibility::Inherited,
            OcclusionTarget {
                center: Vec3::new(0.0, 0.65, -2.64),
                radius: 5.2,
                is_occluder: false,
            },
        ))
        .with_children(|back| {
            back.spawn((
                Mesh3d(meshes.add(Cuboid::new(10.0, 0.80, 0.08))),
                MeshMaterial3d(wainscot_mat.clone()),
                Transform::from_xyz(0.0, -0.35, -2.65),
                NotShadowCaster,
            ));
            back.spawn((
                Mesh3d(meshes.add(Cuboid::new(10.0, 0.035, 0.10))),
                MeshMaterial3d(trim_mat.clone()),
                Transform::from_xyz(0.0, 0.055, -2.64),
                NotShadowCaster,
            ));
            back.spawn((
                Mesh3d(meshes.add(Cuboid::new(8.8, 2.00, 0.03))),
                MeshMaterial3d(window_glass_mat.clone()),
                Transform::from_xyz(0.0, 1.07, -2.67),
                NotShadowCaster,
            ));
            let pillar_mesh = meshes.add(Cuboid::new(0.65, 2.15, 0.10));
            for wx in [-4.55, 4.55] {
                back.spawn((
                    Mesh3d(pillar_mesh.clone()),
                    MeshMaterial3d(upper_wall_mat.clone()),
                    Transform::from_xyz(wx, 1.12, -2.65),
                    NotShadowCaster,
                ));
            }
            back.spawn((
                Mesh3d(meshes.add(Cuboid::new(10.0, 0.24, 0.12))),
                MeshMaterial3d(upper_wall_mat.clone()),
                Transform::from_xyz(0.0, 2.18, -2.64),
                NotShadowCaster,
            ));
            let mullion_mesh = meshes.add(Cuboid::new(0.04, 2.02, 0.06));
            for mx in [-3.0, -1.5, 0.0, 1.5, 3.0] {
                back.spawn((
                    Mesh3d(mullion_mesh.clone()),
                    MeshMaterial3d(trim_mat.clone()),
                    Transform::from_xyz(mx, 1.07, -2.64),
                    NotShadowCaster,
                ));
            }
            // Shared mesh untuk semua slat vertical blinds (lebih sedikit draw call di web)
            let blind_step = if cfg!(target_arch = "wasm32") { 2 } else { 1 };
            let blind_w = if cfg!(target_arch = "wasm32") { 0.17 } else { 0.095 };
            let blind_mesh = meshes.add(Cuboid::new(blind_w, 1.96, 0.012));
            let blind_rot = Quat::from_rotation_y(0.28);
            for i in (-30..=30).step_by(blind_step) {
                let bx = i as f32 * 0.14;
                back.spawn((
                    Mesh3d(blind_mesh.clone()),
                    MeshMaterial3d(blind_mat.clone()),
                    Transform::from_xyz(bx, 1.06, -2.60).with_rotation(blind_rot),
                    NotShadowCaster,
                ));
            }
        });

    // Dinding kiri & kanan (x = ±4.75) dengan shared mesh & OcclusionTarget
    let side_wainscot_mesh = meshes.add(Cuboid::new(0.08, 0.80, 8.5));
    let side_trim_mesh = meshes.add(Cuboid::new(0.10, 0.035, 8.5));
    let side_upper_mesh = meshes.add(Cuboid::new(0.08, 2.15, 8.5));
    for sx in [-4.75_f32, 4.75_f32] {
        commands
            .spawn((
                Transform::default(),
                Visibility::Inherited,
                OcclusionTarget {
                    center: Vec3::new(sx, 0.65, 0.20),
                    radius: 4.6,
                    is_occluder: false,
                },
            ))
            .with_children(|side| {
                side.spawn((
                    Mesh3d(side_wainscot_mesh.clone()),
                    MeshMaterial3d(wainscot_mat.clone()),
                    Transform::from_xyz(sx, -0.35, 0.20),
                    NotShadowCaster,
                ));
                side.spawn((
                    Mesh3d(side_trim_mesh.clone()),
                    MeshMaterial3d(trim_mat.clone()),
                    Transform::from_xyz(sx, 0.055, 0.20),
                    NotShadowCaster,
                ));
                side.spawn((
                    Mesh3d(side_upper_mesh.clone()),
                    MeshMaterial3d(upper_wall_mat.clone()),
                    Transform::from_xyz(sx, 1.12, 0.20),
                    NotShadowCaster,
                ));
            });
    }

    // 4. Meja Kantor Kayu Oak Hangat (permukaan atas tepat di y = 0.0)
    let wood_tex = images.add(build_wood_desk_texture());
    let wood_mat = materials.add(StandardMaterial {
        base_color_texture: Some(wood_tex),
        perceptual_roughness: 0.58,
        metallic: 0.02,
        ..default()
    });
    let metal_leg_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.24, 0.30),
        perceptual_roughness: 0.45,
        metallic: 0.65,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(2.04, 0.04, 1.24))),
        MeshMaterial3d(wood_mat.clone()),
        Transform::from_xyz(0.0, -0.02, 0.03),
    ));
    let leg_mesh = meshes.add(Cuboid::new(0.05, 0.71, 0.05));
    for (lx, lz) in [
        (-0.92, -0.52),
        (0.92, -0.52),
        (-0.92, 0.56),
        (0.92, 0.56),
    ] {
        commands.spawn((
            Mesh3d(leg_mesh.clone()),
            MeshMaterial3d(metal_leg_mat.clone()),
            Transform::from_xyz(lx, -0.395, lz),
            NotShadowCaster,
        ));
    }
    let brace_mesh = meshes.add(Cuboid::new(1.84, 0.035, 0.035));
    for lz in [-0.52, 0.56] {
        commands.spawn((
            Mesh3d(brace_mesh.clone()),
            MeshMaterial3d(metal_leg_mat.clone()),
            Transform::from_xyz(0.0, -0.058, lz),
            NotShadowCaster,
        ));
    }

    // 4b. Meja Kosong Baru di Sebelah Kiri Meja Utama untuk Battery Box Device (x = -2.55..-1.35, z = -0.47..+0.53, y = 0.0)
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.20, 0.04, 1.00))),
        MeshMaterial3d(wood_mat),
        Transform::from_xyz(-1.95, -0.02, 0.03),
    ));
    for (lx, lz) in [
        (-2.46, -0.38),
        (-1.44, -0.38),
        (-2.46, 0.44),
        (-1.44, 0.44),
    ] {
        commands.spawn((
            Mesh3d(leg_mesh.clone()),
            MeshMaterial3d(metal_leg_mat.clone()),
            Transform::from_xyz(lx, -0.395, lz),
            NotShadowCaster,
        ));
    }
    let side_brace_mesh = meshes.add(Cuboid::new(1.02, 0.035, 0.035));
    for lz in [-0.38, 0.44] {
        commands.spawn((
            Mesh3d(side_brace_mesh.clone()),
            MeshMaterial3d(metal_leg_mat.clone()),
            Transform::from_xyz(-1.95, -0.058, lz),
            NotShadowCaster,
        ));
    }

    // 5. Deskmat Teknis Dark Slate + Garis Emas (y = 0.0018)
    let deskmat_tex = images.add(build_deskmat_texture());
    let deskmat_mat = materials.add(StandardMaterial {
        base_color_texture: Some(deskmat_tex),
        perceptual_roughness: 0.85,
        metallic: 0.03,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(1.78, 0.003, 1.06))),
        MeshMaterial3d(deskmat_mat),
        Transform::from_xyz(0.0, 0.0015, 0.03),
        NotShadowCaster,
    ));

    // 6. Kursi Kantor Ergonomis Minimalis (di-cull otomatis saat tidak terlihat di frustum)
    spawn_office_chair(
        commands,
        meshes,
        materials,
        Vec3::new(0.68, -0.75, 1.10),
        -0.42,
    );
}

/// Model 3D prosedural untuk Modem Router Kantor (2 antena + LED status).
pub fn spawn_modem_visual(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    pos: Vec3,
) -> Entity {
    let body_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.92, 0.94, 0.97),
        perceptual_roughness: 0.38,
        metallic: 0.08,
        ..default()
    });
    let trim_dark_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.17, 0.22),
        perceptual_roughness: 0.55,
        metallic: 0.15,
        ..default()
    });
    let led_green_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.95, 0.45),
        emissive: LinearRgba::rgb(0.15, 0.95, 0.45) * 3.0,
        ..default()
    });
    let led_cyan_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.80, 1.0),
        emissive: LinearRgba::rgb(0.10, 0.80, 1.0) * 2.8,
        ..default()
    });
    let ant_mesh = meshes.add(Cylinder::new(0.005, 0.14));

    commands
        .spawn((
            Transform::from_translation(pos),
            Visibility::Inherited,
        ))
        .with_children(|m| {
            // Bodi utama modem
            m.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.22, 0.042, 0.14))),
                MeshMaterial3d(body_mat.clone()),
                Transform::from_xyz(0.0, 0.021, 0.0),
            ));
            // Panel aksen depan gelap
            m.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.21, 0.018, 0.006))),
                MeshMaterial3d(trim_dark_mat),
                Transform::from_xyz(0.0, 0.026, 0.071),
            ));
            // 2 antena putih
            for ax in [-0.085_f32, 0.085_f32] {
                m.spawn((
                    Mesh3d(ant_mesh.clone()),
                    MeshMaterial3d(body_mat.clone()),
                    Transform::from_xyz(ax, 0.095, -0.055)
                        .with_rotation(Quat::from_rotation_x(-0.12)),
                ));
            }
            // LED Power, WAN, LAN1, LAN2
            for (i, lx) in [-0.055_f32, -0.025, 0.005, 0.035].iter().enumerate() {
                let mat = if i < 2 { led_green_mat.clone() } else { led_cyan_mat.clone() };
                m.spawn((
                    Mesh3d(meshes.add(Sphere::new(0.0026))),
                    MeshMaterial3d(mat),
                    Transform::from_xyz(*lx, 0.026, 0.075),
                ));
            }
        })
        .id()
}

/// Model 3D prosedural untuk Laptop ASUS ROG Strix G16 beserta display statis Spectra Insight.
pub fn spawn_rog_strix_g16_visual(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    pos: Vec3,
) {
    let chassis_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.11, 0.13, 0.16),
        perceptual_roughness: 0.42,
        metallic: 0.55,
        ..default()
    });
    let keycap_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.07, 0.08, 0.10),
        perceptual_roughness: 0.70,
        ..default()
    });
    let touchpad_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.17, 0.21),
        perceptual_roughness: 0.28,
        metallic: 0.25,
        ..default()
    });
    let rgb_bar_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.45, 0.30, 0.95),
        emissive: LinearRgba::rgb(0.42, 0.28, 1.0) * 2.2,
        ..default()
    });
    let display_tex: Handle<Image> = asset_server.load("ui/laptop_display.jpg");
    let screen_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(display_tex.clone()),
        emissive_texture: Some(display_tex),
        emissive: LinearRgba::rgb(0.75, 0.75, 0.80),
        perceptual_roughness: 0.25,
        ..default()
    });

    commands
        .spawn((
            Transform::from_translation(pos),
            Visibility::Inherited,
        ))
        .with_children(|lap| {
            // Base chassis ROG Strix G16 (0.354m x 0.020m x 0.256m)
            lap.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.354, 0.020, 0.256))),
                MeshMaterial3d(chassis_mat.clone()),
                Transform::from_xyz(0.0, 0.010, 0.0),
            ));
            // ROG Front RGB Lightbar
            lap.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.320, 0.004, 0.005))),
                MeshMaterial3d(rgb_bar_mat.clone()),
                Transform::from_xyz(0.0, 0.004, 0.129),
            ));
            // Keyboard deck
            lap.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.310, 0.003, 0.115))),
                MeshMaterial3d(keycap_mat),
                Transform::from_xyz(0.0, 0.021, -0.032),
            ));
            // RGB Keyboard underglow strip
            lap.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.314, 0.0015, 0.119))),
                MeshMaterial3d(rgb_bar_mat),
                Transform::from_xyz(0.0, 0.0202, -0.032),
            ));
            // Glass Touchpad
            lap.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.125, 0.002, 0.076))),
                MeshMaterial3d(touchpad_mat),
                Transform::from_xyz(0.0, 0.0205, 0.076),
            ));

            // Layar Lid terbuka ~112 derajat dari engsel belakang (z = -0.122, y = 0.020)
            lap.spawn((
                Transform::from_xyz(0.0, 0.020, -0.122)
                    .with_rotation(Quat::from_rotation_x(-0.36)),
                Visibility::Inherited,
            ))
            .with_children(|lid| {
                // Casing belakang layar
                lid.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.354, 0.226, 0.007))),
                    MeshMaterial3d(chassis_mat),
                    Transform::from_xyz(0.0, 0.115, 0.0),
                ));
                // Panel layar 16:10 Spectra Insight (menghadap +Z ke arah user)
                lid.spawn((
                    Mesh3d(meshes.add(Plane3d::default().mesh().size(0.338, 0.210))),
                    MeshMaterial3d(screen_mat),
                    Transform::from_xyz(0.0, 0.116, 0.0042)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                ));
            });
        });
}

fn spawn_office_chair(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    floor_pos: Vec3,
    yaw: f32,
) {
    let fabric_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.17, 0.22),
        perceptual_roughness: 0.88,
        ..default()
    });
    let frame_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.24, 0.27, 0.33),
        perceptual_roughness: 0.40,
        metallic: 0.60,
        ..default()
    });
    let wheel_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.09, 0.11),
        perceptual_roughness: 0.70,
        ..default()
    });

    let star_leg_mesh = meshes.add(Cuboid::new(0.26, 0.025, 0.035));
    let wheel_mesh = meshes.add(Cylinder::new(0.024, 0.022));
    let arm_post_mesh = meshes.add(Cuboid::new(0.03, 0.18, 0.03));
    let arm_pad_mesh = meshes.add(Cuboid::new(0.055, 0.025, 0.24));

    commands
        .spawn((
            Transform::from_translation(floor_pos).with_rotation(Quat::from_rotation_y(yaw)),
            Visibility::Inherited,
            OcclusionTarget {
                center: floor_pos + Vec3::Y * 0.48,
                radius: 0.55,
                is_occluder: false,
            },
        ))
        .with_children(|chair| {
            for i in 0..5 {
                let ang = (i as f32) * std::f32::consts::TAU / 5.0;
                let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
                chair.spawn((
                    Mesh3d(star_leg_mesh.clone()),
                    MeshMaterial3d(frame_mat.clone()),
                    Transform::from_translation(dir * 0.14 + Vec3::Y * 0.055)
                        .with_rotation(Quat::from_rotation_y(-ang)),
                    NotShadowCaster,
                ));
                chair.spawn((
                    Mesh3d(wheel_mesh.clone()),
                    MeshMaterial3d(wheel_mat.clone()),
                    Transform::from_translation(dir * 0.26 + Vec3::Y * 0.024)
                        .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                    NotShadowCaster,
                ));
            }
            chair.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.026, 0.38))),
                MeshMaterial3d(frame_mat.clone()),
                Transform::from_xyz(0.0, 0.24, 0.0),
                NotShadowCaster,
            ));
            chair.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.46, 0.065, 0.44))),
                MeshMaterial3d(fabric_mat.clone()),
                Transform::from_xyz(0.0, 0.44, 0.0),
                NotShadowCaster,
            ));
            chair.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.42, 0.50, 0.05))),
                MeshMaterial3d(fabric_mat.clone()),
                Transform::from_xyz(0.0, 0.74, 0.21)
                    .with_rotation(Quat::from_rotation_x(-0.10)),
                NotShadowCaster,
            ));
            chair.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.06, 0.32, 0.03))),
                MeshMaterial3d(frame_mat.clone()),
                Transform::from_xyz(0.0, 0.52, 0.21),
                NotShadowCaster,
            ));
            for ax in [-0.24_f32, 0.24_f32] {
                chair.spawn((
                    Mesh3d(arm_post_mesh.clone()),
                    MeshMaterial3d(frame_mat.clone()),
                    Transform::from_xyz(ax, 0.53, 0.02),
                    NotShadowCaster,
                ));
                chair.spawn((
                    Mesh3d(arm_pad_mesh.clone()),
                    MeshMaterial3d(fabric_mat.clone()),
                    Transform::from_xyz(ax, 0.625, 0.02),
                    NotShadowCaster,
                ));
            }
        });
}

fn build_tile_floor_texture() -> Image {
    let size = 256u32;
    let mut buf = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let tx = x / 64;
            let ty = y / 64;
            let is_grout = (x % 64) < 2 || (y % 64) < 2;
            let col = if is_grout {
                [88, 96, 108, 255]
            } else if (tx + ty) % 2 == 0 {
                [112, 121, 134, 255]
            } else {
                [124, 133, 146, 255]
            };
            let idx = ((y * size + x) * 4) as usize;
            buf[idx..idx + 4].copy_from_slice(&col);
        }
    }
    Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        buf,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
}

fn build_wood_desk_texture() -> Image {
    let w = 512u32;
    let h = 256u32;
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let grain = ((y as f32 * 0.22) + ((x as f32 * 0.02).sin() * 2.5)).sin() * 0.5 + 0.5;
            let fine = ((y as f32 * 0.85) + (x as f32 * 0.05)).sin() * 0.5 + 0.5;
            let r = (192.0 + grain * 18.0 + fine * 6.0) as u8;
            let g = (148.0 + grain * 15.0 + fine * 5.0) as u8;
            let b = (104.0 + grain * 12.0 + fine * 4.0) as u8;
            let idx = ((y * w + x) * 4) as usize;
            buf[idx..idx + 4].copy_from_slice(&[r, g, b, 255]);
        }
    }
    Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        buf,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
}

fn build_deskmat_texture() -> Image {
    let w = 1024u32;
    let h = 512u32;
    let mut buf = vec![0u8; (w * h * 4) as usize];

    let set_px = |buf: &mut [u8], x: u32, y: u32, col: [u8; 4]| {
        if x < w && y < h {
            let idx = ((y * w + x) * 4) as usize;
            buf[idx..idx + 4].copy_from_slice(&col);
        }
    };

    for y in 0..h {
        for x in 0..w {
            let on_grid = (x % 32 == 0) || (y % 32 == 0);
            let col = if on_grid {
                [50, 58, 72, 255]
            } else {
                [42, 48, 60, 255]
            };
            set_px(&mut buf, x, y, col);
        }
    }

    let gold = [212, 175, 55, 255];
    let m = 16u32;
    for x in m..(w - m) {
        for t in 0..3 {
            set_px(&mut buf, x, m + t, gold);
            set_px(&mut buf, x, h - 1 - m - t, gold);
        }
    }
    for y in m..(h - m) {
        for t in 0..3 {
            set_px(&mut buf, m + t, y, gold);
            set_px(&mut buf, w - 1 - m - t, y, gold);
        }
    }

    for (cx, cy) in [(30i32, 30i32), (w as i32 - 30, 30), (30, h as i32 - 30), (w as i32 - 30, h as i32 - 30)] {
        for dy in -6..=6 {
            for dx in -6..=6 {
                if dx * dx + dy * dy <= 36 {
                    set_px(&mut buf, (cx + dx) as u32, (cy + dy) as u32, gold);
                }
            }
        }
    }

    let draw_dashed_rect = |buf: &mut [u8], x0: u32, y0: u32, x1: u32, y1: u32, col: [u8; 4]| {
        for x in x0..=x1 {
            if (x / 10) % 2 == 0 {
                set_px(buf, x, y0, col);
                set_px(buf, x, y0 + 1, col);
                set_px(buf, x, y1, col);
                set_px(buf, x, y1 + 1, col);
            }
        }
        for y in y0..=y1 {
            if (y / 10) % 2 == 0 {
                set_px(buf, x0, y, col);
                set_px(buf, x0 + 1, y, col);
                set_px(buf, x1, y, col);
                set_px(buf, x1 + 1, y, col);
            }
        }
    };

    let cyan_border = [72, 168, 214, 255];
    let slate_border = [110, 128, 152, 255];
    draw_dashed_rect(&mut buf, 280, 34, 744, 150, slate_border);
    draw_dashed_rect(&mut buf, 120, 175, 580, 440, cyan_border);
    draw_dashed_rect(&mut buf, 610, 175, 960, 440, slate_border);

    Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        buf,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
}
