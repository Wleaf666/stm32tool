use crate::patches::{Patch, apply_patch};
use anyhow::Context;
use regex::Regex;
use std::fs;
use tracing::{debug, info, warn};

const CMAKE_C_BLOCK: &str = r#"set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS ON)"#;

const CMAKE_CXX_BLOCK: &str = r#"set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

# disable cxa_atexit to avoid global/static destructor registration
# suitable for bare-metal targets without process exit
add_compile_options(
        $<$<COMPILE_LANGUAGE:CXX>:-fno-use-cxa-atexit>
)"#;

const COMPILE_DATABASE: &str = "set(CMAKE_EXPORT_COMPILE_COMMANDS ON)\n\n";
const SUPPORT_INCLUDE: &str = "include(cmake/stm32tool-project.cmake)";

/// CubeMX generates the toolchain file with `-O0` debug builds.
///
/// Debug builds must still be optimized for the target to behave like release
/// code; keep `-g3` so debug info stays available.
const TOOLCHAIN_FILE: &str = "cmake/gcc-arm-none-eabi.cmake";

pub fn init() -> anyhow::Result<()> {
    initialize(false)
}

pub(super) fn init_new_project() -> anyhow::Result<()> {
    let path = "CMakeLists.txt";
    let contents =
        fs::read_to_string(path).context("Could not read the new CubeMX CMakeLists.txt")?;
    let project = Regex::new(r"(?im)^[\t ]*project[\t ]*\(")
        .unwrap()
        .find(&contents)
        .context("Could not find project() in the new CubeMX CMakeLists.txt")?;
    let (preamble, body) = contents.split_at(project.start());
    let has_database = preamble.lines().any(|line| {
        matches!(
            line.trim(),
            "set(CMAKE_EXPORT_COMPILE_COMMANDS ON)" | "set(CMAKE_EXPORT_COMPILE_COMMANDS TRUE)"
        )
    });
    let has_support = body.lines().any(|line| line.trim() == SUPPORT_INCLUDE);
    if !has_database || !has_support {
        let mut updated = String::with_capacity(
            contents.len() + COMPILE_DATABASE.len() + SUPPORT_INCLUDE.len() + 3,
        );
        updated.push_str(preamble);
        if !has_database {
            updated.push_str(COMPILE_DATABASE);
        }
        updated.push_str(body);
        if !has_support {
            updated.push_str("\n\n");
            updated.push_str(SUPPORT_INCLUDE);
            updated.push('\n');
        }
        fs::write(path, updated)
            .context("Could not add Support and the compilation database to CMakeLists.txt")?;
    }

    initialize(true)
}

fn initialize(new_project: bool) -> anyhow::Result<()> {
    let cxx_standard = if new_project { "23" } else { "20" };
    let standard_setting = format!("set(CMAKE_CXX_STANDARD {cxx_standard})");
    let user_include = if new_project {
        "target_include_directories(${CMAKE_PROJECT_NAME} PRIVATE UserCode)"
    } else {
        "include_directories(UserCode)"
    };
    info!("Initializing CMake project...");
    debug!("Applying STM32 CMake initialization patches to CMakeLists.txt");

    apply_patch(&Patch::Replace {
        file: "CMakeLists.txt".to_string(),
        find: "set(CMAKE_CXX_STANDARD 17)".to_string(),
        insert: standard_setting.clone(),
    })?;

    apply_patch(&Patch::Replace {
        file: "CMakeLists.txt".to_string(),
        find: CMAKE_C_BLOCK.to_string(),
        insert: format!("{CMAKE_C_BLOCK}\n{standard_setting}\n{CMAKE_CXX_BLOCK}"),
    })?;
    if new_project {
        warn!(
            "stm32tool create requires a C++23 compiler and standard library with std::expected."
        );
    } else {
        warn!("{}", super::CXX_STANDARD_WARNING);
    }

    apply_patch(&Patch::Replace {
        file: "CMakeLists.txt".to_string(),
        find: "enable_language(C ASM)".to_string(),
        insert: "enable_language(C CXX ASM)".to_string(),
    })?;

    apply_patch(&Patch::Append {
        file: "CMakeLists.txt".to_string(),
        after: "# Add sources to executable".to_string(),
        insert: if new_project {
            r#"file(GLOB_RECURSE USER_CODE_SOURCES CONFIGURE_DEPENDS
    "UserCode/*.c" "UserCode/*.cc" "UserCode/*.cpp" "UserCode/*.cxx"
    "UserCode/*.s" "UserCode/*.S")"#
        } else {
            r#"file(GLOB_RECURSE USER_CODE_SOURCES "UserCode/*.*")"#
        }
        .to_string(),
        marker: "USER_CODE_SOURCES".to_string(),
    })?;

    apply_patch(&Patch::Append {
        file: "CMakeLists.txt".to_string(),
        after: "# Add user sources here".to_string(),
        insert: r#"    ${USER_CODE_SOURCES}"#.to_string(),
        marker: r#"${USER_CODE_SOURCES}"#.to_string(),
    })?;

    apply_patch(&Patch::Append {
        file: "CMakeLists.txt".to_string(),
        after: "# Add include paths".to_string(),
        insert: user_include.to_string(),
        marker: user_include.to_string(),
    })?;

    apply_patch(&Patch::Append {
        file: "CMakeLists.txt".to_string(),
        after: "list(REMOVE_ITEM CMAKE_C_IMPLICIT_LINK_LIBRARIES ob)".to_string(),
        insert: "\ninclude(cmake/wtr_modules.cmake)\
                 \n\
                 \nwtr_link_packages(${CMAKE_PROJECT_NAME})\
                 \n\
                 \n# Add driver module dependencies here\
                 \n# ===================== DEPENDENCIES =====================\
                 \n# e.g.\
                 \n# add_subdirectory(Modules/YourDriver)\
                 \n# target_link_libraries(${CMAKE_PROJECT_NAME} YourDriver)\
                 \n\
                 \n# ======================================================="
            .to_string(),
        marker: "wtr_link_packages(${CMAKE_PROJECT_NAME})".to_string(),
    })?;

    debug!("Applying debug build flag patches to {TOOLCHAIN_FILE}");
    apply_patch(&Patch::Replace {
        file: TOOLCHAIN_FILE.to_string(),
        find: r#"set(CMAKE_C_FLAGS_DEBUG "-O0 -g3")"#.to_string(),
        insert: r#"set(CMAKE_C_FLAGS_DEBUG "-O2 -g3")"#.to_string(),
    })?;

    apply_patch(&Patch::Replace {
        file: TOOLCHAIN_FILE.to_string(),
        find: r#"set(CMAKE_CXX_FLAGS_DEBUG "-O0 -g3")"#.to_string(),
        insert: r#"set(CMAKE_CXX_FLAGS_DEBUG "-O2 -g3")"#.to_string(),
    })?;

    debug!("Finished applying CMake initialization patches");
    Ok(())
}
