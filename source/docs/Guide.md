# Grand Theft Horizon 1.0.1

Grand Theft Horizon brings a racing feel to GTA VI. Fine-tune steering for fast cars, adjust how closely the chase camera follows through turns and choose between manual and automatic shifting. Track speed, revs and mileage with the Classic or Racing HUD.

**Single player** · GTA VI 1.0.2.3 · Linux x86-64 · PengVIn ABI 1.8 · Keyboard or controller slot 0

## Installation and updates

1. Close the game. Extract the `grand-theft-horizon` folder into `~/.local/share/PengVIn/mods/`. If you use a custom mod directory, use that directory instead. Check that `mod.toml` and `libgrand_theft_horizon.so` sit directly inside `grand-theft-horizon/`.
2. In the PengVIn launcher, open **Mods** and enable **Grand Theft Horizon**. Disable other gearbox and handling mods and any older copies of this mod. VISE and ViceGarage can stay installed.
3. Start GTA and open **Pause → Settings → PengVIn → Mods → Grand Theft Horizon**. The surrounding menu follows your game's language. The mod's own text is in English.

To update, replace the mod folder with the game closed. Keep your separate settings file. The ZIP does not include player preferences or saves.

## Camera comparison

In single player, choose a large empty area with room to accelerate, turn and coast. The test drives by time and has no obstacle detection. Stay ready to take over.

1. Use a car with its engine running, a connected controller, the third-person chase camera and automatic transmission (F6 switches modes). Set **Forward swing** to the level you want to compare, from 0 to 9. Leave that setting in place for both runs.
2. Stop, point the camera forward behind the car, release both sticks and triggers and press **Ctrl + F8** once. The three-second countdown precedes 21 seconds of driving. The first run leaves both camera directions to GTA. The test supplies steering, throttle and braking through controller slot 0. It follows an S-bend with a brief steering input, brakes and applies full right lock with throttle, then unwinds and brakes again. Braking cuts out near rest to avoid reverse. The car can still roll when control returns.
3. Drive the same car back to the same starting spot, facing the same way, with the same camera distance. Stop and press **Ctrl + F8** again. The second run uses the configured camera. A message reports whether the donut stabilization reached full strength at any point in the full-lock segment, partially engaged or stayed inactive.
4. To abort, take over with the controller or press **Ctrl + F8** again. An interruption, loss of focus or a stale controller also cancels the run. The same leg can be retried. Changing car or camera settings between runs invalidates the pairing. Restarting the game starts a new pair. Neither run changes any saved settings. The odometer still counts actual driving.

The same game-time profile supplies the final steering and throttle values in both passes. Braking releases according to measured forward speed. Frame timing, traction and vehicle motion can differ. The exact path and a full donut depend on the car and surface. The standalone camera tester is unnecessary.

### Measurements

Files are local to `mods/.pengvin/data/grand-theft-horizon/`. Both runs share an `airport-<pair>` prefix. Each has a `-drive.csv` with game time, speed, the last command sent to the controller filter and a separate gameplay camera reading. The corresponding `-camera.csv` carries the native and output angles from the same camera update, car heading, aiming offset, pitch, roll, spin state and write flag. The latest script frame gives context to the camera measurements. Script samples and camera updates can occur at different times. Negative run times cover the countdown. Incomplete runs have `complete=0` or empty files. The source archive includes `python3 tools/compare-camera.py` for the latest complete pair.

Outside the comparison, one short automatic recording of a sustained turn is saved as `donut-1.0.1-*.csv`. It only observes, including when the stabilization stays inactive. The recorder keeps a short lead-in and up to nine seconds after detection. It stops after the first recording. No recording contains plate numbers, world coordinates, keyboard codes or physical button presses.

## Options

- **Steering** — Try 5 for finer corrections. You still get full steering at the edge of the stick.
- **Chase camera** — Start at 3 for up to 12° per side. Choose 0 to stay directly behind the car or 10 for GTA's camera. Reverse has its own slider from 1 to 10.
- **Transmission** — Tap Xbox Share, or press F6. In manual mode, tap X to shift down and B to shift up.
- **HUD** — Choose Classic or Racing, select mph or km/h and adjust the size on the phone or in PengVIn.

