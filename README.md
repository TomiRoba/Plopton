# Plopton

A calm town building toy for Android. Tap the sea to raise an
island, tap again to build a house, and watch blocks turn into towers, arches,
terraces, gardens and quays. No goals, no ads, no purchases, no tracking.

![A town on the water](design/screenshots/day.png)

| Dusk | Night |
| --- | --- |
| ![Dusk](design/screenshots/dusk.png) | ![Night](design/screenshots/night.png) |

| Winter | Autumn rain |
| --- | --- |
| ![Winter](design/screenshots/winter.png) | ![Autumn rain](design/screenshots/rain.png) |

## Features

- No two houses are alike: brick, stone, siding, planks, plaster or timber frame,
  with their own shades, windows, doors, chimneys, dormers and ivy
- A tutorial shows with glowing blocks what can be built, a guide keeps it all
- Shapes are generated from the surroundings of a block: gables, spires, terraces with
  railings, arches and stilts under floating blocks, gardens in closed courtyards
- 15 colours, undo and redo, any number of saved towns, photo mode
- Share a town as a short text code
- Time of day from dawn to a night with lit windows
- People walk along the quays, wave from windows and sit on terraces, cats sleep on
  the roofs and run when their house is touched, gulls take off when you build nearby
- Lighthouse, windmill, market, pier and footbridges appear from the right blocks
- Four seasons that follow the calendar, rain, snow, fog and rainbows, garlands and
  snowmen in winter, lanterns in summer
- Calm music, one tune for the day and one for the night, composed by code
- A ten second film of your town growing out of the sea, ready to share
- Chimney smoke, boats, waves
- 16 languages: English, Russian, Ukrainian, Japanese, Korean, Chinese
  (simplified and traditional), Spanish, Portuguese, French, German, Italian,
  Polish, Turkish, Indonesian, Hindi
- Updates itself from GitHub releases

## Controls

| Gesture | Action |
| --- | --- |
| Tap | Build a block |
| Hold | Remove a block |
| Drag | Look around |
| Two fingers | Move, zoom and turn |

## Made for old phones

Android 5.0 and OpenGL ES 2.0 are enough.

- No game engine: the renderer is written for this game
- Houses are built once into vertex buffers; lighting is computed per vertex
- The shadow map is only redrawn when something changes
- Quality and resolution adapt to the speed of the device while playing
- While only the water moves, the frame rate is halved to save battery

## Building

Needs Rust, a JDK, Python 3 and the Android SDK with platform 36, build-tools 36
and an NDK. There is no Gradle.

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
python tools/build_apk.py
```

For development there is a desktop window with the same core:

```sh
cargo run -p town-desktop
cargo test -p town-core
```

Releases are signed with a private key. `tools/build_apk.py --release` reads
`~/.android/skerry.properties` with the lines `storeFile=`, `storePassword=` and
`keyAlias=`; the key store lies in the same folder.
Updates only install over an app signed with the same key.

## Code

| Folder | Content |
| --- | --- |
| `core` | Grid, town, mesh generation, renderer, people and weather, input, sound and music synthesis |
| `android` | Java shell, JNI bindings, resources |
| `desktop` | Development window and headless screenshots |
| `tools` | APK build, device tests, icon drawing, tutorial pictures |

## License

[MIT](LICENSE). Inspired by Townscaper by Oskar Stålberg; this project is not
affiliated with it and contains none of its code or assets.
