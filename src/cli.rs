use clap::{Parser, Subcommand};

pub(crate) const COMMAND_NAME: &str = "stm32-project-tool";

#[derive(Parser, Debug)]
#[command(name = COMMAND_NAME)]
#[command(about = "STM32 CMake project helper tool", long_about = None)]
#[command(version = crate::update::CURRENT_TAG)]
#[command(
    after_help = "项目命令运行前检查 Wleaf666/stm32tool 的最新正式版本（最多等待 3 秒）。\n发现新版本则停止并提示运行 stm32tool update；无法确认时向 stderr 警告并继续。\n永久关闭：stm32tool update --auto-check off"
)]
pub struct Cli {
    /// 输出调试信息，包括外部命令的 stdout/stderr
    #[arg(short, long, global = true, default_value_t = false)]
    pub verbose: bool,

    /// 仅本次禁用自动更新检查，不影响 update --check
    #[arg(long, global = true)]
    pub no_update_check: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// 初始化 STM32 CMake 项目
    ///
    /// 默认启用 C++20，生成 CMake 配置时输出兼容性警告；默认 .gitignore 保留 .ld 链接脚本。
    /// WTR-CoreV2.1 Board 项目另应用专属 Ethernet 文件、app/linker patch、CMake 线程栈修正和默认依赖。
    /// 在 PATH 中查找 my_cpkg 以初始化和同步驱动依赖，不调用上游 cpkg。
    Init(InitArgs),

    /// 创建新的 STM32 CMake 项目
    ///
    /// 默认初始化为 C++23 工程，并生成 Support、AGENTS.md 和项目内 skills；使用 --skip-init 可跳过初始化。
    /// CubeMX 预设默认给 Init 任务 512 words 栈并启用 FreeRTOS 栈溢出检测（Option2）。
    /// 默认初始化使用 my_cpkg 管理驱动依赖。
    /// 可选择 STM32F103C8T6、F407、G474、H723 或 WTR-CoreV2.1 Board。
    /// 普通 MCU 预设只生成 Init 应用任务；WTR-CoreV2.1 保留用于初始化 lwIP 的 defaultTask。
    /// Board 的 Ethernet linker patch 和 CMake 线程栈修正不受 --skip-init 影响。
    Create(CreateArgs),

    /// 清除生成的代码和构建文件
    ///
    /// 运行 git clean -fdX
    Purge,

    /// 使用 STM32CubeMX 生成 CMake 代码
    ///
    /// 对新模板工程恢复 C++23、Support 和编译数据库设置；其他工程保留原有生成行为。
    /// WTR-CoreV2.1 Board 仍重新应用 Ethernet linker patch 和 CMake 线程栈修正。
    Generate,

    /// 检查或安装 Wleaf666/stm32tool 的最新正式版本
    Update(UpdateArgs),
}

#[derive(Parser, Debug)]
pub struct CreateArgs {
    /// 项目名
    pub project_name: String,

    /// 是否在创建后立即初始化项目
    ///
    /// 该行为已默认启用，此参数仅为兼容旧命令保留；指定后工具会提示该行为已默认开启
    #[arg(long)]
    pub run_init: bool,

    /// 创建后跳过初始化
    #[arg(long, conflicts_with = "run_init")]
    pub skip_init: bool,

    /// 写入 VS Code 的 CMake Tools、C/C++ 与格式检查任务配置
    #[arg(long, conflicts_with = "skip_init")]
    pub vscode: bool,

    /// 使用 init 的参数
    #[command(flatten)]
    pub init_args: InitArgs,
}

#[derive(Parser, Debug)]
pub struct InitArgs {
    /// 跳过生成 UserCode 文件及板级 app patch（app.cpp、memory.hpp、Board 专属文件）
    /// 不跳过 Board 的 Ethernet linker patch 和 CMake 线程栈修正。
    #[arg(long, default_value_t = false)]
    pub skip_generate_user_code: bool,

    /// 跳过生成 .clang-format
    #[arg(long, default_value_t = false)]
    pub skip_generate_clang_format: bool,

    /// 强制重新生成
    #[arg(long)]
    pub force: bool,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug)]
pub enum AutoCheckMode {
    On,
    Off,
    Status,
}

