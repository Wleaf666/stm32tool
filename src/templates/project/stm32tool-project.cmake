if(NOT EXISTS "${CMAKE_CURRENT_LIST_DIR}/../Support/CMakeLists.txt")
    message(FATAL_ERROR "Support is missing. Run git submodule update --init --recursive.")
endif()

add_subdirectory(Support)
target_link_libraries(${CMAKE_PROJECT_NAME} result::result)
set_target_properties(${CMAKE_PROJECT_NAME} PROPERTIES
    CXX_STANDARD 23 CXX_STANDARD_REQUIRED ON CXX_EXTENSIONS OFF)
