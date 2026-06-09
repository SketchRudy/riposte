# RIPOSTE

A 1v1 dueling game about **baiting, not mashing**. The rival's attacks are
telegraphed. Its cooldowns are hidden. You win by making it whiff and
punishing the recovery — first to 3 rounds.

Built in Rust + [Bevy 0.17](https://bevy.org), written entirely by an AI agent
and verified headlessly — including a small computer-vision test harness the
agent wrote to playtest its own duel AI.

## The duel

- The rival **circles** you at its preferred range, strafing unpredictably.
- Step into range while its lunge is off cooldown and it **will** commit:
  it blazes white, rears back (~0.4s), then lunges at where you *were*.
- It is **guarded** at all times except while recovering from a whiffed
  lunge — your pokes ricochet off with steel sparks.
- After a lunge it's **spent** for ~0.85s: dim, slow, and vulnerable.
  That's your window. Chase it and strike.
- Its lunge cooldown is **never shown**. Tracking it in your head is the game.

## Controls

- **WASD** — move
- **Mouse** — aim · **left click** — blade poke
- **Space / right click** — dash (i-frames; dodge *through* the lunge)
- **R** — rematch after the match ends

## Run it

```sh
cd riposte
cargo run
```

First build compiles the engine (several minutes); after that, seconds.
