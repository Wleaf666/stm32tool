
# FreeRTOS calls the application handler instead of CubeMX's generated empty hook.
target_compile_definitions(${CMAKE_PROJECT_NAME} PRIVATE STM32TOOL_STACK_OVERFLOW_HANDLER)
target_link_options(${CMAKE_PROJECT_NAME} PRIVATE "LINKER:--wrap=vApplicationStackOverflowHook")
