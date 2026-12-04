cmake_minimum_required(VERSION 3.22)

get_filename_component(project_root "${CMAKE_CURRENT_LIST_DIR}/.." ABSOLUTE)
file(GLOB_RECURSE sources RELATIVE "${project_root}"
    "${project_root}/UserCode/*.c" "${project_root}/UserCode/*.cc"
    "${project_root}/UserCode/*.cpp" "${project_root}/UserCode/*.cxx"
    "${project_root}/UserCode/*.h" "${project_root}/UserCode/*.hh"
    "${project_root}/UserCode/*.hpp" "${project_root}/UserCode/*.hxx")
if(sources)
    find_program(CLANG_FORMAT NAMES clang-format REQUIRED)
    execute_process(
        COMMAND "${CLANG_FORMAT}" --dry-run --Werror --ferror-limit=0 ${sources}
        WORKING_DIRECTORY "${project_root}"
        COMMAND_ERROR_IS_FATAL ANY)
endif()
