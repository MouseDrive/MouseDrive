# MouseDrive

![MouseDrive — Steer with your mouse. Race without a wheel.](MouseDrive/image/banner.png)

MouseDrive turns your mouse into a steering wheel and pedals for racing sims on **Windows and Linux**. Move the mouse to steer, hold the left button to accelerate and hold the right button to brake.

It works through a virtual wheel, so your game needs to support a wheel or joystick with separate pedal axes. MouseDrive is free and open source, with menus in English and Turkish.

**[Download the latest version](https://github.com/MouseDrive/MouseDrive/releases/latest)** · [Install](#download) · [Quick start](#quick-start) · [Controls](#controls) · [Help](#help)

![MouseDrive dashboard showing 28% steering to the right, 43% throttle and 26% brake as the brake releases](MouseDrive/image/MainPage.png)

## Features

- **Steering that suits your hand.** Choose linear, soft-centre, smoothed, self-centering or adaptive steering, and set how far the mouse travels to full lock.
- **Pedals you can shape.** Set how quickly the throttle and brake build and release, limit the brake pressure and ease the throttle in corners.
- **Clutch and handbrake.** Add them as extra axes with their own keys, including a clutch bite point for starts.
- **A profile for each car.** Save your settings per car or track, and switch between two setups while you drive. Twelve [example profiles](https://github.com/MouseDrive/MouseDrive/blob/main/MouseDrive/examples/profiles/README.md) give you a starting point.
- **See what the game receives.** The dashboard and input monitor show the live output, and you can save the last 30 seconds as CSV.
- **Brake assist for Assetto Corsa Competizione.** On Windows, MouseDrive can use the car's speed to limit braking when you are slow. It is off by default.
- **Built-in updates.** MouseDrive tells you when a new version is out. The Windows app and the Linux ZIP can install it with one click.

## Download

Open the **[latest release](https://github.com/MouseDrive/MouseDrive/releases/latest)** and choose the file for your x86-64 system:

| System | File |
| --- | --- |
| [Windows 10 or 11](#windows) | The `windows-x64.zip` file, or `mousedrive.exe` on its own |
| [Debian or Ubuntu](#linux) | The `.deb` package |
| [Fedora or openSUSE](#linux) | The `.rpm` package |
| [Other Linux desktops](#linux) | The `linux-x64.zip` file |

### Windows

1. Install the [vJoy 2.2.2.0](https://github.com/BrunnerInnovation/vJoy/releases/tag/v2.2.2.0) driver.
2. Open **Configure vJoy** and select **Device 1**. Enable **X**, **Y** and **Rz**, plus **Z** if you want a clutch and **Rx** if you want a handbrake. Set at least **two buttons** and click **Apply**.
3. Extract the ZIP and run `mousedrive.exe`, or start the EXE you downloaded.

The program is not code-signed, so Windows may show a warning the first time. You can check your download against `SHA256SUMS.txt` on the release page.

### Linux

You need an X11 or Wayland desktop with glibc 2.35 or newer. Run MouseDrive as your regular user.

- **DEB or RPM:** Install the package, then open MouseDrive from the application menu. The package sets up the permissions.
- **ZIP:** Extract it and run `./mousedrive`. Open **Setup → Setup commands** and select **Copy setup commands**. Run them in a terminal, then click **Check again**. The [setup guide](https://github.com/MouseDrive/MouseDrive/blob/main/docs/reference.md#one-time-setup) explains each command.

> These permissions let every program in your session read and inject mouse events and create virtual input devices.

Keyboard keys such as **F8**, **W** and **S** need one more, optional step. **It lets every program in your session read your keystrokes, including passwords.** Read about [keyboard access](https://github.com/MouseDrive/MouseDrive/blob/main/docs/reference.md#optional-keyboard-access) first, or use mouse side buttons instead.

See also: [NixOS, Steam Deck and systems without logind](https://github.com/MouseDrive/MouseDrive/blob/main/docs/reference.md#other-systems) · [Required libraries](https://github.com/MouseDrive/MouseDrive/blob/main/docs/reference.md#requirements) · [Linux packages](https://github.com/MouseDrive/MouseDrive/blob/main/packaging/README.md)

## Quick start

Start MouseDrive before your game.

1. **Check the connection.** Open **Setup**. If something is missing, the page shows how to fix it.
2. **Test the output.** Under **Live output**, move the mouse sideways and press each pedal button. If capture is paused, click **Start capture**.
3. **Select the wheel in your game.** Choose **vJoy Device** on Windows or **MouseDrive Virtual Wheel** on Linux. Use wheel mode with separate pedals.
4. **Bind one control at a time.** Open **Setup → Axis bind helper** and select **Steering**. Switch to the game during the five-second countdown and click its steering binding. Only that axis moves, so the game picks the right one. Repeat for the throttle and brake.
5. **Drive a practice lap.** Middle-click to centre the wheel. Press **F8** to pause before you use the game's menus.

## Controls

| Action | Default input | Game binding |
| --- | --- | --- |
| Steer | Move the mouse sideways | X |
| Throttle | Hold left mouse button | Y |
| Brake | Hold right mouse button | Rz, or Z with the default axes under Proton/Wine |
| Gear up / down | W / S | Buttons 1 / 2 |
| Recenter steering | Middle-click | Handled by MouseDrive |
| Pause or resume | F8 | Handled by MouseDrive |
| Clutch / bite point | Unassigned | Z on vJoy, `ABS_Z` on Linux |
| Handbrake | Unassigned | Rx on vJoy, `ABS_RX` on Linux |

Change the keys and buttons under **Settings → Keys**. The clutch and handbrake stay off until you give them a key.

## In-game settings

MouseDrive already shapes your input, so turn off the game's own processing. Use **deadzone 0**, **linearity or gamma 1**, **filtering off** and **speed-sensitive steering off**. Keep the steering rotation recommended for the car. If a pedal reads full when released, invert that axis in the game.

## Help

- [Tuning guide](https://github.com/MouseDrive/MouseDrive/blob/main/docs/reference.md#tuning): steering modes, pedals, profiles and A/B comparison
- [Troubleshooting](https://github.com/MouseDrive/MouseDrive/blob/main/docs/reference.md#troubleshooting): common problems and their fixes
- [Configuration](https://github.com/MouseDrive/MouseDrive/blob/main/docs/reference.md#configuration): settings files, logs and command-line options
- [Full reference](https://github.com/MouseDrive/MouseDrive/blob/main/docs/reference.md) · [Changelog](CHANGELOG.md)

If a pedal stays pressed after a crash, start MouseDrive again. It resets the axes.

To [report a problem](https://github.com/MouseDrive/MouseDrive/issues/new), include the game, your operating system and the steps to reproduce it. **Connection details → Copy diagnostics** gives you a summary to paste. Review it before you share it.

## Build

With [rustup](https://rustup.rs/) installed, run this from the repository root:

```sh
cargo build --locked --release --manifest-path MouseDrive/Cargo.toml
```

The program is in `MouseDrive/target/release/`. See the [build notes](https://github.com/MouseDrive/MouseDrive/blob/main/docs/reference.md#build) and [project layout](https://github.com/MouseDrive/MouseDrive/blob/main/docs/reference.md#project-layout) for more. MouseDrive began as a [C++ project](https://github.com/Toxpox/MouseDrive-old-cpp).

## License

Copyright © 2025–2026 [Toxpox](https://github.com/Toxpox). MouseDrive is distributed under the [GNU General Public License, version 3 or later](https://github.com/MouseDrive/MouseDrive/blob/main/LICENSE). Releases through v0.5.0 remain available under the MIT License.

The license grants no rights to the MouseDrive name or logo (GPL section 7(e)). Modified versions must not be presented as the original MouseDrive (section 7(c)). Each release ZIP and package includes `THIRD_PARTY_LICENSES.html` for bundled libraries and fonts.
