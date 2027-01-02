# The OGDF program of the benchmark: a process of its own, as OGDF is under the GPL. Nothing of it is linked to kosmeo
# or published.
cmake_minimum_required(VERSION 3.24)
project(kosmeo-bench-ogdf CXX)

if(NOT CMAKE_BUILD_TYPE)
  set(CMAKE_BUILD_TYPE Release)
endif()

include(FetchContent)
# foxglove-202510, by its commit: a tag can move
FetchContent_Declare(
  ogdf
  GIT_REPOSITORY https://github.com/ogdf/ogdf.git
  GIT_TAG 5b6795655399b9d8e2921afec9d97bab9107d5ee
)
FetchContent_MakeAvailable(ogdf)

add_executable(ogdf_layout main.cpp)
target_compile_features(ogdf_layout PRIVATE cxx_std_20)
# The same place on every system, where run.ts looks
set_target_properties(ogdf_layout PROPERTIES RUNTIME_OUTPUT_DIRECTORY "$<1:${CMAKE_BINARY_DIR}/bin>")
target_link_libraries(ogdf_layout PRIVATE OGDF)
