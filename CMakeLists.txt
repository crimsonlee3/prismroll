cmake_minimum_required(VERSION 3.22)
project(PrismRoll VERSION 0.1.6 LANGUAGES C CXX)
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
option(PRISM_BUILD_PLUGINS "Build the native JUCE plugin and standalone" ON)
option(PRISM_BUILD_TESTS "Build headless engine tests" ON)
set(PRISM_JUCE_PATH "" CACHE PATH "Existing JUCE 8.0.12 source checkout; otherwise fetched")
add_library(prism_engine STATIC Source/engine/Engine.cpp Source/recording/RecordingEngine.cpp)
target_include_directories(prism_engine PUBLIC Source)
if(MSVC)
  target_compile_options(prism_engine PRIVATE /W4)
else()
  target_compile_options(prism_engine PRIVATE -Wall -Wextra -Wpedantic)
endif()
if(PRISM_BUILD_TESTS)
  enable_testing()
  add_executable(prism_engine_tests Tests/EngineTests.cpp)
  target_link_libraries(prism_engine_tests PRIVATE prism_engine)
  if(MSVC)
    target_compile_options(prism_engine_tests PRIVATE /UNDEBUG)
  else()
    target_compile_options(prism_engine_tests PRIVATE -UNDEBUG)
  endif()
  add_test(NAME prism_engine_tests COMMAND prism_engine_tests)
  add_executable(prism_recording_tests Tests/RecordingTests.cpp)
  target_link_libraries(prism_recording_tests PRIVATE prism_engine)
  if(MSVC)
    target_compile_options(prism_recording_tests PRIVATE /UNDEBUG)
  else()
    target_compile_options(prism_recording_tests PRIVATE -UNDEBUG)
  endif()
  add_test(NAME prism_recording_tests COMMAND prism_recording_tests)
