cmake_minimum_required(VERSION 3.22)
project(TrueMIDI VERSION 0.1.0)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_OSX_DEPLOYMENT_TARGET "11.0" CACHE STRING "")

# Use a local JUCE checkout if given (-DJUCE_DIR=/path/to/JUCE), else download it.
if(DEFINED JUCE_DIR)
    add_subdirectory(${JUCE_DIR} JUCE)
else()
    include(FetchContent)
    FetchContent_Declare(JUCE
        GIT_REPOSITORY https://github.com/juce-framework/JUCE.git
        GIT_TAG 8.0.4
        GIT_SHALLOW ON)
    FetchContent_MakeAvailable(JUCE)
endif()

juce_add_plugin(TrueMIDI
    COMPANY_NAME "TrueMIDI"
    PRODUCT_NAME "TrueMIDI"
    BUNDLE_ID "com.truemidi.plugin"
    PLUGIN_MANUFACTURER_CODE Trmd
    PLUGIN_CODE Tmd1
    FORMATS AU VST3 Standalone
    IS_SYNTH FALSE
    NEEDS_MIDI_INPUT FALSE
    NEEDS_MIDI_OUTPUT FALSE
    IS_MIDI_EFFECT FALSE
    EDITOR_WANTS_KEYBOARD_FOCUS FALSE
    COPY_PLUGIN_AFTER_BUILD TRUE
    AU_MAIN_TYPE kAudioUnitType_Effect
    VST3_CATEGORIES Fx Analyzer
    MICROPHONE_PERMISSION_ENABLED TRUE
    MICROPHONE_PERMISSION_TEXT "TrueMIDI records audio you play so it can turn it into MIDI.")

juce_generate_juce_header(TrueMIDI)

target_sources(TrueMIDI PRIVATE
    Source/PluginProcessor.cpp
    Source/PluginEditor.cpp
    Source/EngineClient.cpp
    Source/PreviewPlayer.cpp)

target_compile_definitions(TrueMIDI PUBLIC
    JUCE_WEB_BROWSER=0
    JUCE_USE_CURL=1
    JUCE_VST3_CAN_REPLACE_VST2=0
    JUCE_DISPLAY_SPLASH_SCREEN=0)

target_link_libraries(TrueMIDI
    PRIVATE
        juce::juce_audio_utils
        juce::juce_audio_formats
    PUBLIC
        juce::juce_recommended_config_flags
        juce::juce_recommended_lto_flags
        juce::juce_recommended_warning_flags)

# Linux builds (for testing) need libcurl for juce::URL; macOS uses its own networking.
if(UNIX AND NOT APPLE)
    find_package(CURL REQUIRED)
    target_link_libraries(TrueMIDI PRIVATE CURL::libcurl)
endif()

# Headless test harness (not needed on your Mac): cmake -DTRUEMIDI_TESTS=ON
option(TRUEMIDI_TESTS "Build the test harness" OFF)
if(TRUEMIDI_TESTS)
    juce_add_console_app(TrueMIDITest PRODUCT_NAME "TrueMIDITest")
    juce_generate_juce_header(TrueMIDITest)
    target_sources(TrueMIDITest PRIVATE
        Tests/TestMain.cpp Source/PluginProcessor.cpp Source/PluginEditor.cpp
        Source/EngineClient.cpp Source/PreviewPlayer.cpp)
    target_include_directories(TrueMIDITest PRIVATE Source)
    target_compile_definitions(TrueMIDITest PRIVATE JUCE_WEB_BROWSER=0 JUCE_USE_CURL=1 JUCE_MODAL_LOOPS_PERMITTED=1 JucePlugin_Name="TrueMIDI")
    target_link_libraries(TrueMIDITest PRIVATE juce::juce_audio_utils juce::juce_audio_formats
                          juce::juce_recommended_config_flags)
    if(UNIX AND NOT APPLE)
        target_link_libraries(TrueMIDITest PRIVATE CURL::libcurl)
    endif()
endif()
