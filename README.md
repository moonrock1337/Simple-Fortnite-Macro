# Moonrock Fortnite Macros

A Windows desktop app for keyboard and mouse macros. Set up a delayed hold and two independent repeat macros, then control them from the Slint interface or with one global shortcut.

[**Download the latest release**](https://github.com/moonrock1337/Simple-Fortnite-Macro/releases/latest) • [Release history](https://github.com/moonrock1337/Simple-Fortnite-Macro/releases)

## Install on Windows

1. Open the latest release and download the **Simple-Fortnite-Macro-v1.1.0.zip** file under **Assets**. The GitHub source archives contain only the project files.
2. Extract the ZIP and open `rust_macro.exe`. Windows will ask for administrator permission.
3. Choose your bindings. All three macros start disabled.

The packaged app runs without Rust or a separate configuration file.

## Set up a macro

Choose a **trigger** to hold and an **output** for the app to send. Both support keyboard keys and left, right, middle or side mouse buttons.

| Macro | While you hold the trigger | Settings |
| --- | --- | --- |
| Delayed hold | Holds the output after the press delay, then releases it after you let go and the release delay expires | Separate press and release delays in milliseconds |
| Spam 1 | Repeatedly taps the output | 1–1,000 presses per second (CPS) |
| Spam 2 | Repeats independently with its own bindings | Its own CPS target |

Use **Start** or **Stop** on each card to control one macro. **Start all macros** enables all three. If any macro is enabled, the button changes to **Stop all macros**.

The configurable shortcut (default **F12**) does the same thing with the window focused or in the background. Holding the shortcut down toggles once. Stopping a macro releases its held output.

## Saved settings

The app saves bindings, delays, CPS and the global shortcut for your Windows account in `%APPDATA%\Moonrock Fortnite Macros\settings.json`. Restarting restores these preferences and leaves all macros off.

## Build from source

On Windows with Rust and Cargo installed, run the following command from the project directory.

```powershell
cargo build --release --locked
```

Open `target\release\rust_macro.exe` and approve the Windows elevation prompt.

## Compatibility

The app uses Windows SendInput. Some applications block simulated input. Check the rules of the game or application before using macros.
