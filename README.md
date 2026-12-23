# ctrpass

Library, Linux command-line tool and desktop app for StreetPass-ing nearby Nintendo 3DS consoles over local wireless.

[Get Started](https://github.com/finthetechguy/ctrpass/wiki)

[Protocol](https://github.com/finthetechguy/ctrpass/wiki/Protocol-Overview)

<!-- TODO screenshot: StreetPass page with a nearby console -->
<!-- TODO screenshot: Messages page and a Mii Plaza message -->

## Features

- Find nearby consoles with StreetPass enabled and exchange messages with them.
- Keep an inbox and outbox, and choose which games to receive messages for.
- Create and inspect StreetPass messages using plugins.
- Import messages from a CEC save image, folder or message file.
- Copy inbox messages to an existing StreetPass folder in emulators, including ZipPass.
- Decode StreetPass packet captures and inspect message files as JSON.

## Requirements

- Rust 1.86 or newer to build from source.
- Linux, `iw` and `ip` (iproute2) for local wireless.
- A Wi-Fi adapter that supports monitor mode for scanning and frame injection for exchanges. ctrpass uses active monitor mode when available or instead tries mixed mode on channel 1.
- For exchanges, an `aes_keys.txt` dumped from your own 3DS. It needs `slot0x2EKeyN` or both `slot0x2EKeyX` and `slot0x2EKeyY`, plus `streetpassHmacKey`. Reading or creating Mii records also needs the key for slot `0x31`. Creating signed messages requires a signing key for the game.

For the desktop app:

- Python 3.10 or newer.
- GTK 4, libadwaita 1.7 or newer, and PyGObject 3.48 or newer.
- polkit.

## Installing from release

Download the archive for your architecture (`x86_64` or `aarch64`) from [Releases](https://github.com/finthetechguy/ctrpass/releases/latest). Rust is not needed.

```sh
tar -xzf ctrpass-linux-x86_64.tar.gz
cd ctrpass-linux-x86_64
sudo sh install.sh --no-rule
```

The above commands installs the CLI tool. For the desktop app, also run:

```sh
python3 -m venv --system-site-packages ~/.local/share/ctrpass-app
~/.local/share/ctrpass-app/bin/pip install ./*.whl
mkdir -p ~/.local/bin
ln -sf ~/.local/share/ctrpass-app/bin/ctrpass-app ~/.local/bin/
```

`~/.local/bin` needs to be on your `PATH`. See [Installing the desktop app](#installing-the-desktop-app) for first-time setup and the password prompt options.

## Building

```sh
cargo build --release
```

To build the Python module for development, run this from the repository root in an active Python virtual environment with maturin installed.

```sh
maturin develop --release --manifest-path crates/ctrpass-py/Cargo.toml
```

## Installing the desktop app

The commands below install a source build. After installing from a release, skip them.

The app runs as your user and starts `ctrpass serve` through polkit when it needs the radio.

```sh
sudo sh app/install.sh --no-rule
python3 -m pip install ./crates/ctrpass-py ./app
```

Open `ctrpass-app` and select your key file and wireless adapter in **Preferences**. The installer option shown above keeps the polkit password prompt. To allow your account to start the helper without a prompt, use `--user "$(id -un)"` in place of `--no-rule`, then log out and back in.

## Preparing a key file

Start with your own console's `aes_keys.txt`. Use `ctrpass keys` to add the StreetPass HMAC key from your own decrypted StreetPass system module (`code.bin`) and the game signing keys from a CEC save image or folder.

```sh
ctrpass --keys aes_keys.txt keys --module code.bin --titles cec-save.bin
```

## Command line

Radio commands need root or `CAP_NET_ADMIN` and `CAP_NET_RAW`. The key file comes from `--keys` or `CTRPASS_KEYS`. Replace `wlan1` with your wireless interface. The exchange example uses a separate store for commands run with `sudo`.

```sh
# List nearby consoles with StreetPass enabled
sudo ctrpass scan -i wlan1

# Enable receiving Mii Plaza messages in the CLI store
sudo ctrpass --store /var/lib/ctrpass store receive 00020800 on

# Exchange messages with nearby consoles until interrupted
sudo ctrpass --store /var/lib/ctrpass --keys aes_keys.txt exchange -i wlan1

# Inspect a StreetPass message as JSON
ctrpass info message.bin

# Preview copying the CLI inbox to an emulator's StreetPass folder
sudo ctrpass --store /var/lib/ctrpass export --dry-run /path/to/emulator/data
```

`ctrpass --help` lists the commands. Run `ctrpass <command> --help` for its options.

## Notes

ctrpass contains no Nintendo code, it was built through extensive reverse engineering and testing on my own hardware.

Nintendo, Nintendo 3DS and StreetPass are trademarks of Nintendo. This project is not affiliated with or endorsed by Nintendo.

> [!NOTE]  
> [Tuxchange](https://github.com/finthetechguy/Tuxchange) is my older Python PoC for StreetPass on Linux, ctrpass is designed to be more stable, user-friendly, and not tightly integrated with Linux + `systemd`. It is still available for those who must use an always running systemd service daemon, or referencing the Python code, etc.

## License

[MIT](LICENSE).
