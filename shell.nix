{ pkgs ? import <nixpkgs> { } }:

pkgs.mkShell {
  nativeBuildInputs = with pkgs; [
    rustc
    cargo
    clippy
    rustfmt
    rust-analyzer
    pkg-config
    cmake
    gnumake
    gcc
    python3
    llvmPackages.clang
    llvmPackages.libclang
    llvmPackages.llvm
    openssl
    zstd
    gh
  ];

  buildInputs = with pkgs; [
    libx11
    libxcursor
    libxrandr
    libxi
    libxcb
    libxkbcommon
    wayland
    dejavu_fonts
    xvfb-run
    xdotool
  ];

  LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (with pkgs; [
    libx11
    libxcursor
    libxrandr
    libxi
    libxkbcommon
    wayland
  ]);

  LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";

  BINDGEN_EXTRA_CLANG_ARGS = "-isystem ${pkgs.llvmPackages.libclang.lib}/lib/clang/${pkgs.lib.versions.major (pkgs.lib.getVersion pkgs.llvmPackages.clang)}/include -isystem ${pkgs.glibc.dev}/include";

  IPART_FONT_DIRS = "${pkgs.dejavu_fonts}/share/fonts";

  RUST_BACKTRACE = "1";
}
