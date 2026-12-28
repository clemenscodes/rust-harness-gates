{
  craneLibrary,
  lib,
}:
let
  inherit (lib) fileset;
  root = ../..;
in
craneLibrary.buildPackage {
  pname = "gates";
  src = fileset.toSource {
    inherit root;
    fileset = fileset.unions [
      (root + "/Cargo.lock")
      (root + "/Cargo.toml")
      (root + "/commands.toml")
      (root + "/hooks.toml")
      (root + "/layers.toml")
      (root + "/rules")
      (root + "/src")
      (root + "/words.toml")
    ];
  };
  strictDeps = true;
  doCheck = false;
  meta.mainProgram = "gates";
}
