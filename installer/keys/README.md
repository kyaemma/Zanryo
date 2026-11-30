# Release public key

`release.pub` (to be added) is the **public** key embedded in `Zanryo-Installer.exe` to verify the
signed release manifest. It is the `.pub` file written by `bun run tauri signer generate`.

Never put a private key here, nor anywhere in the repository or CI: `build.rs` refuses anything
that looks like one. Key generation, backup and signing: see [../README.md](../README.md#release-key).
