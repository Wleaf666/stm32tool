---
name: stm32tool
description: Use when operating the stm32tool CLI to create, initialize, regenerate, or clean an STM32CubeMX CMake firmware project, or to check or update the installed tool. Not for modifying stm32tool source.
---

# Use stm32tool

## Start Here

- Confirm that the task is about using the `stm32tool` executable, not changing this repository's source code.
- Prefer the installed `stm32tool` binary. Use `cargo run -- ...` only when the user explicitly wants to validate a source checkout instead of the compiled artifact.
- Run `stm32tool --help` and the relevant subcommand `--help` before using unfamiliar flags.
- Use [references/prerequisites.md](references/prerequisites.md) before the first run in a new environment.
- Use [references/command-recipes.md](references/command-recipes.md) to pick the right command and flags.
- Treat generated CubeMX output as generated. Prefer changing the `.ioc` file and rerunning generation instead of hand-editing `Core/`, `Drivers/`, or `Middlewares/`.
- Read the project marker `cmake/stm32tool-project.cmake` before deciding which build defaults apply. `create` uses C++23 and pinned `Support/`; `init` on an older project retains its legacy C++20 defaults.
- Keep `.ld` linker scripts tracked; do not ignore them or hand-edit generated output as a workaround. The WTR-CoreV2.1 Board preset is the explicit exception that applies `STM32H723xx_FLASH.ld` Ethernet layout and a root CMake stack block during `create` / `init` and restores both after CubeMX in `generate`. Ordinary MCU presets do not apply these Board patches.

## Choose A Workflow

### Create A New Project

- Use `stm32tool create <PROJECT_NAME>` when the project directory does not exist yet.
- Expect an interactive peer selection prompt with MCU presets and a fourth option, `WTR-CoreV2.1 (Board)`. Use a TTY when driving this command from an agent session.
- `create` initializes the new C++23 template by default, including pinned `Support/`, `AGENTS.md`, and project-local skills. Add `--vscode` for optional shared editor integration.
- Add `--skip-init` to omit the new template and dependency initialization. For the Board output that still gets generated, see [command recipes](references/command-recipes.md).
- `--run-init` is kept only for compatibility with older scripts; passing it logs a warning that the behavior is already the default, and behaves the same as omitting it.
- `--skip-generate-user-code`, `--skip-generate-clang-format`, and `--force` on `create` apply to the `init` step that runs by default; `--skip-init` makes all of them ineffective.
- `--skip-generate-user-code` skips `UserCode/app.cpp`, the conditional `UserCode/memory.hpp`, Board Ethernet files, and Board app patches. It does not skip Board linker changes, the CMake stack block, or dependency initialization when `init` runs.

### Initialize An Existing Project

- Use `stm32tool init` from the project root after the `.ioc` file already exists.
- Use `--skip-generate-user-code` to leave all UserCode untouched, including Board Ethernet files and app patches; Board linker changes, the CMake stack block, and dependencies still apply.
- Use `--skip-generate-clang-format` to skip `.clang-format` generation.
- Use `--force` only when the user wants existing templated files to be overwritten. Existing `.gitignore`, `memory.hpp`, and Board Ethernet files are preserved without it; Board app integration patches an existing `app.cpp` without requiring `--force`.
- Expect `init` to run `git init`, generate `.gitignore`, scaffold `UserCode/`, patch `CMakeLists.txt`, rewrite debug flags in `cmake/gcc-arm-none-eabi.cmake`, attempt optional `cpkg` bootstrap, and try an initial Git commit. With explicit Board metadata it also applies the Board linker layout and CMake stack block and, unless UserCode is skipped, integrates Ethernet code.
- Expect `UserCode/memory.hpp` only when the single `.ioc` declares exactly `Mcu.CPN=STM32H723VET6`; H7 family or `Mcu.Name=STM32H723VETx` alone is not enough. It provides `MEM_DTCMRAM`, `MEM_RAM_AXI`, `MEM_RAM_D2`, `MEM_RAM_D3`, `MEM_ITCMRAM`, `MEM_BKUPRAM`, with `MEM_DMA` mapped to AXI RAM and `MEM_DEFAULT` to DTCMRAM.
- Expect the default `.gitignore` to keep `.ld` linking scripts and ignore CubeMX-generated `cmake/stm32cubemx/`; `cmake/gcc-arm-none-eabi.cmake` stays tracked.
- Expect `init` on a legacy project to raise old C++17 defaults to C++20. It does not adopt the new template. Debug flags in `cmake/gcc-arm-none-eabi.cmake` are still patched to `-O2 -g3`.
- Board identity comes only from versioned root `stm32tool.toml` containing `version = 1` and `board = "WTR-CoreV2.1"`; `init` and `generate` use it. STM32H723VET6 detection alone never selects Board behavior.
- For the Board, `init` writes `UserCode/eth/msp.cpp`, `eth.cpp`, and `eth.hpp` (preserved unless `--force`), adds `eth/eth.hpp` and `gpio_driver.hpp` to the existing app, calls `ETH_Init()` inside `extern "C"` `Init` before `osThreadExit()`, and adds a global C-linkage `HAL_GPIO_EXTI_Callback(uint16_t GPIO_Pin)` dispatching to `bsp::gpio::DispatchExtiInterrupt(GPIO_Pin)`. Repeated initialization avoids duplicates; conflicting callbacks or unsupported app layouts fail with context rather than creating another definition.
- Board linker sections go inside `SECTIONS`, outside CubeMX's auto-generated / `MEMORYMAP` markers: RX descriptors at `0x24000000`, TX descriptors at `0x24000100`, RX pool at `0x24000200`, and a `0x4000`-byte lwIP heap at `0x24005000`, in `RAM_AXI`, aligned to 32 bytes, with descriptor-size and pool/heap overlap assertions.
- The Board CMake block is inserted directly after the active `add_executable(${CMAKE_PROJECT_NAME})` in root `CMakeLists.txt`. At configure time it sets `INTERFACE_THREAD_STACK_SIZE` in `LWIP/Target/ethernetif.c` to 1024 bytes, requires exactly one definition or raises `FATAL_ERROR`, and writes only when content changes. `CMAKE_CONFIGURE_DEPENDS` tracks that source so the next build reconfigures and reapplies the patch after CubeMX regenerates it; do not hand-edit the generated source.

