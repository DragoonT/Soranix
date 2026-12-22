// Lightweight zero-dependency audio tag, cover, bitrate, sample-rate, and lyrics reader
// for Soranix Local Player. Supports MP3 (ID3v2 + MPEG frame header), FLAC, M4A/MP4,
// OGG/Opus, and WAV. Falls back to filename parsing when tags are absent.
'use strict';
const fs = require('fs');
const path = require('path');

const PLAYABLE_EXT = new Set(['.mp3', '.m4a', '.aac', '.flac', '.ogg', '.opus', '.wav', '.webm']);
const UNSUPPORTED_EXT = new Set(['.wma', '.ape', '.alac', '.aiff', '.aif', '.mpc', '.wv']);
const MIME_BY_EXT = {
  '.mp3': 'audio/mpeg', '.m4a': 'audio/mp4', '.aac': 'audio/aac', '.flac': 'audio/flac',
  '.ogg': 'audio/ogg', '.opus': 'audio/opus', '.wav': 'audio/wav', '.webm': 'audio/webm',
};
const COVER_NAMES = ['cover.jpg', 'cover.jpeg', 'cover.png', 'folder.jpg', 'folder.jpeg', 'folder.png', 'front.jpg', 'front.png', 'album.jpg', 'album.png'];

function readSlice(fd, offset, length) {
  const buf = Buffer.alloc(length);
  const n = fs.readSync(fd, buf, 0, length, offset);
  return n < length ? buf.subarray(0, n) : buf;
}

function decodeId3Text(buf, enc) {
  if (!buf || !buf.length) return '';
  if (enc === 1 || enc === 2) {
    // UTF-16 with or without BOM
    let start = 0, be = enc === 2;
    if (buf.length >= 2 && buf[0] === 0xff && buf[1] === 0xfe) { start = 2; be = false; }
    else if (buf.length >= 2 && buf[0] === 0xfe && buf[1] === 0xff) { start = 2; be = true; }
    let sub = buf.subarray(start);
    if (sub.length % 2 === 1) sub = sub.subarray(0, sub.length - 1);
    if (be) {
      const sw = Buffer.allocUnsafe(sub.length);
      for (let i = 0; i < sub.length; i += 2) { sw[i] = sub[i + 1]; sw[i + 1] = sub[i]; }
      sub = sw;
    }
    return sub.toString('utf16le').replace(/\u0000+$/g, '').trim();
  }
  if (enc === 3) return buf.toString('utf8').replace(/\u0000+$/g, '').trim();
  return buf.toString('latin1').replace(/\u0000+$/g, '').trim();
}

function syncsafe(b, o) {
  return ((b[o] & 0x7f) << 21) | ((b[o + 1] & 0x7f) << 14) | ((b[o + 2] & 0x7f) << 7) | (b[o + 3] & 0x7f);
}

// what is read from a file: raised when more is (saved songs are then read again, once)
const TAGS_V = 2;

/* ---- FLAC and OGG / Opus comments: one NAME=value ---- */
function vorbisTag(out, k, v) {
  if (k === 'TITLE') out.title = v;
  else if (k === 'ARTIST') out.artist = out.artist ? out.artist + ', ' + v : v;
  else if (k === 'ALBUM') out.album = v;
  else if (k === 'ALBUMARTIST' || k === 'ALBUM ARTIST') { if (v && !out.albumArtist) out.albumArtist = v; }
  else if (k === 'TRACKNUMBER') out.track = parseInt(v, 10) || 0;
  else if (k === 'DISCNUMBER') out.disc = parseInt(v, 10) || 0;
  else if (k === 'COMPILATION') out.comp = v === '1';
  else if (k === 'DATE' || k === 'YEAR') out.year = parseInt(v, 10) || 0;
  else if (k === 'LYRICS' || k === 'UNSYNCEDLYRICS') out.lyrics = v;
}

/* ---- MP3 (ID3v2.3 / ID3v2.4 + MPEG frame header) ---- */
const MP3_BR_V1_L3 = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0];
const MP3_BR_V2_L3 = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0];
const MP3_SR = { 3: [44100, 48000, 32000], 2: [22050, 24000, 16000], 0: [11025, 12000, 8000] };

