# Command Recipes

## Inspect Available Commands

- `stm32tool --help`
- `stm32tool init --help`
- `stm32tool create --help`
- `stm32tool generate --help`
- `stm32tool purge --help`
- `stm32tool update --help`

## Create A New Project

- Use `stm32tool create <PROJECT_NAME>` in a new directory, then choose a preset or `WTR-CoreV2.1 (Board)`. The project uses C++23, a pinned `Support/` submodule, and local `AGENTS.md`, `.agents/skills/`, and `.clang-format`.
- Check the `.ioc` when inspecting FreeRTOS defaults: all new presets set the `init` task to 512 words (2 KiB) and `CHECK_FOR_STACK_OVERFLOW` to Option2. CubeMX regeneration preserves these inputs. The default `UserCode/app.cpp` records a detected overflow and stops; it is omitted when initialization or UserCode generation is skipped.
- Ordinary MCU presets generate `Init` without `defaultTask`; WTR-CoreV2.1 retains `defaultTask` to initialize lwIP.
- Add `--vscode` to generate shared CMake Tools / C/C++ settings and a formatting check task when formatting is enabled. Configure the selected CMake preset; install `clang-format` on `PATH` for the task.
- Add `--skip-init` to omit the new template and dependency initialization. Board creation still renames the two project name fields in its embedded `.ioc`, writes `stm32tool.toml`, and applies the Board linker and CMake stack patches.
- `--run-init` still parses for backward compatibility but only logs a warning that initialization already runs by default.
- If you also pass `--skip-generate-user-code`, `--skip-generate-clang-format`, or `--force`, those flags apply to the `init` step that runs by default; they are ignored when `--skip-init` is present.
- `--skip-generate-user-code` skips `UserCode/app.cpp`, conditional `UserCode/memory.hpp`, the three Board Ethernet files, and Board app patches; it does not skip Board linker layout, the CMake stack block, or dependencies when initialization runs.

```sh
stm32tool create MyCore
# Select WTR-CoreV2.1 (Board); init runs by default
cd MyCore
my_cpkg sync       # If not already run during init
stm32tool generate # After editing the .ioc
```

The peer selection is:

```text
Choose MCU or Board
  STM32F103C8T6
  STM32F407VETx
  STM32G474CBTx
  STM32H723VETx
> WTR-CoreV2.1 (Board)
```

## Initialize An Existing Project

- Use `stm32tool init` from the project root after the `.ioc` file is already present.
- Add `--skip-generate-user-code` when the agent must not touch UserCode, including Board Ethernet files and app patches. This does not skip Board linker changes, the CMake stack block, or dependencies.
- Add `--skip-generate-clang-format` when the agent must not write `.clang-format`.
- Add `--force` only when overwriting templated files is intended; existing `.gitignore`, `memory.hpp`, and Board Ethernet files are otherwise preserved. Board app integration patches existing `app.cpp` even without `--force`.
- Expect legacy `init` to keep its C++20 defaults (including upgrading a generated C++17 default to C++20) without installing new template files. A project already carrying `cmake/stm32tool-project.cmake` retains C++23.
- Expect `UserCode/memory.hpp` only when the `.ioc` declares `Mcu.CPN=STM32H723VET6`; the header defines the `MEM_*` section macros and is skipped by `--skip-generate-user-code`.
- Expect `init` to rewrite `CMAKE_C_FLAGS_DEBUG` and `CMAKE_CXX_FLAGS_DEBUG` from `-O0 -g3` to `-O2 -g3` in `cmake/gcc-arm-none-eabi.cmake` when that file exists.
- `init` and `generate` read explicit root `stm32tool.toml` with `version = 1` and `board = "WTR-CoreV2.1"`. Keep it versioned. Do not infer Board identity from an H723 `.ioc`.
- Board initialization writes `UserCode/eth/msp.cpp`, `eth.cpp`, and `eth.hpp`; preserves each existing file unless `--force`; and patches `app.cpp` to include `eth/eth.hpp` / `gpio_driver.hpp`, call `ETH_Init()` in `extern "C"` `Init` before `osThreadExit()`, and provide a global C-linkage `HAL_GPIO_EXTI_Callback(uint16_t GPIO_Pin)` forwarding to `bsp::gpio::DispatchExtiInterrupt(GPIO_Pin)`. It avoids duplicate integration and fails with context on callback conflicts or unsupported app layouts.
- Board `create` / `init` patch exact `STM32H723xx_FLASH.ld` with RX/TX descriptors, RX pool, and lwIP heap sections in `RAM_AXI`, inside `SECTIONS` but outside CubeMX auto-generated / `MEMORYMAP` markers. Keep the script tracked; ordinary MCU presets do not apply Board patches.
- Board `create` / `init` also insert the stack block directly after active `add_executable(${CMAKE_PROJECT_NAME})` in root `CMakeLists.txt`. At configure time it sets `LWIP/Target/ethernetif.c`'s `INTERFACE_THREAD_STACK_SIZE` to 1024 bytes, requires exactly one definition or reports `FATAL_ERROR`, and writes only changed content. The source is tracked with `CMAKE_CONFIGURE_DEPENDS`, so the next build reconfigures and reapplies the patch after CubeMX regeneration; no generated-source hand edits are needed.

