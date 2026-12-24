# The GStreamer plugins that go into the packages, for every system: what playing, the equalizer,
# the visualizer and the video view use. A name that a system doesn't have is left out there;
# "Soranix --check-package" says whether something is missing.
# shellcheck disable=SC2034
plugins="coreelements coretracers playback typefindfunctions autodetect app gio soup
 audioconvert audioresample audiorate volume equalizer spectrum audiofx level replaygain
 wasapi wasapi2 directsound pulseaudio alsa osxaudio applemedia
 audioparsers mpg123 flac ogg vorbis opus opusparse speex theora
 isomp4 matroska wavparse wavpack aiff auparse alaw mulaw adpcmdec faad fdkaac libav asf
 id3demux apetag icydemux taglib musepack modplug sndfile rawparse mpegtsdemux mpegpsdemux
 hls dash adaptivedemux2 smoothstreaming flv avi subparse pbtypes tcp
 vpx dav1d aom openh264 mediafoundation videoconvertscale videofilter videorate videoparsersbad
 videocrop deinterlace overlaycomposition gdkpixbuf jpeg png"
