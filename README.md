# OpenRAC Dual Screen Mod

A mod for [OpenRAC](https://git.openrac.dev/OpenRAC/OpenRAC) that puts a touch companion on a second screen, such as the AYN Thor's lower display. The game stays on the main screen.

Works with **Ratchet & Clank** (NTSC), **Ratchet & Clank: Going Commando** (NTSC), **Ratchet & Clank: Up Your Arsenal** (NTSC and PAL) and **Ratchet: Deadlocked** (NTSC), on Android only. Up Your Arsenal and Deadlocked need OpenRAC 1.3 or newer.

The companion is drawn with each game's own font, colours, menu shapes and icons, read from your disc.

**Up Your Arsenal:** the companion covers the single-player levels and stays off in multiplayer. Weapons cannot be changed from it in the Vid-Comics or while playing as Clank.

**Deadlocked:** the companion covers the campaign and stays off in multiplayer matches. In co-op, on one device or online, it shows your weapons, map and missions, but weapons and the pause menu are used with the controller. The European disc (Ratchet: Gladiator) follows when OpenRAC offers it.

## What it does

The companion screen shows:

- **Quick select.** Tap a weapon or gadget to equip it, or to put it in a quick select slot.
- **Map.** Drag to pan and pinch to zoom. Tracking keeps Ratchet centred, and markers show without opening the game's map.
- **Pause menu.** Touch the game's own pause menu, with the planet, the current objective, and gold (platinum, titanium) bolt and skill point counters. In Deadlocked, mission points take the bolts' place.
- **Skip scenes.** One tap skips a cutscene.

You can turn the second screen off in the mod's settings ("Use the second screen").

Clicking the top left logo on the companion screen (qforce logo in rac 1, Megacorp in GC, the round emblem in Up Your Arsenal, the wings in Deadlocked) will take you back to the home page (weapon wheel+map)

## Screenshots

**Ratchet & Clank**

![Ratchet & Clank with the companion on the lower screen](screenshots/rac1.png)

Tap the star for the planet's skill points:

![The skill point list on the companion screen](screenshots/rac1-skill-points.png)

The pause menu, with the planet, counters and objective beside it:

![The pause menu on the companion screen](screenshots/rac1-pause.png)

**Going Commando**

![Going Commando with the companion on the lower screen](screenshots/rac2.png)

## Install

1. Download `dual-screen-<version>-android-arm64.zip` from [Releases](../../releases).
2. In the OpenRAC launcher, open the game's page and go to the **Mods** tab.
3. Choose **Add a mod** and pick the zip.
4. Turn on the **Mods** switch under **Play**, then start the game.

Mods are installed per game, so do steps 2 to 4 for each game you want it in.

## Build from source

Needs the OpenRAC SDK, an Android NDK (r26+), an Android SDK, JDK 17 and Rust with the `aarch64-linux-android` target:

```sh
OPENRAC_SDK=... ANDROID_NDK=... ANDROID_SDK=... JAVA_HOME=... tools/build_android.sh
```

The mod is built into `build/package/dual-screen/`.

The companion's tests run on a PC, without a game: `cargo test` in `companion/`. To check the pictures and maps of your own discs too, set `DS_RAC3_DISC` and `DS_RAC4_DISC` to the images and run `cargo test -- --ignored`.

## Credits

This mod is under the MIT license (`LICENSE`). The companion comes from ReRAC; its code in `companion/vendor` keeps ReRAC's ISC license (`companion/vendor/LICENSE-ReRAC`).