function parseMp3(fd, size, wantCover) {
  const out = {};
  const head = readSlice(fd, 0, Math.min(size, 10));
  let audioStart = 0;
  if (head.length === 10 && head.toString('ascii', 0, 3) === 'ID3') {
    const ver = head[3];
    const tagSize = syncsafe(head, 6);
    audioStart = 10 + tagSize;
    const readLen = Math.min(tagSize, wantCover ? 8 * 1024 * 1024 : 512 * 1024);
    const tag = readSlice(fd, 10, readLen);
    let pos = 0;
    while (pos + 10 <= tag.length) {
      const id = tag.toString('ascii', pos, pos + 4);
      if (!/^[A-Z0-9]{4}$/.test(id)) break;
      const fsize = ver === 4 ? syncsafe(tag, pos + 4) : tag.readUInt32BE(pos + 4);
      if (fsize <= 0 || pos + 10 + fsize > tag.length) break;
      const data = tag.subarray(pos + 10, pos + 10 + fsize);
      pos += 10 + fsize;
      if (id === 'TIT2') out.title = decodeId3Text(data.subarray(1), data[0]);
      else if (id === 'TPE1') out.artist = decodeId3Text(data.subarray(1), data[0]);
      else if (id === 'TALB') out.album = decodeId3Text(data.subarray(1), data[0]);
      else if (id === 'TRCK') out.track = parseInt(decodeId3Text(data.subarray(1), data[0]), 10) || 0;
      else if (id === 'TPE2') out.albumArtist = decodeId3Text(data.subarray(1), data[0]);
      else if (id === 'TPOS') out.disc = parseInt(decodeId3Text(data.subarray(1), data[0]), 10) || 0;
      else if (id === 'TCMP') out.comp = decodeId3Text(data.subarray(1), data[0]) === '1';
      else if (id === 'TDRC' || id === 'TYER') out.year = parseInt(decodeId3Text(data.subarray(1), data[0]), 10) || 0;
      else if (id === 'USLT' && data.length > 5 && !out.lyrics) {
        const enc = data[0];
        let p = 4; // skip enc + 3-byte lang
        if (enc === 1 || enc === 2) {
          while (p + 1 < data.length && !(data[p] === 0 && data[p + 1] === 0)) p += 2;
          p += 2;
        } else {
          while (p < data.length && data[p] !== 0) p++;
          p += 1;
        }
        if (p < data.length) out.lyrics = decodeId3Text(data.subarray(p), enc);
      } else if (id === 'APIC' && data.length > 10 && !out.hasCover) {
        out.hasCover = true;
        if (wantCover) {
          const enc = data[0];
          let p = 1;
          const mEnd = data.indexOf(0, p);
          if (mEnd > p) {
            const mime = data.toString('latin1', p, mEnd) || 'image/jpeg';
            p = mEnd + 2; // skip NUL + picture type
            if (enc === 1 || enc === 2) {
              while (p + 1 < data.length && !(data[p] === 0 && data[p + 1] === 0)) p += 2;
              p += 2;
            } else {
              while (p < data.length && data[p] !== 0) p++;
              p += 1;
            }
            if (p < data.length) out.cover = { mime, data: Buffer.from(data.subarray(p)) };
          }
        }
      }
    }
  }
  // Scan for first valid MPEG audio frame header
  const probe = readSlice(fd, audioStart, Math.min(size - audioStart, 16384));
  for (let i = 0; i + 4 <= probe.length; i++) {
    if (probe[i] === 0xff && (probe[i + 1] & 0xe0) === 0xe0) {
      const mpegVer = (probe[i + 1] >> 3) & 3;
      const layer = (probe[i + 1] >> 1) & 3;
      const brIdx = (probe[i + 2] >> 4) & 15;
      const srIdx = (probe[i + 2] >> 2) & 3;
      const sr = MP3_SR[mpegVer]?.[srIdx] || 0;
      const br = (mpegVer === 3 ? MP3_BR_V1_L3 : MP3_BR_V2_L3)[brIdx] || 0;
      if (layer === 1 && sr && br) {
        out.khz = Math.round(sr / 1000);
        out.kbps = br;
        // Check Xing/Info VBR header for accurate frame count. It sits after the frame's side
        // info, which is shorter for mono (channel mode 3): MPEG-1 32 / 17 bytes, MPEG-2 17 / 9.
        const mono = ((probe[i + 3] >> 6) & 3) === 3;
        const xOff = i + 4 + (mpegVer === 3 ? (mono ? 17 : 32) : (mono ? 9 : 17));
        let durMs = 0;
        if (xOff + 12 <= probe.length) {
          const xTag = probe.toString('ascii', xOff, xOff + 4);
          if (xTag === 'Xing' || xTag === 'Info') {
            const flags = probe.readUInt32BE(xOff + 4);
            if (flags & 1) {
              const frames = probe.readUInt32BE(xOff + 8);
              const spf = mpegVer === 3 ? 1152 : 576;
              durMs = Math.round((frames * spf / sr) * 1000);
              if (durMs > 1000) out.kbps = Math.round(((size - audioStart) * 8) / durMs);
            }
          }
        }
        if (!durMs && br > 0) durMs = Math.round(((size - audioStart) * 8) / br);
        out.dur = durMs;
        break;
      }
    }
  }
  return out;
}

