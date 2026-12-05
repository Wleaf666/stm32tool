# stm32tool

本工具遵照 [STM32 + Git 多人合作方案](https://syhanjin.moe/20250908/698d9cb67753/) 初始化 STM32 CMake 项目结构。

当前仅支持 STM32CubeMX 的 CMake 工具链；不再提供 Makefile、STM32CubeIDE、Keil、IAR 等非 CMake 生成架构的初始化或生成入口。纯 CMake 项目应保留并跟踪 `CMakeLists.txt`。

**Windows 下需要配置环境变量 `STM32CubeMX_PATH` 为 `STM32CubeMX` 的安装路径**

## 项目结构

- `src/commands/`：各个 CLI 子命令的执行入口，按命令拆分，避免逻辑堆在单文件中。
- `src/configs/`：内置配置资产；其中 `gitignore/` 存放 `.gitignore` 片段，`stm32cubemx/scripts/` 存放按 MCU 分类的 CubeMX 脚本模板。
- `src/templates/`：项目初始化时写入目标工程的文本模板。
- `src/configs.rs` 与 `src/templates.rs`：统一管理内置资产入口，业务代码不再直接引用深层相对路径。

## 生成结果

- `stm32tool create <name>` 默认生成 C++23 的 STM32CubeMX CMake 工程，保留 C11 并启用 `C CXX ASM`。ARM 工具链及其标准库须支持 `std::expected`（验证使用 Arm GNU Toolchain 14.3）。新工程从 `UserCode/` 搜索可编译的 C、C++、汇编源文件，并将该目录的 include 路径限定在固件目标；使用 Ninja 或 Makefile 生成器配置后，在对应构建目录导出 `compile_commands.json`。
- `Support/` 是独立于 `UserCode/` 与 `Modules/` 的 [固定提交子模块](https://github.com/Wleaf666/stm32-support)。新建时需要访问该仓库；克隆生成的固件仓库后运行 `git submodule update --init --recursive`。CMake 接入 `result::result`；新工程的 `UserCode/app.cpp` 默认包含 `<result/result.hpp>`，并说明如何绑定项目自己的错误类型。配置和构建时不下载此依赖。
- 工程根写入 `AGENTS.md`、`.agents/skills/`（Matt Pocock v1.3.2，`58af1d77d729`）及接近 rustfmt 的 `.clang-format`；skills 不安装到全局。`--skip-generate-clang-format` 不写格式配置。
- 已有工程不会因工具升级而迁移。未采用新模板的项目保留直接 `init` 的上游 C++20 默认行为。新模板工程由 `cmake/stm32tool-project.cmake` 标记；`generate` 恢复其通用 CMake 接入，并照旧恢复适用的板级补丁，不拉取依赖或重写 `UserCode/`。
- `UserCode/` 默认生成 `app.cpp`；仅当项目唯一 `.ioc` 文件声明 `Mcu.CPN=STM32H723VET6` 时，另生成 `memory.hpp`，不按 H7 系列或 `Mcu.Name=STM32H723VETx` 通配名称判断。显式选择 WTR-CoreV2.1 Board 时，还会生成 Ethernet 文件并补丁现有 `app.cpp`，详见下文。
- 所有 `create` 预设在 `.ioc` 中设置 FreeRTOS `init` 任务栈为 **512 words（2 KiB）**、`CHECK_FOR_STACK_OVERFLOW` 为 **Option2**。在 CubeMX 的 FreeRTOS **Tasks and Queues** 与 **Config parameters → Hook function related definitions** 页面可查看和修改；不会改已存在项目的配置。
- 普通 MCU 预设只创建 `Init`，不创建示例 `defaultTask`；WTR-CoreV2.1 继续用 `defaultTask` 初始化 lwIP。
- 默认 `UserCode/app.cpp` 提供栈溢出处理。构建时将 FreeRTOS 的 hook 调用接到 `__wrap_vApplicationStackOverflowHook`；命中后保存任务句柄和名称指针到 `stack_overflow_record` 并停在原地。可用调试器在该函数下断点，不在 hook 中打印、分配内存或自动复位。它不负责关闭正在运行的外设，也不保证所有越界都能被检测到。
- 工具内部维护初始依赖表，默认依赖为 `memory::StaticObject`；仅 WTR-CoreV2.1 Board 额外加入 `EthernetPHY::DP83822` 和 `EthernetPHY::LwipPlatform`。从 [Wleaf666/cpkg Releases](https://github.com/Wleaf666/cpkg/releases/latest) 安装 fork 二进制，并以 `my_cpkg`（Windows 为 `my_cpkg.exe`）放入 `PATH`。初始化依次运行 `my_cpkg init` 和 `my_cpkg add --offline <初始依赖列表>`，再询问是否运行 `my_cpkg sync`（默认选是）；非交互环境提示手动同步。
- 缺少 `my_cpkg` 时跳过依赖初始化并提示，不回退到上游 `cpkg`。同步生成的 `cmake/wtr_modules.cmake` 由工程 CMake 接入。
- 默认 `.gitignore` 不忽略 `.ld` 链接脚本，忽略 CubeMX 生成的 `cmake/stm32cubemx/`；`cmake/gcc-arm-none-eabi.cmake` 保持跟踪，并在 `init` 时把 C/C++ 的 Debug 优化档由 `-O0 -g3` 改写为 `-O2 -g3`。已有 `.gitignore` 保持不变，只有 `init --force` 才会按新默认规则重写。

### VS Code（可选）

`stm32tool create <name> --vscode` 生成项目共享的设置和扩展建议。在 VS Code 安装推荐的 CMake Tools 与 C/C++，选择 CubeMX 工程的 CMake 预设并执行 **CMake: Configure**。C/C++ 从 CMake Tools 获取当前配置的头文件、宏及交叉编译命令，不需要维护项目的绝对 include 路径，也无需把编译数据库复制到根目录。

把 `clang-format` 放入 `PATH` 后，在 **Tasks: Run Task** 运行 **STM32: Check C/C++ formatting**。偏差显示在 Problems 中；任务只检查 `UserCode/` 的 C/C++ 文件，不改文件、不检查 CubeMX、`Support/` 或 `Modules/`。未生成 `.clang-format` 时也不生成检查任务。

### STM32H723VET6 内存段头文件

`UserCode/memory.hpp` 提供 `MEM_DTCMRAM`、`MEM_RAM_AXI`、`MEM_RAM_D2`、`MEM_RAM_D3`、`MEM_ITCMRAM`、`MEM_BKUPRAM`；`MEM_DMA` 指向 AXI RAM，`MEM_DEFAULT` 指向 DTCMRAM。匹配该芯片时会输出 `Detected STM32H723VET6 MCU, generating UserCode/memory.hpp`。

- 默认 `create` 和直接 `init` 都会为 STM32H723VET6 生成；其他芯片不生成。`--skip-generate-user-code` 同时跳过源文件和头文件，已有文件仅在 `--force` 时覆盖。
- 宏仅设置 section，适用于全局或 static 变量；专用段首次读取前须显式写入，DMA 可达性、Cache 一致性和备份 RAM 供电由调用方处理。
- 头文件按 STM32H723VET6 使用的 `STM32H723xx_FLASH.ld` section 名称生成；生成此头文件本身不修改链接脚本。下述 WTR-CoreV2.1 Board 有独立的链接布局补丁，普通 MCU 预设不应用该补丁。
- 模板注释保留 `.data/.bss` 位于 DTCMRAM 的使用场景；仓库当前 H723 内存配置将 `RAM` 标为默认数据区，实际放置应以项目链接脚本为准。

### STM32F103C8T6

使用板载 **8 MHz 外部晶振**，PLL ×9 得到 72 MHz SYSCLK，APB1 为 36 MHz。开启 SWD；TIM4 提供 HAL 的 1 ms 时基，FreeRTOS 使用 SysTick。该芯片没有 FPU，FreeRTOS heap 配置为 6144 B。型号、时钟、时基与 RTOS 参数都由 CubeMX 从 `.ioc` 读取。

### WTR-CoreV2.1 Board

交互选择示例（Board 与普通 MCU 预设同级）：

```text
Choose MCU or Board
  STM32F103C8T6
  STM32F407VETx
  STM32G474CBTx
  STM32H723VETx
> WTR-CoreV2.1 (Board)
```

`create` 在普通 MCU 预设之外提供 `WTR-CoreV2.1 (Board)` 选项。使用方式：

```sh
stm32tool create MyCore
# 在交互列表中选择 WTR-CoreV2.1 (Board)，默认继续执行 init
cd MyCore
my_cpkg sync              # 若 init 中未执行同步
stm32tool generate        # 修改 .ioc 后重新生成
```

- Board 使用内嵌的完整 `.ioc`，仅将 `ProjectManager.ProjectName` 与 `ProjectManager.ProjectFileName` 改为目标项目名称，不重新拼装 MCU 配置。
- 工程根目录写入并应跟踪 `stm32tool.toml`，显式记录 Board 身份；`init` 与 `generate` 读取此元数据。仅检测到 STM32H723VET6 不会推断工程属于 Board，普通 MCU 预设的行为不变。

```toml
version = 1
board = "WTR-CoreV2.1"
```

- `init` 为 Board 生成 `UserCode/eth/msp.cpp`、`eth.cpp`、`eth.hpp`，已有这三个文件时默认保留，只有 `--force` 才覆盖。同时在现有 `UserCode/app.cpp` 中加入 `eth/eth.hpp`、`gpio_driver.hpp`，在 `extern "C"` 的 `Init` 中、`osThreadExit()` 前调用 `ETH_Init()`，并添加全局 C 链接的 `HAL_GPIO_EXTI_Callback(uint16_t GPIO_Pin)`，转发至 `bsp::gpio::DispatchExtiInterrupt(GPIO_Pin)`。重复初始化不重复插入；回调冲突或无法识别的 app 布局会附带上下文报错，不另造重复定义。
- Board 会修改确切的 `STM32H723xx_FLASH.ld`：在 `SECTIONS` 内、CubeMX 自动生成段和 `MEMORYMAP` 标记之外放置 Ethernet 布局。RX/TX 描述符分别位于 `0x24000000` / `0x24000100`，RX pool 位于 `0x24000200`，lwIP heap 位于 `0x24005000`、大小 `0x4000`；均位于 `RAM_AXI`，按 32 字节对齐，并包含描述符大小及 pool/heap 重叠断言。`create`、`init` 应用此布局，`generate` 在 CubeMX 完成后恢复布局。`.ld` 仍应纳入版本控制；这是仅限 Board 的修改例外。
- Board 的 `create`、`init` 和 CubeMX 生成后的 `generate` 还会在根 `CMakeLists.txt` 的有效 `add_executable(${CMAKE_PROJECT_NAME})` 后直接插入 CMake 栈补丁块。该块在 CMake 配置阶段将 `LWIP/Target/ethernetif.c` 的 `INTERFACE_THREAD_STACK_SIZE` 设置为 1024 字节；必须恰有一个定义，否则 `FATAL_ERROR`。仅内容变化时写入，并通过 `CMAKE_CONFIGURE_DEPENDS` 跟踪此源文件，CubeMX 重新生成后，下次构建会重新配置并恢复栈大小，无需手改生成的源文件。此行为仅由根 `stm32tool.toml` 的显式 Board 身份启用，普通 MCU 预设不变。
- `create --skip-init` 仍生成 Board `.ioc`、元数据、链接布局和 CMake 栈补丁块，但跳过 UserCode、依赖、Support、Agent 资产及通用初始化。
- `--skip-generate-user-code` 同时跳过 `app.cpp`、条件生成的 `memory.hpp`、三个 Board Ethernet 文件及 app 补丁；不跳过 Board 链接布局、CMake 栈补丁块或依赖初始化。
- `--skip-init` 或 `--skip-generate-user-code` 不生成应用栈溢出处理；`.ioc` 的栈大小和检测选项仍生效，CubeMX 仍会生成自己的空 hook。

## 检查更新与安装

`init`、`create`、`generate` 和 `purge` 默认在执行任何项目操作前查询 [Wleaf666/stm32tool 的最新正式 Release](https://github.com/Wleaf666/stm32tool/releases/latest)，包括 CI、重定向和非交互调用。每次启动单独查询，最多等待约 3 秒，不使用历史结果。

- 确认有更新时，以非零状态退出，不修改工程，提示运行 `stm32tool update`。不会自动下载或安装。
- 无法验证最新版本（如离线、超时或响应无效）时，向 stderr 输出警告，随后继续执行原命令。
- `--help`、`--version` 和 `update` 不受前置检查限制。普通命令的检查只查询公开版本，不发送工程路径或 MCU 配置，并沿用 HTTP 客户端的环境代理设置。

```sh
stm32tool --version                   # 查看当前实际发布标签
stm32tool update --check              # 只查询最新正式版本，不下载
stm32tool update                      # 确认后安装；非交互使用 update --yes
stm32tool update --auto-check off     # 永久关闭，仅修改本地用户配置
stm32tool update --auto-check on      # 重新启用
stm32tool update --auto-check status  # 查看保存的设置及环境变量覆盖状态
stm32tool --no-update-check init      # 仅本次关闭，也可放在子命令后
```
`--version` 直接在终端显示时在版本号后追加 `(wleaf666)`；管道和重定向仍输出原格式，便于已发布旧版校验更新文件。

设置环境变量 `STM32TOOL_NO_UPDATE_CHECK=1` 也可关闭自动检查；该变量只要存在就生效，包括空值。自动检查的开关不影响显式 `stm32tool update --check`。`--auto-check` 不能与 `--check` 或 `--yes` 同用，配置命令不联网。

`update` 仅使用该仓库为 Windows 和 Linux 发布的同名资产，核对 GitHub 提供的 SHA-256 和下载二进制报告的发布标签后才替换当前可执行文件。Windows 也可使用本仓库的 `install-stm32tool.ps1` 或 `install-stm32tool.cmd`。从上游版本切换时，请先从本仓库安装；现有上游二进制不会自动切换更新源。

正式发布标签为 `vX.Y.Z` 或 `vX.Y.Z-fixN`；同一基础版本的 `fixN` 比无后缀的新，且按数字排序（如 `fix10` 比 `fix2` 新）。发布构建记录实际标签；从源码构建且未设置 `STM32TOOL_RELEASE_TAG` 时使用 Cargo 版本。

自动检查设置不写入工程目录。Linux 配置位于 `$XDG_CONFIG_HOME/stm32tool/update-check.json`（未设置有效绝对路径时回退到 `$HOME/.config`）；Windows 配置位于 `%APPDATA%\stm32tool\update-check.json`。配置无法读取时，普通命令警告后继续；可用 `--auto-check on` / `off` 重写损坏的配置。

## Help

```
STM32 CMake project helper tool

Usage: stm32tool [OPTIONS] <COMMAND>

Commands:
  init      初始化 STM32 CMake 项目
  create    创建新的 STM32 CMake 项目
  purge     清除生成的代码和构建文件
  generate  使用 STM32CubeMX 生成 CMake 代码
  update    检查或安装 Wleaf666/stm32tool 的最新正式版本
  help      Print this message or the help of the given subcommand(s)

Options:
  -v, --verbose          输出调试信息，包括外部命令的 stdout/stderr
      --no-update-check  仅本次禁用自动更新检查，不影响 update --check
  -h, --help             Print help
  -V, --version          Print version

项目命令运行前检查 Wleaf666/stm32tool 的最新正式版本（最多等待 3 秒）。
发现新版本则停止并提示运行 stm32tool update；无法确认时向 stderr 警告并继续。
永久关闭：stm32tool update --auto-check off
```