## In-game phone

Open **Grand Theft Horizon** on the phone. Tap **LB** or **RB** to jump to the previous or next page. The pages wrap around. Use Up and Down to scroll through individual settings. Tap Right or A to advance and Left to go back. Taps wrap at either end. Holding a direction stops at the limit. Back closes the app. The phone shows 15 settings. Show speedometer remains available in PengVIn only. Both menus share the same preferences. Transmission shows your saved preference. The HUD displays the selected transmission throughout phone use. Swing level 10 leaves that direction to GTA.

The tile requires the mod to be loaded at startup. If the phone cannot accept a new tile, use the PengVIn settings menu.

## Progressive steering

Lower the sensitivity to make small corrections in fast cars without weaving through a long bend. The effect is strongest near the center of the left stick. As you push farther, the response builds up to full steering. There is no added dead zone or delay.

| Stick travel | Level 1 | Level 5 | Level 10 (GTA) |
| --- | --- | --- | --- |
| 10% | 1% | 5% | 10% |
| 40% | 16% | 26.7% | 40% |
| 70% | 49% | 58.3% | 70% |
| 100% | 100% | 100% | 100% |

These percentages show the steering signal sent to GTA. The actual wheel angle depends on the vehicle. The curve works equally in both directions and stays the same at every speed. Level 4 is the default. Motorcycles are optional.

## Speed units and settings

**Show speed in mph** is on by default. Switch it off for km/h. The number and unit change together when you return to driving. For example, 25 meters per second displays as **56 MPH** or **90 KM/H**. Both readings use the same unrounded vehicle speed. Shifting, braking, camera behavior and interaction thresholds stay the same.

If the host runs the mod but its settings screen is unavailable, close the game and edit `mods/.pengvin/config/grand-theft-horizon.toml` under your PengVIn installation. Set `mph = true` for miles per hour or `mph = false` for kilometers per hour. Change the existing line if present, or add it once. Keep the rest of the file intact. The host reads it on the next launch.

| Option | File key | Default |
| --- | --- | --- |
| Enable Grand Theft Horizon | `active` | On |
| Camera swing in turns | `camera_lag` | 3 (12°) |
| Camera swing in reverse | `reverse_camera_lag` | 6 (16°) |
| Auto camera return speed | `auto_return_speed` | On |
| Camera return speed | `camera_return_speed` | 4 |
| Transmission (Manual / Auto) | `manual` | On (manual) |
| Custom driving controls | `custom_controls` | On |
| Holster weapon on entry | `holster_on_entry` | On |
| Hold threshold (ms) | `hold_ms` | 250 |
| Progressive steering | `progressive` | On |
| Steering sensitivity | `sensitivity` | 4 |
| Apply steering to motorcycles | `motorcycles` | Off |
| Show speedometer | `hud` | On |
| Show speed in mph | `mph` | On |
| Racing HUD | `racing_hud` | On (Racing) |
| Speedometer size | `hud_scale` | 1.0 |

## First drive

Get in the driver's seat. With manual mode enabled, you can select a gear in a parked vehicle before the engine starts. The small badge on the gear indicator shows **A** for automatic or **M** for manual. Press **Xbox Share** to change modes. **F6** changes the same setting.

In manual mode, brake to a stop from second or third gear with LT. Keep holding LT. The selected gear should stay engaged on the display, the brake lights should stay on and the clutch should prevent the vehicle from creeping. Tap X to select first gear, then release and tap X again for reverse. The reversing lights should come on while you are still holding LT, before you touch the accelerator. Release LT and squeeze RT gently to back up. Brake with LT. Tap B to return to first.

## Button layout

Open **Controls** on the phone to change **Transmission** or **Button layout** at any time. In Vanilla, tap **Xbox Share** or press **F6** to switch between Manual and Auto. Holding Share has no mod action in Vanilla. Camera, steering sensitivity, HUD and mileage work in both layouts.