## Regenerate After `.ioc` Changes

- Use `stm32tool generate` from the project root.
- `generate` restores the C++23 CMake wiring in projects marked by `cmake/stm32tool-project.cmake`. For explicit Board metadata it also restores the Board linker and CMake stack patches. It never rewrites UserCode or synchronizes dependencies. Legacy projects retain their existing workflow.
- Fix missing or ambiguous `.ioc` files before retrying.
- When generation fails on Windows, check `STM32CubeMX_PATH`.
- When generation fails on Linux or macOS, check whether `stm32cubemx` is available in `PATH`.

## Clean Ignored Build Output

- Use `stm32tool purge` only when the user wants to remove ignored files and directories.
- Remember that `purge` maps to `git clean -fdX`.

## Update The Tool

- Use `stm32tool update --check` when the user only wants to know whether a newer release exists.
- Use `stm32tool update --yes` in agent sessions, because the interactive prompt requires a TTY.
- Only Windows and Linux release assets exist; other platforms must update manually.
- Every ordinary command checks `Wleaf666/stm32tool` before project work. A confirmed newer release blocks and directs the user to `stm32tool update`. A failed check warns, then allows the command. The check is bounded (~3 seconds), uses no cache, and never installs releases.
- `stm32tool update --auto-check off` / `on` / `status` control the setting under `%APPDATA%/stm32tool/` on Windows or the XDG config directory on Linux. The flag `--no-update-check` or environment variable `STM32TOOL_NO_UPDATE_CHECK` skips automatic checking only.
- An upstream installation keeps using upstream releases. Install a fork release once to switch the channel; restarting the shell may be needed to refresh its `PATH`.

## Expected Side Effects

- `create`: generates the CubeMX skeleton and, unless `--skip-init` is set, initializes Git, UserCode, C++23/CMake, initial dependencies, pinned `Support/` and project-local skills. Board linker and stack patches apply even when initialization is skipped.
- `init`: preserves the existing profile, generates the applicable project files, rewrites the toolchain Debug flags to `-O2 -g3`, and attempts cpkg bootstrap. Initial packages are `memory::StaticObject`, plus `EthernetPHY::DP83822` and `EthernetPHY::LwipPlatform` for WTR-CoreV2.1.
- `generate`: reruns CubeMX and restores applicable generated CMake and board wiring, without initializing UserCode or dependencies.
- `purge`: deletes ignored files and directories from the repository. Because `.ld` scripts and `cmake/gcc-arm-none-eabi.cmake` are tracked, they are not removed.
- `update`: replaces the running `stm32tool` executable with the newest published release for the current platform, after verifying its sha256 digest. It refuses to touch binaries under a Cargo `target/` directory.
- Automatic update checks only query release metadata; they do not write project files.
