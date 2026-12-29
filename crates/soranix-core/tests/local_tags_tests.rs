use std::fs;

use soranix_core::local_tags::read_tags;

fn syncsafe_bytes(n: usize) -> [u8; 4] {
    [
        ((n >> 21) & 0x7f) as u8,
        ((n >> 14) & 0x7f) as u8,
        ((n >> 7) & 0x7f) as u8,
        (n & 0x7f) as u8,
    ]
}

fn id3_text_frame(id: &[u8; 4], enc: u8, payload: &[u8], v4: bool) -> Vec<u8> {
    let fsize = 1 + payload.len();
    let sz_bytes = if v4 {
        syncsafe_bytes(fsize)
    } else {
        (fsize as u32).to_be_bytes()
    };
    let mut out = Vec::new();
    out.extend_from_slice(id);
    out.extend_from_slice(&sz_bytes);
    out.extend_from_slice(&[0, 0]);
    out.push(enc);
    out.extend_from_slice(payload);
    out
}

#[test]
fn test_mp3_id3v23_tags_cover_lyrics_and_cbr() {
    let dir = tempfile::tempdir().unwrap();
    let mp3 = dir.path().join("track.mp3");

    let mut frames = Vec::new();
    frames.extend(id3_text_frame(b"TIT2", 3, b"Neon Lights", false));
    frames.extend(id3_text_frame(b"TPE1", 3, b"Synth Artist", false));
    frames.extend(id3_text_frame(b"TALB", 3, b"Night Drive", false));
    frames.extend(id3_text_frame(b"TRCK", 3, b"3/12", false));
    frames.extend(id3_text_frame(b"TDRC", 3, b"2024", false));

    // APIC frame (UTF-8, image/png, type 3, empty desc, fake PNG bytes)
    let mut apic_body = vec![3u8];
    apic_body.extend_from_slice(b"image/png\0");
    apic_body.push(3);
    apic_body.push(0);
    apic_body.extend_from_slice(&[0x89, b'P', b'N', b'G', 1, 2, 3, 4]);
    frames.extend_from_slice(b"APIC");
    frames.extend_from_slice(&(apic_body.len() as u32).to_be_bytes());
    frames.extend_from_slice(&[0, 0]);
    frames.extend_from_slice(&apic_body);

    // USLT frame
    let mut uslt_body = vec![3u8, b'e', b'n', b'g', 0];
    uslt_body.extend_from_slice(b"Line one\nLine two");
    frames.extend_from_slice(b"USLT");
    frames.extend_from_slice(&(uslt_body.len() as u32).to_be_bytes());
    frames.extend_from_slice(&[0, 0]);
    frames.extend_from_slice(&uslt_body);

    let mut file_bytes = Vec::new();
    file_bytes.extend_from_slice(b"ID3");
    file_bytes.extend_from_slice(&[3, 0, 0]);
    file_bytes.extend_from_slice(&syncsafe_bytes(frames.len()));
    file_bytes.extend_from_slice(&frames);

    // Valid MPEG-1 Layer III 128 kbps 44.1 kHz frame header: FF FB 90 00
    file_bytes.extend_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
    file_bytes.resize(file_bytes.len() + 16000, 0);

    fs::write(&mp3, &file_bytes).unwrap();

    let tags = read_tags(&mp3, true).unwrap();
    assert_eq!(tags.title, "Neon Lights");
    assert_eq!(tags.artist, "Synth Artist");
    assert_eq!(tags.album, "Night Drive");
    assert_eq!(tags.track, 3);
    assert_eq!(tags.year, 2024);
    assert_eq!(tags.kbps, 128);
    assert_eq!(tags.khz, 44);
    assert!(tags.has_cover);
    assert_eq!(tags.cover.as_ref().unwrap().mime, "image/png");
    assert!(tags.has_lyrics);
    assert_eq!(tags.lyrics, "Line one\nLine two");
}

