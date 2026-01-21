# Maintainer: Don <your-email@example.com>
pkgname=dcli
pkgver=0.2.0
pkgrel=1
pkgdesc="A declarative package management CLI tool for Arch Linux, inspired by NixOS"
arch=('x86_64' 'aarch64')
url="https://gitlab.com/theblackdon/dcli"
license=('0BSD')
depends=('gcc-libs' 'glibc')
makedepends=('cargo' 'git' 'clang')
optdepends=(
    'paru: AUR helper (recommended)'
    'yay: Alternative AUR helper'
    'fzf: Fuzzy finder for search and TUI features'
    'timeshift: System backup tool'
    'snapper: Alternative system backup tool (btrfs)'
    'flatpak: Flatpak package support'
)
source=("$pkgname-$pkgver.tar.gz::https://gitlab.com/theblackdon/dcli/-/archive/v$pkgver/$pkgname-v$pkgver.tar.gz")
sha256sums=('SKIP')

prepare() {
    cd "$pkgname-v$pkgver"
    export RUSTUP_TOOLCHAIN=stable
    cargo fetch --locked --target "$(rustc -vV | sed -n 's/host: //p')"
}

build() {
    cd "$pkgname-v$pkgver"
    export RUSTUP_TOOLCHAIN=stable
    export CARGO_TARGET_DIR=target
    cargo build --frozen --release --all-features
}

check() {
    cd "$pkgname-v$pkgver"
    export RUSTUP_TOOLCHAIN=stable
    cargo test --frozen --all-features
}

package() {
    cd "$pkgname-v$pkgver"
    install -Dm0755 -t "$pkgdir/usr/bin/" "target/release/$pkgname"

    # Install documentation
    install -Dm0644 -t "$pkgdir/usr/share/doc/$pkgname/" README.md
    install -Dm0644 -t "$pkgdir/usr/share/doc/$pkgname/" LICENSE

    # Install docs directory for dcli init to copy from
    install -d "$pkgdir/usr/share/$pkgname/docs"
    install -Dm0644 docs/*.md "$pkgdir/usr/share/$pkgname/docs/"

    # Install zsh completion if present
    if [[ -f "_dcli" ]]; then
        install -Dm0644 "_dcli" "$pkgdir/usr/share/zsh/site-functions/_dcli"
    fi
}