- **Vanilla + Auto** leaves the vehicle buttons and pedals with GTA.
- **Vanilla + Manual** shifts down on a short X tap and up on a short B tap. Hold either button for its original action. Keep holding until GTA responds.
- **Custom** uses the bindings below. The defaults match the previous layout. The phone always uses LB and RB for pages.

In PengVIn, assign the six driving actions to LB, RB, D-pad Left, D-pad Right, X and B. Choosing an occupied button swaps the two assignments when the mod loads. For example, assign shifting to LB/RB and signals to D-pad Left/Right. Headlights and beam selection move to X/B. Tap LB + RB together for hazards in any Custom layout. With remapped buttons, short taps trigger on release and holds pass through to GTA. In Auto, the shift buttons operate the weapon and door.

In Custom, engine, transmission mode, HUD and trunk use a separate group of four shortcuts. On foot, hold View near your last vehicle for the trunk in Custom.

## Default Custom controls

| Control | Tap | Hold |
| --- | --- | --- |
| LB | Signal left | Original action, such as the weapon wheel |
| RB | Signal right | Original action, including firing with some weapons |
| LB + RB | Toggle hazard lights | No repeat |
| D-pad Left | Toggle headlights | Open and keep the vehicle and radio menu open |
| Tap View | Map, sent on release | — |
| Hold View while driving, or on foot beside your last car | Open or close the trunk | Once per hold |
| Xbox button (Guide) | Engine on or off (accelerating also starts it) | Once per press |
| Tap Xbox Share | Switch between M and A | On release |
| Hold Xbox Share | Switch between Classic and Racing | Once per hold |
| D-pad Right | Switch low/high beams if headlights are on | Original action |
| X in A | Draw or holster the equipped weapon with D-pad headlights enabled | Hold at low speed to refuel or pay for a ferry |
| X in M | Shift down, select first when stopped, or reverse from first | Hold to refuel or pay for a ferry at low speed |
| B in M | Shift up on release, or go from reverse to first | Open the door without shifting |
| LT in M | Brake in either direction | Hold the vehicle still without changing gear |
| RT in M | Accelerate in the selected gear | Start the engine and back up in reverse |
| LT + RT in M | — | Fully press both in a forward gear at rest for a burnout |
| F6 | Toggle manual/automatic | — |

**Mode switching.** Tap Share or press F6. Turn off **Vanilla Share** under **Controls** on the phone or **Xbox Share in Vanilla** in PengVIn to free the Share button in Vanilla. Custom shortcuts stay unchanged. A tap switches on release. A hold counts after **Hold threshold (ms)**. Xbox Share requires a Microsoft Xbox controller on Linux joystick js0 with a readable input device that reports KEY_RECORD. The mod checks the button state while driving with the game focused. A View tap keeps its original function. If Share is unavailable, use F6. D-pad Down passes through to GTA. Hold Left for the radio. A alone still operates the handbrake. Y alone still exits the vehicle.


**Turn signals and hazards.** Tap LB to signal left or RB to signal right. Tap the opposite side to switch directions, or the same side to cancel. GTA still cancels the signal after a turn. Tap both together to make both arrows flash. Tap both again or tap either side to turn hazards off. That tap never starts a turn signal. Each press of both toggles the hazards once. Adjust **Hold threshold (ms)** between 180 and 500 ms.

**Headlights.** Left toggles the lights and Right changes beams directly.

## Driving and interactions

