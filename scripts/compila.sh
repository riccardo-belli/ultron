#!/bin/zsh
# Compila Ultron con le versioni esatte delle librerie scritte in Cargo.lock.
cd "${0:A:h:h}" || exit 1
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:$PATH"
command -v rustup >/dev/null || { print "Manca Rust. Lancia scripts/installa.sh, che ti dice come metterlo."; exit 1; }
# La versione di Rust sta in rust-toolchain.toml. La prima volta si scarica.
rust="$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)"
rustup toolchain list | grep -q "^$rust-" || rustup toolchain install "$rust" --profile minimal || exit 1
cargo="$(rustup which cargo)" || exit 1
export PATH="${cargo:h}:$PATH"
export DYLD_FALLBACK_LIBRARY_PATH="$(rustc --print sysroot)/lib"
exec cargo build --release --locked -p ultron "$@"
