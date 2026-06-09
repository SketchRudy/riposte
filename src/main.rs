//! RIPOSTE — a 1v1 dueling game about baiting, not mashing.
//! The enemy's attacks are telegraphed. Its cooldowns are hidden.
//! Make it whiff. Punish the recovery. First to 3.

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::post_process::bloom::Bloom;
use bevy::render::view::Hdr;
use bevy::prelude::*;
use rand::Rng;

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
struct Rival {
    state: RivalState,
    lunge_cd: f32,    // hidden from the player — tracking it in your head IS the game
    strafe_dir: f32,  // current circling direction
    rethink: f32,     // time until it may flip strafe direction
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum RivalState {
    Stalk,
    Windup { left: f32 },
    Lunge { dir: Vec2, left: f32, has_hit: bool },
    Recover { left: f32 },
}

const RIVAL_SPEED: f32 = 230.0;
const RIVAL_PREFERRED_RANGE: f32 = 160.0;
const LUNGE_TRIGGER_RANGE: f32 = 215.0;
const LUNGE_SPEED: f32 = 1150.0;
const LUNGE_TIME: f32 = 0.22;
const WINDUP_TIME: f32 = 0.42;
const RECOVER_TIME: f32 = 0.85;
const LUNGE_COOLDOWN: f32 = 2.6;

/// Fading afterimage left behind during dashes.
#[derive(Component)]
struct Afterimage {
    ttl: f32,
    life: f32,
}

/// The player's blade arc — brief hitbox that flashes in front of you.
#[derive(Component)]
struct Blade {
    ttl: f32,
    has_hit: bool,
}

#[derive(Component)]
struct Health {
    hp: i32,
    max: i32,
}

/// Marks HP bar segments: which fighter, which segment index.
#[derive(Component)]
struct HpPip {
    rival: bool,
    index: i32,
}

#[derive(Resource, Default)]
struct AttackCooldown(f32);

#[derive(States, Clone, PartialEq, Eq, Hash, Debug, Default)]
enum Phase {
    #[default]
    Fighting,
    RoundEnd,
    MatchOver,
}

#[derive(Resource, Default)]
struct Score {
    you: u32,
    rival: u32,
}

#[derive(Resource)]
struct RoundTimer(Timer);

#[derive(Component)]
struct Banner;

#[derive(Component)]
struct ScoreText;

const ROUNDS_TO_WIN: u32 = 3;

const POKE_COOLDOWN: f32 = 0.45;
const POKE_RANGE: f32 = 52.0;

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
        .init_resource::<AttackCooldown>()
        .init_resource::<Score>()
        .insert_resource(RoundTimer(Timer::from_seconds(1.4, TimerMode::Once)))
        .init_state::<Phase>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                move_player,
                player_attack,
                update_blades,
                rival_brain,
                check_round_over,
            )
                .run_if(in_state(Phase::Fighting)),
        )
        .add_systems(Update, (fade_afterimages, update_hp_bars))
        .add_systems(Update, round_end_tick.run_if(in_state(Phase::RoundEnd)))
        .add_systems(Update, rematch.run_if(in_state(Phase::MatchOver)))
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
        Health { hp: 3, max: 3 },
        Sprite::from_color(CRIMSON, Vec2::splat(26.0)),
        Transform::from_xyz(0.0, -160.0, 1.0)
            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_4)),
    ));

    // The rival: steel diamond, north position.
    commands.spawn((
        Rival {
            state: RivalState::Stalk,
            lunge_cd: 1.5,
            strafe_dir: 1.0,
            rethink: 1.0,
        },
        Health { hp: 3, max: 3 },
        Sprite::from_color(STEEL, Vec2::splat(26.0)),
        Transform::from_xyz(0.0, 160.0, 1.0)
            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_4)),
    ));

    // Score and banner text.
    commands.spawn((
        ScoreText,
        Text2d::new("0  -  0"),
        TextFont::from_font_size(30.0),
        TextColor(GOLD),
        Transform::from_xyz(0.0, ARENA_RADIUS + 40.0, 5.0),
    ));
    commands.spawn((
        Banner,
        Text2d::new(""),
        TextFont::from_font_size(48.0),
        TextColor(GOLD),
        Transform::from_xyz(0.0, 0.0, 6.0),
    ));

    // Segmented HP bars: yours bottom-left (crimson), rival's top-right (steel).
    for i in 0..3 {
        let off = i as f32 * 46.0;
        commands.spawn((
            HpPip { rival: false, index: i },
            Sprite::from_color(CRIMSON, Vec2::new(40.0, 8.0)),
            Transform::from_xyz(-ARENA_RADIUS - 200.0 + off, -ARENA_RADIUS + 20.0, 5.0),
        ));
        commands.spawn((
            HpPip { rival: true, index: i },
            Sprite::from_color(STEEL, Vec2::new(40.0, 8.0)),
            Transform::from_xyz(ARENA_RADIUS + 110.0 + off, ARENA_RADIUS - 20.0, 5.0),
        ));
    }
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