/* ---- FLAC ---- */
function parseFlac(fd, size, wantCover) {
  const out = {};
  // an ID3v2 tag (or a few) can come before the FLAC stream (some taggers, C2PA content
  // credentials): skip them, as ffmpeg does
  let start = 0;
  for (let n = 0; n < 4; n++) {
    const id3 = readSlice(fd, start, 10);
    if (id3.length < 10 || id3.toString('ascii', 0, 3) !== 'ID3') break;
    start += 10 + syncsafe(id3, 6) + (id3[5] & 0x10 ? 10 : 0);
  }
  const sig = readSlice(fd, start, 4);
  if (sig.toString('ascii') !== 'fLaC') return out;
  let pos = start + 4;
  for (let iter = 0; iter < 64 && pos + 4 <= size; iter++) {
    const hdr = readSlice(fd, pos, 4);
    const last = (hdr[0] & 0x80) !== 0;
    const type = hdr[0] & 0x7f;
    const len = (hdr[1] << 16) | (hdr[2] << 8) | hdr[3];
    pos += 4;
    if (type === 0 && len >= 18) {
      const b = readSlice(fd, pos, 18);
      const sr = (b[10] << 12) | (b[11] << 4) | (b[12] >> 4);
      const totalSamples = ((b[13] & 0x0f) * 4294967296) + b.readUInt32BE(14);
      if (sr > 0) {
        out.khz = Math.round(sr / 1000);
        if (totalSamples > 0) {
          out.dur = Math.round((totalSamples / sr) * 1000);
          if (out.dur > 1000) out.kbps = Math.round(((size - start) * 8) / out.dur);
        }
      }
    } else if (type === 4 && len < 1024 * 1024) {
      const b = readSlice(fd, pos, len);
      let p = 0;
      if (p + 4 <= b.length) {
        const vlen = b.readUInt32LE(p); p += 4 + vlen;
        if (p + 4 <= b.length) {
          const count = b.readUInt32LE(p); p += 4;
          for (let i = 0; i < count && p + 4 <= b.length; i++) {
            const clen = b.readUInt32LE(p); p += 4;
            if (p + clen > b.length) break;
            const s = b.toString('utf8', p, p + clen); p += clen;
            const eq = s.indexOf('=');
            if (eq > 0) {
              const k = s.slice(0, eq).toUpperCase(), v = s.slice(eq + 1).trim();
              vorbisTag(out, k, v);
            }
          }
        }
      }
    } else if (type === 6) {
      out.hasCover = true;
      if (wantCover && !out.cover && len < 10 * 1024 * 1024) {
        const b = readSlice(fd, pos, len);
        let p = 4; // picture type
        if (p + 4 <= b.length) {
          const mlen = b.readUInt32BE(p); p += 4;
          const mime = b.toString('ascii', p, p + mlen) || 'image/jpeg'; p += mlen;
          const dlen = b.readUInt32BE(p); p += 4 + dlen + 16; // desc + w/h/depth/colors
          if (p + 4 <= b.length) {
            const ilen = b.readUInt32BE(p); p += 4;
            if (p + ilen <= b.length) out.cover = { mime, data: Buffer.from(b.subarray(p, p + ilen)) };
          }
        }
      }
    }
    pos += len;
    if (last) break;
  }
  return out;
}

/* ---- WAV ---- */
function parseWav(fd, size) {
  const out = {};
  const b = readSlice(fd, 0, Math.min(size, 4096));
  if (b.length < 44 || b.toString('ascii', 0, 4) !== 'RIFF' || b.toString('ascii', 8, 12) !== 'WAVE') return out;
  let pos = 12, byteRate = 0, dataSize = 0;
  while (pos + 8 <= b.length) {
    const id = b.toString('ascii', pos, pos + 4);
    const len = b.readUInt32LE(pos + 4);
    pos += 8;
    if (id === 'fmt ' && pos + 16 <= b.length) {
      const sr = b.readUInt32LE(pos + 4);
      byteRate = b.readUInt32LE(pos + 8);
      if (sr > 0) out.khz = Math.round(sr / 1000);
      if (byteRate > 0) out.kbps = Math.round((byteRate * 8) / 1000);
    } else if (id === 'data') {
      dataSize = len;
      break;
    }
    pos += len + (len & 1);
  }
  if (byteRate > 0 && dataSize > 0) out.dur = Math.round((dataSize / byteRate) * 1000);
  return out;
}