#[test]
fn local_tag_regression_reads_id3_frames_after_extended_headers() {
    let dir = tempfile::tempdir().unwrap();
    let mp3 = dir.path().join("track.mp3");
    for (version, extended) in [
        (3, &[0, 0, 0, 6, 0, 0, 0, 0, 0, 0][..]),
        (4, &[0, 0, 0, 6, 1, 0][..]),
    ] {
        let mut tag = extended.to_vec();
        tag.extend(id3_text_frame(b"TIT2", 0, b"Synthetic title", version == 4));
        tag.extend(id3_text_frame(b"USLT", 0, b"eng\0Synthetic line", version == 4));
        let mut bytes = b"ID3".to_vec();
        bytes.extend([version, 0, 0x40]);
        bytes.extend(syncsafe_bytes(tag.len()));
        bytes.extend(tag);
        bytes.extend([0xff, 0xfb, 0x90, 0x00]);
        fs::write(&mp3, bytes).unwrap();

        let tags = read_tags(&mp3, true).unwrap();
        assert_eq!(tags.title, "Synthetic title", "ID3v2.{version}");
        assert_eq!(tags.lyrics, "Synthetic line");
        assert_eq!(tags.kbps, 128);
    }
}

#[test]
fn test_flac_vorbis_comments_and_picture() {
    let dir = tempfile::tempdir().unwrap();
    let flac = dir.path().join("song.flac");

    let mut out = Vec::new();
    out.extend_from_slice(b"fLaC");

    // STREAMINFO block (type 0, 34 bytes): 44100 Hz, 441000 samples => 10s
    let mut si = [0u8; 34];
    let sr: u32 = 44100;
    si[10] = (sr >> 12) as u8;
    si[11] = (sr >> 4) as u8;
    si[12] = ((sr & 0x0f) << 4) as u8;
    let samples: u32 = 441000;
    si[14..18].copy_from_slice(&samples.to_be_bytes());
    out.push(0);
    out.extend_from_slice(&[0, 0, 34]);
    out.extend_from_slice(&si);

    // VORBIS_COMMENT block (type 4, last = true)
    let mut vc = Vec::new();
    let vendor = b"soranix";
    vc.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    vc.extend_from_slice(vendor);
    let comments = [
        "TITLE=Crystal",
        "ARTIST=Alpha",
        "ARTIST=Beta",
        "ALBUM ARTIST=Various",
        "ALBUM=Glass",
        "TRACKNUMBER=5",
        "DISCNUMBER=2",
        "COMPILATION=1",
        "DATE=2023-05-01",
    ];
    vc.extend_from_slice(&(comments.len() as u32).to_le_bytes());
    for c in comments {
        vc.extend_from_slice(&(c.len() as u32).to_le_bytes());
        vc.extend_from_slice(c.as_bytes());
    }
    let vc_len = vc.len();
    out.push(0x80 | 4);
    out.extend_from_slice(&[(vc_len >> 16) as u8, (vc_len >> 8) as u8, vc_len as u8]);
    out.extend_from_slice(&vc);

    fs::write(&flac, &out).unwrap();
    let tags = read_tags(&flac, false).unwrap();
    assert_eq!(tags.title, "Crystal");
    assert_eq!(tags.artist, "Alpha, Beta");
    assert_eq!(tags.album_artist, "Various");
    assert_eq!(tags.album, "Glass");
    assert_eq!(tags.track, 5);
    assert_eq!(tags.disc, 2);
    assert!(tags.comp);
    assert_eq!(tags.year, 2023);
    assert_eq!(tags.khz, 44);
    assert_eq!(tags.dur, 10000);
}