endif()
if(PRISM_BUILD_PLUGINS)
  if(PRISM_JUCE_PATH)
    add_subdirectory("${PRISM_JUCE_PATH}" "${CMAKE_BINARY_DIR}/JUCE")
  else()
    include(FetchContent)
    set(PRISM_JUCE_ARCHIVE "${CMAKE_CURRENT_SOURCE_DIR}/dependencies/juce-8.0.12.tar.gz")
    if(NOT EXISTS "${PRISM_JUCE_ARCHIVE}")
      set(PRISM_JUCE_ARCHIVE "https://codeload.github.com/juce-framework/JUCE/tar.gz/29396c22c93392d6738e021b83196283d6e4d850")
    endif()
    FetchContent_Declare(JUCE
      URL "${PRISM_JUCE_ARCHIVE}"
      URL_HASH SHA256=97cc01e0fe15278f6edadc895a3cf0aac2fd98bcd023823384d5ca7025beb91c
      DOWNLOAD_EXTRACT_TIMESTAMP TRUE)
    FetchContent_MakeAvailable(JUCE)
  endif()
  set(RACK_FORMATS VST3 Standalone)
  if(APPLE)
    list(APPEND RACK_FORMATS AU)
  endif()
  juce_add_plugin(PrismRoll
    COMPANY_NAME "PrismRoll Project"
    BUNDLE_ID "im.prismroll.rack"
    PLUGIN_MANUFACTURER_CODE Prsm
    PLUGIN_CODE Prrl
    PRODUCT_NAME "PrismRoll"
    DESCRIPTION "Native piano roll and sample/instrument rack"
    VERSION ${PROJECT_VERSION}
    IS_SYNTH TRUE NEEDS_MIDI_INPUT TRUE NEEDS_MIDI_OUTPUT FALSE
    IS_MIDI_EFFECT FALSE EDITOR_WANTS_KEYBOARD_FOCUS TRUE
    COPY_PLUGIN_AFTER_BUILD FALSE
    FORMATS ${RACK_FORMATS})
  set(PRISM_SOURCES Source/PluginProcessor.cpp Source/PluginEditor.cpp Source/ScoreFiles.cpp Source/transfer/ChannelTransfer.cpp Source/transfer/QuickSamplerTransfer.cpp Source/QuickSamplerHandoff.cpp)
  if(APPLE)
    enable_language(OBJCXX)
    set(CMAKE_OBJCXX_STANDARD 20)
    set(CMAKE_OBJCXX_STANDARD_REQUIRED ON)
    list(APPEND PRISM_SOURCES Source/MacPluginCatalog.mm Source/MacQuickSamplerHandoff.mm)
    set_target_properties(PrismRoll PROPERTIES OBJCXX_STANDARD 20 OBJCXX_STANDARD_REQUIRED YES)
  endif()
  target_sources(PrismRoll PRIVATE ${PRISM_SOURCES})
  target_compile_definitions(PrismRoll PUBLIC
    JUCE_WEB_BROWSER=0 JUCE_USE_CURL=0 JUCE_VST3_CAN_REPLACE_VST2=0
    JUCE_PLUGINHOST_VST3=1 JUCE_PLUGINHOST_AU=$<BOOL:${APPLE}>
    PRISM_MIDI_FX=0)
  target_link_libraries(PrismRoll PRIVATE prism_engine juce::juce_audio_utils juce::juce_audio_processors juce::juce_gui_extra juce::juce_cryptography
    PUBLIC juce::juce_recommended_config_flags juce::juce_recommended_warning_flags)
  if(PRISM_BUILD_TESTS)
    add_executable(prism_processor_smoke Tests/ProcessorSmoke.cpp)
    target_include_directories(prism_processor_smoke PRIVATE Source $<TARGET_PROPERTY:PrismRoll,INCLUDE_DIRECTORIES>)
    target_compile_definitions(prism_processor_smoke PRIVATE JUCE_GLOBAL_MODULE_SETTINGS_INCLUDED=1
      JUCE_WEB_BROWSER=0 JUCE_USE_CURL=0 JUCE_PLUGINHOST_VST3=1 JUCE_PLUGINHOST_AU=$<BOOL:${APPLE}> PRISM_MIDI_FX=0)
    target_link_libraries(prism_processor_smoke PRIVATE PrismRoll)
    find_program(PRISM_XVFB_RUN xvfb-run)
    if(UNIX AND NOT APPLE AND PRISM_XVFB_RUN)
      add_test(NAME prism_processor_smoke COMMAND ${PRISM_XVFB_RUN} -a bash ${CMAKE_SOURCE_DIR}/scripts/run-ui-test.sh $<TARGET_FILE:prism_processor_smoke> ${CMAKE_BINARY_DIR}/smoke-output)
    elseif(APPLE OR WIN32)
      add_test(NAME prism_processor_smoke COMMAND prism_processor_smoke ${CMAKE_BINARY_DIR}/smoke-output)
    endif()
    add_executable(prism_audio_routing_tests Tests/AudioRoutingTests.cpp)
    target_include_directories(prism_audio_routing_tests PRIVATE Source $<TARGET_PROPERTY:PrismRoll,INCLUDE_DIRECTORIES>)
    target_compile_definitions(prism_audio_routing_tests PRIVATE JUCE_GLOBAL_MODULE_SETTINGS_INCLUDED=1
      JUCE_WEB_BROWSER=0 JUCE_USE_CURL=0 JUCE_PLUGINHOST_VST3=1 JUCE_PLUGINHOST_AU=$<BOOL:${APPLE}> PRISM_MIDI_FX=0)
    target_link_libraries(prism_audio_routing_tests PRIVATE PrismRoll)
    if(UNIX AND NOT APPLE AND PRISM_XVFB_RUN)
      add_test(NAME prism_audio_routing_tests COMMAND ${PRISM_XVFB_RUN} -a bash ${CMAKE_SOURCE_DIR}/scripts/run-ui-test.sh $<TARGET_FILE:prism_audio_routing_tests> ${CMAKE_BINARY_DIR}/audio-test-output)
    elseif(APPLE OR WIN32)
      add_test(NAME prism_audio_routing_tests COMMAND prism_audio_routing_tests ${CMAKE_BINARY_DIR}/audio-test-output)
    endif()
    add_executable(prism_editor_workflow_tests Tests/EditorWorkflowTests.cpp)
    target_include_directories(prism_editor_workflow_tests PRIVATE Source $<TARGET_PROPERTY:PrismRoll,INCLUDE_DIRECTORIES>)
    target_compile_definitions(prism_editor_workflow_tests PRIVATE JUCE_GLOBAL_MODULE_SETTINGS_INCLUDED=1
      JUCE_WEB_BROWSER=0 JUCE_USE_CURL=0 JUCE_PLUGINHOST_VST3=1 JUCE_PLUGINHOST_AU=$<BOOL:${APPLE}> PRISM_MIDI_FX=0)
    target_link_libraries(prism_editor_workflow_tests PRIVATE PrismRoll)
    if(UNIX AND NOT APPLE AND PRISM_XVFB_RUN)
      add_test(NAME prism_editor_workflow_tests COMMAND ${PRISM_XVFB_RUN} -a bash ${CMAKE_SOURCE_DIR}/scripts/run-ui-test.sh $<TARGET_FILE:prism_editor_workflow_tests> ${CMAKE_BINARY_DIR}/workflow-test-output)
    elseif(APPLE OR WIN32)
      add_test(NAME prism_editor_workflow_tests COMMAND prism_editor_workflow_tests ${CMAKE_BINARY_DIR}/workflow-test-output)
    endif()
    function(add_prism_followup_test target source)
      add_executable(${target} ${source})
      target_include_directories(${target} PRIVATE Source $<TARGET_PROPERTY:PrismRoll,INCLUDE_DIRECTORIES>)
      target_compile_definitions(${target} PRIVATE JUCE_GLOBAL_MODULE_SETTINGS_INCLUDED=1
        JUCE_WEB_BROWSER=0 JUCE_USE_CURL=0 JUCE_PLUGINHOST_VST3=1 JUCE_PLUGINHOST_AU=$<BOOL:${APPLE}> PRISM_MIDI_FX=0)
      target_link_libraries(${target} PRIVATE PrismRoll)
      if(UNIX AND NOT APPLE AND PRISM_XVFB_RUN)
        add_test(NAME ${target} COMMAND ${PRISM_XVFB_RUN} -a bash ${CMAKE_SOURCE_DIR}/scripts/run-ui-test.sh $<TARGET_FILE:${target}> ${ARGN})
      elseif(APPLE OR WIN32)
        add_test(NAME ${target} COMMAND ${target} ${ARGN})
      endif()
    endfunction()
    add_prism_followup_test(prism_precount_tests Tests/PreCountTests.cpp)
    add_prism_followup_test(prism_velocity_tests Tests/VelocityTests.cpp)
    add_prism_followup_test(prism_workflow014_tests Tests/Workflow014Tests.cpp ${CMAKE_BINARY_DIR}/workflow014-output)
    if(EXISTS "${CMAKE_SOURCE_DIR}/Tests/LoopTimingTests.cpp")
      add_prism_followup_test(prism_loop_timing_tests Tests/LoopTimingTests.cpp ${CMAKE_BINARY_DIR}/loop-timing-output)
    endif()
    if(EXISTS "${CMAKE_SOURCE_DIR}/Tests/TransferFilesTests.cpp")
      add_prism_followup_test(prism_transfer_files_tests Tests/TransferFilesTests.cpp ${CMAKE_BINARY_DIR}/transfer-files-output)
    endif()
    if(EXISTS "${CMAKE_SOURCE_DIR}/Tests/ToolIconTests.cpp")
      add_prism_followup_test(prism_tool_icon_tests Tests/ToolIconTests.cpp ${CMAKE_BINARY_DIR}/tool-icons-output)
    endif()
    if(EXISTS "${CMAKE_SOURCE_DIR}/Tests/ChannelDeleteTests.cpp")
      add_prism_followup_test(prism_channel_delete_tests Tests/ChannelDeleteTests.cpp ${CMAKE_BINARY_DIR}/channel-delete-output)
    endif()
    add_prism_followup_test(prism_channel_transfer_tests Tests/ChannelTransferTests.cpp ${CMAKE_BINARY_DIR}/channel-transfer-output)
    add_prism_followup_test(prism_quick_sampler_transfer_tests Tests/QuickSamplerTransferTests.cpp ${CMAKE_BINARY_DIR}/quick-sampler-transfer-output)
    add_prism_followup_test(prism_quick_sampler_handoff_tests Tests/QuickSamplerHandoffTests.cpp ${CMAKE_BINARY_DIR}/quick-sampler-handoff-output)
    add_prism_followup_test(prism_hosted_lifecycle_tests Tests/HostedLifecycleTests.cpp ${CMAKE_BINARY_DIR}/hosted-lifecycle-output)
    add_prism_followup_test(prism_transform_preview_tests Tests/TransformPreviewTests.cpp ${CMAKE_BINARY_DIR}/transform-preview-output)
    if(EXISTS "${CMAKE_SOURCE_DIR}/Tests/LoopUiTests.cpp")
      add_prism_followup_test(prism_loop_ui_tests Tests/LoopUiTests.cpp ${CMAKE_BINARY_DIR}/loop-ui-output)
    endif()
  endif()
  if(APPLE)
    juce_add_plugin(PrismRollMidi
      COMPANY_NAME "PrismRoll Project"
      BUNDLE_ID "im.prismroll.midifx"
      PLUGIN_MANUFACTURER_CODE Prsm PLUGIN_CODE Prmf
      PRODUCT_NAME "PrismRoll MIDI FX" VERSION ${PROJECT_VERSION}
      IS_SYNTH FALSE NEEDS_MIDI_INPUT TRUE NEEDS_MIDI_OUTPUT TRUE
      IS_MIDI_EFFECT TRUE EDITOR_WANTS_KEYBOARD_FOCUS TRUE
      AU_MAIN_TYPE kAudioUnitType_MIDIProcessor
      COPY_PLUGIN_AFTER_BUILD FALSE FORMATS AU)
    target_sources(PrismRollMidi PRIVATE ${PRISM_SOURCES})
    target_compile_definitions(PrismRollMidi PUBLIC
      JUCE_WEB_BROWSER=0 JUCE_USE_CURL=0 JUCE_VST3_CAN_REPLACE_VST2=0
      JUCE_PLUGINHOST_AU=1 JUCE_PLUGINHOST_VST3=1 PRISM_MIDI_FX=1)
    target_link_libraries(PrismRollMidi PRIVATE prism_engine juce::juce_audio_utils juce::juce_audio_processors juce::juce_gui_extra juce::juce_cryptography
      PUBLIC juce::juce_recommended_config_flags juce::juce_recommended_warning_flags)
    if(PRISM_BUILD_TESTS)
      add_executable(prism_midi_fx_routing_tests Tests/MidiFxRoutingTests.cpp)
      target_include_directories(prism_midi_fx_routing_tests PRIVATE Source $<TARGET_PROPERTY:PrismRollMidi,INCLUDE_DIRECTORIES>)
      target_compile_definitions(prism_midi_fx_routing_tests PRIVATE JUCE_GLOBAL_MODULE_SETTINGS_INCLUDED=1
        JUCE_WEB_BROWSER=0 JUCE_USE_CURL=0 JUCE_PLUGINHOST_VST3=1 JUCE_PLUGINHOST_AU=1 PRISM_MIDI_FX=1)
      target_link_libraries(prism_midi_fx_routing_tests PRIVATE PrismRollMidi)
      add_test(NAME prism_midi_fx_routing_tests COMMAND prism_midi_fx_routing_tests)
    endif()
  endif()
endif()
