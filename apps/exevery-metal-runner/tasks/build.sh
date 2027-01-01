#!/bin/bash
set -eu
cc=x86_64-w64-mingw32-gcc
if [ -n "${EXEVERY_LLVM_MINGW_DIR:-}" ]; then
  cc="$EXEVERY_LLVM_MINGW_DIR/bin/aarch64-w64-mingw32-clang"
fi
"$cc" -municode -Wall -Wextra -O2 -s "$(dirname "$0")/tasks.c" -o "$1" -ladvapi32