/* ---- M4A / MP4 ---- */
function parseMp4(fd, size, wantCover) {
  const out = {};
  const walkAtoms = (start, end, depth = 0) => {
    if (depth > 8) return;
    let pos = start;
    while (pos + 8 <= end) {
      const hdr = readSlice(fd, pos, 8);
      let len = hdr.readUInt32BE(0);
      const name = hdr.toString('latin1', 4, 8);
      let body = pos + 8;
      if (len === 1 && pos + 16 <= end) {
        const ext = readSlice(fd, pos + 8, 8);
        len = Number(ext.readBigUInt64BE(0));
        body = pos + 16;
      } else if (len === 0) {
        len = end - pos;
      }
      if (len < 8 || pos + len > end) break;
      const next = pos + len;
      if (name === 'moov' || name === 'udta' || name === 'ilst' || name === 'trak' || name === 'mdia' || name === 'minf' || name === 'stbl') {
        walkAtoms(body, next, depth + 1);
      } else if (name === 'meta') {
        walkAtoms(body + 4, next, depth + 1);
      } else if (name === 'mvhd') {
        const b = readSlice(fd, body, Math.min(32, next - body));
        const ver = b[0];
        const ts = ver === 1 ? b.readUInt32BE(20) : b.readUInt32BE(12);
        const dur = ver === 1 ? Number(b.readBigUInt64BE(24)) : b.readUInt32BE(16);
        if (ts > 0 && dur > 0) {
          out.dur = Math.round((dur / ts) * 1000);
          if (out.dur > 1000) out.kbps = Math.round((size * 8) / out.dur);
        }
      } else if (name === 'stsd' && next - body > 40) {
        const b = readSlice(fd, body, Math.min(96, next - body));
        // entry starts at +8, sampleRate (16.16 fixed) at +32 inside AudioSampleEntry
        const srOff = 8 + 24;
        if (srOff + 2 <= b.length) {
          const sr = b.readUInt16BE(srOff);
          if (sr >= 8000 && sr <= 192000) out.khz = Math.round(sr / 1000);
        }
      } else if (depth >= 2 && (name === '\xa9nam' || name === '\xa9ART' || name === '\xa9alb' || name === '\xa9day' || name === '\xa9lyr' || name === 'trkn' || name === 'aART' || name === 'disk' || name === 'cpil' || name === 'covr')) {
        const dLen = next - body;
        if (name === 'covr') {
          out.hasCover = true;
          if (wantCover && !out.cover && dLen < 10 * 1024 * 1024) {
            const b = readSlice(fd, body, dLen);
            if (b.length > 16 && b.toString('ascii', 4, 8) === 'data') {
              const type = b.readUInt32BE(8);
              out.cover = { mime: type === 14 ? 'image/png' : 'image/jpeg', data: Buffer.from(b.subarray(16)) };
            }
          }
        } else if (dLen > 16 && dLen < 256 * 1024) {
          const b = readSlice(fd, body, dLen);
          if (b.toString('ascii', 4, 8) === 'data') {
            const payload = b.subarray(16);
            if (name === 'trkn' && payload.length >= 4) out.track = payload.readUInt16BE(2);
            else if (name === 'disk') out.disc = payload.length >= 4 ? payload.readUInt16BE(2) : 0;
            else if (name === 'cpil') out.comp = payload[0] === 1;
            else {
              const txt = payload.toString('utf8').replace(/\u0000+$/g, '').trim();
              if (name === '\xa9nam') out.title = txt;
              else if (name === '\xa9ART') out.artist = txt;
              else if (name === '\xa9alb') out.album = txt;
              else if (name === 'aART') out.albumArtist = txt;
              else if (name === '\xa9day') out.year = parseInt(txt, 10) || 0;
              else if (name === '\xa9lyr') out.lyrics = txt;
            }
          }
        }
      }
      pos = next;
    }
  };
  walkAtoms(0, size);
  return out;
}

