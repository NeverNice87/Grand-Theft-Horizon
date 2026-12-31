
<h1 align="center">Grand Theft Horizon</h1>

<p align="center">
  <b>A new driving experience for GTA VI</b>
</p>

<p align="center">
  Adjustable Chase Camera · Progressive Steering · Manual Transmission · Custom HUDs · Odometer
</p>

<p align="center">
  <a href="https://github.com/NeverNice87/Grand-Theft-Horizon/releases/latest"><img src="https://img.shields.io/badge/Download-Latest%20Release-2EA44F?style=for-the-badge&logo=github&logoColor=white" alt="Download latest release"></a>
  <a href="https://github.com/NeverNice87/Grand-Theft-Horizon/tree/main/source"><img src="https://img.shields.io/badge/View-Source%20Code-2563EB?style=for-the-badge&logo=github&logoColor=white" alt="View source code"></a>
</p>

> [!IMPORTANT]
> Grand Theft Horizon currently only supports the PengVIn Launcher.

<p align="center">
  <img src="assets/GTH-Chase-Cam-Slide-28-41-Web.gif" width="640">
</p>

<p align="center">
  <i>Keep the road in sight as the rear of your car slides out.</i>
</p>

---

<p align="center">
  <a href="#chase-camera">Chase Camera</a> ·
  <a href="#improved-reverse-camera">Reverse Camera</a> ·
  <a href="#steering-and-transmission">Steering & Transmission</a> ·
  <a href="#hud-styles">HUDs</a> ·
  <a href="#persistent-odometer">Odometer</a> ·
  <a href="#in-game-settings">Settings</a> ·
  <a href="#custom-controller-layout">Controls</a> ·
  <a href="#installation">Installation</a>
</p>

---

Grand Theft Horizon brings a racing game feel to GTA VI with a fully adjustable chase camera, finer steering control, manual transmission, two distinct HUD styles and persistent vehicle mileage.

## Chase Camera

Take control of how the camera follows your vehicle. Whether you're cruising through the city, drifting around corners or racing at high speeds, adjust the camera to match your driving style.

<p align="center">
  <img src="assets/GTH-Chase-Cam-Quad-Smooth-704.gif" width="704">
</p>

<p align="center">
  <i>Camera swing comparison.</i>
</p>

| Forward Swing | Camera Behavior |
| :---: | :--- |
| **10** | Original GTA VI camera |
| **6** | Moderate camera swing |
| **3** | Tight camera swing (recommended)|
| **0** | Fully locked behind the vehicle |

**Auto Return** controls how quickly the camera settles behind your vehicle. Disable it to manually adjust the return speed.

You can still freely look around using the right stick or mouse.

---

### Improved Reverse Camera

An improved reverse camera with independently adjustable camera swing.

<p align="center">
  <img src="assets/GTH-Reverse-480.gif" width="640">
</p>

---

## Steering and Transmission

### Progressive Steering

Adjust the steering sensitivity to suit your driving style.

Small analog stick movements produce gentler turns, making it easier to follow long bends and make precise corrections at high speeds. Steering response increases progressively as you push the stick farther.

Full stick travel always provides 100% steering, regardless of the sensitivity setting.

Lower settings provide finer control, while level 10 retains the original GTA VI steering response.

Progressive steering can also be enabled for motorcycles.

<p align="center">
  <img src="assets/GTH-Steering-Response.png" width="704">
</p>

<p align="center">
  <i>Steering response comparison across different progression levels.</i>
</p>

### Manual Transmission

Let the game shift automatically or take full control of your gears.

| Action | Default Control |
| :--- | :---: |
| Shift Down | X |
| Shift Up | B |
| Toggle Transmission Mode | Xbox Share / F6 |

Switch between automatic and manual transmission at any time while driving.

---

## HUD Styles

Choose between two distinct instrument layouts.
Both HUD styles can be scaled from 60% to 180% of their default size to suit your personal preference.

