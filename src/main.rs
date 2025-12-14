use bevy::{
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    reflect::TypePath,
    render::{
        mesh::MeshVertexBufferLayoutRef,
        render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderRef, SpecializedMeshPipelineError},
    },
    window::PrimaryWindow,
};
use bevy_panorbit_camera::{PanOrbitCamera, PanOrbitCameraPlugin};

// Simulation Constants
// Scaled for visual stability in the engine
const GRAVITY_CONST: f32 = 100.0; 
const BLACK_HOLE_MASS: f32 = 1000.0;
const EVENT_HORIZON_RAD: f32 = 3.0;

#[derive(Component)]
struct CelestialBody {
    mass: f32,
    velocity: Vec3,
}

#[derive(Component)]
struct SkyboxSphere;

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::BLACK))
        .add_plugins((
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Relativistic Black Hole Simulation".into(),
                    ..default()
                }),
                ..default()
            }),
            PanOrbitCameraPlugin,
            MaterialPlugin::<BlackHoleMaterial>::default(),
        ))
        .add_systems(Startup, setup)
        .add_systems(Update, (
            update_uniforms, 
            handle_input,         
            physics_step,               
            planet_lifecycle,
            sync_sphere,
        ))
        .run();
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<BlackHoleMaterial>>,
) {
    // Camera initialized with a large Far Plane to accommodate the skybox sphere
    commands.spawn((
        Camera3dBundle {
            transform: Transform::from_translation(Vec3::new(0.0, 25.0, 70.0))
                .looking_at(Vec3::ZERO, Vec3::Y),
            projection: Projection::Perspective(PerspectiveProjection {
                far: 200_000.0, 
                ..default()
            }),
            ..default()
        },
        PanOrbitCamera::default(),
    ));

    // Scene Lighting
    commands.spawn(PointLightBundle {
        point_light: PointLight {
            intensity: 10_000.0,
            range: 2000.0,
            shadows_enabled: true,
            ..default()
        },
        transform: Transform::from_xyz(50.0, 50.0, 50.0),
        ..default()
    });

    // Inverted Sphere for Raymarching Skybox
    commands.spawn((
        MaterialMeshBundle {
            mesh: meshes.add(Sphere::new(100_000.0).mesh().ico(3).unwrap()), 
            material: materials.add(BlackHoleMaterial {
                params: Vec4::ZERO,
            }),
            transform: Transform::from_xyz(0.0, 0.0, 0.0),
            ..default()
        },
        SkyboxSphere,
    ));
}

fn sync_sphere(
    camera_query: Query<&Transform, (With<Camera>, Without<SkyboxSphere>)>,
    mut sphere_query: Query<&mut Transform, With<SkyboxSphere>>,
) {
    if let Ok(cam_transform) = camera_query.get_single() {
        if let Ok(mut sphere_transform) = sphere_query.get_single_mut() {
            sphere_transform.translation = cam_transform.translation;
        }
    }
}

// N-Body Simulation Step
// Implements Newton's Law of Universal Gravitation with Symplectic Euler integration
fn physics_step(
    time: Res<Time>,
    mut query: Query<(Entity, &mut Transform, &mut CelestialBody)>,
) {
    let dt = time.delta_seconds().min(0.05);
    let bodies: Vec<(Vec3, f32, Entity)> = query.iter().map(|(e, t, b)| (t.translation, b.mass, e)).collect();

    for (entity, mut transform, mut body) in query.iter_mut() {
        let pos = transform.translation;
        let mut force = Vec3::ZERO;

        // Singularity Attraction
        let dist_sq_bh = pos.length_squared();
        if dist_sq_bh > 0.1 {
            let dist_bh = dist_sq_bh.sqrt();
            let dir_bh = -pos / dist_bh; 
            let accel_mag = GRAVITY_CONST * BLACK_HOLE_MASS / dist_sq_bh;
            force += dir_bh * accel_mag; 
        }

        // Mutual Planetary Attraction
        for (other_pos, other_mass, other_entity) in &bodies {
            if *other_entity == entity { continue; } 
            let dir = *other_pos - pos;
            let dist_sq = dir.length_squared();
            if dist_sq < 0.5 { continue; } 
            let accel = GRAVITY_CONST * other_mass / dist_sq;
            force += dir.normalize() * accel;
        }

        body.velocity += force * dt;
        transform.translation += body.velocity * dt;
    }
}

