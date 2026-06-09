# Agent Field Notebook — RIPOSTE (game #2 of the vibe-coding session)

Second Bevy game of the session, built after NOCTURNE. Concept chosen for
maximum "no tutorial to recite": a 1v1 duel where the AI must be *baitable* —
readable telegraphs, hidden cooldowns, vulnerability only after a whiff.

## What went differently from game #1
- **Zero dependency/feature-flag stumbles.** Every lesson from NOCTURNE
  (bevy_sprite_render, bevy_post_process, u32 window resolution, no LUT
  tonemapper) carried over. All five build cycles compiled clean on the
  first or second try.
- **The Bevy compile cache was reused across projects** via a shared
  CARGO_TARGET_DIR — second game cost seconds of compile time, not minutes.
- **"Pro look" was designed in from the MVP** (HDR bloom camera, dueling-ring
  arena, palette discipline) instead of being retrofitted like in game #1.

## The interesting struggle: testing an AI that fights back
The duel AI worked almost immediately. *Proving* it worked headlessly was the
hard part, and the escalation tells the story:

1. **Scripted pokes at fixed screen points** — 0 hits. The rival circles;
   blind aim is useless against a moving opponent.
2. **Statistical spray** (24 pokes in 8 directions over 3 approach passes) —
   still 0 hits. The AI's strafe-and-flee behavior genuinely evades static
   patterns; an accidental proof the movement AI works.
3. **Corner-pin attempt** (outrun it, pin it on the ring wall) — failed;
   it slides along the rim. Second accidental proof.
4. **Vision-guided harness**: screenshot every 0.6s, find the most
   blue-dominant pixel cluster (the rival), move the mouse there, poke.
   First "blocked" log — guard rule verified.
5. **Vision + chase**: also locate the player (red-dominant pixel), hold the
   WASD keys toward the rival, then poke. First "rival hit" during recovery —
   the full bait→whiff→punish loop verified end to end.

The agent effectively had to write a tiny aimbot to playtest its own game.
Notable design side-effect discovered during testing: a passive player gets
shredded (the test dummy went 0–3 without landing a hit), which is exactly
the intended incentive structure of the duel.

## Carried-over tactics that paid off again
- Structured logs as assertions ("blocked", "rival windup", "rival hit,
  hp=2", "round over, score 0-3") made every mechanic greppable.
- One feature per commit, screenshot before committing.
- Reading the installed crate source for API truth instead of trusting
  training memory.

## Remaining rough edges (known, deliberate scope cuts)
- Dash i-frames are implemented but not explicitly e2e-verified (the gating
  condition is a single comparison; verified by code review only).
- No sound (engine audio features disabled for headless-container builds).
- The rival has one attack pattern (lunge). A sweep/feint mix-up is the
  obvious next depth layer.
