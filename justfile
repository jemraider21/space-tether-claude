# Install prefix. Defaults to your home so no root is needed.
prefix := env_var('HOME') / '.local'
bindir := prefix / 'bin'
appdir := prefix / 'share/applications'
unitdir := env_var_or_default('XDG_CONFIG_HOME', env_var('HOME') / '.config') / 'systemd/user'

bins := 'tether space-tether-applet'

[private]
default:
    @just --list

# Build release binaries
build:
    cargo build --release --bins

# Run tests and clippy
check:
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test

# Install binaries, the applet's desktop entry and the systemd user units
install: build
    install -Dm755 -t {{bindir}} {{ prepend('target/release/', bins) }}
    install -Dm644 -t {{appdir}} res/io.github.jemraider21.SpaceTether.Applet.desktop
    install -Dm644 -t {{unitdir}} systemd/space-tether-usage-sync.service systemd/space-tether-usage-sync.timer
    systemctl --user daemon-reload
    @echo "Installed. Add 'Space Tether' to your panel in Settings > Desktop > Panel > Configure panel applets."
    @echo "Enable 15-minute usage polling with: systemctl --user enable --now space-tether-usage-sync.timer"

# Remove everything `install` added
uninstall:
    -systemctl --user disable --now space-tether-usage-sync.timer
    rm -f {{ prepend(bindir + '/', bins) }}
    rm -f {{appdir}}/io.github.jemraider21.SpaceTether.Applet.desktop
    rm -f {{unitdir}}/space-tether-usage-sync.service {{unitdir}}/space-tether-usage-sync.timer
    systemctl --user daemon-reload
