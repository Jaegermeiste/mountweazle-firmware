# Developer environment punch list

Recommended Windows 11 owns physical USB; Ubuntu 24.04 LTS WSL2 develops/builds; VS Code WSL and Codex CLI. Stock validation used Ubuntu 26.04.1 LTS on x86_64 WSL2. The setup commands below are for provisioning a fresh environment. Windows and hardware readiness remain unverified. Do not flash or destructively test as setup.

## Windows and WSL
PowerShell: `wsl --status`, `wsl --version`, `wsl -l -v`; if needed `wsl --update`, `wsl --set-default-version 2`, `wsl --install -d Ubuntu-24.04`. In Ubuntu:
```sh
sudo apt update
sudo apt install -y build-essential git gh curl wget ca-certificates unzip zip pkg-config gcc-arm-none-eabi binutils-arm-none-eabi gdb-multiarch srecord stm32flash python3 python3-dev python3-pip python3-venv
sudo apt install -y clang clang-format clang-tidy llvm cppcheck cmake ninja-build bear doxygen graphviz lcov shellcheck jq ripgrep tree
```
Verify package availability in distro. Do not force system upgrades without owner approval. Rust official rustup (inspect installer per security policy): https://rustup.rs/ ; `rustup default stable`, `rustup target add thumbv7em-none-eabi`, `rustup component add rustfmt clippy rust-src llvm-tools-preview`. Optional `cargo install cargo-binutils --locked`, `cargo install cargo-audit --locked`, `cargo install cargo-deny --locked`, `rustup toolchain install nightly`, `cargo install cargo-fuzz --locked`. Pin exact versions in repo after baseline. Nightly for fuzz only. Install supported Node LTS in WSL (e.g. nvm official instructions); official Codex install per https://developers.openai.com/codex/cli/ (npm `npm install -g @openai/codex` if supported), `codex --version`, authenticate. VS Code Windows + WSL extension, C/C++, rust-analyzer, Codex, Python, TOML/YAML, EditorConfig, optional Cortex-Debug. `code .` from WSL root. Avoid unrestricted agent permissions; workspace write, approval for network/outside workspace/hardware.

## Fork and baseline
The existing fork is checked out on `mountweazle-dev` at firmware 1.8, `e6396e9ca5fa8b58b8bfbb76805443cc215c339c`. The local `upstream/master` tree matched this checkout at validation. Tag `v1.6` (`c839984`) is an ancestor and serves as the historical comparison point. Preserve upstream README, license and attribution. See [stock build evidence](engineering/M0_STOCK_BUILD.md).
```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install crcmod==1.7 intelhex==2.3.0
# Optional test tooling: pytest pytest-cov hypothesis ruff
# Run each Make command in a separate clean copy of the pinned baseline.
make VERBOSE=1 prod-at32f4
make VERBOSE=1 debug-at32f4
arm-none-eabi-size out/at32f4/prod/greaseweazle/target.elf
arm-none-eabi-size out/at32f4/debug/greaseweazle/target.elf
git rev-parse HEAD
git describe --tags --always
git status --short
```
Exact targets/output paths and dependencies verify at selected revision. Exclude .venv, artifacts and private captures from Git. Record toolchain versions, sizes, build commands and errors; no need to flash to validate build. Compile/link Rust sample as separate experiment after stock build.

## Windows tools and workspace
Install/verify original GW host utilities, Wireshark with USBPcap, USB Device Tree Viewer, HxD, Sysinternals, documented Artery recovery tools. Built-in Device Manager, Disk Management, Event Viewer, mountvol, pnputil, Get-Disk/Get-Volume, DiskPart (read-only inventory unless approved). No WDK needed initially. Create `C:\MountWeazle\{Firmware,Recovery,Captures,DiskImages,Logs,Tools}` folders. Copy known-good official update and full recovery images from official release; verify files. Review forced update via TXO/RXI jumper and board-specific recovery documentation; externally powered controller requires actual reset, not merely USB unplug. Do not modify bootloader. Optional usbipd-win for Linux tests later; do not attach GW to WSL while Windows validation needs ownership.

## Baseline captures (owner controlled)
- `gw info`, help for read/write/update, exact host utility and Windows build; USB tree report and USBPcap stock attach and info; both GW units stock flux reads; cable/jumper/power photos.
- FD-05PU USB oracle before disassembly: no-media attach, insert/remove, Explorer read, WP, approved disposable write and format; capture descriptors, driver IDs and SCSI traces. Generic adapter comparison optional.
- Disposable labeled 720K/1.44M 3.5-inch and 360K/1.2M 5.25-inch, marginal media, protected known-good; 360K write on genuine 48-TPI reference drive only until verified. Optional second V4.1, logic analyzer, 3.3V UART, compatible SWD, standalone drives. No hardware purchases required for M0.
- Save local inventory: uname/os-release, Git remote/SHA/status, GCC/ld/Make/Clang, Rust/Cargo/rustup targets, Python freeze, Codex version, stock ELF size. Redact credentials/private paths/data before sharing.

Completion: clean stock AT32F4 prod/debug build, known upstream SHA, recovery procedure documented and artifacts present, hardware identity and baseline captured or explicitly pending. Codex may begin source inspection before physical readiness; physical tests remain gated.