- **Automatic mode.** GTA controls the pedals and gear selection. With the default Custom layout, tap X to draw or holster your weapon. B keeps its normal function. Vanilla restores the original X binding in Auto. Your selected transmission mode stays the same when you change vehicles, including electric cars. On a supported single-speed gearbox, Manual lets you select first and reverse. Upshifting in the highest gear keeps that gear engaged. Motorcycles retain their reverse assist. GTA retains control of unsupported or locked transmissions without changing your saved mode. The mod releases driving controls when you leave the driver's seat.
- **Keyboard** — Press **F6** to switch modes. In Manual, use **comma (,)** to shift down and **period (.)** to shift up. At rest in first gear, press comma to select reverse. Use **W** to drive in the selected direction and **S** to brake. To change all three keys, open **Settings → PengVIn → Mods → Grand Theft Horizon → Hotkeys** in the game. Choose unused keys to avoid triggering game actions.
- **Gear selection.** X downshifts one gear at a time while moving. At rest it selects first directly from a higher gear. There is no neutral step between first and reverse. In a car, you can shift from first to reverse at up to 7 km/h (4.3 mph). Stop before selecting virtual reverse on a motorcycle. **SHIFT BLOCKED** warns that a shift was refused, for example because the engine would overrev or a required reading is missing.
- **Starting in reverse.** At a stop, tap X in first to select R even if the engine is off. Hold RT to start the engine. Keep holding RT to back up once the engine runs. GTA decides whether the engine can start.
- **Motorcycles.** On manual bikes without a reverse gear, tap X in first while stopped to select a virtual R. Squeeze RT to walk the bike backward using GTA's own controls. LT brakes and takes priority over RT. Tap B to return to first. This leaves the bike's gear ratios unchanged.
- **Clutch and brake.** The clutch disengages near idle or at low speed with the throttle released. Holding the brake keeps it disengaged at a stop. Applying throttle engages it again. In manual mode the first controller poll captures LT, including a brief tap between game ticks.
- **Handbrake.** At rest in manual, while LT is held, A is not passed to GTA so the brake lights stay on. The foot brake holds the car. At rest, hold A and press RT. First gear retains GTA's behavior. In higher gears or reverse, the clutch disengages while the handbrake is held, keeping the gear selected. Releasing A with RT pressed can launch the vehicle.
- **Burnouts.** Select a forward gear, preferably first. Release the handbrake and press both triggers fully. At or below 5.4 km/h (3.4 mph), the mod passes both pedals to GTA once each reaches 80%. This continues up to 14.4 km/h (8.9 mph) while both stay at or above 65%. Release RT while holding LT to brake. Reverse and the handbrake disable this behavior. Wheelspin depends on the vehicle and surface.
- **Partial braking.** The mod passes through combined inputs such as 40% LT and 80% RT. Clutch engagement needs at least 35% throttle and at least 15 percentage points more throttle than brake. Lower disengagement thresholds prevent rapid toggling. Outside burnouts, braking takes priority at 90% LT or above.
- **Phone and menus.** A call on its own keeps your selected transmission and driving controls. With the default manual layout, tap X to shift down and B to shift up. From first gear at parking speed, tap X for reverse and use RT to accelerate. Up and Down alone do not suspend driving controls. While both Answer and Decline are visible, B immediately declines the call and does not shift. During a call, tap B to shift up or hold B to hang up using GTA’s own hold indicator. If the prompt is unavailable, the normal hold threshold still applies. While browsing the home screen or an app such as Messages, the game shifts automatically. Tap B to go back. X and the other menu buttons go straight to the phone. The menu guard lasts up to 300 ms after closing and ends immediately if a call takes over. Release any held buttons before shifting again.
- **Ferries and gas stations.** Hold X until GTA finishes the interaction. Below 9 km/h (5.6 mph), GTA receives X immediately if the mod detects an active prompt. Without a prompt, even with the engine off, a short tap shifts in M or toggles the weapon in A on release and a hold goes to GTA after **Hold threshold (ms)** (250 ms by default). Keep holding through the game's own progress indicator. Releasing a hold never shifts gears. With the original Custom layout, X responds on press at road speed. At any speed, a short B tap shifts on release and holding B passes the button through to GTA for the door. Remapped shifts trigger on release.
- **Fuel and repair menu.** Use the D-pad to select an option, A to confirm or B to go back. When no menu event is available, a low-speed X hold reserves the next B for Back until you confirm, cancel, press X again or reach 9 km/h. This also applies if you hold X without actually opening the menu.
- **Garages and paint shops.** The mod hides the HUD and releases driving controls when it detects a shop menu, a frozen vehicle or a stop indoors. This can include parking garages. During fades and detected scripted exits from shops and ferries, GTA controls the transmission and the mod hides its HUD. The scripted exit check runs for at most six seconds after a shop or fade. Allow 700 ms after the last signal before manual control resumes. Outdoors the HUD and mode switching remain available at rest.
- **Holstering.** On entry, the mod checks for a drawn weapon for up to 2.2 seconds and tries to holster it up to three times. This covers weapons that reappear during the entry animation. Aiming, firing or selecting a weapon cancels the check. It works in both modes and with keyboard and mouse.

