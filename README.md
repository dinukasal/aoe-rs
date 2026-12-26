# Age of Rust

A playable isometric real-time strategy game in the spirit of **Age of Empires**, written entirely in Rust with [macroquad](https://macroquad.rs). All art is generated in code at runtime (shaded 3D models for units, vehicles, ships and buildings, and a shader for the ground and water), so no copyrighted game assets are needed.

![Every unit and building in Age of Rust version 2](screenshot.jpg)

## Features

- Isometric 64×64 map with forests, berry bushes, gold and stone mines, water and fog of war.
- Four resources (food, wood, gold, stone), villager gathering with carry capacity and drop-off at Town Centers.
- Buildings: Town Center, House, **Farm**, **Barracks**, **Archery Range**, **Stable**, **Siege Workshop**, **Temple**, Watch Tower (a stone-powered defensive tower), Dock, and **Walls and Gates** you can drag to enclose an area. Foundations are constructed by villagers and block movement; gates are doorways anyone can pass until you lock them, which shuts them to everyone.
- **Farms**: a renewable food source (60 wood) that villagers work, so you never run dry on a map without fish.
- **Military buildings**: Barracks trains Militia and Spearmen; Archery Range trains Archers and Horse Archers; Stable trains Knights and Horse Carriages; Siege Workshop trains Battering Rams and Catapults.
- **Five soldier types**: Militia (all-round melee), Archer (ranged), Spearman (braces to deal double damage to cavalry), Knight (heavy fast cavalry) and Horse Archer (fast ranged cavalry).
- **Horse Carriage**: a heavy armoured cavalry unit trained at the Stable.
- **Siege vehicles**: a **Battering Ram** (armoured, slow, and devastating against buildings) and a **Catapult** (long-ranged stone thrower), both trained at the Siege Workshop and both dealing heavy bonus damage to structures.
- **Temple and Preachers**: build a Temple (175 wood) and train Preachers, support units that heal wounded allies (right-click a wounded unit or let them tend nearby allies) and **convert enemy units**: right-click an enemy unit to channel for 5 seconds; moving or taking damage interrupts it, and a 10-second cooldown follows a successful conversion. Preachers do not fight.
- **Fishing**: villagers can net fish shoals that touch the shore (right-click a shoal from the bank), and fishing boats work the open sea and drop their catch at a Dock. War galleys rule the water and loose arrows. In the Castle Age their arrows blaze (splashing fire damage) and in the Imperial Age they hit buildings far harder.
- **Navy**: the Dock also builds the much larger **War Galleon** (a heavy flagship with double the galley's hull and guns) and the **Transport Ship**, which carries up to ten soldiers across the water. Right-click a friendly transport with soldiers to board, then right-click land with the loaded transport to unload.
- **Four skirmish maps**: Twin Lakes, The Great Sea, Archipelago and Riverlands, each with its own seas, fish and a long winding river network that reaches every base region so warships can travel between them, plus **easy, medium and hard** computer opponents and a choice of **1, 2 or 3 opponents** (up to four players in total, each with its own colour and base).
- **Online multiplayer** for two to four players in the browser: create a game, share the code or invitation link, and play. Needs the small server in `server/`.
- **Four peoples** for skirmish and multiplayer: Britons, Franks, Mongols and Vikings, each with its own bonuses and a unique Castle Age unit (Longbowman, Axe Thrower, Mangudai, Berserker).
- **Blacksmith and Market**: research three levels of weapons, arrows, armour and gathering carts, and buy or sell resources for gold at prices that move with each trade.
- **New ways to win** outside the campaign: build a **Wonder** (Imperial Age) and keep it standing for 3:20, or have Preachers carry every **relic** to your Temples and hold them that long. Relics in a Temple also earn gold.
- Unit production queues, rally points, population limits and four ages (Dark → Feudal → Castle → Imperial) that upgrade newly trained units. Rally a Town Center onto a resource and new villagers start gathering it.
- Combat with melee and projectile attacks, armor, Town Center and Watch Tower arrow fire, health bars and death.
- Computer opponent that gathers, builds houses, military production buildings and towers, expands to a second Town Center, trains villagers and soldiers, advances ages and sends attack waves.
- **Delete and cancel**: remove your own units, ships and buildings, or cancel a construction and get back the unbuilt share of its price. Your last Town Center cannot be deleted.
- **Campaign with fourteen missions** (conquest, survival and economy objectives), eight of them retelling historical battles, with a story before each one, each on its own map, with progressive unlocking and a level-select screen, plus skirmish on a chosen map.
- Full HUD: resource bar, objective banner, selection details, contextual command buttons with hotkeys, production queue, minimap, notices, pause/help/end screens. The alarm notices when your buildings are under attack.
- **Repairs**: villagers can mend damaged buildings and military vehicles (right-click your own damaged building, siege engine or war carriage) at the cost of half its original price in resources, so a tower that survived a raid is not permanently weakened. Computer opponents repair too when they have spare villagers.
- In-game Escape menu: resume, save the game, load a saved game from the save list, or view your stats (also reachable from the ≡ button next to pause).
- Quality-of-life controls: number-key control groups, double-click to select all units of a type on screen, idle-villager cycling, box select, Shift-additive selection and an adjustable HUD text size (Ctrl + = / Ctrl + -).
- Save and load the complete game state (F5 / F9) to timestamped `savegame-*.json` files; the title screen has a **LOAD GAME** menu listing every save, and campaign progress is kept in `campaign.json`.
- Procedurally synthesised sound effects (selection, commands, chopping, mining, building, collapsing buildings, combat clashes and bow shots, training, age-ups, separate alarms when your buildings or your units are attacked, victory/defeat) and two looping music tracks (a calm menu theme and a marching battle theme), all generated in code with a mute toggle – no audio files needed.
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
| Double click | Select all units of that type on screen |
| Drag | Box-select your units |
| Shift + click | Add/remove from selection |
| Ctrl/Cmd + 1-9 | Assign control group |
| 1-9 (tap twice) | Select control group (and centre camera) |
| Right click | Context command: move, gather, attack, heal or convert (with a Preacher), repair (a damaged building or military vehicle), set rally |
| WASD / arrows / screen edge | Pan camera |
| Shift + WASD / arrows | Pan the camera faster |
| Space + drag / middle drag | Pan the map |
| Ctrl + = / Ctrl + - | Increase / decrease HUD text size |
| Mouse wheel | Zoom |
| H | Select all Town Centers |
| `.` | Cycle idle villagers |
| Q / W | Contextual command-panel hotkeys (Barracks: Militia, Spearman; Archery Range: Archer, Horse Archer; Stable: Knight, Horse Carriage; Siege Workshop: Battering Ram, Catapult) |
| A / S / D (villager selected) | Place an Archery Range / Stable / Siege Workshop |
| F (villager selected) | Place a Farm |
| G / B (villager selected) | Place Walls / a Gate |
| A then click | Attack-move with soldiers |
| V / C / Z / N (villager selected) | Place a Temple / Blacksmith / Market / Wonder |
| E (military building selected) | Train your people's unique unit |
| Q / W / E (Blacksmith), Q (Market) | Research |
| X | Stop selected units |
| Delete / Backspace | Delete the selection, or cancel a construction |
| L (Gate selected) | Lock / unlock the gate |
| Space + drag | Pan the map |
| P | Pause |
| M | Mute/unmute sound |
| F5 / Cmd+S | Save game (also via SAVE GAME in the Esc menu) |
| F9 / Cmd+O | Load game |
| F1 | Controls overlay |
| Esc | Cancel placement / open the game menu (resume, load, stats) |
| R | Replay after victory/defeat |
| N | Next level after a campaign victory |

## How to play

1. Select your villagers and right-click trees, berries, gold or stone to gather. Resources are dropped at the Town Center. Build a **Farm** (60 wood) for a renewable food supply.
2. Build a **House** (30 wood) before hitting the population cap, then a **Barracks** (175 wood) for infantry, an **Archery Range** (175 wood) for archers, a **Stable** (175 wood) for cavalry, and a **Siege Workshop** (200 wood) for siege engines. A **Watch Tower** (100 wood, 50 stone) defends your base with arrows.
3. Train villagers continuously and keep them gathering.
4. Train Militia, Archers, Spearmen, Knights, Horse Archers and Horse Carriages, then right-click the enemy base to attack. Spearmen counter cavalry.
5. Advance ages at the Town Center to make your new units stronger.
6. Build a **Temple** (175 wood) to train **Preachers**, who heal your wounded units and can convert enemy units by right-clicking them.
7. Villagers can net fish shoals near the shore; build a **Dock** (150 wood) for the open sea, then train **Fishing Boats** to net deep-water shoals and **War Galleys** to rule the water. The Dock also launches **Transport Ships** (carry ten soldiers) and the huge **War Galleon**.
8. **Complete the mission objective** – usually destroying the enemy Town Center – and protect your own. Select villagers and right-click one of your damaged buildings or military vehicles to repair it (it costs half of its original price for a full repair).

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
| 7 | Hastings, 1066 | Destroy the English Town Center |
| 8 | Kalka River, 1223 | Destroy the enemy Town Center |
| 9 | Mansurah, 1250 | Survive 8 minutes |
| 10 | White Stone Moscow, 1367 | Stockpile 500 stone |
| 11 | Orleans, 1429 | Destroy the English Town Center |
| 12 | The Great Siege, 1565 | Survive 10 minutes |
| 13 | Sekigahara, 1600 | Destroy the enemy Town Center |
| 14 | Crossing the Delaware, 1776 | Destroy the enemy Town Center |

**SKIRMISH** lets you pick one of four maps (Twin Lakes, The Great Sea, Archipelago, Riverlands) or a Random Map, the number of computer opponents (1, 2 or 3) and an opponent difficulty (easy, medium or hard), then starts a match with the standard rules instead.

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
  render.rs  isometric scene: draw order, resources, effects, overlays
  net.rs     multiplayer client (browser only)
  model.rs   lit 3D primitives projected onto the isometric view
  units.rs   models and animation for people, horses, siege engines and ships
  buildings.rs  building models
  ground.rs  ground, water and fog-of-war shaders
  ui.rs      HUD, menus and overlays
  util.rs    isometric camera math, RNG, palette and draw helpers
```

Multiplayer sends orders, not the world: `server/server.ts` relays everyone's orders in 100 ms turns, and each browser runs the same simulation on them. Checksums are compared every five seconds.

The simulation is independent of the renderer, which is why it can be tested headlessly.

## Multiplayer server

Needs [Bun](https://bun.sh). It serves both the game page and the WebSocket on one port (8791, or `PORT`):

```bash
./web.sh --build
bun server/server.ts
```

## Tests

```bash
cargo test
bun test server
```

To eyeball the art, `AOE_SCREEN=gallery AOE_SCREENSHOT=out.png cargo run --release` renders one of every unit and building (`gallery-sea` for ships; `AOE_ZOOM` sets the zoom).

101 tests cover multiplayer copies staying identical, unique units, research, trading, Wonder and relic victories, pathfinding, world generation, long rivers linking every base region for warships, farm builders auto-harvesting their new field, tall-building click picking, split military production buildings, AI building the full military line, Preacher conversion and interruption, gathering and drop-off, population limits, production, construction, repairs (healing damaged buildings with wood, stopping when the wood runs out), combat (melee and arrows), ages, fog of war, victory, AI army creation, AI difficulty scaling, campaign objectives and progression, save/load determinism, rally-to-resource gathering, control groups, under-attack alarms, Watch Tower fire and cost, same-type selection, multi-villager construction, map variants with fish, fishing boats, shore netting by villagers, ships staying on water, Dock production, transport boarding/unloading and capacity, the War Galleon's size, farm gathering and builder hand-off, the new soldier types, the Spearman's anti-cavalry counter, wall enclosure with a passable gate, wall builder chaining, HUD text scaling, the menu and battle music tracks, Temple production, Preacher healing, the Horse Carriage, campaign map variety, multi-opponent skirmishes, siege vehicles and a 5-minute soak simulation.

## Prior art

Existing Rust AoE projects were checked first: [Chariot](https://github.com/ChariotEngine/Chariot) is an engine reimplementation that is not playable and requires the original 1997 game CD, and [age-rs](https://github.com/age-rs/age-rs) is an early port of openage's core requiring its C++/Python toolchain. Neither provides a playable game, so this project is a from-scratch, self-contained game.
