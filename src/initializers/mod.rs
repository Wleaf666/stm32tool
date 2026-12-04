mod cmake;

pub const CXX_STANDARD_WARNING: &str =
    "stm32tool defaults to C++20; ensure your compiler and dependencies support C++20.";

pub(crate) const PROJECT_CMAKE: &str = "cmake/stm32tool-project.cmake";

pub fn init_cmake() -> anyhow::Result<()> {
    cmake::init()
}

pub(crate) fn init_new_project_cmake() -> anyhow::Result<()> {
    cmake::init_new_project()
}
