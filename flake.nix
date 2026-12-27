{
  description = "The gates of the rust harness";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
  };

  outputs =
    inputs:
    let
      system = "x86_64-linux";
      pkgs = import inputs.nixpkgs {
        inherit system;
        overlays = [ inputs.rust-overlay.overlays.default ];
      };
      rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
      craneLibrary = (inputs.crane.mkLib pkgs).overrideToolchain rustToolchain;
    in
    {
      packages.${system} = rec {
        gates = pkgs.callPackage ./nix/gates { inherit craneLibrary; };
        default = gates;
      };
    };
}
