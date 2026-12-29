#!/bin/sh
# Baut das schlanke ffmpeg (LGPL 2.1 oder neuer), das Lippentakt beiliegt.
# Im entpackten, unveränderten Ordner ffmpeg-9.0.2 ausführen.
# Benötigt im PATH: w64devkit 2.12.1 (GCC, make) und NASM 3.01.
set -e
./configure --prefix=out --target-os=mingw32 --arch=x86_64 --cc=gcc \
  --enable-static --disable-shared --disable-autodetect --disable-debug --disable-doc \
  --disable-ffplay --disable-network --disable-everything \
  --enable-protocol=file,pipe \
  --enable-demuxer=mov,matroska,avi,mpegts,wav,mp3,aac,flac,ogg \
  --enable-decoder=h264,hevc,vp8,vp9,mpeg4,mpeg2video,mjpeg,prores,dnxhd,rawvideo \
  --enable-decoder=aac,mp3,ac3,eac3,alac,flac,opus,vorbis,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_f32le \
  --enable-parser=h264,hevc,vp8,vp9,mpeg4video,mpegvideo,mjpeg,aac,mpegaudio,ac3,flac,opus,vorbis \
  --enable-bsf=h264_mp4toannexb,hevc_mp4toannexb,vp9_superframe_split,aac_adtstoasc \
  --enable-encoder=rawvideo,pcm_f32le --enable-muxer=rawvideo,pcm_f32le \
  --enable-filter=scale,pad,format,null,copy,transpose,hflip,vflip,rotate,aresample,aformat,anull,trim,atrim \
  --extra-ldflags=-static
make -j${JOBS:-10} ffmpeg.exe ffprobe.exe
strip ffmpeg.exe ffprobe.exe
