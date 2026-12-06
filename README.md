# Age of Rust

A playable isometric real-time strategy game in the spirit of **Age of Empires**, written entirely in Rust with [macroquad](https://macroquad.rs). All art is drawn procedurally at runtime, so no copyrighted game assets are needed.

![screenshot](screenshot.png)

## Features

- Isometric 64×64 map with forests, berry bushes, gold and stone mines, water and fog of war.
- Four resources (food, wood, gold, stone), villager gathering with carry capacity and drop-off at Town Centers.
- Buildings: Town Center, House, Barracks. Foundations are constructed by villagers and block movement.
- Unit production queues, rally points, population limits and four ages (Dark → Feudal → Castle → Imperial) that upgrade newly trained units.
- Combat with melee and projectile attacks, armor, Town Center arrow fire, health bars and death.
- Computer opponent that gathers, builds houses and a barracks, trains villagers and soldiers, advances ages and sends attack waves.
- **Campaign with six missions** (conquest, survival and economy objectives), progressive unlocking and a level-select screen, plus a random-map skirmish mode.
- Full HUD: resource bar, objective banner, selection details, contextual command buttons with hotkeys, production queue, minimap, notices, pause/help/end screens.
- Save and load the complete game state (F5 / F9) to timestamped `savegame-*.json` files; the title screen has a **LOAD GAME** menu listing every save, and campaign progress is kept in `campaign.json`.
- Procedurally synthesised sound effects (selection, commands, chopping, building, combat, training, age-ups, victory/defeat) with a mute toggle – no audio files needed.
- Deterministic world generation from a seed (so tests are reproducible).

## Requirements

- macOS, Linux or Windows
- Rust 1.85+ (edition 2024)

Works on Apple Silicon (tested on an arm64 MacBook).

## Run

```bash
cargo run --release
```

The first build downloads macroquad from crates.io. A 1280×800 window opens.

## Controls

| Input | Action |
|---|---|
| Left click | Select unit/building |
| Drag | Box-select your units |
| Shift + click | Add/remove from selection |
| Right click | Context command: move, gather, attack, build, set rally |
| WASD / arrows / screen edge | Pan camera |
| Mouse wheel | Zoom |
| H | Select all Town Centers |
| `.` | Select an idle villager |
| Q / W / E / F | Contextual command-panel hotkeys |
| A then click | Attack-move with soldiers |
| X | Stop selected units |
| Space + drag | Pan the map |
| P | Pause |
| M | Mute/unmute sound |
| F5 / Cmd+S | Save game (to `savegame.json`) |
| F9 / Cmd+O | Load game |
| F1 | Controls overlay |
| Esc | Cancel placement / clear selection |
| R | Replay after victory/defeat |
| N | Next level after a campaign victory |

## How to play

1. Select your villagers and right-click trees, berries, gold or stone to gather. Resources are dropped at the Town Center.
2. Build a **House** (30 wood) before hitting the population cap, then a **Barracks** (175 wood).
3. Train villagers continuously and keep them gathering.
4. Train Militia and Archers, then right-click the enemy base to attack.
5. Advance ages at the Town Center to make your new units stronger.
6. **Complete the mission objective** – usually destroying the enemy Town Center – and protect your own.

## Campaign

Choose **CAMPAIGN** on the title screen. Winning a mission unlocks the next one; progress is saved to `campaign.json`.

| # | Mission | Objective |
|---|---|---|
| 1 | First Steps | Destroy the red Town Center |
| 2 | The Long Winter | Survive 5 minutes |
| 3 | Gold Rush | Stockpile 500 gold |
| 4 | River Crossing | Destroy the fortified enemy Town Center |
| 5 | Imperial Ambition | Crush the red capital |
| 6 | Last Stand | Survive 7 minutes with two Town Centers |

**SKIRMISH** starts a random-map match with the standard rules instead.

## Architecture

```
src/
  main.rs    window, input, camera, screen flow
  game.rs    simulation: map generation, economy, combat, production, selection, fog
  map.rs     terrain grid and A* pathfinding (with string pulling)
  entity.rs  unit/building/resource definitions and stats
  levels.rs  campaign level definitions and persisted progress
  player.rs  resources and age progression
  ai.rs      computer opponent
  render.rs  procedural isometric renderer
  ui.rs      HUD, menus and overlays
  util.rs    isometric camera math, RNG, palette and draw helpers
```

The simulation is independent of the renderer, which is why it can be tested headlessly.

## Tests

```bash
cargo test
```

30 tests cover pathfinding, world generation, gathering and drop-off, population limits, production, construction, combat (melee and arrows), ages, fog of war, victory, AI army creation, campaign objectives and progression, save/load determinism, and a 5-minute soak simulation.

## Prior art

Existing Rust AoE projects were checked first: [Chariot](https://github.com/ChariotEngine/Chariot) is an engine reimplementation that is not playable and requires the original 1997 game CD, and [age-rs](https://github.com/age-rs/age-rs) is an early port of openage's core requiring its C++/Python toolchain. Neither provides a playable game, so this project is a from-scratch, self-contained game.