## Camera swing

**Camera swing in turns** sets the limit behind the car while driving forward (0–10). **Camera swing in reverse** sets a separate limit in front of the car while backing up (1–10). Both work in automatic and manual modes. Set either to 10 to leave that direction to GTA.

| Level | Forward limit per side | Reverse limit per side |
| --- | --- | --- |
| 0 | Locked | — |
| 1 / 2 / 3 | 4° / 8° / 12° | 2° / 4° / 6° |
| 4 / 5 / 6 | 21° / 32° / 46° | 9° / 12° / 16° |
| 7 / 8 / 9 | 63° / 81° / 99° | 20° / 25° / 32° |
| 10 | GTA | GTA |

Each angle is a maximum. On forward levels 4–9, the camera follows GTA back toward the center during steady turns. A drift can still use the wider range. The selected limit stays the same at every speed.

**Auto return** (on by default) picks the return speed from the forward swing level: 1 at levels 1–3, 3 at levels 4–6 and 5 at levels 7–9. Turn it off to set **Camera return speed** yourself.

**Return speed** on the phone and **Camera return speed** in PengVIn control the same setting. It changes how quickly the view settles behind the car after a forward turn. Choose 1 for the slowest return, 4 for the initial manual setting or 10 for the fastest. This works with forward swing levels 1–9. The swing limit, reverse view and manual look controls stay independent.

Forward levels 1–3 follow the vehicle’s rate of turn. Wider settings also use the size of GTA’s camera swing. The car’s turn determines which side the view moves toward, even when GTA’s camera still trails on the opposite side. The view eases back as you straighten the wheel. GTA still handles distance under acceleration and braking, height, field of view and pitch. GTA checks for obstacles before the correction, so take care near walls and narrow passages.

On forward levels 4–9, the camera carries its rotation speed through steering changes. It builds up speed as it returns and slows down near the center, even at return speed 10.

During a sustained donut on forward levels 4–9, the camera settles at its current angle to the car after a full, fast rotation with a wide camera swing. The view keeps turning with the car. Changes in rotation speed during that first lap no longer restart the count while the spin stays fast. As the spin slows, normal tracking resumes. Countersteering or looking around releases the hold immediately.

**Parking.** With both swing levels below 10, a brief tap of the throttle keeps the current view. The camera turns toward the front above 15 km/h (9.3 mph) in reverse or after three seconds of continuous backing. Returning to the rear view requires 0.75 m (2.5 ft) of forward travel over at least 0.18 seconds. Only continuous motion from 0.9 km/h (0.56 mph) counts. Once the camera starts turning, it finishes even if you stop. Moving the mouse or right stick still gives you control immediately.

**Reverse swing** limits the view to either side of the nose. After manual look or with forward swing set to 10, GTA gets the first chance to rotate the view. If it stays to one side, the mod assists after three seconds of backing or after 0.8 seconds if reverse speed exceeds 15 km/h. Reverse level 10 leaves the reverse view to GTA.

During a sideways drift, the camera keeps the forward limit even if the car briefly slides backward. To switch views mid-slide, the car must travel mostly straight backward for 0.35 seconds. Backing up from a stop has no extra delay. Speed never changes the swing limits.

Look around with the mouse or right stick at any time. While parked, you can leave the camera to one side. With forward swing set to 0–9, the camera eases back behind the car once you roll forward and the camera controls have been idle for 250 ms. This works even if you pull away in a tight circle. A 90° side view takes about a second to return. At 0 the view centers directly behind the car. At 1–9 it follows the turn within the selected limit.

Moving the mouse or right stick interrupts the return immediately and resets the reverse timer. Free look starts from the view on screen. Small adjustments no longer bring back an earlier side view. Aiming, looking behind, first-person and cinematic views suspend the correction. The separate Kameratest diagnostic mod is optional.