// Handles tidal forces visualization and entity despawn
fn planet_lifecycle(
    mut commands: Commands,
    mut query: Query<(Entity, &mut Transform, &CelestialBody)>,
) {
    for (entity, mut transform, _body) in query.iter_mut() {
        let dist = transform.translation.length();
        
        // Visual "Spaghettification" scaling near the Event Horizon
        if dist < EVENT_HORIZON_RAD * 3.0 {
            let scale_factor = (dist - EVENT_HORIZON_RAD) / (EVENT_HORIZON_RAD * 2.0);
            let safe_scale = scale_factor.clamp(0.05, 1.0);
            transform.scale = Vec3::splat(safe_scale);
        }
        
        if dist < EVENT_HORIZON_RAD {
            commands.entity(entity).despawn();
        }
    }
}

fn handle_input(
    mut commands: Commands,
    mouse_button: Res<ButtonInput<MouseButton>>,
    window_query: Query<&Window, With<PrimaryWindow>>,
    camera_query: Query<(&Camera, &GlobalTransform)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if mouse_button.just_pressed(MouseButton::Right) {
        let (camera, camera_transform) = camera_query.single();
        let window = window_query.single();

        if let Some(cursor_position) = window.cursor_position() {
            if let Some(ray) = camera.viewport_to_world(camera_transform, cursor_position) {
               if ray.direction.y.abs() > 0.01 {
                    let t = -ray.origin.y / ray.direction.y;
                    if t > 0.0 {
                        let spawn_pos = ray.origin + ray.direction * t;
                        let dist = spawn_pos.length();
                        
                        if dist > EVENT_HORIZON_RAD * 2.0 {
                            // Circular orbit velocity: v = sqrt(GM/r)
                            let orbit_speed = (GRAVITY_CONST * BLACK_HOLE_MASS / dist).sqrt();
                            let vel_dir = Vec3::Y.cross(spawn_pos).normalize();
                            
                            let r_col = rand::random::<f32>();
                            let g_col = rand::random::<f32>();

                            commands.spawn((
                                PbrBundle {
                                    mesh: meshes.add(Sphere::new(0.6).mesh().uv(32, 16)),
                                    material: materials.add(StandardMaterial {
                                        base_color: Color::srgb(r_col, g_col, 1.0),
                                        emissive: Color::srgb(r_col * 2.0, g_col * 2.0, 5.0).into(),
                                        perceptual_roughness: 0.2,
                                        ..default()
                                    }),
                                    transform: Transform::from_translation(spawn_pos),
                                    ..default()
                                },
                                CelestialBody {
                                    mass: 5.0,
                                    velocity: vel_dir * orbit_speed,
                                },
                            ));
                        }
                    }
                }
            }
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
struct BlackHoleMaterial {
    #[uniform(0)]
    params: Vec4, 
}

impl Material for BlackHoleMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/black_hole.wgsl".into() 
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    // Disable backface culling to render from inside the volume
    fn specialize(
        _pipeline: &MaterialPipeline<Self>,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

fn update_uniforms(
    time: Res<Time>,
    camera_query: Query<&Transform, With<Camera>>,
    mut materials: ResMut<Assets<BlackHoleMaterial>>,
) {
    let camera_transform = camera_query.single();
    let cam_pos = camera_transform.translation;
    let t = time.elapsed_seconds();
    for (_, mat) in materials.iter_mut() {
        mat.params = Vec4::new(cam_pos.x, cam_pos.y, cam_pos.z, t);
    }
}