#[test]
fn test_wav_m4a_ogg_and_filename_fallback() {
    let dir = tempfile::tempdir().unwrap();

    // Bare WAV with filename fallback
    let wav = dir.path().join("One - Song.wav");
    let mut wb = Vec::new();
    wb.extend_from_slice(b"RIFF");
    wb.extend_from_slice(&(36 + 192000u32).to_le_bytes());
    wb.extend_from_slice(b"WAVE");
    wb.extend_from_slice(b"fmt ");
    wb.extend_from_slice(&16u32.to_le_bytes());
    let mut fmt = [0u8; 16];
    fmt[4..8].copy_from_slice(&48000u32.to_le_bytes());
    fmt[8..12].copy_from_slice(&192000u32.to_le_bytes());
    wb.extend_from_slice(&fmt);
    wb.extend_from_slice(b"data");
    wb.extend_from_slice(&192000u32.to_le_bytes());
    wb.resize(wb.len() + 192000, 0);
    fs::write(&wav, &wb).unwrap();

    let wt = read_tags(&wav, false).unwrap();
    assert_eq!(wt.artist, "One");
    assert_eq!(wt.title, "Song");
    assert_eq!(wt.khz, 48);
    assert_eq!(wt.kbps, 1536);
    assert_eq!(wt.dur, 1000);

    // M4A with moov/udta/meta/ilst
    let m4a = dir.path().join("apple.m4a");
    let atom = |name: &[u8; 4], body: &[u8]| -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&((8 + body.len()) as u32).to_be_bytes());
        v.extend_from_slice(name);
        v.extend_from_slice(body);
        v
    };
    let data_atom = |dtype: u32, payload: &[u8]| -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&dtype.to_be_bytes());
        b.extend_from_slice(&0u32.to_be_bytes());
        b.extend_from_slice(payload);
        atom(b"data", &b)
    };
    let mut ilst_body = Vec::new();
    ilst_body.extend(atom(b"\xa9nam", &data_atom(1, b"Fruit")));
    ilst_body.extend(atom(b"\xa9ART", &data_atom(1, b"Orchard")));
    ilst_body.extend(atom(b"trkn", &data_atom(0, &[0, 0, 0, 7, 0, 10])));
    let mut meta_body = vec![0u8; 4];
    meta_body.extend(atom(b"ilst", &ilst_body));
    let mut mvhd_body = vec![0u8; 20];
    mvhd_body[12..16].copy_from_slice(&1000u32.to_be_bytes());
    mvhd_body[16..20].copy_from_slice(&5000u32.to_be_bytes());
    let mut moov_body = Vec::new();
    moov_body.extend(atom(b"mvhd", &mvhd_body));
    moov_body.extend(atom(b"udta", &atom(b"meta", &meta_body)));
    let m4a_bytes = atom(b"moov", &moov_body);
    fs::write(&m4a, &m4a_bytes).unwrap();
    let mt = read_tags(&m4a, false).unwrap();
    assert_eq!(mt.title, "Fruit");
    assert_eq!(mt.artist, "Orchard");
    assert_eq!(mt.track, 7);
    assert_eq!(mt.dur, 5000);

    // OGG Opus
    let opus = dir.path().join("voice.opus");
    let mut ob = Vec::new();
    ob.extend_from_slice(b"OggS");
    ob.extend_from_slice(&[0u8; 2]);
    ob.extend_from_slice(&(48000u64 * 3).to_le_bytes());
    ob.resize(32, 0);
    ob.extend_from_slice(b"OpusHead");
    ob.extend_from_slice(b"OpusTags");
    ob.extend_from_slice(&4u32.to_le_bytes());
    ob.extend_from_slice(b"opus");
    ob.extend_from_slice(&1u32.to_le_bytes());
    let tag = b"TITLE=Podcast Ep";
    ob.extend_from_slice(&(tag.len() as u32).to_le_bytes());
    ob.extend_from_slice(tag);
    fs::write(&opus, &ob).unwrap();
    let ot = read_tags(&opus, false).unwrap();
    assert_eq!(ot.title, "Podcast Ep");
    assert_eq!(ot.khz, 48);
    assert_eq!(ot.dur, 3000);
}

#[test]
fn damaged_m4a_and_ogg_headers_do_not_panic_or_loop() {
    let dir = tempfile::tempdir().unwrap();

    // 8-byte atom followed by an extended-size atom whose 64-bit length wraps pos back to 0.
    let m4a = dir.path().join("damaged.m4a");
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&8u32.to_be_bytes());
    bytes.extend_from_slice(b"free");
    bytes.extend_from_slice(&1u32.to_be_bytes());
    bytes.extend_from_slice(b"free");
    bytes.extend_from_slice(&(u64::MAX - 7).to_be_bytes());
    fs::write(&m4a, &bytes).unwrap();
    let mt = read_tags(&m4a, true).unwrap();
    assert_eq!(mt.title, "damaged");

    // Vorbis header with a zero sample rate should fall back to 44.1 kHz rather than 1 Hz.
    let ogg = dir.path().join("zero_sr.ogg");
    let mut ob = Vec::new();
    ob.extend_from_slice(b"OggS");
    ob.extend_from_slice(&[0u8; 2]);
    ob.extend_from_slice(&44100u64.to_le_bytes());
    ob.resize(32, 0);
    ob.extend_from_slice(b"\x01vorbis");
    ob.extend_from_slice(&[0u8; 9]); // version (4), channels (1), sample_rate = 0 (4)
    fs::write(&ogg, &ob).unwrap();
    let ot = read_tags(&ogg, false).unwrap();
    assert_eq!(ot.khz, 44);
    assert_eq!(ot.dur, 1000);
}