/// World-space cursor position.
fn cursor_world_pos(
    window: &Window,
    camera: &Camera,
    camera_transform: &GlobalTransform,
) -> Option<Vec2> {
    let cursor = window.cursor_position()?;
    camera.viewport_to_world_2d(camera_transform, cursor).ok()
}

fn player_attack(
    mut commands: Commands,
    buttons: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    mut cooldown: ResMut<AttackCooldown>,
    windows: Query<&Window>,
    camera: Query<(&Camera, &GlobalTransform)>,
    player: Query<&Transform, With<Player>>,
) {
    cooldown.0 = (cooldown.0 - time.delta_secs()).max(0.0);
    if !buttons.just_pressed(MouseButton::Left) || cooldown.0 > 0.0 {
        return;
    }
    let (Ok(window), Ok((cam, cam_tf)), Ok(player_tf)) =
        (windows.single(), camera.single(), player.single())
    else {
        return;
    };
    let origin = player_tf.translation.truncate();
    let aim = cursor_world_pos(window, cam, cam_tf)
        .map(|target| (target - origin).normalize_or_zero())
        .unwrap_or(Vec2::Y);
    if aim == Vec2::ZERO {
        return;
    }
    cooldown.0 = POKE_COOLDOWN;

    // The blade: a gold slash that lives for a few frames in front of you.
    let blade_pos = origin + aim * 38.0;
    commands.spawn((
        Blade {
            ttl: 0.1,
            has_hit: false,
        },
        Sprite::from_color(GOLD, Vec2::new(34.0, 7.0)),
        Transform::from_translation(blade_pos.extend(1.5))
            .with_rotation(Quat::from_rotation_z(aim.y.atan2(aim.x))),
    ));
}

fn update_blades(
    mut commands: Commands,
    time: Res<Time>,
    mut blades: Query<(Entity, &mut Blade, &Transform, &mut Sprite)>,
    mut rival: Query<(&Rival, &Transform, &mut Health, &mut Sprite), Without<Blade>>,
) {
    for (entity, mut blade, blade_tf, mut sprite) in &mut blades {
        blade.ttl -= time.delta_secs();
        if blade.ttl <= 0.0 {
            commands.entity(entity).despawn();
            continue;
        }
        sprite.color = sprite.color.with_alpha((blade.ttl / 0.1).clamp(0.0, 1.0));

        if blade.has_hit {
            continue;
        }
        let Ok((rival_state, rival_tf, mut health, mut rival_sprite)) = rival.single_mut()
        else {
            continue;
        };
        let blade_pos = blade_tf.translation.truncate();
        let rival_pos = rival_tf.translation.truncate();
        if blade_pos.distance(rival_pos) < POKE_RANGE * 0.6 {
            blade.has_hit = true;
            let mut rng = rand::thread_rng();
            // Guarded unless it's recovering from a whiffed lunge.
            // Bait the lunge. Dodge it. THEN strike.
            if matches!(rival_state.state, RivalState::Recover { .. }) {
                health.hp -= 1;
                rival_sprite.color = Color::linear_rgb(9.0, 9.0, 10.0); // hit flash
                info!("rival hit, hp={}", health.hp);
                for _ in 0..8 {
                    let angle = rng.gen_range(0.0..std::f32::consts::TAU);
                    commands.spawn((
                        Afterimage { ttl: 0.3, life: 0.3 },
                        Sprite::from_color(GOLD, Vec2::splat(4.0)),
                        Transform::from_translation(
                            (rival_pos + Vec2::from_angle(angle) * 14.0).extend(1.6),
                        ),
                    ));
                }
            } else {
                info!("blocked");
                // Steel sparks ricochet off the guard.
                for _ in 0..5 {
                    let angle = rng.gen_range(0.0..std::f32::consts::TAU);
                    commands.spawn((
                        Afterimage { ttl: 0.2, life: 0.2 },
                        Sprite::from_color(STEEL, Vec2::splat(3.0)),
                        Transform::from_translation(
                            (rival_pos + Vec2::from_angle(angle) * 18.0).extend(1.6),
                        ),
                    ));
                }
            }
        }
    }
}

