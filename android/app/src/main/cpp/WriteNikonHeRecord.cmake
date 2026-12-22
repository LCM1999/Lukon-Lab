# Runs in script mode from calibraw_stage_libraw after raw_r's archive was
# copied. Binds the selected Nikon HE/HE* decoder source, the pinned LibRaw
# revision and the actual libraw.a digest in the build record that
# calibraw-core's build.rs verifies before exposing the capability.
foreach(required IN ITEMS CALIBRAW_STAGE LUKON_NIKON_HE CALIBRAW_LIBRAW_REVISION CALIBRAW_LIBRAW_ROOT)
    if(NOT DEFINED ${required} OR "${${required}}" STREQUAL "")
        message(FATAL_ERROR "WriteNikonHeRecord.cmake: ${required} is missing")
    endif()
endforeach()

set(calibraw_nikon_he_stub
    "${CMAKE_CURRENT_LIST_DIR}/../../../../../packaging/libraw/nikonhe-disabled.cpp")
set(calibraw_nikon_he_upstream_sha256 146ef6730983a505d24a994c73a32958d55332ec51db634b7c4b2c1af5cc5df3)
set(calibraw_nikon_he_disabled_sha256 ec9f63ddd83858ce2eb4c23b0feca3cd7514522ad5d4d920ed1a7397151f8650)

if(LUKON_NIKON_HE STREQUAL "upstream")
    file(SHA256 "${CALIBRAW_LIBRAW_ROOT}/src/decoders/nikonhe.cpp" decoder_sha256)
    if(NOT decoder_sha256 STREQUAL calibraw_nikon_he_upstream_sha256)
        message(FATAL_ERROR "upstream nikonhe.cpp does not match the pinned decoder digest")
    endif()
elseif(LUKON_NIKON_HE STREQUAL "disabled")
    file(SHA256 "${calibraw_nikon_he_stub}" decoder_sha256)
    if(NOT decoder_sha256 STREQUAL calibraw_nikon_he_disabled_sha256)
        message(FATAL_ERROR "packaging/libraw/nikonhe-disabled.cpp does not match the pinned disabled decoder digest")
    endif()
else()
    message(FATAL_ERROR "LUKON_NIKON_HE must be disabled or upstream (got '${LUKON_NIKON_HE}')")
endif()

set(library "${CALIBRAW_STAGE}/lib/libraw.a")
if(NOT EXISTS "${library}")
    message(FATAL_ERROR "raw_r's archive was not staged at ${library}")
endif()
file(SHA256 "${library}" library_sha256)
file(WRITE "${CALIBRAW_STAGE}/calibraw-nikon-he-build.txt"
    "schema=1\n"
    "mode=${LUKON_NIKON_HE}\n"
    "revision=${CALIBRAW_LIBRAW_REVISION}\n"
    "decoder_sha256=${decoder_sha256}\n"
    "library_sha256=${library_sha256}\n")
message(STATUS "Staged LibRaw Nikon HE/HE* mode=${LUKON_NIKON_HE}; library sha256=${library_sha256}")
