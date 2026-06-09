//! RIPOSTE — a 1v1 dueling game about baiting, not mashing.
//! The enemy's attacks are telegraphed. Its cooldowns are hidden.
//! Make it whiff. Punish the recovery. First to 3.

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::post_process::bloom::Bloom;
use bevy::render::view::Hdr;
use bevy::prelude::*;

// Crimson Elite palette
const BG: Color = Color::srgb(0.02, 0.018, 0.028);
const CRIMSON: Color = Color::linear_rgb(5.0, 0.35, 0.9);
const GOLD: Color = Color::linear_rgb(6.0, 4.0, 1.2);
const STEEL: Color = Color::linear_rgb(2.0, 3.2, 5.0); // the rival's cold light
const RING_DIM: Color = Color::linear_rgb(0.5, 0.12, 0.25);

const ARENA_RADIUS: f32 = 300.0;
const PLAYER_SPEED: f32 = 300.0;
const DASH_SPEED: f32 = 950.0;
const DASH_TIME: f32 = 0.14;
const DASH_COOLDOWN: f32 = 0.9;

#[derive(Component)]
struct Player {
    dash_left: f32,     // time remaining in current dash (i-frames while > 0)
    dash_cd: f32,       // cooldown until next dash
    dash_dir: Vec2,
    facing: Vec2,
}

#[derive(Component)]
struct Rival;

/// Fading afterimage left behind during dashes.
#[derive(Component)]
struct Afterimage {
    ttl: f32,
    life: f32,
}

fn main() {
    App::new()
        .insert_resource(ClearColor(BG))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "RIPOSTE".into(),
                resolution: (1280, 720).into(),
                ..default()
            }),
            ..default()
        }))
        .add_systems(Startup, setup)
        .add_systems(Update, (move_player, fade_afterimages))
        .run();
}

fn setup(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Hdr,
        Tonemapping::AcesFitted,
        Bloom {
            intensity: 0.32,
            ..Bloom::NATURAL
        },
    ));

    // The dueling ring: a circle of 72 glowing segments.
    let segments = 72;
    for i in 0..segments {
        let angle = i as f32 / segments as f32 * std::f32::consts::TAU;
        let pos = Vec2::from_angle(angle) * ARENA_RADIUS;
        commands.spawn((
            Sprite::from_color(RING_DIM, Vec2::new(22.0, 3.0)),
            Transform::from_translation(pos.extend(-0.5))
                .with_rotation(Quat::from_rotation_z(angle + std::f32::consts::FRAC_PI_2)),
        ));
    }
    // Center mark.
    commands.spawn((
        Sprite::from_color(RING_DIM.with_alpha(0.6), Vec2::new(34.0, 2.0)),
        Transform::from_xyz(0.0, 0.0, -0.6),
    ));
    commands.spawn((
        Sprite::from_color(RING_DIM.with_alpha(0.6), Vec2::new(2.0, 34.0)),
        Transform::from_xyz(0.0, 0.0, -0.6),
    ));

    // You: crimson diamond, south position.
    commands.spawn((
        Player {
            dash_left: 0.0,
            dash_cd: 0.0,
            dash_dir: Vec2::ZERO,
            facing: Vec2::Y,
        },
        Sprite::from_color(CRIMSON, Vec2::splat(26.0)),
        Transform::from_xyz(0.0, -160.0, 1.0)
            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_4)),
    ));

    // The rival: steel diamond, north position.
    commands.spawn((
        Rival,
        Sprite::from_color(STEEL, Vec2::splat(26.0)),
        Transform::from_xyz(0.0, 160.0, 1.0)
            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_4)),
    ));
}

fn move_player(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    mut query: Query<(&mut Player, &mut Transform, &Sprite)>,
) {
    let Ok((mut player, mut tf, sprite)) = query.single_mut() else {
        return;
    };
    let dt = time.delta_secs();

    let mut dir = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) {
        dir.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) {
        dir.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyA) {
        dir.x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) {
        dir.x += 1.0;
    }
    let dir = dir.normalize_or_zero();
    if dir != Vec2::ZERO {
        player.facing = dir;
    }

    player.dash_cd = (player.dash_cd - dt).max(0.0);

    // Dash: space or right-click, in the move direction (or facing if standing).
    let wants_dash = keys.just_pressed(KeyCode::Space)
        || buttons.just_pressed(MouseButton::Right);
    if wants_dash && player.dash_cd <= 0.0 && player.dash_left <= 0.0 {
        player.dash_left = DASH_TIME;
        player.dash_cd = DASH_COOLDOWN;
        player.dash_dir = if dir != Vec2::ZERO { dir } else { player.facing };
    }

    let velocity = if player.dash_left > 0.0 {
        player.dash_left -= dt;
        // Afterimage trail while dashing.
        commands.spawn((
            Afterimage {
                ttl: 0.22,
                life: 0.22,
            },
            Sprite::from_color(sprite.color.with_alpha(0.5), Vec2::splat(26.0)),
            Transform::from_translation(tf.translation.with_z(0.5)).with_rotation(tf.rotation),
        ));
        player.dash_dir * DASH_SPEED
    } else {
        dir * PLAYER_SPEED
    };

    let next = tf.translation.truncate() + velocity * dt;
    // Keep duelists inside the ring.
    let clamped = if next.length() > ARENA_RADIUS - 16.0 {
        next.normalize() * (ARENA_RADIUS - 16.0)
    } else {
        next
    };
    tf.translation = clamped.extend(1.0);
}

fn fade_afterimages(
    mut commands: Commands,
    time: Res<Time>,
    mut images: Query<(Entity, &mut Afterimage, &mut Sprite)>,
) {
    for (entity, mut img, mut sprite) in &mut images {
        img.ttl -= time.delta_secs();
        if img.ttl <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        sprite.color = sprite.color.with_alpha(0.5 * img.ttl / img.life);
    }
}
