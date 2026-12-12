cmake_minimum_required(VERSION 3.16)
project(prismtype VERSION 0.3.3 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_VISIBILITY_PRESET hidden)

find_package(Fcitx5Core 5.1 REQUIRED)
find_package(Fcitx5Module REQUIRED COMPONENTS Clipboard)

set(PRISM_RUST_LIB "${CMAKE_CURRENT_SOURCE_DIR}/../target/release/libprism_fcitx.a"
    CACHE FILEPATH "Path to the Rust static library")
# Where the addon library is installed. Empty means fcitx5's addon directory.
set(PRISM_ADDON_DIR "" CACHE PATH "Install directory for libprismtype.so")
set(PRISM_ADDON_CONF_DIR "" CACHE PATH "Install directory for prismtype.conf")

add_library(prismtype MODULE prismtype.cpp)
target_include_directories(prismtype PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/../crates/prism-fcitx/include")
target_link_libraries(prismtype PRIVATE Fcitx5::Core Fcitx5::Module::Clipboard
    "${PRISM_RUST_LIB}" pthread dl m)
target_link_options(prismtype PRIVATE "LINKER:--exclude-libs,ALL" "LINKER:--gc-sections")
set_target_properties(prismtype PROPERTIES PREFIX "lib")

if(PRISM_ADDON_DIR)
    set(addon_dir "${PRISM_ADDON_DIR}")
    # A user-local addon is found through its absolute path.
    set(PRISM_ADDON_LIBRARY "${PRISM_ADDON_DIR}/libprismtype")
else()
    set(addon_dir "${FCITX_INSTALL_ADDONDIR}")
    set(PRISM_ADDON_LIBRARY "libprismtype")
endif()
if(PRISM_ADDON_CONF_DIR)
    set(conf_dir "${PRISM_ADDON_CONF_DIR}")
else()
    set(conf_dir "${FCITX_INSTALL_PKGDATADIR}/addon")
endif()

configure_file(prismtype.conf.in prismtype.conf @ONLY)
install(TARGETS prismtype DESTINATION "${addon_dir}")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/prismtype.conf" DESTINATION "${conf_dir}")

option(PRISM_BUILD_TESTS "Build the fcitx5 integration test" OFF)
if(PRISM_BUILD_TESTS)
    find_package(Fcitx5Module REQUIRED COMPONENTS TestFrontend)
    set(PRISM_TEST_FCITX_ADDONDIR "/usr/lib/fcitx5" CACHE PATH "Installed fcitx5 addon libraries")
    set(PRISM_TEST_FCITX_DATADIR "/usr/share/fcitx5" CACHE PATH "Installed fcitx5 data")
    add_executable(prismtype-test test/integration.cpp)
    target_link_libraries(prismtype-test PRIVATE Fcitx5::Core Fcitx5::Module::TestFrontend)
    set(test_data "${CMAKE_CURRENT_BINARY_DIR}/test-data")
    file(MAKE_DIRECTORY "${test_data}/addon" "${test_data}/home/config" "${test_data}/home/data")
    file(WRITE "${test_data}/addon/testfrontend.conf"
        "[Addon]\nName=testfrontend\nCategory=Frontend\nLibrary=libtestfrontend\nType=SharedLibrary\nOnDemand=False\n")
    file(WRITE "${test_data}/addon/mozc.conf"
        "[Addon]\nName=mozc\nCategory=InputMethod\nLibrary=mozc\nType=StaticLibrary\nOnDemand=False\n")
    add_custom_command(TARGET prismtype POST_BUILD COMMAND ${CMAKE_COMMAND} -E copy
        "${CMAKE_CURRENT_BINARY_DIR}/prismtype.conf" "${test_data}/addon/prismtype.conf")
    enable_testing()
    set(test_env
        "FCITX_ADDON_DIRS=${CMAKE_CURRENT_BINARY_DIR}:${PRISM_TEST_FCITX_ADDONDIR}"
        "FCITX_DATA_DIRS=${test_data}:${PRISM_TEST_FCITX_DATADIR}"
        "XDG_CONFIG_HOME=${test_data}/home/config"
        "XDG_DATA_HOME=${test_data}/home/data"
        "HOME=${test_data}/home"
        "XDG_RUNTIME_DIR=${test_data}/run")
    add_test(NAME prismtype COMMAND prismtype-test)
    add_test(NAME prismtype-390 COMMAND prismtype-test 390)
    add_test(NAME prismtype-japanese COMMAND prismtype-test japanese)
    add_test(NAME prismtype-predict COMMAND prismtype-test predict)
    add_test(NAME prismtype-pause COMMAND prismtype-test pause)
    add_test(NAME prismtype-rules COMMAND prismtype-test rules)
    set(PRISM_TEST_BIN_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../target/release" CACHE PATH
        "Directory with the prism-type binary for the panel test")
    add_test(NAME prismtype-inline
        COMMAND "${CMAKE_CURRENT_SOURCE_DIR}/test/run-inline.sh"
                "$<TARGET_FILE:prismtype-test>" "${PRISM_TEST_BIN_DIR}")
    set_tests_properties(prismtype prismtype-390 prismtype-japanese prismtype-predict prismtype-pause prismtype-rules prismtype-inline PROPERTIES ENVIRONMENT "${test_env}" RUN_SERIAL TRUE)
endif()