### Racing HUD

<p align="center">
  <img src="assets/Racing.png" width="640">
</p>

### Classic HUD

A compact layout positioned next to the minimap.

<p align="center">
  <img src="assets/Classic.png" width="300">
</p>

---

## Persistent Odometer

**Every car has its own odometer.**

<!-- Odometer screenshot -->

Your mileage continues where you left off, even after restarting the game or switching vehicles.

- Individual mileage for each vehicle.
- Mileage saved locally by vehicle model and license plate.
- Separate readings for vehicles of the same model with different plates.
- Switch between miles and kilometers at any time.

Mileage tracking begins with your first drive using Grand Theft Horizon. Changing a vehicle's license plate creates a new mileage entry.

---

## In-Game Settings

Customize your driving experience directly through the in-game Grand Theft Horizon phone app.

<p align="center">
  <img src="assets/preview.png" width="260">
</p>

All changes take effect immediately without restarting the game.

---

## Custom Controller Layout

Grand Theft Horizon includes an optional custom Xbox controller layout that rearranges existing driving controls and adds direct access to additional vehicle functions.

Choose between the Vanilla and Custom layout in the settings.

### Default Custom Layout

| Button | Function |
| :--- | :--- |
| LB (Tap) | Left turn signal |
| RB (Tap) | Right turn signal |
| D-Pad Left | Headlights on / off |
| D-Pad Right | Low / high beam |
| X (Tap) | Shift down |
| B (Tap) | Shift up |
| Xbox Button | Engine start / stop |
| View (Hold) | Open / close trunk |
| Share (Tap) | Switch transmission mode |
| Share (Hold) | Switch HUD style |

### Control Customization

Selected button assignments and button hold duration can be adjusted in the settings. For example, turn signals can be reassigned to the D-pad or X / B instead of LB / RB.

### Vanilla Layout & Control Compatibility

The Custom layout changes some of the original GTA VI button assignments. Existing game functions remain accessible wherever possible through alternative button assignments or by holding instead of tapping a button.

As a result, certain actions, such as shooting while driving, may feel different or be less convenient than with the original controls.

If you prefer the original GTA VI controls, simply switch back to the Vanilla layout.

The following controls remain available in both layouts:

- **X / B:** Shift down / up when manual transmission is enabled.
- **Share (Tap):** Switch between manual and automatic transmission.

The Share button shortcut can also be disabled in the settings if it conflicts with other system functions.

---

## Installation

### Requirements

- GTA VI in single-player mode
- PengVIn Launcher on Linux x86-64
- Controller recommended

### How to install

1. Close GTA VI and download the mod ZIP from the [latest release](https://github.com/NeverNice87/Grand-Theft-Horizon/releases/latest). Skip the source code archives.
2. In the PengVIn Launcher, select **Mods → Open folder**.
3. Extract the `grand-theft-horizon` folder from the ZIP into the folder that opens.
4. Check that `mod.toml` and `libgrand_theft_horizon.so` are directly inside `mods/grand-theft-horizon/`.
5. Enable **Grand Theft Horizon** in the launcher and select **Play with mods**.

> [!WARNING]
> Disable other transmission, steering or handling mods before playing to avoid conflicting controls.

### Keyboard setup

In the game, go to **Pause → Settings → PengVIn → Mods → Grand Theft Horizon → Hotkeys** to change the default keys.

| Action | Default key |
| --- | --- |
| Shift down | Comma (`,`) |
| Shift up | Period (`.`) |
| Switch between manual and automatic | F6 |

Choose keys that the game does not already use.

### Updating

Close GTA VI and replace the existing `grand-theft-horizon` folder with the one from the latest release. Your settings and vehicle mileage are stored separately. Leave the `.pengvin` folder in place to keep them.

---

<p align="center">
  <b>Enjoy the ride!</b>
</p>

<p align="center">
  <a href="#grand-theft-horizon">Back to top ↑</a>
</p>
