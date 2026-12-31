# Building Grand Theft Horizon

The source package includes the SDK and pre-rendered HUD sprites. Build and test on Linux with Rust 1.100.1.

```sh
cargo test --release --locked --offline
cargo build --release --locked --offline
cc -std=gnu17 -Wall -Werror -Ivendor/pengvin-mod/include checks/host.c -ldl -o target/hostcheck
target/hostcheck target/release/libgrand_theft_horizon.so
target/hostcheck target/release/libgrand_theft_horizon.so --no-shop-event
```

The last two commands simulate PengVIn with and without the shop menu event. Neither needs a running game. The mod reads its sprites from `assets/hud.pak`, built from the large masters in `assets/`. To rebuild the racing masters run `python3 checks/race-art.py`, `bash tools/speed-glyphs.sh` and `rsvg-convert -w 936 -h 304 tools/cluster.svg -o assets/race/cluster.png`, with Open Sans, rsvg-convert and ImageMagick installed. For the Classic masters, follow the commands at the top of `checks/hud_art.c`. Then run `python3 tools/pack-hud.py` (needs Pillow). To regenerate the phone font atlas, run `python3 checks/phone_art.py` with Pillow and Open Sans Bold installed.