/// The rival's whole mind. Readable telegraphs, hidden cooldowns, honest whiffs.
fn rival_brain(
    mut commands: Commands,
    time: Res<Time>,
    mut rival: Query<(&mut Rival, &mut Transform, &mut Sprite), Without<Player>>,
    mut player: Query<(&mut Player, &mut Health, &Transform), Without<Rival>>,
) {
    let (Ok((mut rival, mut tf, mut sprite)), Ok((player_data, mut player_hp, player_tf))) =
        (rival.single_mut(), player.single_mut())
    else {
        return;
    };
    let dt = time.delta_secs();
    let pos = tf.translation.truncate();
    let player_pos = player_tf.translation.truncate();
    let to_player = player_pos - pos;
    let dist = to_player.length();

    rival.lunge_cd = (rival.lunge_cd - dt).max(0.0);

    match rival.state {
        RivalState::Stalk => {
            sprite.color = STEEL;
            // Circle the player at preferred range; drift in or out to hold it.
            rival.rethink -= dt;
            if rival.rethink <= 0.0 {
                let mut rng = rand::thread_rng();
                if rng.gen_bool(0.35) {
                    rival.strafe_dir = -rival.strafe_dir;
                }
                rival.rethink = rng.gen_range(0.7..1.6);
            }
            let radial = to_player.normalize_or_zero();
            let tangent = Vec2::new(-radial.y, radial.x) * rival.strafe_dir;
            let range_err = (dist - RIVAL_PREFERRED_RANGE) / RIVAL_PREFERRED_RANGE;
            let steer = (tangent + radial * range_err.clamp(-1.0, 1.0)).normalize_or_zero();
            let next = pos + steer * RIVAL_SPEED * dt;
            tf.translation = clamp_to_ring(next).extend(1.0);
            tf.rotate_z(0.9 * dt);

            // The bait: step into range while its lunge is up, and it WILL commit.
            if rival.lunge_cd <= 0.0 && dist < LUNGE_TRIGGER_RANGE {
                info!("rival windup");
                rival.state = RivalState::Windup { left: WINDUP_TIME };
            }
        }
        RivalState::Windup { left } => {
            // Telegraph: blazes white, rears back slightly. This is your cue to dash.
            sprite.color = Color::linear_rgb(8.0, 8.5, 10.0);
            let recoil = -to_player.normalize_or_zero() * 40.0 * dt;
            tf.translation += recoil.extend(0.0);
            let left = left - dt;
            if left <= 0.0 {
                // Commits to where you ARE at this instant. Dash now and it whiffs.
                rival.state = RivalState::Lunge {
                    dir: to_player.normalize_or_zero(),
                    left: LUNGE_TIME,
                    has_hit: false,
                };
            } else {
                rival.state = RivalState::Windup { left };
            }
        }
        RivalState::Lunge {
            dir,
            left,
            mut has_hit,
        } => {
            sprite.color = Color::linear_rgb(4.0, 6.0, 9.0);
            let next = pos + dir * LUNGE_SPEED * dt;
            tf.translation = clamp_to_ring(next).extend(1.0);
            // Lunge trail.
            commands.spawn((
                Afterimage { ttl: 0.2, life: 0.2 },
                Sprite::from_color(STEEL.with_alpha(0.5), Vec2::splat(26.0)),
                Transform::from_translation(pos.extend(0.5)).with_rotation(tf.rotation),
            ));
            // Connect? Dash i-frames beat it.
            if !has_hit && dist < 30.0 && player_data.dash_left <= 0.0 {
                has_hit = true;
                player_hp.hp -= 1;
                info!("player hit, hp={}", player_hp.hp);
                let mut rng = rand::thread_rng();
                for _ in 0..10 {
                    let a = rng.gen_range(0.0..std::f32::consts::TAU);
                    commands.spawn((
                        Afterimage { ttl: 0.35, life: 0.35 },
                        Sprite::from_color(CRIMSON, Vec2::splat(5.0)),
                        Transform::from_translation(
                            (player_pos + Vec2::from_angle(a) * 16.0).extend(1.6),
                        ),
                    ));
                }
            }
            let left = left - dt;
            rival.state = if left <= 0.0 {
                rival.lunge_cd = LUNGE_COOLDOWN;
                info!("rival recovering");
                RivalState::Recover {
                    left: RECOVER_TIME,
                }
            } else {
                RivalState::Lunge { dir, left, has_hit }
            };
        }
        RivalState::Recover { left } => {
            // Spent. Dim, slow, and — crucially — vulnerable. This is your window.
            sprite.color = Color::linear_rgb(0.5, 0.8, 1.3);
            let drift = -to_player.normalize_or_zero() * 40.0 * dt;
            tf.translation = clamp_to_ring(pos + drift).extend(1.0);
            let left = left - dt;
            rival.state = if left <= 0.0 {
                RivalState::Stalk
            } else {
                RivalState::Recover { left }
            };
        }
    }
}

