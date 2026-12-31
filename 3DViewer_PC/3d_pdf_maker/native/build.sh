#!/bin/sh
# MSYS2 ucrt64 g++ 로 prcwriter.dll 을 만든다: sh native/build.sh
cd "$(dirname "$0")"; export PATH=/c/msys64/ucrt64/bin:$PATH; mkdir -p obj
for f in adler32 compress crc32 deflate trees zutil; do gcc -O2 -c -Izlib zlib/$f.c -o obj/$f.o & done
for f in oPRCFile PRCbitStream PRCdouble writePRC; do g++ -O2 -w -D_USE_MATH_DEFINES -Izlib -Iasymptote_prc/include -c asymptote_prc/$f.cc -o obj/$f.o || touch obj/fail & done
g++ -O2 -Izlib -Iasymptote_prc/include -c prcdll.cpp -o obj/prcdll.o || touch obj/fail &
wait; [ -e obj/fail ] && { rm obj/fail; exit 1; }
g++ -shared -static -s -o ../step3dpdf/prcwriter.dll obj/*.o && ls -la ../step3dpdf/prcwriter.dll