#[test]
fn wav_metadata_skips_large_padded_chunks() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("with-padding.wav");
    let chunk = |kind: &[u8; 4], body: &[u8]| {
        let mut bytes = kind.to_vec();
        bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
        bytes.extend_from_slice(body);
        if body.len() % 2 != 0 {
            bytes.push(0);
        }
        bytes
    };
    let mut format = vec![0; 16];
    format[0..2].copy_from_slice(&1u16.to_le_bytes());
    format[2..4].copy_from_slice(&1u16.to_le_bytes());
    format[4..8].copy_from_slice(&48000u32.to_le_bytes());
    format[8..12].copy_from_slice(&96000u32.to_le_bytes());
    format[12..14].copy_from_slice(&2u16.to_le_bytes());
    format[14..16].copy_from_slice(&16u16.to_le_bytes());
    let format = chunk(b"fmt ", &format);
    let junk = chunk(b"JUNK", &vec![0; 8193]);
    let data = chunk(b"data", &vec![0; 96000]);
    for leading_chunks in [[&junk, &format], [&format, &junk]] {
        let mut body = b"WAVE".to_vec();
        for chunk in leading_chunks {
            body.extend_from_slice(chunk);
        }
        body.extend_from_slice(&data);
        fs::write(&wav, chunk(b"RIFF", &body)).unwrap();
        let tags = read_tags(&wav, false).unwrap();
        assert_eq!((tags.khz, tags.kbps, tags.dur), (48, 768, 1000));
    }
}

#[test]
fn local_tag_regression_wav_duration_counts_only_audio_that_exists() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("short-copy.wav");
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + 192_000u32).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes()); // PCM
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(48_000u32.to_le_bytes());
    bytes.extend(192_000u32.to_le_bytes());
    bytes.extend(4u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(192_000u32.to_le_bytes());
    bytes.resize(bytes.len() + 48_000, 0);
    fs::write(&wav, bytes).unwrap();

    let tags = read_tags(&wav, false).unwrap();
    assert_eq!((tags.khz, tags.kbps, tags.dur), (48, 1536, 250));
}

#[test]
fn m4a_metadata_reads_the_sample_rate_from_the_audio_entry() {
    let dir = tempfile::tempdir().unwrap();
    let m4a = dir.path().join("audio.m4a");
    let atom = |name: &[u8; 4], body: &[u8]| {
        let mut bytes = ((8 + body.len()) as u32).to_be_bytes().to_vec();
        bytes.extend_from_slice(name);
        bytes.extend_from_slice(body);
        bytes
    };
    let mut audio_entry = [0; 28];
    audio_entry[6..8].copy_from_slice(&1u16.to_be_bytes());
    audio_entry[16..18].copy_from_slice(&2u16.to_be_bytes());
    audio_entry[18..20].copy_from_slice(&16u16.to_be_bytes());
    audio_entry[24..28].copy_from_slice(&(44100u32 << 16).to_be_bytes());
    let mut stsd = vec![0; 4];
    stsd.extend_from_slice(&1u32.to_be_bytes());
    stsd.extend(atom(b"mp4a", &audio_entry));
    let mut bytes = atom(b"stsd", &stsd);
    for name in [b"stbl", b"minf", b"mdia", b"trak", b"moov"] {
        bytes = atom(name, &bytes);
    }
    fs::write(&m4a, bytes).unwrap();
    assert_eq!(read_tags(&m4a, false).unwrap().khz, 44);
}

#[tokio::test]
async fn native_proxy_only_serves_registered_streams() {
    use soranix_core::http_server::{start_media_server, StreamProxyRegistry};
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let server = start_media_server(StreamProxyRegistry::new(), client.clone())
        .await
        .unwrap();
    for path in ["/", "/index.html", "/local/file", "/proxy/stream/unknown"] {
        let url = format!("http://{}{path}", server.addr);
        assert_eq!(client.get(url).send().await.unwrap().status(), 404);
    }
    let url = format!("http://{}/proxy/stream/unknown", server.addr);
    assert_eq!(
        client
            .get(url)
            .header("Host", "invalid.example")
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::BAD_REQUEST
    );
}