fn check_round_over(
    mut next_phase: ResMut<NextState<Phase>>,
    mut score: ResMut<Score>,
    mut timer: ResMut<RoundTimer>,
    fighters: Query<(&Health, Option<&Rival>)>,
    mut banner: Query<(&mut Text2d, &mut TextColor), With<Banner>>,
    mut score_text: Query<&mut Text2d, (With<ScoreText>, Without<Banner>)>,
) {
    let mut you_down = false;
    let mut rival_down = false;
    for (health, is_rival) in &fighters {
        if health.hp <= 0 {
            if is_rival.is_some() {
                rival_down = true;
            } else {
                you_down = true;
            }
        }
    }
    if !you_down && !rival_down {
        return;
    }

    let (Ok((mut text, mut color)), Ok(mut score_t)) =
        (banner.single_mut(), score_text.single_mut())
    else {
        return;
    };
    if rival_down {
        score.you += 1;
        text.0 = "ROUND: CRIMSON".into();
        color.0 = CRIMSON;
    } else {
        score.rival += 1;
        text.0 = "ROUND: STEEL".into();
        color.0 = STEEL;
    }
    score_t.0 = format!("{}  -  {}", score.you, score.rival);
    info!("round over, score {}-{}", score.you, score.rival);
    timer.0 = Timer::from_seconds(1.4, TimerMode::Once);
    next_phase.set(Phase::RoundEnd);
}

#[allow(clippy::too_many_arguments)]
fn round_end_tick(
    mut commands: Commands,
    time: Res<Time>,
    mut timer: ResMut<RoundTimer>,
    score: Res<Score>,
    mut next_phase: ResMut<NextState<Phase>>,
    mut banner: Query<(&mut Text2d, &mut TextColor), With<Banner>>,
    mut player: Query<(&mut Player, &mut Health, &mut Transform), Without<Rival>>,
    mut rival: Query<(&mut Rival, &mut Health, &mut Transform), Without<Player>>,
    cleanup: Query<Entity, Or<(With<Blade>, With<Afterimage>)>>,
) {
    timer.0.tick(time.delta());
    if !timer.0.is_finished() {
        return;
    }
    let Ok((mut text, mut color)) = banner.single_mut() else {
        return;
    };

    if score.you >= ROUNDS_TO_WIN || score.rival >= ROUNDS_TO_WIN {
        if score.you >= ROUNDS_TO_WIN {
            text.0 = "VICTORY\nyou read every move\npress R to rematch".into();
            color.0 = GOLD;
        } else {
            text.0 = "OUTPLAYED\nit read you first\npress R to rematch".into();
            color.0 = STEEL;
        }
        next_phase.set(Phase::MatchOver);
        return;
    }

    // Reset the round.
    for entity in &cleanup {
        commands.entity(entity).despawn();
    }
    if let Ok((mut player, mut hp, mut tf)) = player.single_mut() {
        hp.hp = hp.max;
        tf.translation = Vec3::new(0.0, -160.0, 1.0);
        player.dash_left = 0.0;
        player.dash_cd = 0.0;
    }
    if let Ok((mut rival, mut hp, mut tf)) = rival.single_mut() {
        hp.hp = hp.max;
        tf.translation = Vec3::new(0.0, 160.0, 1.0);
        rival.state = RivalState::Stalk;
        rival.lunge_cd = 1.5;
    }
    text.0 = "".into();
    next_phase.set(Phase::Fighting);
}

fn rematch(
    keys: Res<ButtonInput<KeyCode>>,
    mut score: ResMut<Score>,
    mut timer: ResMut<RoundTimer>,
    mut next_phase: ResMut<NextState<Phase>>,
    mut score_text: Query<&mut Text2d, With<ScoreText>>,
) {
    if !keys.just_pressed(KeyCode::KeyR) {
        return;
    }
    *score = Score::default();
    if let Ok(mut text) = score_text.single_mut() {
        text.0 = "0  -  0".into();
    }
    // Reuse the round-end path to reset the arena cleanly.
    timer.0 = Timer::from_seconds(0.01, TimerMode::Once);
    next_phase.set(Phase::RoundEnd);
}

fn clamp_to_ring(p: Vec2) -> Vec2 {
    if p.length() > ARENA_RADIUS - 16.0 {
        p.normalize() * (ARENA_RADIUS - 16.0)
    } else {
        p
    }
}

fn update_hp_bars(
    fighters: Query<(&Health, Option<&Rival>)>,
    mut pips: Query<(&HpPip, &mut Sprite)>,
) {
    let mut player_hp = 0;
    let mut rival_hp = 0;
    for (health, is_rival) in &fighters {
        if is_rival.is_some() {
            rival_hp = health.hp;
        } else {
            player_hp = health.hp;
        }
    }
    for (pip, mut sprite) in &mut pips {
        let hp = if pip.rival { rival_hp } else { player_hp };
        let on = pip.index < hp;
        sprite.color = sprite.color.with_alpha(if on { 1.0 } else { 0.12 });
    }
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