/* ---- OGG / Opus ---- */
function parseOgg(fd, size) {
  const out = {};
  const head = readSlice(fd, 0, Math.min(size, 65536));
  if (head.toString('ascii', 0, 4) !== 'OggS') return out;
  let sr = 48000;
  const opusIdx = head.indexOf('OpusHead');
  const vorbIdx = head.indexOf('\x01vorbis');
  if (opusIdx >= 0) { sr = 48000; out.khz = 48; }
  else if (vorbIdx >= 0 && vorbIdx + 16 <= head.length) {
    sr = head.readUInt32LE(vorbIdx + 12) || 44100;
    out.khz = Math.round(sr / 1000);
  }
  const tagIdx = head.indexOf('OpusTags');
  const vTagIdx = head.indexOf('\x03vorbis');
  const start = tagIdx >= 0 ? tagIdx + 8 : vTagIdx >= 0 ? vTagIdx + 7 : -1;
  if (start > 0 && start + 4 <= head.length) {
    let p = start;
    const vlen = head.readUInt32LE(p); p += 4 + vlen;
    if (p + 4 <= head.length) {
      const count = head.readUInt32LE(p); p += 4;
      for (let i = 0; i < count && p + 4 <= head.length; i++) {
        const clen = head.readUInt32LE(p); p += 4;
        if (p + clen > head.length) break;
        const s = head.toString('utf8', p, p + clen); p += clen;
        const eq = s.indexOf('=');
        if (eq > 0) {
          const k = s.slice(0, eq).toUpperCase(), v = s.slice(eq + 1).trim();
          vorbisTag(out, k, v);
        }
      }
    }
  }
  // Last OggS page granule position for duration
  const tailLen = Math.min(size, 65536);
  const tail = readSlice(fd, size - tailLen, tailLen);
  const lastOgg = tail.lastIndexOf('OggS');
  if (lastOgg >= 0 && lastOgg + 14 <= tail.length && sr > 0) {
    const gran = Number(tail.readBigInt64LE(lastOgg + 6));
    if (gran > 0) {
      out.dur = Math.round((gran / sr) * 1000);
      if (out.dur > 1000) out.kbps = Math.round((size * 8) / out.dur);
    }
  }
  return out;
}

/* (covers: a folder's answer, kept while many of its files are read: it's asked once, not for every song) */
function findFolderCover(dir, covers) {
  if (covers?.has(dir)) return covers.get(dir);
  const found = lookForCover(dir); covers?.set(dir, found); return found;
}
function lookForCover(dir) {
  for (const name of COVER_NAMES) {
    const p = path.join(dir, name);
    try { if (fs.statSync(p).isFile()) return p; } catch {}
  }
  return '';
}

function readTags(filePath, wantCover = false, covers = null) {
  const ext = path.extname(filePath).toLowerCase();
  const base = path.basename(filePath, ext);
  const st = fs.statSync(filePath);
  const playable = PLAYABLE_EXT.has(ext);
  let meta = {};
  if (playable && st.size > 0) {
    const fd = fs.openSync(filePath, 'r');
    try {
      if (ext === '.mp3') meta = parseMp3(fd, st.size, wantCover);
      else if (ext === '.flac') meta = parseFlac(fd, st.size, wantCover);
      else if (ext === '.wav') meta = parseWav(fd, st.size);
      else if (ext === '.m4a' || ext === '.aac') meta = parseMp4(fd, st.size, wantCover);
      else if (ext === '.ogg' || ext === '.opus') meta = parseOgg(fd, st.size);
    } catch {} finally { fs.closeSync(fd); }
  }
  // Filename fallback ("Artist - Title" or bare filename)
  let title = meta.title || '', artist = meta.artist || '';
  if (!title) {
    const dash = base.match(/^(.+?)\s+-\s+(.+)$/);
    if (dash) { if (!artist) artist = dash[1].trim(); title = dash[2].trim(); }
    else title = base;
  }
  const lrcPath = path.join(path.dirname(filePath), base + '.lrc');
  let hasLrc = false;
  try { hasLrc = fs.statSync(lrcPath).isFile(); } catch {}
  const folderCover = !meta.hasCover ? findFolderCover(path.dirname(filePath), covers) : '';
  return {
    title, artist, album: meta.album || '', track: meta.track || 0, year: meta.year || 0,
    albumArtist: meta.albumArtist || '', disc: meta.disc || 0, comp: !!meta.comp, v: TAGS_V,
    dur: meta.dur || 0, kbps: meta.kbps || 0, khz: meta.khz || 0,
    fmt: ext.slice(1).toUpperCase(), playable,
    hasCover: !!(meta.hasCover || folderCover),
    folderCover,
    cover: meta.cover || null,
    hasLrc,
    hasLyrics: !!(hasLrc || meta.lyrics),
    lyrics: wantCover ? (meta.lyrics || '') : '',
    mtimeMs: st.mtimeMs, size: st.size,
  };
}

module.exports = { PLAYABLE_EXT, UNSUPPORTED_EXT, MIME_BY_EXT, TAGS_V, readTags };