### Regenerate CubeMX Output

- Use `stm32tool generate` from the project root after the `.ioc` file changes.
- Expect exactly one `.ioc` file in the working directory.
- On Windows, ensure `STM32CubeMX_PATH` points to the STM32CubeMX installation directory.
- On non-Windows, ensure the `stm32cubemx` command is available in `PATH`.
- Expect CMake settings to be restored for new-template projects and board patches to be restored for explicit Board metadata. `generate` does not initialize UserCode or dependencies; see [command recipes](references/command-recipes.md) for legacy projects.

### Clean Ignored Output

- Use `stm32tool purge` carefully. It runs `git clean -fdX`, which removes ignored files and directories such as build output.
- Confirm the user really wants cleanup before invoking `purge` in a repository with local build artifacts.

### Update The Tool

- Use `stm32tool update --check` for a metadata-only check against `Wleaf666/stm32tool`. Install only when authorized; use `stm32tool update --yes` if stdin is non-interactive. The updater does not replace Cargo `target/` binaries.
- Normal commands check the fork first and stop before changing projects when a newer release is confirmed. A failed check warns and allows the command. Use [command recipes](references/command-recipes.md) for the explicit opt-outs and channel switching.

### Troubleshoot

- Add `-v` to any command when you need external command stdout and stderr.
- If `cpkg` is missing, explain that initialization still succeeds but the initial dependencies must be added manually: `memory::StaticObject` for every preset, plus `EthernetPHY::DP83822` and `EthernetPHY::LwipPlatform` only for WTR-CoreV2.1 Board.
- If cpkg is available, note that init asks whether to run cpkg sync; when the user declines or stderr is not a terminal, tell them to run cpkg sync manually.
- If `update` fails with a checksum or missing-digest error, tell the user the release asset could not be verified and to install manually rather than retrying blindly.
- If `generate` or `init` fails because `.ioc` discovery is ambiguous, report that zero or multiple `.ioc` files are present and resolve that first.
- If `UserCode/memory.hpp` is missing on an STM32H723VET6 project, confirm the `.ioc` contains `Mcu.CPN=STM32H723VET6`, that `--skip-generate-user-code` was not used, and that `--force` is needed to overwrite an outdated file.
- If a new project cannot compile `<expected>`, check the actual ARM compiler and standard library; do not lower C++23 or replace `result::result` just to bypass the error.
- If an existing `.gitignore` still ignores `.ld` scripts or lacks `cmake/stm32cubemx/`, explain that `init` preserves existing `.gitignore` unless `--force` is used.
- If Board behavior is missing on H723, inspect `stm32tool.toml`; do not infer Board identity from the MCU. For an app-patch conflict, use the error context to reconcile the existing callback or `Init` layout rather than adding a duplicate callback.

## Report Clearly

- State which command you ran and from which directory.
- Call out whether the run created or modified `.gitignore`, `.clang-format`, `UserCode/app.cpp`, `UserCode/memory.hpp`, `UserCode/eth/`, `stm32tool.toml`, `STM32H723xx_FLASH.ld`, `CMakeLists.txt`, `cmake/gcc-arm-none-eabi.cmake`, or `cmake/wtr_modules.cmake`.
- Report the selected MCU or Board, effective C++ standard, and applied build, dependency, and template changes. Do not equate successful generation with hardware validation.
- Mention any follow-up step the user still needs to do, especially `cpkg sync`, fixing environment variables, or restarting a shell after installation.
