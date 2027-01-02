{
  lib,
  rustPlatform,
  cmake,
  pkg-config,
  makeWrapper,
  fcitx5,
  fontconfig,
  libxkbcommon,
  wayland,
  xorg,
}:

rustPlatform.buildRustPackage {
  pname = "prism-type";
  version = "0.3.10";

  src = lib.cleanSource ../..;
  cargoLock = {
    lockFile = ../../Cargo.lock;
    # Changes with Nokmagi's tag in Cargo.toml.
    outputHashes."nokmagi-0.1.1" = "sha256-My1jRk/rWBAhPeX0aqXJDNPzcNIQK2uP5JZnZOa1KqA=";
  };

  nativeBuildInputs = [ cmake pkg-config makeWrapper ];
  buildInputs = [ fcitx5 ];
  dontUseCmakeConfigure = true;

  cargoBuildFlags = [ "-p" "prism-type" "-p" "prism-gui" "-p" "prism-fcitx" ];
  cargoTestFlags = [ "-p" "prism-core" "-p" "prism-config" "-p" "prism-ai" ];

  postBuild = ''
    rustlib=$(find target -path '*release/libprism_fcitx.a' | head -n1)
    cmake -S fcitx5 -B build/fcitx5 -DCMAKE_BUILD_TYPE=Release \
      -DPRISM_RUST_LIB="$PWD/$rustlib" \
      -DPRISM_ADDON_DIR="$out/lib/fcitx5" \
      -DPRISM_ADDON_CONF_DIR="$out/share/fcitx5/addon"
    cmake --build build/fcitx5
  '';

  postInstall = ''
    cmake --install build/fcitx5
    sed "s|@BINDIR@|$out/bin|" packaging/prism-type.desktop.in > prism-type.desktop
    install -Dm644 prism-type.desktop $out/share/applications/prism-type.desktop
    install -Dm644 LICENSE $out/share/licenses/prism-type/LICENSE
    install -Dm644 data/LICENSE $out/share/licenses/prism-type/DATA-LICENSE
    install -Dm644 packaging/THIRD-PARTY-LICENSES $out/share/licenses/prism-type/THIRD-PARTY-LICENSES
    wrapProgram $out/bin/prism-type-gui \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath [ libxkbcommon wayland xorg.libX11 xorg.libxcb xorg.libXcursor xorg.libXi ]} \
      --prefix PATH : ${lib.makeBinPath [ fontconfig ]}
  '';

  meta = {
    description = "AI writing presets and offline English/Korean/Japanese auto-conversion for fcitx5";
    homepage = "https://github.com/lovebycoma/prism-type";
    license = with lib.licenses; [ mit cc-by-sa-40 free ];
    platforms = lib.platforms.linux;
    mainProgram = "prism-type";
  };
}