## Reading the HUD

### Vehicle status and mileage

Both HUDs show the total distance of the vehicle you drive, to one decimal place, in kilometers or miles. Every vehicle counts automatically from the first time you drive it with the mod. It is recognized by model and number plate, so a new plate starts at zero. Totals are stored in `odometer.txt` in the mod data folder, one line per vehicle, shared by all savegames. Without a readable plate no distance is shown.

Both HUDs show engine health and fuel remaining. A gray icon means the reading is unavailable. Green changes to yellow below 25% and red below 10%. These are mod thresholds. Engine health uses 1.0 as full health. Fuel uses the reported tank capacity.

The odometer rolls over after 999999.9 km or mi. The stored distance keeps increasing. Both HUDs fade the previous gear out over 50 ms and the new gear in over 70 ms.

### Racing

With the default Custom layout, hold **Xbox Share** while driving to switch between Classic and Racing. The style is saved independently of the transmission shortcuts. Choose **General → HUD style → Racing** on the phone or enable **Racing HUD** in PengVIn. Keep **Show speedometer** on. The left dial covers 320 km/h or 200 mph. Digital speed continues beyond the scale. The distance is estimated using speed and game time. Switching speed units converts it.

The right dial shows engine RPM in thousands. The inner arc shows left stick input after progressive steering. The left and right bars show LT and RT pressure before remapping. These are controller readings, not wheel angles or brake force.

The red arc marks the engine limit. The steering display ignores the first 5% of input on either side of center. This leaves steering response unchanged.

The status row between the pedals stays visible. Translucent gray means inactive. Turn signals flash green. Low beams show green and high beams show blue.

### Classic

The circle shows the selected gear. The larger number to its right shows speed. The bar shows engine speed relative to the rev limit. The right-aligned odometer opposite the RPM readout uses an outlined decimal point and a mint KM or MI label. The lower row groups the engine and fuel rings with the arrows and headlights. The headlight icon is green for low beams and blue for high beams.

At 3840 × 2160 and default scale, the gear circle is 152 pixels across. The rev bar is 484 pixels wide and starts 32 pixels to the right of the standard minimap. **Speedometer size** scales the layout relative to screen height. Sprites are redrawn for every size and resolution, so they stay sharp.

The Racing tachometer's red zone begins at about 90% of the engine's limiter, and the dial ends just above it.

When a combustion engine starts, the tachometer briefly flares above idle and settles again. This is a display effect only. Cars with one or two forward gears skip this effect regardless of fuel type.

The arrows follow the vehicle's signals. If GTA reports only the on/off state, the HUD uses game time to animate the arrows. The fallback arrows and hazard lights stay on for 400 ms and off for 400 ms. The mod synchronizes both hazard lamps and both arrows, even if you hide the HUD. GTA's original sound can have a different rhythm.

## Troubleshooting

Check `mods/.pengvin/logs/grand-theft-horizon.log` for shop detection and startup messages. “Camera swing limit applied” confirms the first camera correction. If the camera checks fail, GTA keeps control of the view.

To disable the mod, close the game, turn off **Grand Theft Horizon** under **Mods** and restart. You can also move its folder outside the mods directory while the game is closed. The mod does not edit save files. It limits gear selection during transmission calculations and can disengage the clutch until the next calculation. Pedal inputs expire after 55 ms. Offline tests cover the code and simulated host behavior. Vehicle physics, brake lights and exact flash timing still need in-game verification.

## Can I use another launcher?

The launcher starts the game. The mod host loads `libgrand_theft_horizon.so` and calls `pengvin_mod_entry`. Grand Theft Horizon registers its settings, keyboard shortcuts, controller input, game callbacks and HUD with that host. The game build must also match the one listed above.

A different front end can work if it still starts a compatible PengVIn runtime with native mods enabled. This package cannot load directly as a Windows DLL, ASI or VISE plugin. The [VISE installer](https://github.com/letilav0/VISE) recognizes VODKA and Darner, but that does not supply the PengVIn API this build needs. Renaming the library or copying a settings file cannot add that interface.