#[derive(Parser, Debug)]
pub struct UpdateArgs {
    /// 跳过确认，直接下载并替换当前可执行文件
    #[arg(long, default_value_t = false)]
    pub yes: bool,

    /// 只查询分支仓库的最新正式版本，不下载
    #[arg(long, default_value_t = false)]
    pub check: bool,

    /// 管理运行项目命令前的更新检查；永久关闭：update --auto-check off
    #[arg(long, value_enum, conflicts_with_all = ["yes", "check"])]
    pub auto_check: Option<AutoCheckMode>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_build_release_tag_without_running_a_command() {
        let output = Cli::try_parse_from(["stm32tool", "--version"]).unwrap_err();
        assert_eq!(output.kind(), clap::error::ErrorKind::DisplayVersion);
        assert!(
            output
                .to_string()
                .trim()
                .ends_with(crate::update::CURRENT_TAG)
        );
    }

    #[test]
    fn parses_verbose_before_subcommand() {
        let cli = Cli::try_parse_from(["stm32tool", "-v", "purge"]).unwrap();

        assert!(cli.verbose);
        assert!(matches!(cli.command, Commands::Purge));
    }

    #[test]
    fn parses_verbose_after_subcommand() {
        let cli = Cli::try_parse_from(["stm32tool", "purge", "-v"]).unwrap();

        assert!(cli.verbose);
        assert!(matches!(cli.command, Commands::Purge));
    }

    #[test]
    fn parses_no_update_check_before_and_after_subcommand() {
        for argv in [
            ["stm32tool", "--no-update-check", "purge"],
            ["stm32tool", "purge", "--no-update-check"],
        ] {
            let cli = Cli::try_parse_from(argv).unwrap();

            assert!(cli.no_update_check);
            assert!(matches!(cli.command, Commands::Purge));
        }
    }

    #[test]
    fn parses_auto_check_modes() {
        for mode in ["on", "off", "status"] {
            let cli = Cli::try_parse_from(["stm32tool", "update", "--auto-check", mode]).unwrap();

            let Commands::Update(args) = cli.command else {
                panic!("expected update command");
            };
            assert!(matches!(
                (mode, args.auto_check),
                ("on", Some(AutoCheckMode::On))
                    | ("off", Some(AutoCheckMode::Off))
                    | ("status", Some(AutoCheckMode::Status))
            ));
        }
    }

    #[test]
    fn auto_check_conflicts_with_explicit_update_actions() {
        for mode in ["on", "off", "status"] {
            for action in ["--yes", "--check"] {
                let error =
                    Cli::try_parse_from(["stm32tool", "update", "--auto-check", mode, action])
                        .unwrap_err();

                assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
            }
        }
    }

    #[test]
    fn no_update_check_allows_explicit_update_check() {
        for argv in [
            ["stm32tool", "--no-update-check", "update", "--check"],
            ["stm32tool", "update", "--check", "--no-update-check"],
        ] {
            let cli = Cli::try_parse_from(argv).unwrap();

            assert!(cli.no_update_check);
            let Commands::Update(args) = cli.command else {
                panic!("expected update command");
            };
            assert!(args.check);
        }
    }

    fn create_args(extra: &[&str]) -> CreateArgs {
        let mut argv = vec!["stm32tool", "create", "demo"];
        argv.extend_from_slice(extra);
        let cli = Cli::try_parse_from(argv).unwrap();

        match cli.command {
            Commands::Create(args) => args,
            other => panic!("expected create command, got {other:?}"),
        }
    }

    #[test]
    fn create_runs_init_by_default() {
        let args = create_args(&[]);

        assert!(!args.run_init);
        assert!(!args.skip_init);
    }

    #[test]
    fn create_accepts_legacy_run_init() {
        let args = create_args(&["--run-init"]);

        assert!(args.run_init);
        assert!(!args.skip_init);
    }

    #[test]
    fn create_accepts_skip_init() {
        let args = create_args(&["--skip-init"]);

        assert!(!args.run_init);
        assert!(args.skip_init);
    }

    #[test]
    fn create_rejects_run_init_with_skip_init() {
        assert!(
            Cli::try_parse_from(["stm32tool", "create", "demo", "--run-init", "--skip-init"])
                .is_err()
        );
    }
}
