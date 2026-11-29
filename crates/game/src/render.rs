//! SDF instanced renderer (TRA-31). Units are procedural signed-distance shapes (no sprites).
//!
//! One dynamic mesh and one [`ShapeMaterial`] per shape id => one draw call per shape kind. Each living unit is
//! one quad inside its kind's mesh; the fragment shader (`assets/shaders/sdf_shape.wesl`) evaluates the SDF.
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};
use shapefront_sim::Sim;

pub const SHAPE_KINDS: usize = 8;
const SHADER: &str = "shaders/sdf_shape.wesl";

/// Half-size of a unit quad in world units.
pub const UNIT_HALF: f32 = 2.4;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct ShapeMaterial {
    /// x = shape id.
    #[uniform(0)]
    pub params: Vec4,
}

impl Material2d for ShapeMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

/// Team colours (linear sRGB). Index = team.
#[derive(Resource, Clone)]
pub struct TeamColors(pub [Color; 2]);

impl Default for TeamColors {
    fn default() -> Self {
        Self([Color::srgb(0.95, 0.45, 0.38), Color::srgb(0.55, 0.57, 0.62)])
    }
}

/// The simulation being drawn.
#[derive(Resource)]
pub struct SimRes(pub Sim);

#[derive(Resource)]
pub struct ShapeMeshes(pub [Handle<Mesh>; SHAPE_KINDS]);

/// Optional per-unit draw scale (pop-in, squash). Index = sim unit slot; missing entries draw at 1.0.
#[derive(Resource, Default)]
pub struct UnitScale(pub Vec<f32>);

/// Counts for diagnostics.
#[derive(Resource, Default)]
pub struct RenderStats {
    pub drawn: usize,
    pub draw_calls: usize,
}

pub struct ShapeRenderPlugin;

impl Plugin for ShapeRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<ShapeMaterial>::default())
            .init_resource::<TeamColors>()
            .init_resource::<RenderStats>()
            .add_systems(Startup, setup_batches)
            .add_systems(PostUpdate, rebuild_meshes.run_if(resource_exists::<SimRes>));
    }
}

fn empty_mesh() -> Mesh {
    let mut m = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    write_batch(&mut m, vec![], vec![], vec![]);
    m
}

/// Upload a quad batch. An empty batch becomes one degenerate quad (Bevy warns about vertex-less meshes).
fn write_batch(
    mesh: &mut Mesh,
    mut pos: Vec<[f32; 3]>,
    mut uv: Vec<[f32; 2]>,
    mut col: Vec<[f32; 4]>,
) {
    if pos.is_empty() {
        pos = vec![[0.0; 3]; 4];
        uv = vec![[0.0; 2]; 4];
        col = vec![[0.0; 4]; 4];
    }
    let n = pos.len() as u32 / 4;
    let mut idx = Vec::with_capacity(n as usize * 6);
    for q in 0..n {
        let b = q * 4;
        idx.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    mesh.insert_indices(Indices::U32(idx));
}

fn setup_batches(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<ShapeMaterial>>,
) {
    let handles: [Handle<Mesh>; SHAPE_KINDS] = std::array::from_fn(|k| {
        let mesh = meshes.add(empty_mesh());
        commands.spawn((
            Mesh2d(mesh.clone()),
            MeshMaterial2d(mats.add(ShapeMaterial {
                params: Vec4::new(k as f32, 0.0, 0.0, 0.0),
            })),
            Transform::from_xyz(0.0, 0.0, k as f32 * 0.01),
            NoFrustumCulling,
        ));
        mesh
    });
    commands.insert_resource(ShapeMeshes(handles));
}

/// Shape id used to draw a sim unit kind (Phase 1 kinds: circle, square, triangle, dot-ring).
pub fn shape_of_kind(kind: u8) -> usize {
    kind as usize % SHAPE_KINDS
}

/// Build the per-shape quad batches from the sim. World origin is centred on the screen.
pub fn rebuild_meshes(
    sim: Res<SimRes>,
    colors: Res<TeamColors>,
    scale: Option<Res<UnitScale>>,
    handles: Option<Res<ShapeMeshes>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut stats: ResMut<RenderStats>,
) {
    let Some(handles) = handles else { return };
    let u = &sim.0.units;
    let half = shapefront_sim::WORLD_SIZE as f32 / 2.0;
    let col: [[f32; 4]; 2] = std::array::from_fn(|t| colors.0[t].to_linear().to_f32_array());
    let mut count = [0usize; SHAPE_KINDS];
    for i in 0..u.len() {
        if u.hp[i] > 0 {
            count[shape_of_kind(u.kind[i])] += 1;
        }
    }
    let mut pos: Vec<Vec<[f32; 3]>> = count.iter().map(|&n| Vec::with_capacity(n * 4)).collect();
    let mut uv: Vec<Vec<[f32; 2]>> = count.iter().map(|&n| Vec::with_capacity(n * 4)).collect();
    let mut cl: Vec<Vec<[f32; 4]>> = count.iter().map(|&n| Vec::with_capacity(n * 4)).collect();
    for i in 0..u.len() {
        if u.hp[i] <= 0 {
            continue;
        }
        let k = shape_of_kind(u.kind[i]);
        let x = u.pos_x[i].to_bits() as f32 / 4096.0 - half;
        let y = u.pos_y[i].to_bits() as f32 / 4096.0 - half;
        let h = UNIT_HALF
            * scale
                .as_ref()
                .and_then(|s| s.0.get(i))
                .copied()
                .unwrap_or(1.0);
        pos[k].extend_from_slice(&[
            [x - h, y - h, 0.0],
            [x + h, y - h, 0.0],
            [x + h, y + h, 0.0],
            [x - h, y + h, 0.0],
        ]);
        uv[k].extend_from_slice(&[[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
        let c = col[u.team[i] as usize & 1];
        cl[k].extend_from_slice(&[c, c, c, c]);
    }
    let mut drawn = 0;
    let mut calls = 0;
    for k in 0..SHAPE_KINDS {
        let n = count[k];
        drawn += n;
        calls += (n > 0) as usize;
        let Some(mut mesh) = meshes.get_mut(&handles.0[k]) else {
            continue;
        };
        write_batch(
            &mut mesh,
            std::mem::take(&mut pos[k]),
            std::mem::take(&mut uv[k]),
            std::mem::take(&mut cl[k]),
        );
    }
    stats.drawn = drawn;
    stats.draw_calls = calls;
}
